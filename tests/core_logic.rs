// Declare the shared helper module - Purpose: Reuse the ledger builders
mod common;
// Import the JSON value type and macro - Purpose: Build and inspect documents
use serde_json::{json, Value};
// Import the library parts under test - Purpose: Exercise real collaborators, the Chicago style
use feature_lineage_skew_ledger::audit_gate::audit_gate_audit_model;
// Import the policy default - Purpose: Give audits a policy
use feature_lineage_skew_ledger::audit_policy::audit_policy_default;
// Import the canonical serializer - Purpose: Check exact bytes
use feature_lineage_skew_ledger::canonical_json::canonical_json_serialize;
// Import the checkpoint functions - Purpose: Check truncation detection
use feature_lineage_skew_ledger::checkpoint::{checkpoint_create, checkpoint_verify};
// Import the clock helpers - Purpose: Check time conversion
use feature_lineage_skew_ledger::clock_source::{clock_source_add_days, clock_source_format_timestamp, clock_source_parse_timestamp};
// Import the hashing helpers - Purpose: Check identifiers
use feature_lineage_skew_ledger::content_addressing::{content_addressing_compute_identifier, content_addressing_is_valid_hash};
// Import the data model - Purpose: Name families
use feature_lineage_skew_ledger::data_model::Family;
// Import the drift correlation - Purpose: Check the ranking rule
use feature_lineage_skew_ledger::drift_correlation::drift_correlation_correlate;
// Import the hash chain functions - Purpose: Check linking and verification
use feature_lineage_skew_ledger::hash_chain::{hash_chain_append, hash_chain_verify_chain, hash_chain_verify_records};
// Import the history query - Purpose: Check backfill handling
use feature_lineage_skew_ledger::history_query::{history_query_query_feature, HistoryFilters};
// Import the store interface - Purpose: Read chains
use feature_lineage_skew_ledger::ledger_store::LedgerStore;
// Import recording - Purpose: Record skew and signoffs
use feature_lineage_skew_ledger::recording::{recording_record_features, recording_record_signoff, recording_record_skew};
// Import the verdict rule - Purpose: Check boundaries
use feature_lineage_skew_ledger::skew_evaluation::skew_evaluation_decide_verdict;
// Import the waiver rules - Purpose: Check waiver validity
use feature_lineage_skew_ledger::waiver::waiver_validate_request;
// Import the digital signature helpers - Purpose: Check signing
use feature_lineage_skew_ledger::digital_signature::{digital_signature_public_key, digital_signature_sign, digital_signature_verify};
// Import the memory store - Purpose: Build ledgers
use feature_lineage_skew_ledger::storage_memory::storage_memory_new;

// Define a constant signing seed - Purpose: Use a fixed test key that protects nothing
const TEST_SEED: &str = "0101010101010101010101010101010101010101010101010101010101010101";

// Define a function called audit_report with parameters store, as_of, and require_signoff - Purpose: Run the audit of churn_v4 quickly
fn audit_report(store: &dyn LedgerStore, as_of: &str, require_signoff: bool) -> Value {
    // Return the report - Purpose: Use the default policy and the pre_production scope
    audit_gate_audit_model(store, "churn_v4", None, &audit_policy_default(), require_signoff, &["pre_production".to_string()], as_of).unwrap()
}

// Define a function called finding_types with parameter report - Purpose: List the finding types of a report with their severities
fn finding_types(report: &Value) -> Vec<String> {
    // Return type and severity text for each finding - Purpose: Compare easily in assertions
    report["findings"].as_array().unwrap().iter().map(|finding| format!("{}:{}", finding["finding_type"].as_str().unwrap(), finding["severity"].as_str().unwrap())).collect()
}

// Declare a test - Purpose: Check canonical JSON bytes
#[test]
// Define the test of canonical output - Purpose: Sorted keys, no spaces, whole floats as integers
fn canonical_json_sorts_keys_and_spells_numbers_shortest() {
    // Create a value with out-of-order keys and unusual numbers - Purpose: Exercise the rules
    let value = json!({"b": 1.0, "a": [true, null, "é"], "c": 0.5});
    // Check the exact text - Purpose: Byte-exact output is the contract
    assert_eq!(canonical_json_serialize(&value), "{\"a\":[true,null,\"é\"],\"b\":1,\"c\":0.5}");
}

// Declare a test - Purpose: Check identifiers
#[test]
// Define the test of content addressing - Purpose: Same content, same name; any change, new name
fn identifiers_depend_only_on_content() {
    // Create two records that differ in key order only - Purpose: Order must not matter
    let (first, second) = (json!({"x": 1, "y": 2, "id": "ignored"}), json!({"y": 2, "id": "other", "x": 1}));
    // Check equality - Purpose: The identifier field is excluded
    assert_eq!(content_addressing_compute_identifier(&first, "id"), content_addressing_compute_identifier(&second, "id"));
    // Check a change - Purpose: A changed field changes the name
    assert_ne!(content_addressing_compute_identifier(&first, "id"), content_addressing_compute_identifier(&json!({"x": 1, "y": 3}), "id"));
    // Check the hash form - Purpose: Identifiers use the sha256 spelling
    assert!(content_addressing_is_valid_hash(&content_addressing_compute_identifier(&first, "id")));
}

// Declare a test - Purpose: Check time conversion
#[test]
// Define the test of timestamps - Purpose: Round trip and date arithmetic
fn timestamps_round_trip_and_add_days() {
    // Create a known time - Purpose: Check against a known epoch value
    assert_eq!(clock_source_parse_timestamp("2026-12-23T10:00:00Z"), Some(1798020000));
    // Check the round trip - Purpose: Formatting inverts parsing
    assert_eq!(clock_source_format_timestamp(1798020000), "2026-12-23T10:00:00Z");
    // Check adding days across a year end - Purpose: Calendar arithmetic must be right
    assert_eq!(clock_source_add_days("2026-12-30T00:00:00Z", 5).unwrap(), "2027-01-04T00:00:00Z");
    // Check a leap day - Purpose: Leap years must be right
    assert_eq!(clock_source_parse_timestamp("2028-02-29T00:00:00Z").map(clock_source_format_timestamp), Some("2028-02-29T00:00:00Z".to_string()));
    // Check a bad time - Purpose: Only the exact form is accepted
    assert_eq!(clock_source_parse_timestamp("2026-12-23 10:00:00"), None);
}

// Declare a test - Purpose: Check the verdict rule at the boundary
#[test]
// Define the test of verdicts - Purpose: At, just below, and just above the threshold
fn verdicts_follow_the_threshold_rule() {
    // Check a value equal to the threshold - Purpose: Equal passes
    assert_eq!(skew_evaluation_decide_verdict("population_stability_index", 0.0, 0.1, 0.1), "pass");
    // Check just above - Purpose: Above breaches
    assert_eq!(skew_evaluation_decide_verdict("population_stability_index", 0.0, 0.1000001, 0.1), "breach");
    // Check the absolute difference rule for a rise - Purpose: missing_rate_delta uses the difference
    assert_eq!(skew_evaluation_decide_verdict("missing_rate_delta", 0.10, 0.30, 0.15), "breach");
    // Check the absolute difference rule for a fall - Purpose: A drop counts the same
    assert_eq!(skew_evaluation_decide_verdict("missing_rate_delta", 0.30, 0.10, 0.15), "breach");
    // Check a small difference - Purpose: Within the threshold passes
    assert_eq!(skew_evaluation_decide_verdict("missing_rate_delta", 0.30, 0.20, 0.15), "pass");
}

// Declare a test - Purpose: Check chain building
#[test]
// Define the test of appends - Purpose: Positions count up and links point back
fn appended_records_are_linked_and_verify_clean() {
    // Create the ledger - Purpose: Use the real recording path
    let store = common::common_ledger();
    // Append a second entry for user_age - Purpose: Make a chain of two
    let features = vec![common::common_feature("user_age", "1.1.0", "age_two", "churn_v4")];
    // Record it - Purpose: Add the second version
    recording_record_features(&store, &features, &[], &common::common_context("2026-12-24T10:00:00Z")).unwrap();
    // Read the chain - Purpose: Inspect links
    let chain = store.ledger_store_read_chain(Family::LedgerEntry, "user_age").unwrap();
    // Check positions and links - Purpose: The second record points at the first
    assert_eq!((chain[0]["sequence_number"].as_u64(), chain[1]["sequence_number"].as_u64()), (Some(1), Some(2)));
    // Check the link - Purpose: Hash chaining
    assert_eq!(chain[1]["previous_record_identifier"], chain[0]["entry_identifier"]);
    // Check verification - Purpose: An untouched chain is clean
    assert!(hash_chain_verify_chain(&store, Family::LedgerEntry, "user_age").unwrap().is_empty());
}

// Define a function called three_record_chain with no parameters - Purpose: Build records of one chain for tamper tests
fn three_record_chain() -> Vec<Value> {
    // Create the store - Purpose: Hold the chain
    let store = storage_memory_new();
    // Loop block: For three versions - Purpose: Append three records
    for number in 0..3 {
        // Create the record - Purpose: A minimal valid entry
        let record = json!({"entry_identifier": "", "feature_identifier": "f", "recorded_at": format!("2026-12-2{}T00:00:00Z", number + 1), "value": number});
        // Append it - Purpose: Link it
        hash_chain_append(&store, Family::LedgerEntry, "f", &record, None).unwrap();
    }
    // Return the chain - Purpose: Hand back the records
    store.ledger_store_read_chain(Family::LedgerEntry, "f").unwrap()
}

// Declare a test - Purpose: Check tamper detection by edit
#[test]
// Define the test of a changed record - Purpose: Any edit is found and named
fn changing_a_record_is_detected_and_named() {
    // Create the chain - Purpose: Start clean
    let mut chain = three_record_chain();
    // Change one value - Purpose: Simulate an edit
    chain[1]["value"] = json!(99);
    // Verify - Purpose: Find the problem
    let problems = hash_chain_verify_records(Family::LedgerEntry, "f", &chain);
    // Check the problem names the record - Purpose: The auditor must see which record
    assert!(problems.iter().any(|problem| problem["problem_type"] == "content_changed" && problem["sequence_number"] == 2));
}

// Declare a test - Purpose: Check tamper detection by removal
#[test]
// Define the test of a removed record - Purpose: A gap is found
fn removing_a_middle_record_is_detected() {
    // Create the chain - Purpose: Start clean
    let mut chain = three_record_chain();
    // Remove the middle record - Purpose: Simulate a deletion
    chain.remove(1);
    // Verify - Purpose: Find the problem
    let problems = hash_chain_verify_records(Family::LedgerEntry, "f", &chain);
    // Check a gap and a broken link - Purpose: Both signs are reported
    assert!(problems.iter().any(|problem| problem["problem_type"] == "sequence_gap") && problems.iter().any(|problem| problem["problem_type"] == "link_broken"));
}

// Declare a test - Purpose: Check tamper detection by reordering
#[test]
// Define the test of swapped records - Purpose: Reordering is found
fn swapping_two_records_is_detected() {
    // Create the chain - Purpose: Start clean
    let mut chain = three_record_chain();
    // Swap two records - Purpose: Simulate reordering
    chain.swap(0, 1);
    // Check the problems are not empty - Purpose: Reordering must not pass
    assert!(!hash_chain_verify_records(Family::LedgerEntry, "f", &chain).is_empty());
}

// Declare a test - Purpose: Check tamper detection by insertion
#[test]
// Define the test of an inserted record - Purpose: A forged record is found
fn inserting_a_forged_record_is_detected() {
    // Create the chain - Purpose: Start clean
    let mut chain = three_record_chain();
    // Create a forged copy of the first record - Purpose: Simulate insertion
    let forged = chain[0].clone();
    // Insert it in the middle - Purpose: Break the order
    chain.insert(1, forged);
    // Check the problems are not empty - Purpose: Insertion must not pass
    assert!(!hash_chain_verify_records(Family::LedgerEntry, "f", &chain).is_empty());
}

// Declare a test - Purpose: Check truncation detection
#[test]
// Define the test of tail removal - Purpose: Only a checkpoint can catch a cut tail
fn cutting_the_tail_is_caught_only_because_a_checkpoint_exists() {
    // Create the ledger and a checkpoint - Purpose: Record the heads
    let store = common::common_ledger();
    // Create the checkpoint - Purpose: Promise the heads
    let checkpoint = checkpoint_create(&store, "2026-12-23T11:00:00Z", None).unwrap();
    // Check it is clean now - Purpose: Nothing is cut yet
    assert!(checkpoint_verify(&store, &checkpoint).unwrap().is_empty());
    // Build a second store with the same chains but a shorter user_age chain - Purpose: Simulate a cut tail
    let cut = storage_memory_new();
    // Loop block: For each record of plan_type - Purpose: Copy it
    for record in store.ledger_store_read_chain(Family::LedgerEntry, "plan_type").unwrap() {
        // Copy the record - Purpose: Keep this chain whole
        cut.ledger_store_append_if_absent(Family::LedgerEntry, "plan_type", record["sequence_number"].as_u64().unwrap(), &record).unwrap();
    }
    // Check the cut chain verifies by itself but the checkpoint objects - Purpose: Prove the checkpoint is what catches it
    let problems = checkpoint_verify(&cut, &checkpoint).unwrap();
    // Check a truncation is named - Purpose: The finding the Demonstration promises
    assert!(problems.iter().any(|problem| problem["problem_type"] == "chain_truncated"));
}

// Declare a test - Purpose: Check signatures
#[test]
// Define the test of signing - Purpose: Good signatures verify, wrong text and wrong keys fail
fn signatures_verify_only_for_the_signed_text() {
    // Create a signature - Purpose: Sign some text
    let signature = digital_signature_sign("hello", TEST_SEED).unwrap();
    // Check it verifies - Purpose: The honest path
    assert!(digital_signature_verify("hello", &signature));
    // Check other text fails - Purpose: Tampered text is caught
    assert!(!digital_signature_verify("hellp", &signature));
    // Create a signature object with another key but the old value - Purpose: Simulate a forgery
    let forged = json!({"signer_public_key": digital_signature_public_key(&"02".repeat(32)).unwrap(), "signature_value": signature["signature_value"]});
    // Check the forgery fails - Purpose: A wrong key is caught
    assert!(!digital_signature_verify("hello", &forged));
    // Check a bad seed is refused without echoing it - Purpose: Secrets never appear in errors
    assert!(!digital_signature_sign("hello", "short").unwrap_err().message.contains("short"));
}

// Declare a test - Purpose: Check a signed checkpoint
#[test]
// Define the test of signed checkpoints - Purpose: The signature is stored and checked by verification
fn signed_checkpoints_carry_a_verifiable_signature() {
    // Create the ledger - Purpose: Have something to checkpoint
    let store = common::common_ledger();
    // Create a signed checkpoint - Purpose: Add the signature
    let checkpoint = checkpoint_create(&store, "2026-12-23T11:00:00Z", Some(TEST_SEED)).unwrap();
    // Check the signature object exists - Purpose: It must be stored
    assert!(checkpoint["signature"]["signer_public_key"].is_string());
    // Check the chain verifies - Purpose: The signature must verify inside the chain walk
    assert!(hash_chain_verify_chain(&store, Family::LedgerCheckpoint, "ledger").unwrap().is_empty());
}

// Declare a test - Purpose: Check the gate on complete evidence
#[test]
// Define the test of an allowed audit - Purpose: Complete evidence passes
fn audit_allows_a_model_with_complete_evidence() {
    // Create the ledger - Purpose: Two features with baselines
    let store = common::common_ledger();
    // Run the audit without signoff - Purpose: Evidence alone is enough
    let report = audit_report(&store, "2026-12-23T12:00:00Z", false);
    // Check the verdict - Purpose: Allow
    assert_eq!(report["verdict"], "allow");
}

// Declare a test - Purpose: Check the gate on a missing baseline
#[test]
// Define the test of a missing baseline - Purpose: Fail closed
fn audit_blocks_when_a_baseline_is_missing() {
    // Create the ledger - Purpose: Start with complete evidence
    let store = common::common_ledger();
    // Record a third feature with no statistics - Purpose: Create the missing evidence
    recording_record_features(&store, &[common::common_feature("tenure", "1.0.0", "tenure_one", "churn_v4")], &[], &common::common_context("2026-12-23T10:30:00Z")).unwrap();
    // Run the audit - Purpose: See the finding
    let report = audit_report(&store, "2026-12-23T12:00:00Z", false);
    // Check the block and the finding - Purpose: Name the missing evidence
    assert_eq!((report["verdict"].as_str(), finding_types(&report)), (Some("block"), vec!["missing_baseline_skew_record:blocker".to_string()]));
}

// Declare a test - Purpose: Check the signoff requirement
#[test]
// Define the test of required signoff - Purpose: No signoff, no allow
fn audit_requires_a_valid_signoff_when_asked() {
    // Create the ledger - Purpose: Complete evidence
    let store = common::common_ledger();
    // Run the audit requiring signoff - Purpose: There is none yet
    assert_eq!(finding_types(&audit_report(&store, "2026-12-23T12:00:00Z", true)), vec!["missing_signoff:blocker".to_string()]);
    // Record a signoff - Purpose: Provide the evidence
    let request = json!({"model_identifier": "churn_v4", "reviewer": "alice", "role": "risk", "scope": "pre_production", "rationale": "reviewed", "expires_at": "2027-01-23T00:00:00Z"});
    // Record it - Purpose: Append the signoff
    recording_record_signoff(&store, &request, &common::common_context("2026-12-23T11:00:00Z")).unwrap();
    // Run the audit again - Purpose: It should allow now
    assert_eq!(audit_report(&store, "2026-12-23T12:00:00Z", true)["verdict"], "allow");
    // Run the audit after the signoff expired - Purpose: Expiry must block again
    assert_eq!(audit_report(&store, "2027-02-01T00:00:00Z", true)["verdict"], "block");
}

// Define a function called waive_missing_baseline with parameters store and expires - Purpose: Record a waiver for the missing baseline of tenure
fn waive_missing_baseline(store: &dyn LedgerStore, expires: &str) {
    // Create the request - Purpose: A valid waiver
    let request = json!({"model_identifier": "churn_v4", "reviewer": "bob", "role": "owner", "scope": "exception", "rationale": "baseline arrives next week", "waived_finding_type": "missing_baseline_skew_record", "expires_at": expires});
    // Record it - Purpose: Append the waiver
    recording_record_signoff(store, &request, &common::common_context("2026-12-23T11:00:00Z")).unwrap();
}

// Declare a test - Purpose: Check waivers
#[test]
// Define the test of waivers - Purpose: Valid waiver waives, expired waiver blocks with waiver_expired
fn waivers_waive_only_while_valid() {
    // Create the ledger with a missing baseline - Purpose: Something to waive
    let store = common::common_ledger();
    // Record the feature without statistics - Purpose: Create the finding
    recording_record_features(&store, &[common::common_feature("tenure", "1.0.0", "tenure_one", "churn_v4")], &[], &common::common_context("2026-12-23T10:30:00Z")).unwrap();
    // Record the waiver - Purpose: Waive for five days
    waive_missing_baseline(&store, "2026-12-28T00:00:00Z");
    // Audit inside the window - Purpose: The finding is waived
    let inside = audit_report(&store, "2026-12-24T00:00:00Z", false);
    // Check allow and waived - Purpose: Waived findings do not block
    assert_eq!((inside["verdict"].as_str(), finding_types(&inside)), (Some("allow"), vec!["missing_baseline_skew_record:waived".to_string()]));
    // Audit after the expiry - Purpose: The waiver is void
    let outside = audit_report(&store, "2026-12-29T00:00:00Z", false);
    // Check block and waiver_expired - Purpose: The finding returns and the expiry is named
    assert!(outside["verdict"] == "block" && finding_types(&outside).contains(&"waiver_expired:blocker".to_string()));
}

// Declare a test - Purpose: Check waiver rules
#[test]
// Define the test of waiver validation - Purpose: Tamper evidence is never waivable and length is limited
fn waiver_rules_refuse_unwaivable_and_overlong_waivers() {
    // Create a base request - Purpose: Start from a valid waiver
    let valid = json!({"reviewer": "bob", "role": "owner", "rationale": "x", "waived_finding_type": "baseline_breach", "expires_at": "2026-12-30T00:00:00Z"});
    // Check the valid one - Purpose: It passes
    assert!(waiver_validate_request(&valid, "2026-12-23T00:00:00Z", 90).is_ok());
    // Check a tamper finding - Purpose: chain_broken is never waivable
    assert!(waiver_validate_request(&json!({"reviewer": "bob", "role": "owner", "rationale": "x", "waived_finding_type": "chain_broken", "expires_at": "2026-12-30T00:00:00Z"}), "2026-12-23T00:00:00Z", 90).is_err());
    // Check a too-long waiver - Purpose: The maximum is enforced
    assert!(waiver_validate_request(&valid, "2026-12-23T00:00:00Z", 3).is_err());
    // Check an already-expired waiver - Purpose: Expiry must be in the future
    assert!(waiver_validate_request(&valid, "2027-01-23T00:00:00Z", 90).is_err());
}

// Declare a test - Purpose: Check backfill handling
#[test]
// Define the test of backfills - Purpose: Backfills never satisfy baselines, hide from monitoring, and never become current
fn backfill_records_never_count_as_live_evidence() {
    // Create the ledger - Purpose: Complete evidence first
    let store = common::common_ledger();
    // Create a backfill context - Purpose: Tag records as backfill
    let mut backfill = common::common_context("2026-12-23T10:40:00Z");
    // Mark it - Purpose: Records get is_backfill true
    backfill.is_backfill = true;
    // Record a new backfill version of a new feature with a baseline - Purpose: It must not satisfy anything
    recording_record_features(&store, &[common::common_feature("tenure", "1.0.0", "tenure_one", "churn_v4")], &[common::common_measurement("tenure", "population_stability_index", 0.01, 0.1)], &backfill).unwrap();
    // Audit - Purpose: A feature that has only backfill entries is not an input at all
    assert_eq!(finding_types(&audit_report(&store, "2026-12-23T12:00:00Z", false)).len(), 0);
    // Record a breaching backfill monitoring record for user_age - Purpose: It must not raise a monitoring breach
    recording_record_skew(&store, "user_age", "1.0.0", &[common::common_measurement("user_age", "population_stability_index", 0.9, 0.1)], None, &backfill).unwrap();
    // Query with defaults - Purpose: The breach is hidden
    let hidden = history_query_query_feature(&store, "user_age", &HistoryFilters { version: None, since: None, until: None, include_backfill: false }).unwrap();
    // Check no breach is counted - Purpose: Monitoring views ignore backfills
    assert_eq!(hidden["entries"][0]["summary"]["breach_count"], 0);
    // Query with include_backfill - Purpose: The breach shows
    let shown = history_query_query_feature(&store, "user_age", &HistoryFilters { version: None, since: None, until: None, include_backfill: true }).unwrap();
    // Check the breach is counted - Purpose: The flag reveals it
    assert_eq!(shown["entries"][0]["summary"]["breach_count"], 1);
    // Check the audit raises no monitoring_breach - Purpose: Backfills never raise live warnings
    assert!(!finding_types(&audit_report(&store, "2026-12-23T12:00:00Z", false)).iter().any(|text| text.starts_with("monitoring_breach")));
}

// Declare a test - Purpose: Check idempotent recording
#[test]
// Define the test of repeating a recording - Purpose: Same content gives unchanged, forced gives a new entry
fn recording_the_same_content_twice_is_unchanged_unless_forced() {
    // Create the ledger - Purpose: One entry per feature
    let store = common::common_ledger();
    // Record the same feature again - Purpose: Same content
    let again = recording_record_features(&store, &[common::common_feature("user_age", "1.0.0", "age_one", "churn_v4")], &[], &common::common_context("2026-12-23T10:50:00Z")).unwrap();
    // Check the status - Purpose: Unchanged
    assert_eq!(again[0]["status"], "unchanged");
    // Force a new entry - Purpose: Override
    let mut forced = common::common_context("2026-12-23T10:55:00Z");
    // Set the flag - Purpose: Ask for a new entry
    forced.force_new_entry = true;
    // Record again - Purpose: A new entry appears
    let result = recording_record_features(&store, &[common::common_feature("user_age", "1.0.0", "age_one", "churn_v4")], &[], &forced).unwrap();
    // Check the status - Purpose: Appended
    assert_eq!(result[0]["status"], "appended");
}

// Declare a test - Purpose: Check input validation
#[test]
// Define the test of bad input - Purpose: Bad hashes, versions, and missing thresholds are refused before any write
fn bad_input_is_refused_before_anything_is_written() {
    // Create an empty store - Purpose: Check nothing is written
    let store = storage_memory_new();
    // Create a feature with a bad hash - Purpose: Not a sha256 value
    let mut bad = common::common_feature("f", "1.0.0", "x", "m");
    // Set the bad hash - Purpose: Break it
    bad["transform_hash"] = json!("md5:abc");
    // Check the refusal - Purpose: Exit code two kind
    assert!(recording_record_features(&store, &[bad], &[], &common::common_context("2026-12-23T10:00:00Z")).is_err());
    // Create a feature with a bad version - Purpose: Not semantic
    assert!(recording_record_features(&store, &[common::common_feature("f", "1.0", "x", "m")], &[], &common::common_context("2026-12-23T10:00:00Z")).is_err());
    // Create a measurement without a threshold - Purpose: No threshold anywhere
    let mut unmeasured = common::common_measurement("f", "population_stability_index", 0.1, 0.1);
    // Remove the threshold - Purpose: Trigger missing_threshold
    unmeasured["threshold"] = Value::Null;
    // Check the refusal kind - Purpose: missing_threshold
    let error = recording_record_features(&store, &[common::common_feature("f", "1.0.0", "x", "m")], &[unmeasured], &common::common_context("2026-12-23T10:00:00Z")).unwrap_err();
    // Check the kind - Purpose: Exit code two
    assert_eq!(feature_lineage_skew_ledger::error_model::error_model_code(error.kind), "missing_threshold");
    // Check nothing was written - Purpose: Validation happens first
    assert!(store.ledger_store_list_chains().unwrap().is_empty());
}

// Declare a test - Purpose: Check correlation ranking
#[test]
// Define the test of ranking - Purpose: Changed transform hash first, then breaches
fn correlation_ranks_changed_transform_first_and_labels_candidates() {
    // Create the ledger - Purpose: Two features at version one
    let store = common::common_ledger();
    // Create new versions: one with a changed hash, one with the same hash - Purpose: Two transitions
    recording_record_features(&store, &[common::common_feature("user_age", "1.1.0", "age_two", "churn_v4"), common::common_feature("plan_type", "1.0.1", "plan_one", "churn_v4")], &[common::common_measurement("plan_type", "infinity_norm_distance", 0.5, 0.01)], &common::common_context("2026-12-25T10:00:00Z")).unwrap();
    // Correlate - Purpose: Rank the candidates
    let report = drift_correlation_correlate(&store, "churn_v4", "2026-12-28T00:00:00Z", 7).unwrap();
    // Check the order - Purpose: user_age changed its transform, so it is first even though plan_type has a breach
    assert_eq!((report["candidates"][0]["feature_identifier"].as_str(), report["candidates"][1]["feature_identifier"].as_str()), (Some("user_age"), Some("plan_type")));
    // Check the caution - Purpose: Candidates are never proven causes
    assert!(report["caution"].as_str().unwrap().contains("not proven causes"));
    // Check a window that excludes everything - Purpose: No transitions gives an empty list
    assert_eq!(drift_correlation_correlate(&store, "churn_v4", "2026-12-20T00:00:00Z", 1).unwrap()["candidates"].as_array().unwrap().len(), 0);
}
