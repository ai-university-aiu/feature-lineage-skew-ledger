// Import the property testing macros - Purpose: Generate thousands of random inputs
use proptest::prelude::*;
// Import the JSON macro and value - Purpose: Build records
use serde_json::{json, Value};
// Import the parts under test - Purpose: Check laws that must hold for all inputs
use feature_lineage_skew_ledger::canonical_json::canonical_json_serialize;
// Import the clock helpers - Purpose: Check the time round trip
use feature_lineage_skew_ledger::clock_source::{clock_source_format_timestamp, clock_source_parse_timestamp};
// Import the data model - Purpose: Name families
use feature_lineage_skew_ledger::data_model::Family;
// Import the hash chain - Purpose: Build and verify chains
use feature_lineage_skew_ledger::hash_chain::{hash_chain_append, hash_chain_verify_records};
// Import the store interface - Purpose: Read chains
use feature_lineage_skew_ledger::ledger_store::LedgerStore;
// Import the verdict rule - Purpose: Check it against its definition
use feature_lineage_skew_ledger::skew_evaluation::skew_evaluation_decide_verdict;
// Import the local store - Purpose: Check key encoding on a real disk
use feature_lineage_skew_ledger::storage_local_directory::storage_local_directory_open;
// Import the memory store - Purpose: Build chains quickly
use feature_lineage_skew_ledger::storage_memory::storage_memory_new;

// Define a function called build_chain with parameter length - Purpose: Build a verified chain of the given length
fn build_chain(length: usize) -> Vec<Value> {
    // Create the store - Purpose: Hold the chain
    let store = storage_memory_new();
    // Loop block: For each position - Purpose: Append one record
    for number in 0..length {
        // Append the record - Purpose: Link it
        hash_chain_append(&store, Family::LedgerEntry, "f", &json!({"entry_identifier": "", "recorded_at": "2026-12-23T10:00:00Z", "value": number, "label": format!("label_{}", number)}), None).unwrap();
    }
    // Return the chain - Purpose: Hand back the records
    store.ledger_store_read_chain(Family::LedgerEntry, "f").unwrap()
}

// Declare the property tests - Purpose: Run each law over many random inputs
proptest! {
    // Declare a test - Purpose: Mark the law as a test
    #[test]
    // Define the law that key order never changes canonical output - Purpose: Equal content must give equal bytes
    fn canonical_output_never_depends_on_key_order(pairs in proptest::collection::btree_map("[a-z]{1,6}", -1000i64..1000, 1..8)) {
        // Create the text with keys in forward order - Purpose: One spelling
        let forward = format!("{{{}}}", pairs.iter().map(|(key, value)| format!("\"{}\":{}", key, value)).collect::<Vec<String>>().join(","));
        // Create the text with keys in reverse order - Purpose: Another spelling
        let backward = format!("{{{}}}", pairs.iter().rev().map(|(key, value)| format!("\"{}\":{}", key, value)).collect::<Vec<String>>().join(","));
        // Parse both - Purpose: Read them as documents
        let (left, right): (Value, Value) = (serde_json::from_str(&forward).unwrap(), serde_json::from_str(&backward).unwrap());
        // Check equal canonical text - Purpose: The law
        prop_assert_eq!(canonical_json_serialize(&left), canonical_json_serialize(&right));
    }

    // Declare a test - Purpose: Mark the law as a test
    #[test]
    // Define the law that any single edit is detected - Purpose: Tamper detection must have no blind spot
    fn any_single_edit_to_any_record_is_detected(length in 1usize..7, position in 0usize..7, replacement in 1000i64..2000) {
        // Create the chain - Purpose: Start clean
        let mut chain = build_chain(length);
        // Create the edited position - Purpose: Stay inside the chain
        let target = position % length;
        // Edit the value - Purpose: The tamper
        chain[target]["value"] = json!(replacement);
        // Verify - Purpose: Look for the edit
        let problems = hash_chain_verify_records(Family::LedgerEntry, "f", &chain);
        // Check the edited record is named - Purpose: The law
        prop_assert!(problems.iter().any(|problem| problem["problem_type"] == "content_changed" && problem["sequence_number"] == json!(target + 1)));
    }

    // Declare a test - Purpose: Mark the law as a test
    #[test]
    // Define the law that removing a non-final record is detected - Purpose: Deletion inside a chain has no blind spot
    fn removing_any_record_before_the_tail_is_detected(length in 2usize..7, position in 0usize..7) {
        // Create the chain - Purpose: Start clean
        let mut chain = build_chain(length);
        // Remove a record that is not the last - Purpose: The tamper
        chain.remove(position % (length - 1));
        // Check problems exist - Purpose: The law
        prop_assert!(!hash_chain_verify_records(Family::LedgerEntry, "f", &chain).is_empty());
    }

    // Declare a test - Purpose: Mark the law as a test
    #[test]
    // Define the law that timestamps round trip - Purpose: Formatting and parsing must agree
    fn timestamps_round_trip(seconds in 0i64..4_102_444_800) {
        // Check the round trip - Purpose: The law
        prop_assert_eq!(clock_source_parse_timestamp(&clock_source_format_timestamp(seconds)), Some(seconds));
    }

    // Declare a test - Purpose: Mark the law as a test
    #[test]
    // Define the law that the verdict matches its definition - Purpose: The rule must be exactly the Specification rule
    fn verdict_matches_the_specification_rule(baseline in -10.0f64..10.0, observed in -10.0f64..10.0, threshold in 0.0f64..10.0) {
        // Check the direct metrics - Purpose: breach exactly when observed is above the threshold
        prop_assert_eq!(skew_evaluation_decide_verdict("jensen_shannon_divergence", baseline, observed, threshold) == "breach", observed > threshold);
        // Check the missing rate metric - Purpose: breach exactly when the absolute change is above the threshold
        prop_assert_eq!(skew_evaluation_decide_verdict("missing_rate_delta", baseline, observed, threshold) == "breach", (observed - baseline).abs() > threshold);
    }
}

// Declare the slower disk property - Purpose: Limit cases because each one touches the disk
proptest! {
    // Set the case count - Purpose: Keep the disk test quick
    #![proptest_config(ProptestConfig::with_cases(24))]
    // Declare a test - Purpose: Mark the law as a test
    #[test]
    // Define the law that any chain key survives the folder encoding - Purpose: Odd keys must never collide or escape
    fn any_chain_key_round_trips_through_the_folder_name(key in "[ -~]{1,20}") {
        // Create a temporary folder - Purpose: Use a real disk
        let folder = tempfile::tempdir().unwrap();
        // Create the store - Purpose: Write under the key
        let store = storage_local_directory_open(folder.path().to_str().unwrap(), true).unwrap();
        // Append a record - Purpose: Create the chain folder
        hash_chain_append(&store, Family::LedgerEntry, &key, &json!({"entry_identifier": "", "recorded_at": "2026-12-23T10:00:00Z"}), None).unwrap();
        // Check the listing returns the key unchanged - Purpose: The law
        prop_assert_eq!(store.ledger_store_list_chains().unwrap(), vec![(Family::LedgerEntry, key.clone())]);
    }
}
