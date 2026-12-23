// Import the file system - Purpose: Write the bundle folder
use std::fs;
// Import the JSON value type and macro - Purpose: Build files and the manifest
use serde_json::{json, Value};
// Import the checkpoint helper - Purpose: Include the latest checkpoint
use crate::checkpoint::checkpoint_latest;
// Import the content hash - Purpose: Hash every file
use crate::content_addressing::content_addressing_sha256_hex;
// Import the record helpers - Purpose: Read fields
use crate::data_model::{data_model_family_from_name, data_model_number, data_model_text, Family};
// Import the error types - Purpose: Report failures
use crate::error_model::{error_model_invalid_input, error_model_storage, LedgerResult};
// Import the verification report builder - Purpose: Include a verification report
use crate::ledger_verification::ledger_verification_verify_all;
// Import the store interface - Purpose: Read records
use crate::ledger_store::LedgerStore;
// Import the renderers - Purpose: Write JSON and CSV files
use crate::report_rendering::{report_rendering_json, report_rendering_records_csv};
// Import the clock helper - Purpose: Filter by time
use crate::clock_source::clock_source_parse_timestamp;

// Define the bundle filters structure - Purpose: Carry the export options
pub struct BundleFilters {
    // Field for the earliest time - Purpose: Narrow by time
    pub since: Option<String>,
    // Field for the latest time - Purpose: Narrow by time
    pub until: Option<String>,
    // Field for one feature - Purpose: Narrow to a feature
    pub feature: Option<String>,
    // Field for one model - Purpose: Narrow to a model
    pub model: Option<String>,
    // Field naming the format: json, csv, or both - Purpose: Choose whether CSV files are added
    pub format: String,
}

// Define a function called audit_bundle_accepts with the record and the filter facts - Purpose: Decide whether one record belongs in the bundle
fn audit_bundle_accepts(record: &Value, filters: &BundleFilters, limits: (Option<i64>, Option<i64>), model_features: &[String]) -> bool {
    // Create whether the record is a signoff - Purpose: Signoffs belong to models, not features
    let is_signoff = record.get("signoff_identifier").is_some();
    // Create the feature of the record - Purpose: Entries and skew records name a feature
    let feature = data_model_text(record, "feature_identifier");
    // Create the time of the record - Purpose: Apply since and until
    let time = clock_source_parse_timestamp(data_model_text(record, "recorded_at")).or_else(|| clock_source_parse_timestamp(data_model_text(record, "created_at"))).unwrap_or(0);
    // Return whether every filter accepts the record - Purpose: Keep only matching records
    limits.0.map(|limit| time >= limit).unwrap_or(true) && limits.1.map(|limit| time <= limit).unwrap_or(true) && filters.feature.as_deref().map(|wanted| is_signoff || feature == wanted).unwrap_or(true) && filters.model.as_deref().map(|model| if is_signoff { data_model_text(record, "model_identifier") == model } else { model_features.iter().any(|name| name == feature) }).unwrap_or(true)
}

// Define a function called audit_bundle_select with parameters records and filters - Purpose: Pick the records a bundle holds, sorted by chain and position
fn audit_bundle_select(records: Vec<Value>, filters: &BundleFilters) -> Vec<Value> {
    // Create the time limits - Purpose: Compare as numbers
    let limits = (filters.since.as_deref().and_then(clock_source_parse_timestamp), filters.until.as_deref().and_then(clock_source_parse_timestamp));
    // Create the model features - Purpose: A model filter picks the features that name the model
    let model_features: Vec<String> = records.iter().filter(|record| filters.model.as_deref().map(|model| data_model_text(record, "consumer_model_identifier") == model).unwrap_or(false)).map(|record| data_model_text(record, "feature_identifier").to_string()).collect();
    // Create the selected list - Purpose: Apply every filter
    let mut selected: Vec<Value> = records.into_iter().filter(|record| audit_bundle_accepts(record, filters, limits, &model_features)).collect();
    // Sort by chain key and position - Purpose: Keep the bundle deterministic
    selected.sort_by(|left, right| (data_model_text(left, "chain_key"), data_model_number(left, "sequence_number")).cmp(&(data_model_text(right, "chain_key"), data_model_number(right, "sequence_number"))));
    // Return the selected records - Purpose: Hand back the list
    selected
}

// Define the table of record files - Purpose: Name each file, its family, and its CSV columns
const AUDIT_BUNDLE_FAMILY_FILES: [(&str, &str, &[&str]); 3] = [
    // Entry for ledger entries - Purpose: Write entries.json and entries.csv
    ("entries", "ledger_entry", &["entry_identifier", "feature_identifier", "feature_version", "sequence_number", "previous_record_identifier", "recorded_at", "recorded_by", "commit_hash", "artifact_location", "producer_job", "consumer_model_identifier", "transform_hash", "is_backfill"]),
    // Entry for skew records - Purpose: Write skew_records.json and skew_records.csv
    ("skew_records", "skew_record", &["skew_record_identifier", "entry_identifier", "feature_identifier", "sequence_number", "record_kind", "window_start", "window_end", "metric", "baseline_value", "observed_value", "threshold", "verdict", "is_backfill", "statistics_source", "recorded_at"]),
    // Entry for signoffs - Purpose: Write signoffs.json and signoffs.csv
    ("signoffs", "approval_signoff", &["signoff_identifier", "model_identifier", "entry_identifier", "sequence_number", "reviewer", "role", "scope", "rationale", "waived_finding_type", "recorded_at", "expires_at"]),
];

// Define a function called audit_bundle_build_files with parameters store, selected, and filters - Purpose: Build the name and text of every bundle file
fn audit_bundle_build_files(store: &dyn LedgerStore, selected: &[Value], filters: &BundleFilters) -> LedgerResult<Vec<(String, String)>> {
    // Create the files list - Purpose: Hold each file name and text
    let mut files: Vec<(String, String)> = Vec::new();
    // Loop block: For each family file - Purpose: Write JSON and optional CSV for it
    for (name, family, columns) in AUDIT_BUNDLE_FAMILY_FILES {
        // Create the family records - Purpose: Pick those of this family
        let group: Vec<Value> = selected.iter().filter(|record| audit_bundle_family_of(record) == data_model_family_from_name(family)).cloned().collect();
        // Add the JSON file - Purpose: Always write JSON, which verify_bundle reads
        files.push((format!("{}.json", name), report_rendering_json(&Value::Array(group.clone()), false) + "\n"));
        // Conditional block: If CSV is wanted - Purpose: Add the CSV file
        if filters.format != "json" {
            // Add the CSV file - Purpose: Offer the open table format
            files.push((format!("{}.csv", name), report_rendering_records_csv(&group, columns)));
        }
    }
    // Add the checkpoint file - Purpose: Include the latest checkpoint
    files.push(("checkpoint.json".to_string(), report_rendering_json(&checkpoint_latest(store)?.unwrap_or(Value::Null), false) + "\n"));
    // Add the verification report - Purpose: Record how the ledger verified at export time
    files.push(("verification_report.json".to_string(), report_rendering_json(&ledger_verification_verify_all(store)?, false) + "\n"));
    // Sort the files by name - Purpose: Keep the manifest deterministic
    files.sort();
    // Return the files - Purpose: Hand back the list
    Ok(files)
}

// Define a function called audit_bundle_export with parameters store, destination, and filters - Purpose: Write a compliance bundle folder with a hashed manifest
pub fn audit_bundle_export(store: &dyn LedgerStore, destination: &str, filters: &BundleFilters) -> LedgerResult<Value> {
    // Conditional block: If the format is unknown - Purpose: Only three formats exist
    if !["json", "csv", "both"].contains(&filters.format.as_str()) {
        // Return an invalid input error - Purpose: Exit code two
        return Err(error_model_invalid_input("the format must be json, csv, or both", "format"));
    }
    // Conditional block: If the folder already holds a manifest - Purpose: Never overwrite evidence
    if fs::metadata(format!("{}/manifest.json", destination)).is_ok() {
        // Return a storage error - Purpose: Exit code three
        return Err(error_model_storage("the bundle folder already holds a bundle", destination));
    }
    // Create the folder - Purpose: Give the files a place
    fs::create_dir_all(destination).map_err(|failure| error_model_storage(&format!("cannot create the bundle folder: {}", failure), destination))?;
    // Create the files - Purpose: Build every file text first
    let files = audit_bundle_build_files(store, &audit_bundle_select(store.ledger_store_read_all_records()?, filters), filters)?;
    // Create the manifest entries - Purpose: List each file with its hash
    let listed: Vec<Value> = files.iter().map(|(name, text)| json!({"name": name, "sha256": content_addressing_sha256_hex(text.as_bytes())})).collect();
    // Loop block: For each file - Purpose: Write it to disk
    for (name, text) in &files {
        // Write the file - Purpose: Save the evidence
        fs::write(format!("{}/{}", destination, name), text).map_err(|failure| error_model_storage(&format!("cannot write a bundle file: {}", failure), name))?;
    }
    // Create the complete flag - Purpose: Tell the verifier whether gaps are expected
    let complete = filters.since.is_none() && filters.until.is_none() && filters.feature.is_none() && filters.model.is_none();
    // Create the manifest - Purpose: Hash every file
    let manifest = json!({"bundle_format": "1", "complete": complete, "files": listed, "latest_checkpoint_identifier": checkpoint_latest(store)?.map(|checkpoint| data_model_text(&checkpoint, "checkpoint_identifier").to_string())});
    // Write the manifest - Purpose: Save the list of hashes
    fs::write(format!("{}/manifest.json", destination), report_rendering_json(&manifest, false) + "\n").map_err(|failure| error_model_storage(&format!("cannot write the manifest: {}", failure), destination))?;
    // Return the manifest - Purpose: Tell the caller what was written
    Ok(manifest)
}

// Define a function called audit_bundle_family_of with parameter record - Purpose: Find the family of a record from the identifier field that only its family has
pub fn audit_bundle_family_of(record: &Value) -> Option<Family> {
    // Return the family whose own identifier field is present, checking entries last because other families also carry an entry reference - Purpose: Support verification and export of bundle records
    [Family::LedgerCheckpoint, Family::SkewRecord, Family::ApprovalSignoff, Family::LedgerEntry].into_iter().find(|family| record.get(crate::data_model::data_model_identifier_field(*family)).is_some())
}
