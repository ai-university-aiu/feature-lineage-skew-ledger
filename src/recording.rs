// Import the JSON value type and macro - Purpose: Build records as JSON documents
use serde_json::{json, Value};
// Import the clock helpers - Purpose: Check windows
use crate::clock_source::clock_source_parse_timestamp;
// Import the content addressing helpers - Purpose: Validate hashes
use crate::content_addressing::content_addressing_is_valid_hash;
// Import the record helpers - Purpose: Read fields and name families
use crate::data_model::{data_model_flag, data_model_is_semantic_version, data_model_text, Family};
// Import the error types - Purpose: Report failures
use crate::error_model::{error_model_invalid_input, error_model_new, ErrorKind, LedgerResult};
// Import the append function - Purpose: Add records to chains
use crate::hash_chain::hash_chain_append;
// Import the store interface - Purpose: Read the latest entries
use crate::ledger_store::LedgerStore;
// Import the policy helpers - Purpose: Resolve thresholds and waiver limits
use crate::audit_policy::{audit_policy_number, audit_policy_threshold};
// Import the verdict rule - Purpose: Decide pass or breach
use crate::skew_evaluation::{skew_evaluation_decide_verdict, skew_evaluation_is_valid_metric};
// Import the waiver rules - Purpose: Check waivers before recording them
use crate::waiver::waiver_validate_request;

// Define the recording context structure - Purpose: Carry the settings every recording shares
pub struct RecordingContext {
    // Field holding who is recording - Purpose: Fill recorded_by from the caller, never from input records
    pub recorded_by: String,
    // Field holding the current time text - Purpose: Fill recorded_at from the clock
    pub now: String,
    // Field marking a backfill - Purpose: Tag backfill records
    pub is_backfill: bool,
    // Field forcing a new entry - Purpose: Override idempotent recording
    pub force_new_entry: bool,
    // Field holding defaults for entry fields - Purpose: Fill fields the manifest leaves out; keys are commit_hash, artifact_location, producer_job, consumer_model_identifier
    pub defaults: Value,
    // Field holding the lineage sources list - Purpose: Record where the facts came from
    pub lineage_sources: Value,
    // Field holding the audit policy - Purpose: Supply fallback thresholds and waiver limits
    pub policy: Value,
    // Field holding the signing seed - Purpose: Sign signoffs when a key is given
    pub signing_seed: Option<String>,
}

// Define a constant list of the fields that make two entries the same - Purpose: Support idempotent recording
const RECORDING_SUBJECT_FIELDS: [&str; 7] = ["feature_version", "commit_hash", "artifact_location", "producer_job", "consumer_model_identifier", "transform_hash", "is_backfill"];

// Define a function called recording_text_or_null with parameters feature, field, and context - Purpose: Take a text field from the manifest, else from the defaults, else null
fn recording_text_or_null(feature: &Value, field: &str, context: &RecordingContext) -> Value {
    // Return the manifest value, the default, or null - Purpose: Give manifest facts priority over flags
    [feature.get(field), context.defaults.get(field)].into_iter().flatten().find(|value| value.is_string()).cloned().unwrap_or(Value::Null)
}

// Define a function called recording_validate_feature with parameters feature and context - Purpose: Check one manifest feature before anything is written
fn recording_validate_feature(feature: &Value, context: &RecordingContext) -> LedgerResult<()> {
    // Create the identifier text - Purpose: Name the feature in errors
    let identifier = data_model_text(feature, "feature_identifier");
    // Conditional block: If the transform hash is not a sha256 value - Purpose: The ledger stores only well-formed opaque hashes
    if !content_addressing_is_valid_hash(data_model_text(feature, "transform_hash")) {
        // Return an invalid input error - Purpose: Exit code two
        return Err(error_model_invalid_input("the transform_hash must be sha256: followed by 64 lowercase hexadecimal characters", identifier));
    }
    // Conditional block: If the version is not semantic - Purpose: Versions must be three-part labels
    if !data_model_is_semantic_version(data_model_text(feature, "feature_version")) {
        // Return an invalid input error - Purpose: Exit code two
        return Err(error_model_invalid_input("the feature_version must be a semantic version such as 2.1.0", identifier));
    }
    // Create the artifact location - Purpose: Check its form
    let location = recording_text_or_null(feature, "artifact_location", context);
    // Conditional block: If the location has an unsupported scheme - Purpose: Only local paths, gs://, s3://, and abfss:// are accepted
    if location.as_str().map(|text| text.contains("://") && !["gs://", "s3://", "abfss://"].iter().any(|prefix| text.starts_with(prefix))).unwrap_or(false) {
        // Return an invalid input error - Purpose: Exit code two
        return Err(error_model_invalid_input("the artifact_location must be a local path, gs://, s3://, or abfss://", identifier));
    }
    // Return success - Purpose: The feature may be recorded
    Ok(())
}

// Define a function called recording_resolve_threshold with parameters measurement and context - Purpose: Find the threshold from the measurement or the policy
fn recording_resolve_threshold(measurement: &Value, context: &RecordingContext) -> LedgerResult<f64> {
    // Return the measurement threshold, else the policy threshold, else an error - Purpose: Never guess a threshold
    measurement.get("threshold").and_then(|value| value.as_f64()).or_else(|| audit_policy_threshold(&context.policy, data_model_text(measurement, "metric"))).ok_or_else(|| error_model_new(ErrorKind::MissingThreshold, "no threshold in the statistics or the audit policy", data_model_text(measurement, "feature_identifier")))
}

// Define a function called recording_append_skew_record with parameters store, entry, measurement, record_kind, window, and context - Purpose: Append one skew record with its verdict
pub fn recording_append_skew_record(store: &dyn LedgerStore, entry: &Value, measurement: &Value, record_kind: &str, window: Option<(String, String)>, context: &RecordingContext) -> LedgerResult<Value> {
    // Create the threshold - Purpose: Needed for the verdict
    let threshold = recording_resolve_threshold(measurement, context)?;
    // Create the metric and numbers - Purpose: Read the measurement
    let (metric, baseline, observed) = (data_model_text(measurement, "metric"), measurement["baseline_value"].as_f64().unwrap_or(0.0), measurement["observed_value"].as_f64().unwrap_or(0.0));
    // Create the window start and end - Purpose: Use the override, the measurement window, or the recording time
    let (start, end) = window.unwrap_or_else(|| (measurement.get("window_start").and_then(|value| value.as_str()).unwrap_or(&context.now).to_string(), measurement.get("window_end").and_then(|value| value.as_str()).unwrap_or(&context.now).to_string()));
    // Conditional block: If a time is invalid or the end is before the start - Purpose: Refuse impossible windows
    if clock_source_parse_timestamp(&start).is_none() || clock_source_parse_timestamp(&end).is_none() || clock_source_parse_timestamp(&end) < clock_source_parse_timestamp(&start) {
        // Return an invalid input error - Purpose: Exit code two
        return Err(error_model_invalid_input("the window must use YYYY-MM-DDTHH:MM:SSZ and end no earlier than it starts", data_model_text(measurement, "feature_identifier")));
    }
    // Create the record - Purpose: Build it before linking and naming
    let record = json!({"skew_record_identifier": "", "schema_version": "1", "entry_identifier": data_model_text(entry, "entry_identifier"), "feature_identifier": data_model_text(entry, "feature_identifier"), "chain_key": data_model_text(entry, "feature_identifier"), "sequence_number": 0, "previous_record_identifier": null, "record_kind": record_kind, "window_start": start, "window_end": end, "metric": metric, "baseline_value": baseline, "observed_value": observed, "threshold": threshold, "verdict": skew_evaluation_decide_verdict(metric, baseline, observed, threshold), "is_backfill": context.is_backfill, "statistics_source": data_model_text(measurement, "statistics_source"), "recorded_at": context.now, "recorded_by": context.recorded_by});
    // Return the appended record - Purpose: Link and name it
    hash_chain_append(store, Family::SkewRecord, data_model_text(entry, "feature_identifier"), &record, None)
}

// Define a function called recording_check_measurements with parameters measurements, features, and context - Purpose: Validate every measurement before any record is written
fn recording_check_measurements(measurements: &[Value], features: &[Value], context: &RecordingContext) -> LedgerResult<()> {
    // Loop block: For each measurement - Purpose: Check it fully
    for measurement in measurements {
        // Create the matching feature - Purpose: Find the manifest feature it measures
        let feature = features.iter().find(|feature| data_model_text(feature, "feature_identifier") == data_model_text(measurement, "feature_identifier"));
        // Conditional block: If the feature is not in the manifest - Purpose: A source that disagrees with the manifest exits two
        if feature.is_none() {
            // Return an invalid input error - Purpose: Name the feature
            return Err(error_model_invalid_input("the statistics name a feature that is not in the manifest", data_model_text(measurement, "feature_identifier")));
        }
        // Conditional block: If the measurement names another version - Purpose: A source that disagrees with the manifest exits two
        if feature.map(|found| !data_model_text(measurement, "feature_version").is_empty() && data_model_text(measurement, "feature_version") != data_model_text(found, "feature_version")).unwrap_or(false) {
            // Return an invalid input error - Purpose: Name the feature
            return Err(error_model_invalid_input("the statistics name a different feature_version than the manifest", data_model_text(measurement, "feature_identifier")));
        }
        // Conditional block: If the metric is unknown - Purpose: Only the five metrics are accepted
        if !skew_evaluation_is_valid_metric(data_model_text(measurement, "metric")) {
            // Return an invalid input error - Purpose: Name the metric
            return Err(error_model_invalid_input("unknown metric", data_model_text(measurement, "metric")));
        }
        // Check the threshold can be found - Purpose: Fail with missing_threshold before writing anything
        recording_resolve_threshold(measurement, context)?;
    }
    // Return success - Purpose: All measurements are usable
    Ok(())
}

// Define a function called recording_record_features with parameters store, features, measurements, and context - Purpose: Append an entry per feature and a baseline skew record per measurement
pub fn recording_record_features(store: &dyn LedgerStore, features: &[Value], measurements: &[Value], context: &RecordingContext) -> LedgerResult<Vec<Value>> {
    // Loop block: For each feature - Purpose: Validate everything before writing anything
    for feature in features {
        // Validate the feature - Purpose: Stop early on bad input
        recording_validate_feature(feature, context)?;
    }
    // Validate the measurements - Purpose: Stop early on bad input
    recording_check_measurements(measurements, features, context)?;
    // Create a list called written with initial value empty - Purpose: Collect the outcome of each record
    let mut written: Vec<Value> = Vec::new();
    // Loop block: For each feature - Purpose: Record it and its baselines
    for feature in features {
        // Create the identifier text - Purpose: Name the chain
        let identifier = data_model_text(feature, "feature_identifier");
        // Create the candidate entry - Purpose: Build it from the manifest and defaults
        let mut candidate = json!({"entry_identifier": "", "schema_version": "1", "feature_identifier": identifier, "feature_version": data_model_text(feature, "feature_version"), "chain_key": identifier, "sequence_number": 0, "previous_record_identifier": null, "recorded_at": context.now, "recorded_by": context.recorded_by, "transform_hash": data_model_text(feature, "transform_hash"), "is_backfill": context.is_backfill, "lineage_sources": context.lineage_sources});
        // Loop block: For each optional text field - Purpose: Fill it from the manifest or the defaults
        for field in ["commit_hash", "artifact_location", "producer_job", "consumer_model_identifier"] {
            // Set the field - Purpose: Keep the supplied fact or null
            candidate[field] = recording_text_or_null(feature, field, context);
        }
        // Create the latest entry of the chain - Purpose: Detect an unchanged recording
        let latest = store.ledger_store_read_head(Family::LedgerEntry, identifier)?.filter(|value| value.is_object());
        // Conditional block: If the latest entry has the same subject and a new entry is not forced - Purpose: Idempotent recording returns the existing entry
        if !context.force_new_entry && latest.as_ref().map(|old| RECORDING_SUBJECT_FIELDS.iter().all(|field| old.get(*field) == candidate.get(*field))).unwrap_or(false) {
            // Add the existing entry marked unchanged - Purpose: Report no change
            written.push(json!({"status": "unchanged", "family": "ledger_entry", "record": latest}));
            // Skip to the next feature - Purpose: Write nothing new
            continue;
        }
        // Create the appended entry - Purpose: Add it to the chain
        let entry = hash_chain_append(store, Family::LedgerEntry, identifier, &candidate, None)?;
        // Add the entry to the outcome - Purpose: Report it
        written.push(json!({"status": "appended", "family": "ledger_entry", "record": entry}));
        // Loop block: For each measurement of this feature - Purpose: Record its baseline
        for measurement in measurements.iter().filter(|measurement| data_model_text(measurement, "feature_identifier") == identifier) {
            // Append the baseline skew record - Purpose: Provide baseline evidence for the audit gate
            let skew = recording_append_skew_record(store, &entry, measurement, "baseline", None, context)?;
            // Add it to the outcome - Purpose: Report it
            written.push(json!({"status": "appended", "family": "skew_record", "record": skew}));
        }
    }
    // Return written to the calling function - Purpose: Hand back the outcome
    Ok(written)
}

// Define a function called recording_record_skew with the monitoring facts - Purpose: Append monitoring skew records to the entry of one feature version
pub fn recording_record_skew(store: &dyn LedgerStore, feature: &str, version: &str, measurements: &[Value], window: Option<(String, String)>, context: &RecordingContext) -> LedgerResult<Vec<Value>> {
    // Create the latest entry with that version - Purpose: Find what the measurements belong to
    let entry = store.ledger_store_read_chain(Family::LedgerEntry, feature)?.into_iter().rev().find(|entry| data_model_text(entry, "feature_version") == version).ok_or_else(|| error_model_invalid_input("no ledger entry exists for that feature and version", feature))?;
    // Create the selected measurements - Purpose: Keep only the feature's own readings
    let selected: Vec<Value> = measurements.iter().filter(|measurement| data_model_text(measurement, "feature_identifier") == feature).cloned().collect();
    // Conditional block: If there are none - Purpose: Nothing would be recorded
    if selected.is_empty() {
        // Return an invalid input error - Purpose: Say what is missing
        return Err(error_model_invalid_input("the statistics hold no measurement for this feature", feature));
    }
    // Loop block: For each selected measurement - Purpose: Check thresholds before writing anything
    for measurement in &selected {
        // Check the threshold - Purpose: Fail with missing_threshold early
        recording_resolve_threshold(measurement, context)?;
    }
    // Create a list called written - Purpose: Collect the outcome
    let mut written: Vec<Value> = Vec::new();
    // Loop block: For each selected measurement - Purpose: Append it
    for measurement in &selected {
        // Append the monitoring record - Purpose: Add production evidence
        let skew = recording_append_skew_record(store, &entry, measurement, "monitoring", window.clone(), context)?;
        // Add it to the outcome - Purpose: Report it
        written.push(json!({"status": "appended", "family": "skew_record", "record": skew}));
    }
    // Return written to the calling function - Purpose: Hand back the outcome
    Ok(written)
}

// Define a function called recording_record_signoff with parameters store, request, and context - Purpose: Validate and append one approval signoff or waiver
pub fn recording_record_signoff(store: &dyn LedgerStore, request: &Value, context: &RecordingContext) -> LedgerResult<Value> {
    // Create the scope text - Purpose: Choose the rules to apply
    let scope = data_model_text(request, "scope");
    // Conditional block: If the scope is unknown - Purpose: Only three scopes exist
    if !["pre_training", "pre_production", "exception"].contains(&scope) {
        // Return an invalid input error - Purpose: Exit code two
        return Err(error_model_invalid_input("the scope must be pre_training, pre_production, or exception", "scope"));
    }
    // Loop block: For each required text field - Purpose: A signoff says who, in what role, for which model, and why
    for field in ["model_identifier", "reviewer", "role", "rationale", "expires_at"] {
        // Conditional block: If the field is empty - Purpose: Refuse incomplete signoffs
        if data_model_text(request, field).is_empty() {
            // Return an invalid input error - Purpose: Name the field
            return Err(error_model_invalid_input("a signoff needs a model_identifier, reviewer, role, rationale, and expires_at", field));
        }
    }
    // Create the expiry time - Purpose: Check it is a real time later than now
    let expiry = clock_source_parse_timestamp(data_model_text(request, "expires_at"));
    // Conditional block: If the expiry is invalid or not later than now - Purpose: A signoff must be valid when recorded
    if expiry.is_none() || expiry <= clock_source_parse_timestamp(&context.now) {
        // Return an invalid input error - Purpose: Exit code two
        return Err(error_model_invalid_input("expires_at must be a time later than now in the form YYYY-MM-DDTHH:MM:SSZ", "expires_at"));
    }
    // Conditional block: If this is a waiver - Purpose: Apply the waiver rules
    if scope == "exception" {
        // Validate the waiver - Purpose: Enforce the length limit and the unwaivable findings
        waiver_validate_request(request, &context.now, audit_policy_number(&context.policy, "maximum_waiver_days", 90))?;
    // Conditional block: Otherwise if a finding type is given - Purpose: Only waivers may name one
    } else if !data_model_text(request, "waived_finding_type").is_empty() {
        // Return an invalid input error - Purpose: Exit code two
        return Err(error_model_invalid_input("only an exception scope signoff may name a waived_finding_type", "waived_finding_type"));
    }
    // Conditional block: If an entry identifier is given but malformed - Purpose: Refuse bad references
    if !data_model_text(request, "entry_identifier").is_empty() && !content_addressing_is_valid_hash(data_model_text(request, "entry_identifier")) {
        // Return an invalid input error - Purpose: Exit code two
        return Err(error_model_invalid_input("entry_identifier must be a sha256 hash", "entry_identifier"));
    }
    // Create the record - Purpose: Build it before linking and naming
    let record = json!({"signoff_identifier": "", "schema_version": "1", "model_identifier": data_model_text(request, "model_identifier"), "entry_identifier": request.get("entry_identifier").filter(|value| !value.as_str().unwrap_or("").is_empty()), "chain_key": data_model_text(request, "model_identifier"), "sequence_number": 0, "previous_record_identifier": null, "reviewer": data_model_text(request, "reviewer"), "role": data_model_text(request, "role"), "scope": scope, "rationale": data_model_text(request, "rationale"), "waived_finding_type": request.get("waived_finding_type").filter(|value| !value.as_str().unwrap_or("").is_empty()), "recorded_at": context.now, "expires_at": data_model_text(request, "expires_at")});
    // Return the appended signoff - Purpose: Link, sign, and name it
    hash_chain_append(store, Family::ApprovalSignoff, data_model_text(request, "model_identifier"), &record, context.signing_seed.as_deref())
}

// Define a function called recording_is_backfill with parameter record - Purpose: Read the backfill tag of a record
pub fn recording_is_backfill(record: &Value) -> bool {
    // Return the flag - Purpose: One place decides what a backfill is
    data_model_flag(record, "is_backfill")
}
