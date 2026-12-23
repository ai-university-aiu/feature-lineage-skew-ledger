// Declare the shared helper module - Purpose: Reuse the capturing sink
mod common;
// Import the cell and the JSON type - Purpose: Let the fake count calls through a shared reference
use std::cell::RefCell;
// Import the JSON value type and macro - Purpose: Build records
use serde_json::{json, Value};
// Import the parts under test - Purpose: Check the calls made across boundaries, the London style
use feature_lineage_skew_ledger::data_model::Family;
// Import the error types - Purpose: Check error kinds
use feature_lineage_skew_ledger::error_model::{error_model_code, LedgerResult};
// Import the hash chain - Purpose: Check retry behavior
use feature_lineage_skew_ledger::hash_chain::hash_chain_append;
// Import the store interface - Purpose: Implement the fake
use feature_lineage_skew_ledger::ledger_store::{LedgerStore, StoreCapabilities};
// Import the secret interface - Purpose: Implement the fake
use feature_lineage_skew_ledger::secret_resolution::{secret_resolution_read_secret_from, SecretSource};

// Define the fake store structure - Purpose: A hand-written mock that records calls and can be told to lose every race
struct FakeStore {
    // Field holding the log of calls - Purpose: Check which calls were made and how often
    calls: RefCell<Vec<String>>,
    // Field holding how many appends should report already exists - Purpose: Script the race
    losses: RefCell<usize>,
    // Field holding the head the store reports - Purpose: Script the chain state
    head: RefCell<Option<Value>>,
}

// Implement the store interface for the fake - Purpose: Let the real hash chain code talk to it
impl LedgerStore for FakeStore {
    // Define reading the head - Purpose: Log the call and return the scripted head
    fn ledger_store_read_head(&self, _family: Family, _key: &str) -> LedgerResult<Option<Value>> {
        // Log the call - Purpose: Count head reads
        self.calls.borrow_mut().push("read_head".to_string());
        // Return the scripted head - Purpose: Control the chain state
        Ok(self.head.borrow().clone())
    }
    // Define create-if-absent - Purpose: Log the call and lose while losses remain
    fn ledger_store_append_if_absent(&self, _family: Family, _key: &str, sequence: u64, record: &Value) -> LedgerResult<bool> {
        // Log the call with its position - Purpose: Check the positions tried
        self.calls.borrow_mut().push(format!("append_if_absent:{}", sequence));
        // Conditional block: If losses remain - Purpose: Pretend another writer won the position
        if *self.losses.borrow() > 0 {
            // Use up one loss - Purpose: Count down the script
            *self.losses.borrow_mut() -= 1;
            // Set the head to a record that now holds the position - Purpose: The next head read sees the winner
            *self.head.borrow_mut() = Some(json!({"entry_identifier": "sha256:winner", "sequence_number": sequence, "recorded_at": "2026-12-23T10:00:00Z"}));
            // Return false - Purpose: Report already exists
            return Ok(false);
        }
        // Remember the stored record as the head - Purpose: Mimic a real store
        *self.head.borrow_mut() = Some(record.clone());
        // Return true - Purpose: Report the win
        Ok(true)
    }
    // Define reading one record - Purpose: Not used by these tests
    fn ledger_store_read_record(&self, _family: Family, _key: &str, _sequence: u64) -> LedgerResult<Option<Value>> {
        // Return nothing - Purpose: Not needed
        Ok(None)
    }
    // Define reading a chain - Purpose: Not used by these tests
    fn ledger_store_read_chain(&self, _family: Family, _key: &str) -> LedgerResult<Vec<Value>> {
        // Return an empty list - Purpose: Not needed
        Ok(Vec::new())
    }
    // Define listing chains - Purpose: Not used by these tests
    fn ledger_store_list_chains(&self) -> LedgerResult<Vec<(Family, String)>> {
        // Return an empty list - Purpose: Not needed
        Ok(Vec::new())
    }
    // Define describing capabilities - Purpose: Say it supports create-if-absent
    fn ledger_store_describe_capabilities(&self) -> StoreCapabilities {
        // Return the capabilities - Purpose: Match a real store
        StoreCapabilities { create_if_absent: true, write_once: false }
    }
    // Define reading metadata - Purpose: Not used by these tests
    fn ledger_store_read_metadata(&self) -> LedgerResult<Option<Value>> {
        // Return nothing - Purpose: Not needed
        Ok(None)
    }
    // Define writing metadata - Purpose: Not used by these tests
    fn ledger_store_write_metadata(&self, _metadata: &Value) -> LedgerResult<bool> {
        // Return false - Purpose: Not needed
        Ok(false)
    }
}

// Define a function called fake_store with parameters losses and head - Purpose: Build a scripted fake
fn fake_store(losses: usize, head: Option<Value>) -> FakeStore {
    // Return the fake - Purpose: Start with an empty call log
    FakeStore { calls: RefCell::new(Vec::new()), losses: RefCell::new(losses), head: RefCell::new(head) }
}

// Define a function called sample_record with parameter time - Purpose: Build a minimal record for the fake
fn sample_record(time: &str) -> Value {
    // Return the record - Purpose: A minimal entry
    json!({"entry_identifier": "", "recorded_at": time})
}

// Declare a test - Purpose: Check the retry limit
#[test]
// Define the test of repeated losses - Purpose: The loser retries five times, then reports chain_conflict
fn a_writer_that_always_loses_gives_up_after_five_attempts() {
    // Create the fake that loses forever - Purpose: Script the race
    let store = fake_store(100, None);
    // Append - Purpose: Try to write
    let error = hash_chain_append(&store, Family::LedgerEntry, "f", &sample_record("2026-12-23T10:00:00Z"), None).unwrap_err();
    // Check the error code - Purpose: chain_conflict
    assert_eq!(error_model_code(error.kind), "chain_conflict");
    // Check the number of append attempts - Purpose: Exactly five
    assert_eq!(store.calls.borrow().iter().filter(|call| call.starts_with("append_if_absent")).count(), 5);
}

// Declare a test - Purpose: Check the retry succeeds at the next position
#[test]
// Define the test of one loss - Purpose: The loser succeeds at the next position
fn a_writer_that_loses_once_wins_the_next_position() {
    // Create the fake that loses once - Purpose: Script the race
    let store = fake_store(1, None);
    // Append - Purpose: Try to write
    let record = hash_chain_append(&store, Family::LedgerEntry, "f", &sample_record("2026-12-23T10:00:00Z"), None).unwrap();
    // Check the final position and the calls - Purpose: Position one was lost, position two won
    assert_eq!((record["sequence_number"].as_u64(), store.calls.borrow().clone()), (Some(2), vec!["read_head", "append_if_absent:1", "read_head", "append_if_absent:2"].into_iter().map(|text| text.to_string()).collect::<Vec<String>>()));
}

// Declare a test - Purpose: Check the clock rule
#[test]
// Define the test of a backward clock - Purpose: The append is refused and nothing is written
fn a_clock_that_went_backwards_is_refused_without_writing() {
    // Create a fake whose head is later than the new record - Purpose: Script the clock
    let store = fake_store(0, Some(json!({"entry_identifier": "sha256:old", "sequence_number": 4, "recorded_at": "2026-12-23T12:00:00Z"})));
    // Append an earlier record - Purpose: Try to write
    let error = hash_chain_append(&store, Family::LedgerEntry, "f", &sample_record("2026-12-23T11:00:00Z"), None).unwrap_err();
    // Check the code - Purpose: clock_went_backwards
    assert_eq!(error_model_code(error.kind), "clock_went_backwards");
    // Check no append call was made - Purpose: Nothing was written
    assert!(!store.calls.borrow().iter().any(|call| call.starts_with("append_if_absent")));
}

// Define the fake secret source structure - Purpose: A mock that records which provider call was made
struct FakeSecrets {
    // Field holding the call log - Purpose: Check the right provider was asked
    calls: RefCell<Vec<String>>,
}

// Implement the secret interface for the fake - Purpose: Let the resolver talk to it
impl SecretSource for FakeSecrets {
    // Define the environment read - Purpose: Log and answer
    fn secret_resolution_environment_value(&self, name: &str) -> Option<String> {
        // Log the call - Purpose: Record which name was asked
        self.calls.borrow_mut().push(format!("environment:{}", name));
        // Return a fixed secret - Purpose: Provide something to resolve
        Some("environment_secret_value".to_string())
    }
    // Define the file read - Purpose: Log and answer
    fn secret_resolution_file_text(&self, path: &str) -> Option<String> {
        // Log the call - Purpose: Record which path was asked
        self.calls.borrow_mut().push(format!("file:{}", path));
        // Return nothing - Purpose: Simulate an unreadable file
        None
    }
}

// Declare a test - Purpose: Check secret routing
#[test]
// Define the test of reference forms - Purpose: Each form calls the right provider and nothing leaks into errors
fn secret_references_call_the_right_provider_and_never_leak() {
    // Create the fake - Purpose: Record calls
    let source = FakeSecrets { calls: RefCell::new(Vec::new()) };
    // Resolve an environment reference - Purpose: It should ask the environment
    assert_eq!(secret_resolution_read_secret_from(&source, "secret:environment:KEY_NAME").unwrap(), "environment_secret_value");
    // Resolve an unreadable file reference - Purpose: It should ask the file provider and fail
    assert!(secret_resolution_read_secret_from(&source, "secret:file:/nowhere").is_err());
    // Check the calls - Purpose: Exactly the two providers asked
    assert_eq!(source.calls.borrow().clone(), vec!["environment:KEY_NAME".to_string(), "file:/nowhere".to_string()]);
    // Resolve a literal secret - Purpose: Literals are refused
    let error = secret_resolution_read_secret_from(&source, "plain_literal_secret").unwrap_err();
    // Check the error does not echo it - Purpose: Secrets never appear in errors
    assert!(!error.message.contains("plain_literal_secret") && !error.detail.contains("plain_literal_secret"));
    // Check the cloud forms are refused plainly - Purpose: Not built means not claimed
    assert!(secret_resolution_read_secret_from(&source, "secret:google:project/name").unwrap_err().message.contains("not built"));
    // Check no extra provider call was made - Purpose: Refused references call nothing
    assert_eq!(source.calls.borrow().len(), 2);
}

// Declare a test - Purpose: Check output through the sink boundary
#[test]
// Define the test of the output sink - Purpose: Results go to standard output, errors to standard error, no stack traces
fn results_and_errors_go_to_the_right_sink_without_stack_traces() {
    // Run show_schema for a real schema - Purpose: A successful command
    let (code, standard, error) = common::common_run(&["show_schema", "ledger_entry"]);
    // Check success and text - Purpose: Output on standard output only
    assert!(code == 0 && standard.contains("ledger_entry") && error.is_empty());
    // Run show_schema for an unknown name - Purpose: Exit code two
    let (code, standard, error) = common::common_run(&["show_schema", "no_such_schema"]);
    // Check the short message - Purpose: One line, no trace
    assert!(code == 2 && standard.is_empty() && error.starts_with("error: unknown_schema") && !error.contains("panicked") && error.lines().count() == 1);
    // Run an unknown command - Purpose: Exit code two
    assert_eq!(common::common_run(&["frobnicate"]).0, 2);
    // Run a typo flag - Purpose: Typos are refused, not ignored
    assert_eq!(common::common_run(&["verify_chain", "--ledgre", "x"]).0, 2);
    // Run against a cloud location - Purpose: Adapters not built are refused with exit code three
    assert_eq!(common::common_run(&["verify_chain", "--ledger", "gs://bucket/ledger"]).0, 3);
    // Run the commands that are not built - Purpose: Say so with exit code two
    assert_eq!(common::common_run(&["serve", "--ledger", "x"]).0, 2);
}
