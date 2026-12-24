// Compile this file only when a cloud feature is on - Purpose: The default build must not need the object store code
#![cfg(feature = "cloud_storage")]
// Declare the shared helper module - Purpose: Reuse the test data builders
mod common;
// Import the shared pointer and the lock - Purpose: Let the spy be shared between the adapter and the test
use std::sync::{Arc, Mutex};
// Import the async trait macro - Purpose: Implement the object store trait by hand
use async_trait::async_trait;
// Import the extension methods - Purpose: Let the tampering test read and write whole objects
use object_store::ObjectStoreExt;
// Import the stream type - Purpose: Match the listing signatures
use futures::stream::BoxStream;
// Import the object store pieces - Purpose: Build the simulated store and the hand-written fake
use object_store::memory::InMemory;
// Import another needed item - Purpose: Bring in the parts this test file names
use object_store::path::Path;
// Import another needed item - Purpose: Bring in the parts this test file names
use object_store::{CopyOptions, GetOptions, GetResult, ListResult, MultipartUpload, ObjectMeta, ObjectStore, PutMultipartOptions, PutOptions, PutPayload, PutResult};
// Import the JSON macro - Purpose: Build records
use serde_json::json;
// Import the parts under test - Purpose: Check the adapter through the same trait as the local folder
use feature_lineage_skew_ledger::data_model::Family;
// Import another needed item - Purpose: Bring in the parts this test file names
use feature_lineage_skew_ledger::error_model::error_model_exit_code;
// Import another needed item - Purpose: Bring in the parts this test file names
use feature_lineage_skew_ledger::ledger_store::LedgerStore;
// Import another needed item - Purpose: Bring in the parts this test file names
use feature_lineage_skew_ledger::location_parsing::{location_parsing_describe, location_parsing_parse, ParsedLocation};
// Import another needed item - Purpose: Bring in the parts this test file names
use feature_lineage_skew_ledger::recording::recording_record_features;
// Import another needed item - Purpose: Bring in the parts this test file names
use feature_lineage_skew_ledger::storage_local_directory::storage_local_directory_open;
// Import another needed item - Purpose: Bring in the parts this test file names
use feature_lineage_skew_ledger::storage_object_store::{storage_object_store_decode_key, storage_object_store_encode_key, storage_object_store_new, ObjectStoreLedger};

// Define the failure modes the fake can simulate - Purpose: Script denied, unauthenticated, generic, and missing outcomes
#[derive(Clone, Copy)]
// Declare the enum itself - Purpose: Name the scripted failures
enum Failure {
    // Variant for denied access - Purpose: Simulate a permission error
    Denied,
    // Variant for missing credentials - Purpose: Simulate an authentication error
    Unauthenticated,
    // Variant for a network failure - Purpose: Simulate an unreachable store
    Unreachable,
}

// Define the fake store structure - Purpose: A hand-written fake of the object store client that logs every request and can fail on demand
#[derive(Debug, Default)]
// Declare the struct itself - Purpose: Name the type
struct SpyStore {
    // Field holding the simulated store - Purpose: Give real behavior when no failure is scripted
    inner: InMemory,
    // Field holding the request log - Purpose: Check exactly which paths were requested
    log: Mutex<Vec<String>>,
    // Field holding the scripted failure number - Purpose: Zero means none, one denied, two unauthenticated, three unreachable
    failure: Mutex<u8>,
}

// Implement the display text - Purpose: The trait requires it
impl std::fmt::Display for SpyStore {
    // Define the format function - Purpose: Name the fake
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Write the name - Purpose: Identify the fake
        write!(formatter, "SpyStore")
    }
}

// Implement the helper operations - Purpose: Log requests and script failures
impl SpyStore {
    // Define a function called record_and_check with parameter entry - Purpose: Log one request and fail when a failure is scripted
    fn record_and_check(&self, entry: String) -> object_store::Result<()> {
        // Log the request - Purpose: Remember it
        self.log.lock().unwrap().push(entry.clone());
        // Create the secret text a careless error might echo - Purpose: Prove that it never reaches the person
        let secret: Box<dyn std::error::Error + Send + Sync> = "SECRET_TOKEN_VALUE".into();
        // Conditional block: Match on the scripted failure - Purpose: Return the matching error
        match *self.failure.lock().unwrap() {
            // Arm for denied - Purpose: Permission error
            1 => Err(object_store::Error::PermissionDenied { path: entry, source: secret }),
            // Arm for unauthenticated - Purpose: Authentication error
            2 => Err(object_store::Error::Unauthenticated { path: entry, source: secret }),
            // Arm for unreachable - Purpose: Generic error
            3 => Err(object_store::Error::Generic { store: "spy", source: secret }),
            // Arm for no failure - Purpose: Carry on
            _ => Ok(()),
        }
    }
}

// Define the shared handle structure - Purpose: Let the test keep a handle while the adapter owns another
#[derive(Debug, Clone)]
// Declare the struct itself - Purpose: Name the type
struct SharedSpy(Arc<SpyStore>);

// Implement the display text - Purpose: The trait requires it
impl std::fmt::Display for SharedSpy {
    // Define the format function - Purpose: Name the fake
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Write the name - Purpose: Identify the fake
        write!(formatter, "SharedSpy")
    }
}

// Implement the object store trait for the shared fake - Purpose: Let the real adapter talk to it
#[async_trait]
// Declare the implementation - Purpose: Every method logs and then delegates
impl ObjectStore for SharedSpy {
    // Define put with options - Purpose: Log the path and the write mode
    async fn put_opts(&self, location: &Path, payload: PutPayload, opts: PutOptions) -> object_store::Result<PutResult> {
        // Log and check - Purpose: Record the exact request
        self.0.record_and_check(format!("put:{}:{:?}", location, opts.mode))?;
        // Delegate - Purpose: Give real simulated behavior
        self.0.inner.put_opts(location, payload, opts).await
    }
    // Define multipart put - Purpose: Delegate, the adapter never uses it
    async fn put_multipart_opts(&self, location: &Path, opts: PutMultipartOptions) -> object_store::Result<Box<dyn MultipartUpload>> {
        // Log and check - Purpose: Record the exact request
        self.0.record_and_check(format!("multipart:{}", location))?;
        // Delegate - Purpose: Give real simulated behavior
        self.0.inner.put_multipart_opts(location, opts).await
    }
    // Define get with options - Purpose: Log head requests and body requests separately
    async fn get_opts(&self, location: &Path, options: GetOptions) -> object_store::Result<GetResult> {
        // Log and check - Purpose: Record whether this was a size check or a read
        self.0.record_and_check(format!("{}:{}", if options.head { "head" } else { "get" }, location))?;
        // Delegate - Purpose: Give real simulated behavior
        self.0.inner.get_opts(location, options).await
    }
    // Define delete - Purpose: Delegate, the adapter never deletes
    fn delete_stream(&self, locations: BoxStream<'static, object_store::Result<Path>>) -> BoxStream<'static, object_store::Result<Path>> {
        // Log the call - Purpose: Prove deletes never happen
        self.0.log.lock().unwrap().push("delete".to_string());
        // Delegate - Purpose: Give real simulated behavior
        self.0.inner.delete_stream(locations)
    }
    // Define list - Purpose: Log the prefix listed
    fn list(&self, prefix: Option<&Path>) -> BoxStream<'static, object_store::Result<ObjectMeta>> {
        // Log the prefix - Purpose: Record the exact request
        self.0.log.lock().unwrap().push(format!("list:{}", prefix.map(|path| path.to_string()).unwrap_or_default()));
        // Check the scripted failure - Purpose: Fail the listing with the same error kinds as the other requests
        let checked = self.0.record_and_check("list".to_string());
        // Conditional block: If a failure is scripted - Purpose: Return a stream holding that one error
        if checked.is_err() {
            // Return a stream holding the error - Purpose: Simulate the failure
            return Box::pin(futures::stream::once(async move { Err(checked.unwrap_err()) }));
        }
        // Delegate - Purpose: Give real simulated behavior
        self.0.inner.list(prefix)
    }
    // Define list with delimiter - Purpose: Delegate, the adapter never uses it
    async fn list_with_delimiter(&self, prefix: Option<&Path>) -> object_store::Result<ListResult> {
        // Delegate - Purpose: Give real simulated behavior
        self.0.inner.list_with_delimiter(prefix).await
    }
    // Define copy - Purpose: Delegate, the adapter never copies
    async fn copy_opts(&self, from: &Path, to: &Path, options: CopyOptions) -> object_store::Result<()> {
        // Delegate - Purpose: Give real simulated behavior
        self.0.inner.copy_opts(from, to, options).await
    }
}

// Define a function called ledger_for with parameter text - Purpose: Build a ledger over a fresh simulated store for a gs, s3, or abfss location
fn ledger_for(text: &str) -> ObjectStoreLedger {
    // Parse the location - Purpose: Use the real parser
    let ParsedLocation::Cloud(cloud) = location_parsing_parse(text).unwrap() else { panic!("not a cloud location") };
    // Return the ledger - Purpose: Use the simulated store with the real size limit
    storage_object_store_new(Arc::new(InMemory::new()), &cloud.path, &location_parsing_describe(&cloud), 64 * 1024 * 1024).unwrap()
}

// Define a function called spy_ledger with parameters text and limit - Purpose: Build a ledger over the logging fake and keep a handle to it
fn spy_ledger(text: &str, limit: u64) -> (ObjectStoreLedger, Arc<SpyStore>) {
    // Parse the location - Purpose: Use the real parser
    let ParsedLocation::Cloud(cloud) = location_parsing_parse(text).unwrap() else { panic!("not a cloud location") };
    // Create the fake - Purpose: Share it
    let spy = Arc::new(SpyStore::default());
    // Return the ledger and the handle - Purpose: Let the test read the log
    (storage_object_store_new(Arc::new(SharedSpy(spy.clone())), &cloud.path, &location_parsing_describe(&cloud), limit).unwrap(), spy)
}

// Define a function called fill with parameter store - Purpose: Record the same features and measurements through the real recording code
fn fill(store: &dyn LedgerStore) {
    // Create the features - Purpose: Two features of one model
    let features = vec![common::common_feature("user_age", "1.0.0", "age_one", "churn_v4"), common::common_feature("plan_type", "1.0.0", "plan_one", "churn_v4")];
    // Create the measurements - Purpose: Two passing baselines
    let measurements = vec![common::common_measurement("user_age", "population_stability_index", 0.02, 0.1), common::common_measurement("plan_type", "infinity_norm_distance", 0.001, 0.01)];
    // Record them - Purpose: Fill the ledger through the real code
    recording_record_features(store, &features, &measurements, &common::common_context("2026-12-23T10:00:00Z")).unwrap();
}

// Define a function called snapshot with parameter store - Purpose: Capture everything a store holds as comparable text
fn snapshot(store: &dyn LedgerStore) -> String {
    // Create the text of the chains and all records - Purpose: Compare byte for byte
    format!("{:?}|{}", store.ledger_store_list_chains().unwrap().iter().map(|(family, key)| (*family as u8, key.clone())).collect::<Vec<_>>(), serde_json::to_string(&store.ledger_store_read_all_records().unwrap()).unwrap())
}

// Define a test for the three cloud forms against the local folder - Purpose: The four_location_forms idea, simulated: same input gives byte-identical output
#[test]
// Define the item the attribute applies to - Purpose: Give the next line its own plain-English description
fn same_input_through_three_cloud_forms_matches_the_local_folder() {
    // Create the local store - Purpose: The reference
    let folder = tempfile::tempdir().unwrap();
    // Open it - Purpose: Use the real local adapter
    let local = storage_local_directory_open(folder.path().to_str().unwrap(), true).unwrap();
    // Fill it - Purpose: Record the input
    fill(&local);
    // Create the expected snapshot - Purpose: The local result
    let expected = snapshot(&local);
    // Conditional check: The snapshot holds records - Purpose: Guard against comparing two empty results
    assert!(expected.contains("user_age") && expected.contains("plan_type"));
    // Loop block: For each cloud form - Purpose: All three must match the local result
    for text in ["gs://example-bucket/ledgers/main", "s3://example-bucket/ledgers/main/", "abfss://container@account.dfs.core.windows.net/ledgers/main"] {
        // Create the simulated cloud ledger - Purpose: Same trait, simulated store
        let cloud = ledger_for(text);
        // Fill it - Purpose: Record the same input
        fill(&cloud);
        // Check the snapshot - Purpose: Byte-identical to the local folder
        assert_eq!(snapshot(&cloud), expected, "{}", text);
    }
}

// Define a test for racing writers - Purpose: Show exactly one of two writers wins a position
#[test]
// Define the item the attribute applies to - Purpose: Give the next line its own plain-English description
fn two_appends_to_one_position_have_exactly_one_winner() {
    // Create the ledger - Purpose: Use the simulated store
    let cloud = ledger_for("s3://bucket/race");
    // Create the first record - Purpose: The winning writer
    let first = json!({"writer": "one"});
    // Create the second record - Purpose: The losing writer
    let second = json!({"writer": "two"});
    // Append both - Purpose: Race for position one
    let outcomes = (cloud.ledger_store_append_if_absent(Family::LedgerEntry, "k", 1, &first).unwrap(), cloud.ledger_store_append_if_absent(Family::LedgerEntry, "k", 1, &second).unwrap());
    // Check the winner - Purpose: First true, second false
    assert_eq!(outcomes, (true, false));
    // Check the stored record is the winner's - Purpose: Never overwritten
    assert_eq!(cloud.ledger_store_read_record(Family::LedgerEntry, "k", 1).unwrap(), Some(first));
}

// Define a test for odd keys and ordering - Purpose: Show keys with odd characters round trip and chains list in sorted order
#[test]
// Define the item the attribute applies to - Purpose: Give the next line its own plain-English description
fn odd_keys_round_trip_and_chains_list_sorted() {
    // Create the ledger and the local reference - Purpose: Compare the two
    let cloud = ledger_for("gs://bucket/odd");
    // Create the local folder - Purpose: The reference
    let folder = tempfile::tempdir().unwrap();
    // Open it - Purpose: Use the real local adapter
    let local = storage_local_directory_open(folder.path().to_str().unwrap(), true).unwrap();
    // Loop block: For each odd key in a scrambled order - Purpose: Append the same records to both
    for key in ["zeta", "a/b c", "alpha%41", "ünï", "a.b", "_x-y"] {
        // Append to the cloud - Purpose: Fill it
        assert!(cloud.ledger_store_append_if_absent(Family::SkewRecord, key, 1, &json!({"key": key})).unwrap());
        // Append to the local folder - Purpose: Fill the reference
        assert!(local.ledger_store_append_if_absent(Family::SkewRecord, key, 1, &json!({"key": key})).unwrap());
        // Check the key encoding round trips - Purpose: Reversible names
        assert_eq!(storage_object_store_decode_key(&storage_object_store_encode_key(key)), key);
    }
    // Check both list the chains the same way - Purpose: Deterministic sorted listing
    assert_eq!(cloud.ledger_store_list_chains().unwrap(), local.ledger_store_list_chains().unwrap());
}

// Define a test for a ledger at the container root - Purpose: Show an empty path works
#[test]
// Define the item the attribute applies to - Purpose: Give the next line its own plain-English description
fn a_ledger_can_live_at_the_container_root() {
    // Create the ledger - Purpose: Empty path
    let cloud = ledger_for("gs://bucket");
    // Write metadata - Purpose: Create the ledger
    assert!(cloud.ledger_store_write_metadata(&json!({"ledger_identifier": "x"})).unwrap());
    // Refuse a second write - Purpose: Never overwrite
    assert!(!cloud.ledger_store_write_metadata(&json!({"ledger_identifier": "y"})).unwrap());
    // Read it back - Purpose: The first write stands
    assert_eq!(cloud.ledger_store_read_metadata().unwrap(), Some(json!({"ledger_identifier": "x"})));
}

// Define a test of the exact requests - Purpose: The London style, check which paths are requested and how
#[test]
// Define the item the attribute applies to - Purpose: Give the next line its own plain-English description
fn requests_name_exactly_the_expected_paths() {
    // Create the ledger over the fake - Purpose: Log requests
    let (cloud, spy) = spy_ledger("gs://bucket/ledgers/main/", 1024);
    // Append one record - Purpose: Trigger a create-only write
    assert!(cloud.ledger_store_append_if_absent(Family::LedgerEntry, "user_age", 1, &json!({"a": 1})).unwrap());
    // Check the log - Purpose: One create-only put at the exact path
    assert_eq!(*spy.log.lock().unwrap(), vec!["put:ledgers/main/records/ledger_entry/user_age/000000000001.json:Create".to_string()]);
    // Clear the log - Purpose: Check the next call alone
    spy.log.lock().unwrap().clear();
    // Read the record - Purpose: Trigger a size check then a read
    cloud.ledger_store_read_record(Family::LedgerEntry, "user_age", 1).unwrap();
    // Check the log - Purpose: Head first, then get
    assert_eq!(*spy.log.lock().unwrap(), vec!["head:ledgers/main/records/ledger_entry/user_age/000000000001.json".to_string(), "get:ledgers/main/records/ledger_entry/user_age/000000000001.json".to_string()]);
    // Clear the log - Purpose: Check the next call alone
    spy.log.lock().unwrap().clear();
    // Read the head - Purpose: Trigger a listing then one read
    cloud.ledger_store_read_head(Family::LedgerEntry, "user_age").unwrap();
    // Check the first request is the listing of the chain folder - Purpose: Find the head without a mutable pointer
    assert_eq!(spy.log.lock().unwrap()[0], "list:ledgers/main/records/ledger_entry/user_age");
    // Check nothing was ever deleted - Purpose: Append only
    assert!(!spy.log.lock().unwrap().iter().any(|entry| entry == "delete" || entry.starts_with("multipart")));
}

// Define a test for oversized objects - Purpose: Show the size limit is applied before the object is read
#[test]
// Define the item the attribute applies to - Purpose: Give the next line its own plain-English description
fn an_oversized_object_is_refused_before_it_is_read() {
    // Create the ledger with a tiny limit - Purpose: Make a small object too large
    let (cloud, spy) = spy_ledger("s3://bucket/big", 10);
    // Write a metadata object larger than the limit - Purpose: Simulate a huge object
    assert!(cloud.ledger_store_write_metadata(&json!({"padding": "0123456789012345678901234567890123456789"})).unwrap());
    // Clear the log - Purpose: Watch only the read
    spy.log.lock().unwrap().clear();
    // Read the metadata - Purpose: Expect refusal
    let failure = cloud.ledger_store_read_metadata().unwrap_err();
    // Check the exit code and the named location - Purpose: Exit code three naming the place
    assert_eq!((error_model_exit_code(failure.kind), failure.detail.as_str()), (3, "s3://bucket/big"));
    // Check only the size check was sent - Purpose: The body was never fetched
    assert_eq!(*spy.log.lock().unwrap(), vec!["head:big/metadata.json".to_string()]);
}

// Define a test for a missing object - Purpose: Show a missing object reads as none rather than an error
#[test]
// Define the item the attribute applies to - Purpose: Give the next line its own plain-English description
fn a_missing_object_reads_as_none() {
    // Create the ledger - Purpose: Empty store
    let cloud = ledger_for("abfss://c@acct.dfs.core.windows.net/none");
    // Check the reads - Purpose: All empty
    assert_eq!((cloud.ledger_store_read_metadata().unwrap(), cloud.ledger_store_read_record(Family::SkewRecord, "k", 7).unwrap(), cloud.ledger_store_read_head(Family::SkewRecord, "k").unwrap()), (None, None, None));
    // Check the chain list is empty - Purpose: No chains
    assert!(cloud.ledger_store_list_chains().unwrap().is_empty());
}

// Define a test for error mapping - Purpose: Show denied, unauthenticated, and unreachable map to exit code three, name the location, and never leak
#[test]
// Define the item the attribute applies to - Purpose: Give the next line its own plain-English description
fn failures_map_to_exit_code_three_name_the_location_and_hide_secrets() {
    // Loop block: For each scripted failure - Purpose: Check each kind
    for (mode, expected) in [(Failure::Denied, "permission was denied"), (Failure::Unauthenticated, "no valid credentials"), (Failure::Unreachable, "unreachable")] {
        // Create the ledger over the fake - Purpose: Script the failure
        let (cloud, spy) = spy_ledger("gs://bucket/denied", 1024);
        // Set the failure - Purpose: Every request fails
        *spy.failure.lock().unwrap() = mode as u8 + 1;
        // Collect the failures from each operation - Purpose: Read, write, and list must all map
        let failures = vec![cloud.ledger_store_read_metadata().unwrap_err(), cloud.ledger_store_write_metadata(&json!({})).unwrap_err(), cloud.ledger_store_list_chains().unwrap_err(), cloud.ledger_store_read_head(Family::LedgerEntry, "k").unwrap_err()];
        // Loop block: For each failure - Purpose: Check the mapping
        for failure in failures {
            // Check the exit code and the location - Purpose: Exit code three naming the place
            assert_eq!((error_model_exit_code(failure.kind), failure.detail.as_str()), (3, "gs://bucket/denied"));
            // Check the plain reason - Purpose: Say what went wrong
            assert!(failure.message.contains(expected) || failure.message.contains("unreachable"), "{}", failure.message);
            // Check no secret leaked - Purpose: Never print a secret
            assert!(!failure.message.contains("SECRET") && !failure.detail.contains("SECRET"));
        }
    }
}

// Test a stored object with a repeated key - Purpose: A tampered cloud record must fail clearly, offline through the simulated store
#[test]
// Define the test called a cloud record with a repeated key is refused - Purpose: Hold the checks of this one behaviour
fn a_cloud_record_with_a_repeated_key_is_refused() {
    // Parse the location - Purpose: Use the real parser
    let ParsedLocation::Cloud(cloud) = location_parsing_parse("gs://bucket/ledger").unwrap() else { panic!("not a cloud location") };
    // Create the simulated store - Purpose: Keep a handle so the test can play the attacker
    let memory = Arc::new(InMemory::new());
    // Create the ledger over it - Purpose: Use the real adapter
    let ledger = storage_object_store_new(memory.clone(), &cloud.path, &location_parsing_describe(&cloud), 64 * 1024 * 1024).unwrap();
    // Fill the ledger - Purpose: Give it records through the real code
    fill(&ledger);
    // Check it reads clean - Purpose: A baseline before tampering
    assert!(ledger.ledger_store_read_all_records().is_ok());
    // Find one stored record - Purpose: Choose the object to tamper with
    let location = futures::executor::block_on(futures::TryStreamExt::try_collect::<Vec<_>>(memory.list(Some(&Path::from("ledger/records"))))).unwrap().remove(0).location;
    // Read its bytes - Purpose: Rewrite it with a repeated key
    let original = futures::executor::block_on(async { memory.get(&location).await.unwrap().bytes().await.unwrap() });
    // Rewrite the object - Purpose: Insert a repeated key after the first brace
    futures::executor::block_on(memory.put(&location, PutPayload::from(String::from_utf8(original.to_vec()).unwrap().replacen('{', "{\"zz_cloud\":1,\"zz_cloud\":2,", 1).into_bytes()))).unwrap();
    // Read everything again - Purpose: The tampered record must be refused
    let failure = ledger.ledger_store_read_all_records().unwrap_err();
    // Check the exit code and message - Purpose: Storage error with the key and position named
    assert!(error_model_exit_code(failure.kind) == 3 && failure.message.contains("zz_cloud") && failure.message.contains("line 1"), "{}", failure.message);
}
