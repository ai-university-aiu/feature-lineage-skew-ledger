// Declare the shared helper module - Purpose: Reuse the runner
mod common;
// Import the file system and thread types - Purpose: Tamper with files and race writers
use std::fs;
// Import the shared pointer - Purpose: Share one store among writer threads
use std::sync::Arc;
// Import the JSON value type and macro - Purpose: Read outputs
use serde_json::{json, Value};
// Import the parts under test - Purpose: Use real files and real collaborators
use feature_lineage_skew_ledger::data_model::Family;
// Import the hash chain - Purpose: Race writers
use feature_lineage_skew_ledger::hash_chain::{hash_chain_append, hash_chain_verify_chain};
// Import the store interface - Purpose: Read chains
use feature_lineage_skew_ledger::ledger_store::LedgerStore;
// Import the local store - Purpose: Open a real folder
use feature_lineage_skew_ledger::storage_local_directory::{storage_local_directory_encode_key, storage_local_directory_open};

// Define a function called make_ledger with parameter folder - Purpose: Initialize a ledger and record the sample features into it
fn make_ledger(folder: &str) {
    // Initialize the ledger - Purpose: Create metadata and the genesis checkpoint
    assert_eq!(common::common_run(&["initialize", "--ledger", folder, "--as-of", "2026-12-23T09:00:00Z"]).0, 0);
    // Record the first manifest with its statistics - Purpose: Add entries and baselines
    assert_eq!(common::common_run(&["record", "--ledger", folder, "--as-of", "2026-12-23T10:00:00Z", "--feature-manifest", "conformance/inputs/manifest_v1.json", "--stats", "conformance/inputs/statistics_neutral.json", "--consumer-model-identifier", "churn_v4"]).0, 0);
    // Create a checkpoint - Purpose: Promise the heads
    assert_eq!(common::common_run(&["create_checkpoint", "--ledger", folder, "--as-of", "2026-12-23T11:00:00Z"]).0, 0);
}

// Define a function called make_writable with parameter path - Purpose: Lift the read-only mark so a test can play the attacker
fn make_writable(path: &std::path::Path) {
    // Read the permissions - Purpose: Change them
    let mut permissions = fs::metadata(path).unwrap().permissions();
    // Allow the lint that warns about making a file writable - Purpose: The attacker has file access
    #[allow(clippy::permissions_set_readonly_false)]
    // Allow writing - Purpose: Simulate an attacker with file access
    permissions.set_readonly(false);
    // Apply - Purpose: Make the change real
    fs::set_permissions(path, permissions).unwrap();
}

// Declare a test - Purpose: Check the whole local flow
#[test]
// Define the test of a clean ledger - Purpose: Verification passes when nothing was touched
fn a_fresh_ledger_verifies_clean() {
    // Create a temporary folder - Purpose: Use a real disk location
    let folder = tempfile::tempdir().unwrap();
    // Create the ledger - Purpose: Fill it
    make_ledger(folder.path().to_str().unwrap());
    // Verify - Purpose: Expect success
    let (code, output, _) = common::common_run(&["verify_chain", "--ledger", folder.path().to_str().unwrap()]);
    // Check the result - Purpose: Exit zero and a pass verdict
    assert!(code == 0 && output.contains("\"verdict\":\"pass\""));
}

// Declare a test - Purpose: Check edit detection on disk
#[test]
// Define the test of an edited file - Purpose: Changing one character exits one and names the record
fn editing_one_character_of_a_stored_record_is_found_and_named() {
    // Create a temporary folder - Purpose: Use a real disk location
    let folder = tempfile::tempdir().unwrap();
    // Create the ledger - Purpose: Fill it
    make_ledger(folder.path().to_str().unwrap());
    // Create the path of the first user_age entry - Purpose: The file to attack
    let path = folder.path().join("records/ledger_entry/user_age/000000000001.json");
    // Read the text - Purpose: Change one character
    let text = fs::read_to_string(&path).unwrap();
    // Make the file writable - Purpose: Play the attacker
    make_writable(&path);
    // Change the producer job name - Purpose: A one character edit
    fs::write(&path, text.replace("nightly_features", "nightly_featurez")).unwrap();
    // Verify - Purpose: Expect failure
    let (code, output, _) = common::common_run(&["verify_chain", "--ledger", folder.path().to_str().unwrap()]);
    // Check the result - Purpose: Exit one with the record named
    assert!(code == 1 && output.contains("content_changed") && output.contains("user_age"));
}

// Declare a test - Purpose: Check tail deletion on disk
#[test]
// Define the test of a deleted newest record - Purpose: The checkpoint expects it, so exit one
fn deleting_the_newest_record_is_found_because_of_the_checkpoint() {
    // Create a temporary folder - Purpose: Use a real disk location
    let folder = tempfile::tempdir().unwrap();
    // Create the ledger - Purpose: Fill it
    make_ledger(folder.path().to_str().unwrap());
    // Create the path of the only plan_type skew record - Purpose: The tail to cut
    let path = folder.path().join("records/skew_record/plan_type/000000000001.json");
    // Make it writable and delete it - Purpose: Play the attacker
    make_writable(&path);
    // Delete the file - Purpose: Cut the tail
    fs::remove_file(&path).unwrap();
    // Verify - Purpose: Expect failure
    let (code, output, _) = common::common_run(&["verify_chain", "--ledger", folder.path().to_str().unwrap()]);
    // Check the result - Purpose: Exit one with chain_truncated
    assert!(code == 1 && output.contains("chain_truncated"));
}

// Declare a test - Purpose: Check initialize refusal
#[test]
// Define the test of a second initialize - Purpose: An existing ledger is never overwritten
fn initializing_twice_exits_three() {
    // Create a temporary folder - Purpose: Use a real disk location
    let folder = tempfile::tempdir().unwrap();
    // Initialize once - Purpose: Create the ledger
    assert_eq!(common::common_run(&["initialize", "--ledger", folder.path().to_str().unwrap(), "--as-of", "2026-12-23T09:00:00Z", "--require-write-once"]).0, 0);
    // Initialize again - Purpose: Must refuse
    assert_eq!(common::common_run(&["initialize", "--ledger", folder.path().to_str().unwrap(), "--as-of", "2026-12-23T09:00:00Z"]).0, 3);
    // Open a folder that holds no ledger - Purpose: Reading needs a ledger
    assert_eq!(common::common_run(&["verify_chain", "--ledger", "/nonexistent_ledger_folder"]).0, 3);
}

// Declare a test - Purpose: Check racing writers on real files
#[test]
// Define the test of racing writers - Purpose: Every writer ends with its own position, never a duplicate
fn racing_writers_each_win_exactly_one_distinct_position() {
    // Create a temporary folder - Purpose: Use a real disk location
    let folder = tempfile::tempdir().unwrap();
    // Create the store - Purpose: Share it among threads
    let store = Arc::new(storage_local_directory_open(folder.path().to_str().unwrap(), true).unwrap());
    // Create the thread handles - Purpose: Collect the writers
    let mut handles = Vec::new();
    // Loop block: For four writers - Purpose: Start them together
    for number in 0..4 {
        // Clone the store handle - Purpose: Give each thread its own reference
        let shared = Arc::clone(&store);
        // Start the writer - Purpose: Append one record
        handles.push(std::thread::spawn(move || hash_chain_append(shared.as_ref(), Family::LedgerEntry, "race", &json!({"entry_identifier": "", "recorded_at": "2026-12-23T10:00:00Z", "writer": number}), None)));
    }
    // Collect the results - Purpose: Check every writer succeeded
    let mut positions: Vec<u64> = handles.into_iter().map(|handle| handle.join().unwrap().unwrap()["sequence_number"].as_u64().unwrap()).collect();
    // Sort the positions - Purpose: Compare with the expected set
    positions.sort();
    // Check the positions are one to four, each once - Purpose: Exactly one winner per position
    assert_eq!(positions, vec![1, 2, 3, 4]);
    // Check the chain verifies - Purpose: Racing never breaks the chain
    assert!(hash_chain_verify_chain(store.as_ref(), Family::LedgerEntry, "race").unwrap().is_empty());
    // Check no temporary files remain - Purpose: Half-written files are never left visible
    assert_eq!(fs::read_dir(folder.path().join("records/ledger_entry/race")).unwrap().count(), 4);
}

// Declare a test - Purpose: Check key encoding
#[test]
// Define the test of odd keys - Purpose: Keys with slashes and dots are stored safely
fn odd_chain_keys_are_stored_in_safe_folder_names() {
    // Check the encoding - Purpose: No slash or dot survives
    assert_eq!(storage_local_directory_encode_key("a/b.c"), "a%2Fb%2Ec");
    // Create a temporary folder - Purpose: Use a real disk location
    let folder = tempfile::tempdir().unwrap();
    // Create the store - Purpose: Write an odd key
    let store = storage_local_directory_open(folder.path().to_str().unwrap(), true).unwrap();
    // Append a record under an odd key - Purpose: It must not escape the folder
    hash_chain_append(&store, Family::LedgerEntry, "../escape", &json!({"entry_identifier": "", "recorded_at": "2026-12-23T10:00:00Z"}), None).unwrap();
    // Check the key is listed back unchanged - Purpose: Decoding inverts encoding
    assert_eq!(store.ledger_store_list_chains().unwrap(), vec![(Family::LedgerEntry, "../escape".to_string())]);
}

// Declare a test - Purpose: Check bundles
#[test]
// Define the test of bundles - Purpose: Export, verify offline, then detect a changed byte
fn bundles_verify_offline_and_name_a_changed_file() {
    // Create a temporary folder - Purpose: Hold ledger and bundle
    let folder = tempfile::tempdir().unwrap();
    // Create the ledger path - Purpose: A subfolder
    let ledger = folder.path().join("ledger");
    // Create the bundle path - Purpose: A subfolder
    let bundle = folder.path().join("bundle");
    // Create a signing key file - Purpose: Sign the checkpoint
    let key_file = folder.path().join("key.txt");
    // Write the seed - Purpose: A test seed that protects nothing
    fs::write(&key_file, "0707070707070707070707070707070707070707070707070707070707070707").unwrap();
    // Create the ledger - Purpose: Fill it
    make_ledger(ledger.to_str().unwrap());
    // Create a signed checkpoint - Purpose: Give the bundle a signature to check
    let reference = format!("secret:file:{}", key_file.to_str().unwrap());
    // Run it - Purpose: Append the signed checkpoint
    assert_eq!(common::common_run(&["create_checkpoint", "--ledger", ledger.to_str().unwrap(), "--as-of", "2026-12-23T12:00:00Z", "--signing-key", &reference]).0, 0);
    // Export the bundle - Purpose: Write the evidence
    assert_eq!(common::common_run(&["export_bundle", "--ledger", ledger.to_str().unwrap(), "--out", bundle.to_str().unwrap(), "--format", "both"]).0, 0);
    // Read the public key from the checkpoint file - Purpose: The verifier supplies the key
    let checkpoint: Value = serde_json::from_str(&fs::read_to_string(bundle.join("checkpoint.json")).unwrap()).unwrap();
    // Create the key text - Purpose: Pass it to verify_bundle
    let public_key = checkpoint["signature"]["signer_public_key"].as_str().unwrap().to_string();
    // Verify with the right key - Purpose: Expect success
    assert_eq!(common::common_run(&["verify_bundle", "--bundle", bundle.to_str().unwrap(), "--public-key", &public_key]).0, 0);
    // Verify with another key - Purpose: A different signer must fail
    assert_eq!(common::common_run(&["verify_bundle", "--bundle", bundle.to_str().unwrap(), "--public-key", &"ab".repeat(32)]).0, 1);
    // Change one byte of one file - Purpose: Tamper with the bundle
    let target = bundle.join("entries.csv");
    // Read the file - Purpose: Change it
    let text = fs::read_to_string(&target).unwrap();
    // Write the changed text - Purpose: One character differs
    fs::write(&target, text.replacen("user_age", "user_agf", 1)).unwrap();
    // Verify - Purpose: The changed file is named
    let (code, output, _) = common::common_run(&["verify_bundle", "--bundle", bundle.to_str().unwrap(), "--public-key", &public_key]);
    // Check the result - Purpose: Exit one naming the file
    assert!(code == 1 && output.contains("file_changed") && output.contains("entries.csv"));
}
