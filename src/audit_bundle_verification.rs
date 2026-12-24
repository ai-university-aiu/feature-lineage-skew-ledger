// Import the file system - Purpose: Read the bundle files
use std::fs;
// Import the JSON value type and macro - Purpose: Read files and build problems
use serde_json::{json, Value};
// Import the bundle helper - Purpose: Find the family of a record
use crate::audit_bundle::audit_bundle_family_of;
// Import the content hash helpers - Purpose: Hash files and records
use crate::content_addressing::{content_addressing_compute_identifier, content_addressing_sha256_hex};
// Import the record helpers - Purpose: Read fields
use crate::data_model::{data_model_family_from_name, data_model_family_name, data_model_identifier_field, data_model_number, data_model_previous_field, data_model_problem, data_model_text, Family};
// Import the signature helpers - Purpose: Check signatures
use crate::digital_signature::digital_signature_verify;
// Import the error types - Purpose: Report failures
use crate::error_model::{error_model_storage, LedgerResult};
// Import the signing text builder - Purpose: Rebuild what was signed
use crate::hash_chain::hash_chain_signing_text;
// Import the repeated key checker - Purpose: Refuse a bundle file that repeats a key instead of skipping it
use crate::repeated_key_checking::repeated_key_checking_check_bytes;
// Import the report builder - Purpose: Give the same report shape as the ledger
use crate::ledger_verification::ledger_verification_build_report;

// Define a function called audit_bundle_verification_file_problem with parameters type, name, and message - Purpose: Build a problem about a bundle file
fn audit_bundle_verification_file_problem(problem_type: &str, name: &str, message: &str) -> Value {
    // Return the problem object - Purpose: Name the file that is wrong
    json!({"problem_type": problem_type, "chain_family": "", "chain_key": "", "sequence_number": 0, "record_identifier": "", "file_name": name, "message": message})
}

// Define a function called audit_bundle_verification_read_json with parameters bundle and name - Purpose: Read one bundle file as JSON
fn audit_bundle_verification_read_json(bundle: &str, name: &str) -> LedgerResult<Value> {
    // Create the file bytes - Purpose: Unreadable files stay null as before so the report can name them
    let Ok(bytes) = fs::read(format!("{}/{}", bundle, name)) else { return Ok(Value::Null) };
    // Conditional block: If the file repeats a key - Purpose: Never let the last copy silently win
    if let Err(refusal) = repeated_key_checking_check_bytes(&bytes) {
        // Return a storage error - Purpose: Make verification fail clearly, naming the key and the file
        return Err(error_model_storage(&format!("a bundle file is refused: {}", refusal), name));
    }
    // Return the parsed file or null - Purpose: Unparseable files stay null as before
    Ok(serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

// Define a function called audit_bundle_verification_records with parameter records - Purpose: Check record hashes, signatures, and links between neighbors
fn audit_bundle_verification_records(records: &[Value]) -> Vec<Value> {
    // Create a list called problems - Purpose: Collect them
    let mut problems: Vec<Value> = Vec::new();
    // Loop block: For each record with its position in the list - Purpose: Check it
    for (position, record) in records.iter().enumerate() {
        // Create the family - Purpose: Know which fields to check
        let family = audit_bundle_family_of(record).unwrap_or(Family::LedgerEntry);
        // Create the identifier, key, and sequence - Purpose: Name the record in problems
        let (identifier, key, sequence) = (data_model_text(record, data_model_identifier_field(family)), data_model_text(record, "chain_key"), data_model_number(record, "sequence_number"));
        // Conditional block: If the content does not match the identifier - Purpose: Detect changed records
        if content_addressing_compute_identifier(record, data_model_identifier_field(family)) != identifier {
            // Add the problem - Purpose: Name the record
            problems.push(data_model_problem("content_changed", family, key, sequence, identifier, "the content no longer matches its identifier"));
        }
        // Conditional block: If a signature does not verify - Purpose: Detect forged signatures
        if record.get("signature").map(|signature| signature.is_object() && !digital_signature_verify(&hash_chain_signing_text(record, family), signature)).unwrap_or(false) {
            // Add the problem - Purpose: Name the record
            problems.push(data_model_problem("signature_invalid", family, key, sequence, identifier, "the signature does not match the record"));
        }
        // Conditional block: If the previous record in the list is the next-lower position of the same chain - Purpose: Check the link only where both records are present
        if position > 0 && data_model_text(&records[position - 1], "chain_key") == key && audit_bundle_family_of(&records[position - 1]) == Some(family) && data_model_number(&records[position - 1], "sequence_number") + 1 == sequence && data_model_text(record, data_model_previous_field(family)) != data_model_text(&records[position - 1], data_model_identifier_field(family)) {
            // Add the problem - Purpose: Name the record
            problems.push(data_model_problem("link_broken", family, key, sequence, identifier, "the previous record identifier does not match the record before it"));
        }
    }
    // Return the problems - Purpose: Hand back the findings
    problems
}

// Define a function called audit_bundle_verification_check_files with parameters bundle and manifest - Purpose: Check every file hash and gather the records of the record files
fn audit_bundle_verification_check_files(bundle: &str, manifest: &Value) -> LedgerResult<(Vec<Value>, Vec<Value>)> {
    // Create the lists - Purpose: Collect problems and records
    let (mut problems, mut records): (Vec<Value>, Vec<Value>) = (Vec::new(), Vec::new());
    // Loop block: For each file in the manifest - Purpose: Check its hash
    for item in manifest.get("files").and_then(|value| value.as_array()).cloned().unwrap_or_default() {
        // Create the name and the file bytes - Purpose: Hash what is on disk
        let (name, bytes) = (data_model_text(&item, "name").to_string(), fs::read(format!("{}/{}", bundle, data_model_text(&item, "name"))));
        // Conditional block: Match on the read result - Purpose: Report missing and changed files
        match bytes {
            // Arm for a missing file - Purpose: Name it
            Err(_) => problems.push(audit_bundle_verification_file_problem("file_missing", &name, "the file named in the manifest is missing")),
            // Arm for a changed file - Purpose: Name it
            Ok(content) if content_addressing_sha256_hex(&content) != data_model_text(&item, "sha256") => problems.push(audit_bundle_verification_file_problem("file_changed", &name, "the file hash differs from the manifest")),
            // Arm for a good file - Purpose: Nothing to report
            Ok(_) => {}
        }
        // Conditional block: If it is a record file - Purpose: Gather its records for the record checks
        if ["entries.json", "skew_records.json", "signoffs.json"].contains(&name.as_str()) {
            // Add the records - Purpose: Check them later
            records.extend(audit_bundle_verification_read_json(bundle, &name)?.as_array().cloned().unwrap_or_default());
        }
    }
    // Return the problems and records - Purpose: Hand back both lists
    Ok((problems, records))
}

// Define a function called audit_bundle_verification_check_checkpoint with the checkpoint facts - Purpose: Check the checkpoint signature and, for complete bundles, that every head is present
fn audit_bundle_verification_check_checkpoint(checkpoint: &Value, records: &[Value], public_key: Option<&str>, complete: bool) -> Vec<Value> {
    // Create a list called problems - Purpose: Collect them
    let mut problems: Vec<Value> = Vec::new();
    // Conditional block: If a public key was given - Purpose: Require a matching signature
    if let Some(key) = public_key {
        // Create the signer key - Purpose: Compare with the given key
        let signer = checkpoint.get("signature").and_then(|signature| signature.get("signer_public_key")).and_then(|value| value.as_str()).unwrap_or("");
        // Conditional block: If the signer differs or the signature is bad - Purpose: Report an untrusted checkpoint
        if signer != key.trim() || !digital_signature_verify(&hash_chain_signing_text(checkpoint, Family::LedgerCheckpoint), checkpoint.get("signature").unwrap_or(&Value::Null)) {
            // Add the problem - Purpose: Name the checkpoint
            problems.push(data_model_problem("checkpoint_signature_invalid", Family::LedgerCheckpoint, "ledger", data_model_number(checkpoint, "sequence_number"), data_model_text(checkpoint, "checkpoint_identifier"), "the checkpoint is unsigned, signed by another key, or the signature is bad"));
        }
    }
    // Loop block: For each head of a complete bundle - Purpose: Look for it in the records
    for head in checkpoint.get("chain_heads").and_then(|value| value.as_array()).cloned().unwrap_or_default().iter().filter(|_| complete) {
        // Conditional block: If no record has the head identifier - Purpose: The tail was cut off
        if !records.iter().any(|record| audit_bundle_family_of(record).map(|family| data_model_text(record, data_model_identifier_field(family))) == Some(data_model_text(head, "head_identifier"))) {
            // Add the problem - Purpose: Name the chain
            problems.push(data_model_problem("chain_truncated", data_model_family_from_name(data_model_text(head, "chain_family")).unwrap_or(Family::LedgerEntry), data_model_text(head, "chain_key"), data_model_number(head, "record_count"), data_model_text(head, "head_identifier"), "the bundle lacks the head record the checkpoint names"));
        }
    }
    // Return the problems - Purpose: Hand back the findings
    problems
}

// Define a function called audit_bundle_verify with parameters bundle and public_key - Purpose: Check a bundle offline: file hashes, records, links, and the checkpoint signature
pub fn audit_bundle_verify(bundle: &str, public_key: Option<&str>) -> LedgerResult<Value> {
    // Create the manifest - Purpose: List the files that must match
    let manifest = audit_bundle_verification_read_json(bundle, "manifest.json")?;
    // Conditional block: If the manifest is unreadable - Purpose: Without it nothing can be checked
    if !manifest.is_object() {
        // Return a storage error - Purpose: Exit code three
        return Err(error_model_storage("the bundle has no readable manifest.json", bundle));
    }
    // Check the files - Purpose: Find missing and changed files and gather records
    let (mut problems, mut records) = audit_bundle_verification_check_files(bundle, &manifest)?;
    // Sort the records by family, key, and position - Purpose: Put neighbors next to each other
    records.sort_by(|left, right| (audit_bundle_family_of(left).map(data_model_family_name), data_model_text(left, "chain_key"), data_model_number(left, "sequence_number")).cmp(&(audit_bundle_family_of(right).map(data_model_family_name), data_model_text(right, "chain_key"), data_model_number(right, "sequence_number"))));
    // Check the records - Purpose: Add record problems
    problems.extend(audit_bundle_verification_records(&records));
    // Check the checkpoint - Purpose: Add checkpoint problems
    problems.extend(audit_bundle_verification_check_checkpoint(&audit_bundle_verification_read_json(bundle, "checkpoint.json")?, &records, public_key, manifest.get("complete") == Some(&Value::Bool(true))));
    // Create the distinct chains seen - Purpose: Report how many chains the bundle covered
    let mut chains: Vec<(Option<&str>, &str)> = records.iter().map(|record| (audit_bundle_family_of(record).map(data_model_family_name), data_model_text(record, "chain_key"))).collect();
    // Remove duplicates - Purpose: Count each chain once
    chains.dedup();
    // Return the report - Purpose: Give the verdict
    Ok(ledger_verification_build_report(problems, chains.len(), records.len()))
}
