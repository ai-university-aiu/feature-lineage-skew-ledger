// Import the JSON value type - Purpose: Records are JSON documents
use serde_json::Value;
// Import the canonical text maker - Purpose: Build the text that signatures cover
use crate::canonical_json::canonical_json_serialize;
// Import the identifier maker - Purpose: Name each record by its content
use crate::content_addressing::content_addressing_compute_identifier;
// Import the clock helpers - Purpose: Refuse a clock that goes backwards
use crate::clock_source::clock_source_parse_timestamp;
// Import the record helpers - Purpose: Read and describe records
use crate::data_model::{data_model_identifier_field, data_model_number, data_model_previous_field, data_model_problem, data_model_text, data_model_time_field, Family};
// Import the signature helpers - Purpose: Sign and check signatures
use crate::digital_signature::{digital_signature_sign, digital_signature_verify};
// Import the error types - Purpose: Report failures
use crate::error_model::{error_model_invalid_input, error_model_new, error_model_storage, ErrorKind, LedgerResult};
// Import the store interface - Purpose: Read and append records
use crate::ledger_store::LedgerStore;

// Define a constant for the number of append attempts - Purpose: Fix the retry limit the Specification names
pub const HASH_CHAIN_MAXIMUM_ATTEMPTS: usize = 5;

// Define a function called hash_chain_signing_text with parameters record and family - Purpose: Build the text a signature covers: the record without its identifier and signature
pub fn hash_chain_signing_text(record: &Value, family: Family) -> String {
    // Create a copy of the record - Purpose: Remove fields without changing the original
    let mut trimmed = record.clone();
    // Conditional block: If the copy is an object - Purpose: Only objects have fields to remove
    if let Some(map) = trimmed.as_object_mut() {
        // Remove the identifier field - Purpose: It is computed after signing
        map.remove(data_model_identifier_field(family));
        // Remove the signature field - Purpose: A signature cannot cover itself
        map.remove("signature");
    }
    // Return the canonical text - Purpose: Give the exact bytes that are signed
    canonical_json_serialize(&trimmed)
}

// Define a function called hash_chain_append with parameters store, family, key, record, and signing_seed - Purpose: Append a record to a chain with the standard retry limit
pub fn hash_chain_append(store: &dyn LedgerStore, family: Family, key: &str, record: &Value, signing_seed: Option<&str>) -> LedgerResult<Value> {
    // Return the result of the append with the standard attempts - Purpose: Use the Specification retry limit
    hash_chain_append_with_attempts(store, family, key, record, signing_seed, HASH_CHAIN_MAXIMUM_ATTEMPTS)
}

// Define a function called hash_chain_link with parameters family, key, head, and record - Purpose: Check the clock and fill in the position and previous link of a candidate record
fn hash_chain_link(family: Family, key: &str, head: &Option<Value>, record: &Value) -> LedgerResult<(u64, Value)> {
    // Create a copy of the record - Purpose: Fill in the chain fields
    let mut candidate = record.clone();
    // Create the sequence number and previous identifier - Purpose: Link to the head, or start the chain
    let (sequence, previous) = match head {
        // Arm for an existing head - Purpose: Continue after it
        Some(head_record) if head_record.is_object() => (data_model_number(head_record, "sequence_number") + 1, Value::String(data_model_text(head_record, data_model_identifier_field(family)).to_string())),
        // Arm for an unreadable head - Purpose: Refuse to guess
        Some(_) => return Err(error_model_storage("the newest record of this chain is unreadable", key)),
        // Arm for an empty chain - Purpose: Start at one with no previous link
        None => (1, Value::Null),
    };
    // Create the new time - Purpose: Every record needs a usable time
    let new_time = clock_source_parse_timestamp(data_model_text(&candidate, data_model_time_field(family)));
    // Conditional block: If the new time is missing or invalid - Purpose: Refuse records with no usable time
    if new_time.is_none() {
        // Return an invalid input error - Purpose: Tell the person which field is wrong
        return Err(error_model_invalid_input("the record time is not in the form YYYY-MM-DDTHH:MM:SSZ", data_model_time_field(family)));
    }
    // Conditional block: If the head time is later than the new time - Purpose: Reject a clock that went backwards
    if head.as_ref().filter(|value| value.is_object()).map(|value| clock_source_parse_timestamp(data_model_text(value, data_model_time_field(family))) > new_time).unwrap_or(false) {
        // Return a clock error - Purpose: Refuse the append
        return Err(error_model_new(ErrorKind::ClockWentBackwards, "the clock is earlier than the previous record of this chain", key));
    }
    // Set the chain fields on the candidate - Purpose: Make the link and position part of the content
    if let Some(map) = candidate.as_object_mut() {
        // Set the sequence number - Purpose: Fix the position
        map.insert("sequence_number".to_string(), Value::from(sequence));
        // Set the previous link - Purpose: Chain to the older record
        map.insert(data_model_previous_field(family).to_string(), previous);
    }
    // Return the position and the candidate - Purpose: Hand back the linked record
    Ok((sequence, candidate))
}

// Define a function called hash_chain_append_with_attempts with the append facts and maximum_attempts - Purpose: Link, sign, name, and append a record, retrying when another writer wins the position
pub fn hash_chain_append_with_attempts(store: &dyn LedgerStore, family: Family, key: &str, record: &Value, signing_seed: Option<&str>, maximum_attempts: usize) -> LedgerResult<Value> {
    // Loop block: For each attempt up to the maximum - Purpose: Retry after losing a race
    for _attempt in 0..maximum_attempts {
        // Create the linked candidate - Purpose: Read the head and link to it
        let (sequence, mut candidate) = hash_chain_link(family, key, &store.ledger_store_read_head(family, key)?, record)?;
        // Conditional block: If a signing seed is given - Purpose: Sign after linking so the signature covers the links
        if let Some(seed) = signing_seed {
            // Create the signature - Purpose: Prove who wrote the record
            let signature = digital_signature_sign(&hash_chain_signing_text(&candidate, family), seed)?;
            // Set the signature field - Purpose: Attach the proof
            candidate.as_object_mut().map(|map| map.insert("signature".to_string(), signature));
        }
        // Create the identifier - Purpose: Name the record by its content
        let identifier = content_addressing_compute_identifier(&candidate, data_model_identifier_field(family));
        // Set the identifier field - Purpose: Make the record complete
        candidate.as_object_mut().map(|map| map.insert(data_model_identifier_field(family).to_string(), Value::String(identifier)));
        // Conditional block: If the store accepts the record at that position - Purpose: Finish when this writer wins
        if store.ledger_store_append_if_absent(family, key, sequence, &candidate)? {
            // Return the stored record - Purpose: Give the caller the new record
            return Ok(candidate);
        }
    }
    // Return a chain conflict error - Purpose: Give up after the retries, as the Specification says
    Err(error_model_new(ErrorKind::ChainConflict, "another writer kept winning the next position of this chain", key))
}

// Define a function called hash_chain_verify_records with parameters family, key, and records - Purpose: Check a list of records in order for gaps, broken links, changed content, and bad signatures
pub fn hash_chain_verify_records(family: Family, key: &str, records: &[Value]) -> Vec<Value> {
    // Create a list variable called problems with initial value empty - Purpose: Collect every problem found
    let mut problems: Vec<Value> = Vec::new();
    // Create a value called expected_previous with initial value null - Purpose: The first record must have no link
    let mut expected_previous = Value::Null;
    // Create a number variable called expected_sequence with initial value one - Purpose: Positions must count up from one
    let mut expected_sequence: u64 = 1;
    // Loop block: For each record in order - Purpose: Check each one against the one before it
    for record in records {
        // Conditional block: If the record is not an object - Purpose: Report unreadable records
        if !record.is_object() {
            // Add an unreadable_record problem - Purpose: Name the position that cannot be read
            problems.push(data_model_problem("unreadable_record", family, key, expected_sequence, "", "the stored record cannot be read as a JSON object"));
            // Advance the expected position - Purpose: Keep checking the records after it
            expected_sequence += 1;
            // Skip to the next record - Purpose: Nothing else can be checked
            continue;
        }
        // Create the stored identifier and position - Purpose: Name the record in any problem
        let (identifier, sequence) = (data_model_text(record, data_model_identifier_field(family)), data_model_number(record, "sequence_number"));
        // Conditional block: If the position differs from the expected one - Purpose: Detect removed, inserted, or reordered records
        if sequence != expected_sequence {
            // Add a sequence_gap problem - Purpose: Name the record after the gap
            problems.push(data_model_problem("sequence_gap", family, key, sequence, identifier, "the position does not follow the previous record"));
        }
        // Conditional block: If the previous link differs from the expected one - Purpose: Detect a broken chain
        if record.get(data_model_previous_field(family)).unwrap_or(&Value::Null) != &expected_previous {
            // Add a link_broken problem - Purpose: Name the record whose link is wrong
            problems.push(data_model_problem("link_broken", family, key, sequence, identifier, "the previous record identifier does not match the record before it"));
        }
        // Conditional block: If the recomputed identifier differs from the stored one - Purpose: Detect changed content
        if content_addressing_compute_identifier(record, data_model_identifier_field(family)) != identifier {
            // Add a content_changed problem - Purpose: Name the record whose content no longer matches its name
            problems.push(data_model_problem("content_changed", family, key, sequence, identifier, "the content no longer matches its identifier"));
        }
        // Conditional block: If the record carries a signature that does not verify - Purpose: Detect forged signatures
        if record.get("signature").map(|signature| !signature.is_null() && !digital_signature_verify(&hash_chain_signing_text(record, family), signature)).unwrap_or(false) {
            // Add a signature_invalid problem - Purpose: Name the record with the bad signature
            problems.push(data_model_problem("signature_invalid", family, key, sequence, identifier, "the signature does not match the record"));
        }
        // Set the expected previous and position from this record - Purpose: Continue the walk
        expected_previous = Value::String(identifier.to_string());
        // Set the expected sequence - Purpose: Continue counting from this record
        expected_sequence = sequence + 1;
    }
    // Return problems to the calling function - Purpose: Hand back the findings
    problems
}

// Define a function called hash_chain_verify_chain with parameters store, family, and key - Purpose: Read one chain from a store and verify it
pub fn hash_chain_verify_chain(store: &dyn LedgerStore, family: Family, key: &str) -> LedgerResult<Vec<Value>> {
    // Return the verification of the chain records - Purpose: Reuse the pure checking function
    Ok(hash_chain_verify_records(family, key, &store.ledger_store_read_chain(family, key)?))
}
