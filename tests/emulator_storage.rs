// Run only when a cloud adapter feature is built in - Purpose: Keep the default build free of cloud code
#![cfg(feature = "object_store_adapter")]
// Share the common helpers - Purpose: Reuse the capture sink and the command runner
mod common;
// Import the shared pointer - Purpose: Hold one neutral store client
use std::sync::Arc;
// Import the process type - Purpose: Call the emulators' plain web interfaces with curl
use std::process::Command;
// Import the one-time guard and counter - Purpose: Set the environment once and make unique names
use std::sync::atomic::{AtomicUsize, Ordering};
// Import the one-time guard - Purpose: Set the emulator environment once per test program
use std::sync::Once;
// Import the object store types - Purpose: Put and purge objects directly, below the ledger
use object_store::path::Path;
// Import the store traits - Purpose: Name the neutral client and its helper methods
use object_store::{ObjectStore, ObjectStoreExt, PutPayload};
// Import the stream helper - Purpose: Collect a full listing for purging
use futures::TryStreamExt;
// Import the JSON macro - Purpose: Build test records
use serde_json::json;
// Import the sha2 digest - Purpose: Sign the Azure development requests with the published development key
use sha2::{Digest, Sha256};
// Import the data model family - Purpose: Name the record family under test
use feature_lineage_skew_ledger::data_model::Family;
// Import the exit code mapper - Purpose: Check the exit code of failures
use feature_lineage_skew_ledger::error_model::error_model_exit_code;
// Import the store trait and opener - Purpose: Open the real adapters the same way the program does
use feature_lineage_skew_ledger::ledger_store::{ledger_store_open, LedgerStore};
// Import the location parser - Purpose: Turn a location text into a platform, container, and path
use feature_lineage_skew_ledger::location_parsing::{location_parsing_describe, location_parsing_parse, CloudPlatform, ParsedLocation};
// Import the object store ledger constructor - Purpose: Build a ledger with a small size limit
use feature_lineage_skew_ledger::storage_object_store::{storage_object_store_encode_key, storage_object_store_new};
// Import the local folder adapter - Purpose: Make the local reference ledger
use feature_lineage_skew_ledger::storage_local_directory::storage_local_directory_open;

// Create the one-time guard - Purpose: Setting environment variables twice from many threads is not safe
static ENVIRONMENT: Once = Once::new();
// Create the counter - Purpose: Give every scratch container a unique name
static COUNTER: AtomicUsize = AtomicUsize::new(0);
// Name the published public development key - Purpose: Sign Azurite requests; this key is printed in Microsoft's documentation and guards nothing
const AZURITE_PUBLIC_KEY: &str = "Eby8vdM02xNOcqFlqUwJPLlmEtlCDXJ1OUzFT50uSRZ6IFsuFq2UVErCz4I6tq/K1SZFPTOtr/KBHBeksoGMGw==";

// Create the Google lock - Purpose: The Google emulator address lives in one process-wide variable, so Google tests that aim at different emulators must take turns
static GOOGLE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

// Define a function called google_lock with parameter host - Purpose: Take the Google turn and point the standard emulator variable at one emulator
fn google_lock(host: &str) -> std::sync::MutexGuard<'static, ()> {
    // Take the lock - Purpose: A failed earlier test must not block the others, so a poisoned lock is still used
    let guard = GOOGLE_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    // Set the variable - Purpose: The adapter reads it each time it builds a client
    std::env::set_var("STORAGE_EMULATOR_HOST", host);
    // Return the guard - Purpose: The caller holds it until its test ends
    guard
}

// Define a function called google_lock_for with parameters platform and host - Purpose: Take the Google turn only for Google tests
fn google_lock_for(platform: CloudPlatform, host: &str) -> Option<std::sync::MutexGuard<'static, ()>> {
    // Return the guard for Google and nothing for the others - Purpose: Amazon and Azure tests never touch the Google variable
    if platform == CloudPlatform::GoogleCloud { Some(google_lock(host)) } else { None }
}

// Define a function called enabled with parameter test_name - Purpose: Skip cleanly with a printed note unless EMULATOR_TESTS is 1
fn enabled(test_name: &str) -> bool {
    // Conditional block: If the switch is not on - Purpose: Keep plain cargo test hermetic
    if std::env::var("EMULATOR_TESTS").as_deref() != Ok("1") {
        // Print the note - Purpose: Say why nothing ran
        println!("SKIPPED {}: set EMULATOR_TESTS=1 to run against the local emulators", test_name);
        // Return false - Purpose: Tell the test to stop
        return false;
    }
    // Set the environment once - Purpose: Point each platform's standard variables at the local emulators only
    ENVIRONMENT.call_once(|| {
        // Set the Amazon variables - Purpose: moto accepts any dummy keys; path-style and plain http are the standard variables
        for (name, value) in [("AWS_ACCESS_KEY_ID", "dummy"), ("AWS_SECRET_ACCESS_KEY", "dummy"), ("AWS_REGION", "us-east-1"), ("AWS_ENDPOINT_URL", "http://127.0.0.1:5001"), ("AWS_ALLOW_HTTP", "true"), ("AZURE_STORAGE_USE_EMULATOR", "true")] {
            // Set one variable - Purpose: Apply the standard setting
            std::env::set_var(name, value);
        }
    });
    // Return true - Purpose: Let the test run
    true
}

// Define a function called web_call with parameters method, url, headers, and body - Purpose: Make one plain web request with curl and return the status code
fn web_call(method: &str, url: &str, headers: &[String], body: &str) -> u16 {
    // Create the command - Purpose: Quiet, status only
    let mut command = Command::new("curl");
    // Add the fixed arguments - Purpose: Print only the status code
    command.args(["-s", "-w", "\n%{http_code}", "-X", method, url, "--data-binary", body]);
    // Add each header - Purpose: Carry the content type and signature
    for header in headers {
        // Add one header - Purpose: Pass it to curl
        command.args(["-H", header]);
    }
    // Run it - Purpose: Get the status text
    let output = command.output().expect("curl must be installed");
    // Split the reply - Purpose: The last line is the status, the rest is the body kept for failure messages
    let text = String::from_utf8_lossy(&output.stdout).to_string();
    // Return the status - Purpose: Let the caller check it
    let status = text.rsplit('\n').next().unwrap_or("").trim().parse().unwrap_or(0);
    // Show the body when the call failed - Purpose: A failing emulator call must explain itself
    if status >= 300 && std::env::var("EMULATOR_TESTS_VERBOSE").is_ok() { println!("{} {} -> {}", method, url, text); }
    // Return the status - Purpose: Let the caller check it
    status
}

// Define a function called hmac_sha256 with parameters key and message - Purpose: Compute the keyed digest the Azure shared key signature needs
fn hmac_sha256(key: &[u8], message: &[u8]) -> Vec<u8> {
    // Create the padded key - Purpose: The keyed digest works on a 64 byte block
    let mut block = [0u8; 64];
    // Fill the block - Purpose: Short keys are padded, long keys are hashed first
    if key.len() > 64 { block[..32].copy_from_slice(&Sha256::digest(key)); } else { block[..key.len()].copy_from_slice(key); }
    // Create the inner digest - Purpose: First pass over the message
    let inner = Sha256::new().chain_update(block.iter().map(|byte| byte ^ 0x36).collect::<Vec<u8>>()).chain_update(message).finalize();
    // Return the outer digest - Purpose: Second pass completes the keyed digest
    Sha256::new().chain_update(block.iter().map(|byte| byte ^ 0x5c).collect::<Vec<u8>>()).chain_update(inner).finalize().to_vec()
}

// Define a function called azure_container_call with parameters method and container - Purpose: Create or delete an Azurite container with a shared key signature
fn azure_container_call(method: &str, container: &str) -> u16 {
    // Use the standard base64 engine - Purpose: Decode the key and encode the signature
    use base64::Engine;
    // Create the date and version - Purpose: Both are signed headers
    let date = "Wed, 23 Dec 2026 10:00:00 GMT";
    // Name the service version - Purpose: A version Azurite 3.38 accepts
    let version = "2021-08-06";
    // Build the text to sign - Purpose: The emulator repeats the account name in the resource path
    let to_sign = format!("{}\n\n\n\n\n\n\n\n\n\n\n\nx-ms-date:{}\nx-ms-version:{}\n/devstoreaccount1/devstoreaccount1/{}\nrestype:container", method, date, version, container);
    // Decode the key - Purpose: The signature uses the raw key bytes
    let key = base64::engine::general_purpose::STANDARD.decode(AZURITE_PUBLIC_KEY).unwrap();
    // Sign - Purpose: Prove knowledge of the development key
    let signature = base64::engine::general_purpose::STANDARD.encode(hmac_sha256(&key, to_sign.as_bytes()));
    // Build the headers - Purpose: Carry the date, version, and authorization
    let headers = vec![format!("x-ms-date: {}", date), format!("x-ms-version: {}", version), format!("Authorization: SharedKey devstoreaccount1:{}", signature), "Content-Type:".to_string()];
    // Make the call - Purpose: Create or delete the container
    web_call(method, &format!("http://127.0.0.1:10000/devstoreaccount1/{}?restype=container", container), &headers, "")
}

// Define a function called open_client with parameter location_text - Purpose: Build the same raw client the program builds for a location
fn open_client(location_text: &str) -> Arc<dyn ObjectStore> {
    // Parse the location - Purpose: Pick the platform adapter
    let ParsedLocation::Cloud(cloud) = location_parsing_parse(location_text).unwrap() else { panic!("not a cloud location") };
    // Pick the adapter - Purpose: Use exactly the production builder
    match cloud.platform {
        // Arm for Google - Purpose: Use the Google adapter
        #[cfg(feature = "google_cloud")]
        // Match this platform - Purpose: Pick its adapter
        CloudPlatform::GoogleCloud => feature_lineage_skew_ledger::platform_google_cloud::platform_google_cloud_open(&cloud).unwrap(),
        // Arm for Amazon - Purpose: Use the Amazon adapter
        #[cfg(feature = "amazon_web_services")]
        // Match this platform - Purpose: Pick its adapter
        CloudPlatform::AmazonWebServices => feature_lineage_skew_ledger::platform_amazon_web_services::platform_amazon_web_services_open(&cloud).unwrap(),
        // Arm for Azure - Purpose: Use the Azure adapter
        #[cfg(feature = "microsoft_azure")]
        // Match this platform - Purpose: Pick its adapter
        CloudPlatform::MicrosoftAzure => feature_lineage_skew_ledger::platform_microsoft_azure::platform_microsoft_azure_open(&cloud).unwrap(),
        // Arm for a feature that is not built - Purpose: Never reached by a test that is compiled for its own feature
        #[allow(unreachable_patterns)]
        // Match anything else - Purpose: Fail loudly if a test is compiled without its platform feature
        _ => panic!("that platform feature is not built"),
    }
}

// Define a struct called Scratch - Purpose: Own one uniquely named container in an emulator and delete it when the test ends
struct Scratch {
    // Field holding the platform - Purpose: Know which emulator to clean
    platform: CloudPlatform,
    // Field holding the container name - Purpose: Name the bucket or container
    name: String,
}

// Implement the scratch container - Purpose: Create and name the location
impl Scratch {
    // Define a function called create with parameter platform - Purpose: Create a uniquely named container and make sure it exists
    fn create(platform: CloudPlatform) -> Scratch {
        // Make the name - Purpose: Start with the tool name; hyphens because bucket and container names forbid underscores
        let name = format!("feature-lineage-skew-ledger-{}-{}", std::process::id(), COUNTER.fetch_add(1, Ordering::SeqCst));
        // Create the container - Purpose: Use each emulator's own plain interface
        let status = match platform {
            // Arm for Amazon - Purpose: moto creates a bucket with a plain PUT
            CloudPlatform::AmazonWebServices => web_call("PUT", &format!("http://127.0.0.1:5001/{}", name), &[], ""),
            // Arm for Google - Purpose: fake-gcs creates a bucket with the JSON interface
            CloudPlatform::GoogleCloud => web_call("POST", "http://127.0.0.1:4443/storage/v1/b?project=emulator", &["Content-Type: application/json".to_string()], &format!("{{\"name\":\"{}\"}}", name)),
            // Arm for Azure - Purpose: Azurite needs a signed request
            CloudPlatform::MicrosoftAzure => azure_container_call("PUT", &name),
        };
        // Check it - Purpose: Fail loudly when an emulator is not answering
        assert!(status == 200 || status == 201, "emulator did not create the container: status {}", status);
        // Return the scratch - Purpose: Hand it to the test
        Scratch { platform, name }
    }
    // Define a function called location with parameter path - Purpose: Write the location text the program would be given
    fn location(&self, path: &str) -> String {
        // Pick the form - Purpose: Each platform has its own location form
        match self.platform {
            // Arm for Amazon - Purpose: s3 form
            CloudPlatform::AmazonWebServices => format!("s3://{}/{}", self.name, path),
            // Arm for Google - Purpose: gs form
            CloudPlatform::GoogleCloud => format!("gs://{}/{}", self.name, path),
            // Arm for Azure - Purpose: abfss form with the development account
            CloudPlatform::MicrosoftAzure => format!("abfss://{}@devstoreaccount1.dfs.core.windows.net/{}", self.name, path),
        }
    }
}

// Implement cleanup - Purpose: Delete what the test created even when it fails
impl Drop for Scratch {
    // Define the drop function - Purpose: Remove every object, then the container
    fn drop(&mut self) {
        // Open a client - Purpose: Purge through the same adapter
        let client = open_client(&self.location("x"));
        // Start a runtime - Purpose: The store interface is asynchronous
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        // Delete every object - Purpose: Some emulators refuse to delete a container that is not empty
        runtime.block_on(async { if let Ok(items) = client.list(None).try_collect::<Vec<_>>().await { for item in items { let _ = client.delete(&item.location).await; } } });
        // Delete the container - Purpose: Leave the shared emulator as clean as it was found
        match self.platform {
            // Arm for Amazon - Purpose: Plain DELETE
            CloudPlatform::AmazonWebServices => { web_call("DELETE", &format!("http://127.0.0.1:5001/{}", self.name), &[], ""); }
            // Arm for Google - Purpose: JSON interface delete
            CloudPlatform::GoogleCloud => { web_call("DELETE", &format!("http://127.0.0.1:4443/storage/v1/b/{}", self.name), &[], ""); }
            // Arm for Azure - Purpose: Signed delete
            CloudPlatform::MicrosoftAzure => { azure_container_call("DELETE", &self.name); }
        }
    }
}

// Define a function called percent_decode with parameter text - Purpose: Undo the local folder's percent spelling of a chain key
fn percent_decode(text: &str) -> String {
    // Create the byte list - Purpose: Collect the decoded bytes
    let mut bytes: Vec<u8> = Vec::new();
    // Create the source and position - Purpose: Walk the text byte by byte
    let (source, mut position) = (text.as_bytes(), 0);
    // Loop over the bytes - Purpose: Decode each percent group
    while position < source.len() {
        // Conditional block: If a percent group - Purpose: Turn two hexadecimal digits into one byte
        if source[position] == b'%' { bytes.push(u8::from_str_radix(&text[position + 1..position + 3], 16).unwrap()); position += 3; } else { bytes.push(source[position]); position += 1; }
    }
    // Return the text - Purpose: The original key
    String::from_utf8(bytes).unwrap()
}

// Define a function called seed_folder with parameters scratch, prefix, and folder - Purpose: Upload every file of a local ledger folder through the Google JSON interface, because fake-gcs-server cannot accept the adapter's writes
fn seed_folder(scratch: &Scratch, prefix: &str, folder: &std::path::Path) {
    // Walk the folder - Purpose: Find every file with its path below the folder
    let mut pending = vec![folder.to_path_buf()];
    // Loop over the pending folders - Purpose: Visit each one
    while let Some(current) = pending.pop() {
        // Loop over the entries - Purpose: Upload files and queue folders
        for entry in std::fs::read_dir(&current).unwrap() {
            // Get the path - Purpose: Decide file or folder
            let path = entry.unwrap().path();
            // Conditional block: If a folder - Purpose: Visit it later
            if path.is_dir() { pending.push(path); continue; }
            // Split the relative path - Purpose: The chain key folder is spelled differently in the two adapters
            let mut parts: Vec<String> = path.strip_prefix(folder).unwrap().iter().map(|part| part.to_str().unwrap().to_string()).collect();
            // Conditional block: If this is a record file - Purpose: Re-spell the key from the local percent form to the cloud dot form
            if parts.len() == 4 && parts[0] == "records" { parts[2] = storage_object_store_encode_key(&percent_decode(&parts[2])); }
            // Build the object name - Purpose: Same layout as the cloud adapter, below the prefix, with slashes percent-coded for the query
            let name = format!("{}/{}", prefix, parts.join("/")).replace('/', "%2F");
            // Upload it - Purpose: The JSON media upload route
            let status = web_call("POST", &format!("http://127.0.0.1:4443/upload/storage/v1/b/{}/o?uploadType=media&name={}", scratch.name, name), &["Content-Type: application/json".to_string()], &std::fs::read_to_string(&path).unwrap());
            // Check it - Purpose: A failed seed would make later results meaningless
            assert_eq!(status, 200, "seeding {} failed", name);
        }
    }
}

// Define a function called round_trip with parameter platform - Purpose: Write then read back byte for byte, exists true and false, and sorted listing
fn round_trip(platform: CloudPlatform) {
    // Take the Google turn - Purpose: These tests aim at fake-gcs-server, so the variable must name it; declared first so it is released last
    let _google = google_lock_for(platform, "127.0.0.1:4443");
    // Create the scratch - Purpose: A private container
    let scratch = Scratch::create(platform);
    // Name the ledger location - Purpose: One ledger prefix
    let text = scratch.location("feature_lineage_skew_ledger/round_trip");
    // Create the local reference - Purpose: Compare listing order with the local folder adapter
    let folder = tempfile::tempdir().unwrap();
    // Open the local reference - Purpose: Same operations, no cloud
    let local = storage_local_directory_open(folder.path().to_str().unwrap(), true).unwrap();
    // Append odd keys - Purpose: Exercise key encoding and sorting
    let keys = ["zeta", "a/b c", "alpha%41", "ünï", "a.b", "_x-y"];
    // Write the local reference - Purpose: The same operations on the local folder
    for key in keys { assert!(local.ledger_store_append_if_absent(Family::SkewRecord, key, 1, &json!({"key": key})).unwrap()); }
    // Write the local metadata - Purpose: Same ledger identity
    local.ledger_store_write_metadata(&json!({"ledger_identifier": "one"})).unwrap();
    // Conditional block: If the emulator cannot accept the adapter's writes - Purpose: Google's emulator lacks the XML upload route, so seed through its JSON interface and check the adapter's write fails cleanly
    if platform == CloudPlatform::GoogleCloud {
        // Seed the objects - Purpose: Make them readable through the adapter
        seed_folder(&scratch, "feature_lineage_skew_ledger/round_trip", folder.path());
        // Open the ledger - Purpose: The real opener
        let ledger = ledger_store_open(&text, false).unwrap();
        // Try a write - Purpose: The emulator refuses it; the adapter must map that to exit code three, not hang or panic
        assert_eq!(error_model_exit_code(ledger.ledger_store_append_if_absent(Family::SkewRecord, "new", 1, &json!({})).unwrap_err().kind), 3);
        // Compare reads - Purpose: Same listing and content as local
        compare_reads(ledger.as_ref(), &local);
        // Stop here - Purpose: The write checks below need a working write path
        return;
    }
    // Open the ledger through the real opener - Purpose: Exercise the production path
    let ledger = ledger_store_open(&text, true).unwrap();
    // Write metadata twice - Purpose: The first write wins and the second says it already exists
    assert_eq!((ledger.ledger_store_write_metadata(&json!({"ledger_identifier": "one"})).unwrap(), ledger.ledger_store_write_metadata(&json!({"ledger_identifier": "two"})).unwrap()), (true, false));
    // Append each key - Purpose: First append wins, second loses
    for key in keys {
        // Append - Purpose: The first append wins everywhere
        assert!(ledger.ledger_store_append_if_absent(Family::SkewRecord, key, 1, &json!({"key": key})).unwrap());
        // Append again - Purpose: Exists is true now, so the second append loses
        assert!(!ledger.ledger_store_append_if_absent(Family::SkewRecord, key, 1, &json!({"other": 1})).unwrap());
    }
    // Compare reads - Purpose: Same listing and content as local
    compare_reads(ledger.as_ref(), &local);
}

// Define a function called compare_reads with parameters cloud and local - Purpose: Check byte-for-byte reads, exists true and false, and sorted listing against the local reference
fn compare_reads(cloud: &dyn LedgerStore, local: &dyn LedgerStore) {
    // Read the metadata - Purpose: Exists is true for what was written
    assert_eq!(cloud.ledger_store_read_metadata().unwrap(), Some(json!({"ledger_identifier": "one"})));
    // Read each record back - Purpose: Byte for byte equal
    for key in ["zeta", "a/b c", "alpha%41", "ünï", "a.b", "_x-y"] { assert_eq!(cloud.ledger_store_read_record(Family::SkewRecord, key, 1).unwrap(), Some(json!({"key": key}))); }
    // Check missing - Purpose: Exists is false for a position never written
    assert_eq!(cloud.ledger_store_read_record(Family::SkewRecord, "zeta", 2).unwrap(), None);
    // Compare the listing - Purpose: Sorted, and identical to the local order
    assert_eq!(cloud.ledger_store_list_chains().unwrap(), local.ledger_store_list_chains().unwrap());
    // Compare the whole content - Purpose: Same records everywhere
    assert_eq!(cloud.ledger_store_read_all_records().unwrap(), local.ledger_store_read_all_records().unwrap());
}

// Define a function called missing_gives_exit_three with parameter platform - Purpose: A missing ledger or container gives a storage error with exit code three
fn missing_gives_exit_three(platform: CloudPlatform) {
    // Take the Google turn - Purpose: These tests aim at fake-gcs-server, so the variable must name it; declared first so it is released last
    let _google = google_lock_for(platform, "127.0.0.1:4443");
    // Create the scratch - Purpose: A private container
    let scratch = Scratch::create(platform);
    // Open a ledger that was never initialised - Purpose: Missing object must be a clear exit code three failure
    let failure = ledger_store_open(&scratch.location("feature_lineage_skew_ledger/never_made"), false).map(|_| ()).unwrap_err();
    // Check the code and the location - Purpose: Exit three, and the location is named
    assert_eq!(error_model_exit_code(failure.kind), 3);
    // Check the message - Purpose: It tells the person what to do
    assert!(failure.message.contains("initialize"), "{}", failure.message);
    // Write to a container that does not exist - Purpose: A missing container also gives exit code three, never a guess
    let lost = ledger_store_open(&scratch.location("x").replace(&scratch.name, "feature-lineage-skew-ledger-does-not-exist"), true).unwrap().ledger_store_write_metadata(&json!({"ledger_identifier": "one"})).unwrap_err();
    // Check the code - Purpose: Exit three
    assert_eq!(error_model_exit_code(lost.kind), 3);
}

// Define a function called oversized_is_refused with parameter platform - Purpose: An object larger than the limit is refused after the size request and not downloaded
fn oversized_is_refused(platform: CloudPlatform) {
    // Take the Google turn - Purpose: These tests aim at fake-gcs-server, so the variable must name it; declared first so it is released last
    let _google = google_lock_for(platform, "127.0.0.1:4443");
    // Create the scratch - Purpose: A private container
    let scratch = Scratch::create(platform);
    // Name the location - Purpose: A ledger prefix
    let text = scratch.location("feature_lineage_skew_ledger/big");
    // Open the raw client - Purpose: Put an object below the ledger layer
    let client = open_client(&text);
    // Start a runtime - Purpose: The store interface is asynchronous
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    // Put a 2000 byte object - Purpose: Larger than the small limit used below; Google's emulator takes it through its JSON interface
    if platform == CloudPlatform::GoogleCloud { assert_eq!(web_call("POST", &format!("http://127.0.0.1:4443/upload/storage/v1/b/{}/o?uploadType=media&name=feature_lineage_skew_ledger%2Fbig%2Fmetadata.json", scratch.name), &["Content-Type: application/json".to_string()], &" ".repeat(2000)), 200); } else { runtime.block_on(client.put(&Path::from("feature_lineage_skew_ledger/big/metadata.json"), PutPayload::from(vec![b' '; 2000]))).unwrap(); }
    // Wrap a fresh client with a 1000 byte limit - Purpose: The real size limit logic, a small number; a fresh client because a connection pool belongs to the runtime that made it
    let ledger = storage_object_store_new(open_client(&text), "feature_lineage_skew_ledger/big", &text, 1000).unwrap();
    // Read it - Purpose: Must be refused
    let failure = ledger.ledger_store_read_metadata().unwrap_err();
    // Check the code, the message, and the location - Purpose: Exit three and the size reason
    assert_eq!((error_model_exit_code(failure.kind), failure.message.contains("larger than the size limit"), failure.detail.as_str()), (3, true, text.as_str()));
}

// Define a function called headline_matches_local with parameter platform - Purpose: Run initialize, record, checkpoint, verify, and audit on the emulator and compare with a local folder
fn headline_matches_local(platform: CloudPlatform) {
    // Take the Google turn - Purpose: These tests aim at fake-gcs-server, so the variable must name it; declared first so it is released last
    let _google = google_lock_for(platform, "127.0.0.1:4443");
    // Create the scratch - Purpose: A private container
    let scratch = Scratch::create(platform);
    // Name the cloud location - Purpose: The ledger under test
    let cloud = scratch.location("feature_lineage_skew_ledger/headline");
    // Create the local folder - Purpose: The reference ledger
    let folder = tempfile::tempdir().unwrap();
    // Name the local location - Purpose: The reference location
    let local = folder.path().to_str().unwrap().to_string();
    // Name the inputs - Purpose: The same files for both runs
    let inputs = format!("{}/conformance/inputs", env!("CARGO_MANIFEST_DIR"));
    // Build the manifest path - Purpose: Feature manifest input
    let manifest = format!("{}/manifest_v1.json", inputs);
    // Build the statistics path - Purpose: Statistics input
    let stats = format!("{}/statistics_neutral.json", inputs);
    // Run every command against one location - Purpose: Collect code, output, and error text for each
    let run_all = |location: &str| -> Vec<(i32, String, String)> {
        // Run the five commands - Purpose: The tool's headline path
        vec![common::common_run(&["initialize", "--ledger", location, "--as-of", "2026-12-23T09:00:00Z"]), common::common_run(&["record", "--ledger", location, "--as-of", "2026-12-23T10:00:00Z", "--feature-manifest", &manifest, "--stats", &stats, "--consumer-model-identifier", "churn_v4"]), common::common_run(&["create_checkpoint", "--ledger", location, "--as-of", "2026-12-23T11:00:00Z"]), common::common_run(&["verify_chain", "--ledger", location]), common::common_run(&["audit", "--ledger", location, "--model-identifier", "churn_v4", "--as-of", "2026-12-23T12:00:00Z"])]
    };
    // Run the local reference - Purpose: The expected results
    let expected = run_all(&local);
    // Conditional block: If Google's emulator - Purpose: It cannot accept writes, so copy the finished local ledger in through its JSON interface and run only the commands that read
    let actual = if platform == CloudPlatform::GoogleCloud {
        // Seed the bucket - Purpose: Same files as the local ledger
        seed_folder(&scratch, "feature_lineage_skew_ledger/headline", folder.path());
        // Run the reading commands - Purpose: verify_chain and audit read only
        let reading = [common::common_run(&["verify_chain", "--ledger", &cloud]), common::common_run(&["audit", "--ledger", &cloud, "--model-identifier", "churn_v4", "--as-of", "2026-12-23T12:00:00Z"])];
        // Pad the list so positions line up - Purpose: Compare only the last two results
        vec![expected[0].clone(), expected[1].clone(), expected[2].clone(), reading[0].clone(), reading[1].clone()]
    // Conditional block: Otherwise - Purpose: The other emulators accept writes
    } else {
        // Run all five against the cloud - Purpose: Full write and read path
        run_all(&cloud)
    };
    // Compare each result modulo the location text - Purpose: The only allowed difference is where the ledger lives
    for (left, right) in expected.iter().zip(actual.iter()) {
        // Compare the exit codes - Purpose: Same decision
        assert_eq!(left.0, right.0, "{} | {}", left.2, right.2);
        // Compare the output - Purpose: Same bytes once the location is masked
        assert_eq!(left.1.replace(&local, "LOCATION"), right.1.replace(&location_parsing_describe(&match location_parsing_parse(&cloud).unwrap() { ParsedLocation::Cloud(found) => found, _ => panic!("not cloud") }), "LOCATION").replace(&cloud, "LOCATION"));
    }
    // Check the verify result - Purpose: Both really verified clean
    assert_eq!((expected[3].0, actual[3].0), (0, 0));
}

// Define a macro called platform_tests with the platform name, feature, and variant - Purpose: Generate the same five tests for each platform under its own feature flag
macro_rules! platform_tests {
    // Match the arguments - Purpose: Take a module name, a feature name, and an enum variant
    ($module:ident, $feature:literal, $variant:expr) => {
        // Gate on the feature - Purpose: Compile only with the platform's own flag
        #[cfg(feature = $feature)]
        // Make a module - Purpose: Name the tests by platform
        mod $module {
            // Bring in the helpers - Purpose: Use the shared scenarios
            use super::*;
            // Test one - Purpose: Write then read back, exists, and sorted listing
            #[test]
            // Define the test - Purpose: Run the scenario
            fn write_read_exists_and_sorted_listing() { if enabled(concat!(stringify!($module), "::round_trip")) { round_trip($variant); } }
            // Test two - Purpose: Missing gives exit three
            #[test]
            // Define the test - Purpose: Run the scenario
            fn missing_gives_exit_code_three() { if enabled(concat!(stringify!($module), "::missing")) { missing_gives_exit_three($variant); } }
            // Test three - Purpose: Oversized refused
            #[test]
            // Define the test - Purpose: Run the scenario
            fn oversized_object_is_refused() { if enabled(concat!(stringify!($module), "::oversized")) { oversized_is_refused($variant); } }
            // Test four - Purpose: Headline commands match the local folder
            #[test]
            // Define the test - Purpose: Run the scenario
            fn headline_commands_match_the_local_folder() { if enabled(concat!(stringify!($module), "::headline")) { headline_matches_local($variant); } }
        }
    };
}

// Generate the Amazon tests - Purpose: Cover moto
platform_tests!(amazon_web_services, "amazon_web_services", CloudPlatform::AmazonWebServices);
// Generate the Google tests - Purpose: Cover fake-gcs-server
platform_tests!(google_cloud, "google_cloud", CloudPlatform::GoogleCloud);
// Generate the Azure tests - Purpose: Cover Azurite
platform_tests!(microsoft_azure, "microsoft_azure", CloudPlatform::MicrosoftAzure);

// Test that the Google emulator variable becomes a plain web address - Purpose: Run in every all-features build without any emulator, so the convention itself is always checked
#[cfg(feature = "google_cloud")]
// Mark it as a test - Purpose: Let the test runner find it
#[test]
// Define the test - Purpose: Check the conversion from the bare host form
fn google_emulator_host_variable_becomes_a_plain_http_address() {
    // Take the Google turn and set the variable - Purpose: Never race with the emulator tests over the shared variable
    let _google = google_lock("127.0.0.1:4443");
    // Check the address - Purpose: A bare host and port means plain http, as the emulator convention says
    assert_eq!(feature_lineage_skew_ledger::platform_google_cloud::platform_google_cloud_emulator_url().as_deref(), Some("http://127.0.0.1:4443"));
}

// Name the testbench default address - Purpose: Google's own storage-testbench listens here on this computer; GOOGLE_TESTBENCH_HOST overrides it, and it must always be a local address, never a real endpoint
#[cfg(feature = "google_cloud")]
// Define the item - Purpose: Carry the attributes above
const TESTBENCH_DEFAULT_HOST: &str = "127.0.0.1:9000";

// Define a function called testbench_host with no parameters - Purpose: Read the documented variable that names where the testbench listens
#[cfg(feature = "google_cloud")]
// Define the item - Purpose: Carry the attributes above
fn testbench_host() -> String {
    // Return the variable or the default - Purpose: Let a different local port be used without editing the tests
    std::env::var("GOOGLE_TESTBENCH_HOST").ok().filter(|host| !host.trim().is_empty()).unwrap_or_else(|| TESTBENCH_DEFAULT_HOST.to_string())
}

// Define a function called testbench_call with parameters method, path, content type, and body - Purpose: Call the testbench with curl and return the status and the exact reply bytes
#[cfg(feature = "google_cloud")]
// Define the item - Purpose: Carry the attributes above
fn testbench_call(method: &str, path: &str, content_type: Option<&str>, body: &[u8]) -> (u16, Vec<u8>) {
    // Make a scratch folder for the reply - Purpose: Keep binary replies exact, which text output cannot
    let folder = tempfile::tempdir().unwrap();
    // Name the reply file and the request file - Purpose: curl reads the body from one and writes the reply to the other
    let (reply, request) = (folder.path().join("reply"), folder.path().join("request"));
    // Write the request body - Purpose: Send the bytes untouched
    std::fs::write(&request, body).unwrap();
    // Create the command - Purpose: Quiet, status printed, reply saved
    let mut command = Command::new("curl");
    // Add the fixed arguments - Purpose: Send the bytes exactly and print only the status code
    command.args(["-s", "-o", reply.to_str().unwrap(), "-w", "%{http_code}", "-X", method, &format!("http://{}{}", testbench_host(), path), "--data-binary", &format!("@{}", request.to_str().unwrap())]);
    // Add the content type - Purpose: Never send the form content type, which makes the testbench store an empty object
    if let Some(kind) = content_type { command.args(["-H", &format!("Content-Type: {}", kind)]); }
    // Run it - Purpose: Get the status text
    let output = command.output().expect("curl must be installed");
    // Parse the status - Purpose: Zero means the connection failed
    let status = String::from_utf8_lossy(&output.stdout).trim().parse().unwrap_or(0);
    // Return the status and the reply bytes - Purpose: Let the caller compare them
    (status, std::fs::read(&reply).unwrap_or_default())
}

// Define a function called testbench_answers with no parameters - Purpose: Find out whether the testbench is listening
#[cfg(feature = "google_cloud")]
// Define the item - Purpose: Carry the attributes above
fn testbench_answers() -> bool {
    // Ask for the bucket list - Purpose: Any answer of 200 means the testbench is up
    testbench_call("GET", "/storage/v1/b?project=emulator", None, b"").0 == 200
}

// Define a function called testbench_enabled with parameter test_name - Purpose: Skip cleanly with a printed note unless the switch is on and the testbench answers
#[cfg(feature = "google_cloud")]
// Define the item - Purpose: Carry the attributes above
fn testbench_enabled(test_name: &str) -> bool {
    // Check the switch first - Purpose: Plain cargo test stays hermetic
    if !enabled(test_name) { return false; }
    // Check the testbench - Purpose: A missing testbench is a skip with a note, not a failure
    if !testbench_answers() {
        // Print the note - Purpose: Say why nothing ran
        println!("SKIPPED {}: no storage-testbench answers at {} (set GOOGLE_TESTBENCH_HOST if it listens elsewhere)", test_name, testbench_host());
        // Return false - Purpose: Tell the test to stop
        return false;
    }
    // Return true - Purpose: Let the test run
    true
}

// Define a function called testbench_encode with parameter text - Purpose: Percent-code an object name for the JSON interface path
#[cfg(feature = "google_cloud")]
// Define the item - Purpose: Carry the attributes above
fn testbench_encode(text: &str) -> String {
    // Return the coded text - Purpose: Keep letters, digits, dot, underscore, and hyphen; code every other byte
    text.bytes().map(|byte| if byte.is_ascii_alphanumeric() || byte == b'.' || byte == b'_' || byte == b'-' { (byte as char).to_string() } else { format!("%{:02X}", byte) }).collect::<String>()
}

// Define a function called proxy_read_message with parameters stream, is_response, and head_only - Purpose: Read one whole web message (head and body) from a connection, or nothing when the connection is closed
#[cfg(feature = "google_cloud")]
// Define the item - Purpose: Carry the attributes above
fn proxy_read_message(stream: &mut std::net::TcpStream, head_only: bool) -> Option<(String, Vec<u8>)> {
    // Use the read trait - Purpose: Read bytes from the connection
    use std::io::Read;
    // Create the buffer - Purpose: Collect bytes until the blank line that ends the head
    let mut buffer: Vec<u8> = Vec::new();
    // Create the chunk - Purpose: Read in small steps
    let mut chunk = [0u8; 4096];
    // Loop until the head is complete - Purpose: Find the blank line
    let head_end = loop {
        // Look for the blank line - Purpose: Stop when the head is whole
        if let Some(found) = buffer.windows(4).position(|window| window == b"\r\n\r\n") { break found + 4; }
        // Read more - Purpose: Zero bytes means the connection closed
        let count = stream.read(&mut chunk).ok()?;
        // Stop on close - Purpose: Nothing more to read
        if count == 0 { return None; }
        // Keep the bytes - Purpose: Extend the buffer
        buffer.extend_from_slice(&chunk[..count]);
    };
    // Split the head text - Purpose: Read the length header
    let head = String::from_utf8_lossy(&buffer[..head_end]).to_string();
    // Find the declared body length - Purpose: Know how many body bytes follow; none when the message says nothing
    let length = head.lines().find_map(|line| line.to_ascii_lowercase().strip_prefix("content-length:").and_then(|value| value.trim().parse::<usize>().ok())).unwrap_or(0);
    // Keep the body bytes already read - Purpose: They arrived with the head
    let mut body = buffer[head_end..].to_vec();
    // Loop until the body is whole - Purpose: A reply to a head request has a length header but no body
    while !head_only && body.len() < length {
        // Read more - Purpose: Fetch the rest of the body
        let count = stream.read(&mut chunk).ok()?;
        // Stop on close - Purpose: A short body ends the loop
        if count == 0 { break; }
        // Keep the bytes - Purpose: Extend the body
        body.extend_from_slice(&chunk[..count]);
    }
    // Return the head and the body - Purpose: Let the caller forward them
    Some((head, body))
}

// Define a function called proxy_serve with parameters client and upstream - Purpose: Forward each request on one connection to the testbench and add the ETag header that the testbench leaves out of its replies to object writes
#[cfg(feature = "google_cloud")]
// Define the item - Purpose: Carry the attributes above
fn proxy_serve(mut client: std::net::TcpStream, upstream: String) {
    // Use the write trait - Purpose: Send bytes on connections
    use std::io::Write;
    // Loop over the requests - Purpose: One client connection may carry many requests
    while let Some((head, body)) = proxy_read_message(&mut client, false) {
        // Read the method - Purpose: Only writes need the added header, and head replies carry no body
        let method = head.split(' ').next().unwrap_or("").to_string();
        // Read the target - Purpose: The second word of the request line is the path and query
        let target = head.split(' ').nth(1).unwrap_or("").to_string();
        // Split the target - Purpose: A bucket list request has one path segment and a list-type query
        let (route, query) = target.split_once('?').unwrap_or((target.as_str(), ""));
        // Check for the XML-style list - Purpose: The testbench answers it with 404, so the helper answers it from the testbench's JSON listing instead
        if method == "GET" && query.split('&').any(|pair| pair == "list-type=2") && route.trim_matches('/').split('/').count() == 1 {
            // Read the prefix - Purpose: The list may be limited to a folder
            let prefix = query.split('&').find_map(|pair| pair.strip_prefix("prefix=")).map(percent_decode).unwrap_or_default();
            // Ask the testbench for the same list through its JSON interface - Purpose: The only listing the testbench implements
            let (_, listing) = testbench_call("GET", &format!("/storage/v1/b/{}/o?prefix={}", route.trim_matches('/'), testbench_encode(&prefix)), None, b"");
            // Parse it - Purpose: Read names, sizes, and times
            let listing: serde_json::Value = serde_json::from_slice(&listing).unwrap_or(json!({}));
            // Build the XML contents - Purpose: The shape the adapter reads, with the fields the adapter needs
            let contents: String = listing["items"].as_array().map(|items| items.iter().map(|item| format!("<Contents><Key>{}</Key><Size>{}</Size><LastModified>{}</LastModified><ETag>\"{}\"</ETag></Contents>", item["name"].as_str().unwrap_or("").replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;"), item["size"].as_str().unwrap_or("0"), item["updated"].as_str().unwrap_or("2026-01-01T00:00:00Z"), item["etag"].as_str().unwrap_or("0"))).collect()).unwrap_or_default();
            // Build the whole body - Purpose: One page with no continuation token
            let xml = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><ListBucketResult>{}</ListBucketResult>", contents);
            // Send the reply - Purpose: Answer the adapter directly
            if client.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/xml\r\nContent-Length: {}\r\n\r\n{}", xml.len(), xml).as_bytes()).is_err() { return; }
            // Go to the next request - Purpose: This one is finished
            continue;
        }
        // Rebuild the request head without the connection header - Purpose: The proxy asks the testbench to close after each reply
        let request_head: String = head.lines().filter(|line| !line.to_ascii_lowercase().starts_with("connection:") && !line.is_empty()).map(|line| format!("{}\r\n", line)).collect::<String>() + "Connection: close\r\n\r\n";
        // Connect to the testbench - Purpose: A fresh connection for each request keeps the proxy simple
        let Ok(mut server) = std::net::TcpStream::connect(&upstream) else { return };
        // Send the request - Purpose: Forward it unchanged apart from the connection header
        if server.write_all(request_head.as_bytes()).and_then(|_| server.write_all(&body)).is_err() { return; }
        // Read the reply - Purpose: Get the whole reply from the testbench
        let Some((reply_head, reply_body)) = proxy_read_message(&mut server, method == "HEAD") else { return };
        // Check whether this is a successful write or read without a version tag - Purpose: Real Google returns an ETag header on every object reply, this testbench does not
        let needs_tag = (method == "PUT" || method == "GET" || method == "HEAD") && reply_head.starts_with("HTTP/1.1 200") && !reply_head.to_ascii_lowercase().contains("\r\netag:");
        // Read the stored digest - Purpose: A read reply carries the md5 of the object, which makes a real-looking tag; a write has none, so its tag comes from the bytes sent
        let digest = reply_head.lines().find_map(|line| line.split("md5=").nth(1)).and_then(|text| base64::Engine::decode(&base64::engine::general_purpose::STANDARD, text.trim()).ok()).map(|bytes| bytes.iter().map(|byte| format!("{:02x}", byte)).collect::<String>()).unwrap_or_else(|| Sha256::digest(&body).iter().take(16).map(|byte| format!("{:02x}", byte)).collect::<String>());
        // Make the added headers - Purpose: A tag, and a modification time because the adapter requires one on reads; the time is fixed because the tool never uses it
        let added = format!("ETag: \"{}\"\r\nLast-Modified: Thu, 01 Jan 2026 00:00:00 GMT\r\n", digest);
        // Insert them before the blank line - Purpose: Leave every other byte of the reply as the testbench sent it
        let final_head = if needs_tag { format!("{}{}\r\n", &reply_head[..reply_head.len() - 2], added) } else { reply_head };
        // Send the reply - Purpose: Hand it back to the adapter
        if client.write_all(final_head.as_bytes()).and_then(|_| client.write_all(&reply_body)).is_err() { return; }
    }
}

// Create the proxy address holder - Purpose: Start the helper once per test program and share its address
#[cfg(feature = "google_cloud")]
// Define the item - Purpose: Carry the attributes above
static PROXY_ADDRESS: std::sync::OnceLock<String> = std::sync::OnceLock::new();

// Define a function called proxy_address with no parameters - Purpose: Start the local helper that sits between the adapter and the testbench, and return its address
#[cfg(feature = "google_cloud")]
// Define the item - Purpose: Carry the attributes above
fn proxy_address() -> String {
    // Get the address, starting the helper the first time - Purpose: One helper serves every test
    let held = PROXY_ADDRESS.get_or_init(|| {
        // Listen on an unused local port - Purpose: Never reachable from outside this computer
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        // Read the address - Purpose: Tell the adapter where to connect
        let address = listener.local_addr().unwrap().to_string();
        // Start the accepting thread - Purpose: Serve connections for the life of the test program
        std::thread::spawn(move || {
            // Loop over the connections - Purpose: Hand each to its own thread
            for connection in listener.incoming().flatten() { std::thread::spawn(move || proxy_serve(connection, testbench_host())); }
        });
        // Return the address - Purpose: Store it for later calls
        address
    });
    // Return a copy - Purpose: Give the caller its own text
    held.clone()
}

// Define a struct called Testbench - Purpose: Own one uniquely named bucket in the testbench and delete it through the JSON interface when the test ends
#[cfg(feature = "google_cloud")]
// Define the item - Purpose: Carry the attributes above
struct Testbench {
    // Field holding the Google turn - Purpose: Hold the lock for the whole test and release it last
    _turn: std::sync::MutexGuard<'static, ()>,
    // Field holding the bucket name - Purpose: Name the bucket
    name: String,
}

// Implement the testbench bucket - Purpose: Create and name locations
#[cfg(feature = "google_cloud")]
// Define the item - Purpose: Carry the attributes above
impl Testbench {
    // Define a function called create with no parameters - Purpose: Create a bucket whose adapter talks to the testbench through the local ETag helper
    fn create() -> Testbench { Testbench::create_at(&proxy_address()) }
    // Define a function called create_direct with no parameters - Purpose: Create a bucket whose adapter talks to the testbench with nothing in between, to record its raw limits
    fn create_direct() -> Testbench { Testbench::create_at(&testbench_host()) }
    // Define a function called create_at with parameter address - Purpose: Take the Google turn aimed at one address and create a uniquely named bucket through the JSON interface
    fn create_at(address: &str) -> Testbench {
        // Take the turn - Purpose: Point the adapter at the chosen address for this test
        let turn = google_lock(address);
        // Make the name - Purpose: Start with the tool name, with hyphens
        let name = format!("feature-lineage-skew-ledger-testbench-{}-{}", std::process::id(), COUNTER.fetch_add(1, Ordering::SeqCst));
        // Create the bucket through the JSON interface - Purpose: The only way the testbench makes buckets
        let (status, reply) = testbench_call("POST", "/storage/v1/b?project=emulator", Some("application/json"), format!("{{\"name\":\"{}\"}}", name).as_bytes());
        // Check it - Purpose: Fail loudly with the reply when the bucket is not made
        assert!(status == 200 || status == 201, "testbench did not create the bucket: status {} {}", status, String::from_utf8_lossy(&reply));
        // Return the bucket - Purpose: Hand it to the test
        Testbench { _turn: turn, name }
    }
    // Define a function called location with parameter path - Purpose: Write the gs location text the program would be given
    fn location(&self, path: &str) -> String {
        // Return the text - Purpose: The same form a person would type
        format!("gs://{}/{}", self.name, path)
    }
    // Define a function called object_names with no parameters - Purpose: List every object name through the JSON interface, sorted
    fn object_names(&self) -> Vec<String> {
        // Ask for the listing - Purpose: The XML-style list is not implemented by the testbench
        let (_, reply) = testbench_call("GET", &format!("/storage/v1/b/{}/o", self.name), None, b"");
        // Parse the reply - Purpose: Read the names
        let listing: serde_json::Value = serde_json::from_slice(&reply).unwrap_or(json!({}));
        // Collect the names - Purpose: An empty bucket has no items field
        let mut names: Vec<String> = listing["items"].as_array().map(|items| items.iter().map(|item| item["name"].as_str().unwrap().to_string()).collect()).unwrap_or_default();
        // Sort them - Purpose: Give a stable order for comparing
        names.sort();
        // Return them - Purpose: Hand back the list
        names
    }
    // Define a function called read_object with parameter name - Purpose: Read one object's exact bytes through the JSON interface, not through the adapter
    fn read_object(&self, name: &str) -> Vec<u8> {
        // Ask for the media - Purpose: alt=media returns the stored bytes
        let (status, reply) = testbench_call("GET", &format!("/storage/v1/b/{}/o/{}?alt=media", self.name, testbench_encode(name)), None, b"");
        // Check it - Purpose: A missing object is a failure
        assert_eq!(status, 200, "reading {} through the JSON interface failed", name);
        // Return the bytes - Purpose: Hand them back
        reply
    }
}

// Implement cleanup - Purpose: Delete what the test created even when it fails, through the JSON interface because the testbench does not implement the XML-style delete
#[cfg(feature = "google_cloud")]
// Define the item - Purpose: Carry the attributes above
impl Drop for Testbench {
    // Define the drop function - Purpose: Remove every object, then the bucket
    fn drop(&mut self) {
        // Loop over the objects - Purpose: A bucket must be empty before it is deleted
        for name in self.object_names() { testbench_call("DELETE", &format!("/storage/v1/b/{}/o/{}", self.name, testbench_encode(&name)), None, b""); }
        // Delete the bucket - Purpose: Leave the shared testbench as clean as it was found
        testbench_call("DELETE", &format!("/storage/v1/b/{}", self.name), None, b"");
    }
}

// Define a function called local_object_files with parameters prefix and folder - Purpose: List what a local ledger folder holds under the names and bytes the cloud adapter should have written for the same ledger
#[cfg(feature = "google_cloud")]
// Define the item - Purpose: Carry the attributes above
fn local_object_files(prefix: &str, folder: &std::path::Path) -> Vec<(String, Vec<u8>)> {
    // Create the result list and the pending folders - Purpose: Walk the folder
    let (mut found, mut pending) = (Vec::new(), vec![folder.to_path_buf()]);
    // Loop over the pending folders - Purpose: Visit each one
    while let Some(current) = pending.pop() {
        // Loop over the entries - Purpose: Collect files and queue folders
        for entry in std::fs::read_dir(&current).unwrap() {
            // Get the path - Purpose: Decide file or folder
            let path = entry.unwrap().path();
            // Queue folders - Purpose: Visit them later
            if path.is_dir() { pending.push(path); continue; }
            // Split the relative path - Purpose: The chain key folder is spelled differently in the two adapters
            let mut parts: Vec<String> = path.strip_prefix(folder).unwrap().iter().map(|part| part.to_str().unwrap().to_string()).collect();
            // Re-spell the key - Purpose: Local percent form to cloud dot form
            if parts.len() == 4 && parts[0] == "records" { parts[2] = storage_object_store_encode_key(&percent_decode(&parts[2])); }
            // Keep the name and the bytes - Purpose: The name is the cloud object name
            found.push((format!("{}/{}", prefix, parts.join("/")), std::fs::read(&path).unwrap()));
        }
    }
    // Sort by name - Purpose: Compare with the sorted bucket listing
    found.sort();
    // Return the files - Purpose: Hand back the expected objects
    found
}

// Define a function called assert_bucket_equals_local with parameters bucket, prefix, and folder - Purpose: Check that the bucket holds exactly the local ledger's bytes, read through the JSON interface
#[cfg(feature = "google_cloud")]
// Define the item - Purpose: Carry the attributes above
fn assert_bucket_equals_local(bucket: &Testbench, prefix: &str, folder: &std::path::Path) {
    // Get the expected files - Purpose: What the local adapter wrote for the same operations
    let expected = local_object_files(prefix, folder);
    // Compare the names - Purpose: Same set of objects, nothing extra
    assert_eq!(bucket.object_names(), expected.iter().map(|(name, _)| name.clone()).collect::<Vec<String>>());
    // Loop over the objects - Purpose: Compare each one's bytes
    for (name, bytes) in &expected { assert_eq!(&bucket.read_object(name), bytes, "bytes of {} differ", name); }
}

// Define a function called testbench_round_trip with no parameters - Purpose: Write through the adapter, read back through the adapter and the JSON interface byte for byte
#[cfg(feature = "google_cloud")]
// Define the item - Purpose: Carry the attributes above
fn testbench_round_trip() {
    // Create the bucket - Purpose: A private bucket in the testbench
    let bucket = Testbench::create();
    // Name the ledger location - Purpose: One ledger prefix
    let text = bucket.location("feature_lineage_skew_ledger/round_trip");
    // Create the local reference - Purpose: The same operations on a local folder
    let folder = tempfile::tempdir().unwrap();
    // Open the local reference - Purpose: Compare listing order and bytes
    let local = storage_local_directory_open(folder.path().to_str().unwrap(), true).unwrap();
    // Name odd keys - Purpose: Exercise key encoding and sorting
    let keys = ["zeta", "a/b c", "alpha%41", "ünï", "a.b", "_x-y"];
    // Write the local reference - Purpose: Same operations without the cloud
    for key in keys { assert!(local.ledger_store_append_if_absent(Family::SkewRecord, key, 1, &json!({"key": key})).unwrap()); }
    // Write the local metadata - Purpose: Same ledger identity
    local.ledger_store_write_metadata(&json!({"ledger_identifier": "one"})).unwrap();
    // Open the ledger through the real opener - Purpose: Exercise the production path, which writes through the adapter
    let ledger = ledger_store_open(&text, true).unwrap();
    // Write metadata twice - Purpose: The first create-only write wins and the second says it already exists
    assert_eq!((ledger.ledger_store_write_metadata(&json!({"ledger_identifier": "one"})).unwrap(), ledger.ledger_store_write_metadata(&json!({"ledger_identifier": "two"})).unwrap()), (true, false));
    // Append each key twice - Purpose: First append wins, second loses
    for key in keys {
        // First append - Purpose: Must create the object
        assert!(ledger.ledger_store_append_if_absent(Family::SkewRecord, key, 1, &json!({"key": key})).unwrap());
        // Second append - Purpose: Must lose and leave the first bytes alone
        assert!(!ledger.ledger_store_append_if_absent(Family::SkewRecord, key, 1, &json!({"other": 1})).unwrap());
    }
    // Compare reads through the adapter - Purpose: Same listing and content as local
    compare_reads(ledger.as_ref(), &local);
    // Compare the stored bytes through the JSON interface - Purpose: The bytes in the bucket equal the local files byte for byte
    assert_bucket_equals_local(&bucket, "feature_lineage_skew_ledger/round_trip", folder.path());
}

// Define a function called testbench_missing_and_oversized with no parameters - Purpose: A missing ledger gives exit code three and an oversized object is refused after the size request, with the object put by the adapter itself
#[cfg(feature = "google_cloud")]
// Define the item - Purpose: Carry the attributes above
fn testbench_missing_and_oversized() {
    // Create the bucket - Purpose: A private bucket in the testbench
    let bucket = Testbench::create();
    // Open a ledger that was never initialised - Purpose: Missing object must be a clear exit code three failure
    let failure = ledger_store_open(&bucket.location("feature_lineage_skew_ledger/never_made"), false).map(|_| ()).unwrap_err();
    // Check the code and the message - Purpose: Exit three and a hint to initialize
    assert_eq!((error_model_exit_code(failure.kind), failure.message.contains("initialize")), (3, true));
    // Write to a bucket that does not exist - Purpose: A missing bucket also gives exit code three
    let lost = ledger_store_open(&bucket.location("x").replace(&bucket.name, "feature-lineage-skew-ledger-testbench-does-not-exist"), true).unwrap().ledger_store_write_metadata(&json!({"ledger_identifier": "one"})).unwrap_err();
    // Check the code - Purpose: Exit three
    assert_eq!(error_model_exit_code(lost.kind), 3);
    // Name the location - Purpose: A ledger prefix
    let text = bucket.location("feature_lineage_skew_ledger/big");
    // Start a runtime - Purpose: The store interface is asynchronous
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    // Put a 2000 byte object through the adapter - Purpose: The adapter's own write, larger than the small limit used below
    runtime.block_on(open_client(&text).put(&Path::from("feature_lineage_skew_ledger/big/metadata.json"), PutPayload::from(vec![b' '; 2000]))).unwrap();
    // Check the stored size through the JSON interface - Purpose: The object really holds 2000 bytes, not an empty body
    assert_eq!(bucket.read_object("feature_lineage_skew_ledger/big/metadata.json").len(), 2000);
    // Wrap a fresh client with a 1000 byte limit - Purpose: The real size limit logic with a small number
    let ledger = storage_object_store_new(open_client(&text), "feature_lineage_skew_ledger/big", &text, 1000).unwrap();
    // Read it - Purpose: Must be refused
    let failure = ledger.ledger_store_read_metadata().unwrap_err();
    // Check the code, the message, and the location - Purpose: Exit three and the size reason
    assert_eq!((error_model_exit_code(failure.kind), failure.message.contains("larger than the size limit"), failure.detail.as_str()), (3, true, text.as_str()));
}

// Define a function called testbench_headline with no parameters - Purpose: Run every command on the testbench, including the writing ones, and compare with a local folder
#[cfg(feature = "google_cloud")]
// Define the item - Purpose: Carry the attributes above
fn testbench_headline() {
    // Create the bucket - Purpose: A private bucket in the testbench
    let bucket = Testbench::create();
    // Name the cloud location - Purpose: The ledger under test
    let cloud = bucket.location("feature_lineage_skew_ledger/headline");
    // Create the local folder - Purpose: The reference ledger
    let folder = tempfile::tempdir().unwrap();
    // Name the local location - Purpose: The reference location
    let local = folder.path().to_str().unwrap().to_string();
    // Name the inputs - Purpose: The same files for both runs
    let inputs = format!("{}/conformance/inputs", env!("CARGO_MANIFEST_DIR"));
    // Build the manifest path - Purpose: Feature manifest input
    let manifest = format!("{}/manifest_v1.json", inputs);
    // Build the statistics path - Purpose: Statistics input
    let stats = format!("{}/statistics_neutral.json", inputs);
    // Run every command against one location - Purpose: Collect code, output, and error text for each; the first three write, the last two read what the adapter wrote
    let run_all = |location: &str| -> Vec<(i32, String, String)> {
        // Run the five commands - Purpose: The tool's headline path
        vec![common::common_run(&["initialize", "--ledger", location, "--as-of", "2026-12-23T09:00:00Z"]), common::common_run(&["record", "--ledger", location, "--as-of", "2026-12-23T10:00:00Z", "--feature-manifest", &manifest, "--stats", &stats, "--consumer-model-identifier", "churn_v4"]), common::common_run(&["create_checkpoint", "--ledger", location, "--as-of", "2026-12-23T11:00:00Z"]), common::common_run(&["verify_chain", "--ledger", location]), common::common_run(&["audit", "--ledger", location, "--model-identifier", "churn_v4", "--as-of", "2026-12-23T12:00:00Z"])]
    };
    // Run the local reference - Purpose: The expected results
    let expected = run_all(&local);
    // Run all five against the testbench - Purpose: Full write and read path through the adapter
    let actual = run_all(&cloud);
    // Describe the cloud location the way messages do - Purpose: Mask it in the comparison
    let described = location_parsing_describe(&match location_parsing_parse(&cloud).unwrap() { ParsedLocation::Cloud(found) => found, _ => panic!("not cloud") });
    // Compare each result modulo the location text - Purpose: The only allowed difference is where the ledger lives
    for (left, right) in expected.iter().zip(actual.iter()) {
        // Compare the exit codes - Purpose: Same decision
        assert_eq!(left.0, right.0, "{} | {}", left.2, right.2);
        // Compare the output - Purpose: Same bytes once the location is masked
        assert_eq!(left.1.replace(&local, "LOCATION"), right.1.replace(&described, "LOCATION").replace(&cloud, "LOCATION"));
    }
    // Check the verify result - Purpose: Both really verified clean on data the adapter wrote
    assert_eq!((expected[3].0, actual[3].0), (0, 0));
    // Compare the written bytes - Purpose: The bytes the tool wrote to the bucket equal the local-file result, read through the JSON interface
    assert_bucket_equals_local(&bucket, "feature_lineage_skew_ledger/headline", folder.path());
}

// Define a function called testbench_documented_limits with no parameters - Purpose: Try the operations the testbench is known not to implement and print what happened, because they are limits of the emulator and not product defects
#[cfg(feature = "google_cloud")]
// Define the item - Purpose: Carry the attributes above
fn testbench_documented_limits() {
    // Create the bucket - Purpose: A private bucket in the testbench, reached directly with no helper in between
    let bucket = Testbench::create_direct();
    // Open a raw client - Purpose: Call the adapter below the ledger layer
    let client = open_client(&bucket.location("x"));
    // Start a runtime - Purpose: The store interface is asynchronous
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    // Put a small object - Purpose: Something to delete; the testbench stores it but its reply lacks the ETag header the client library requires, so the client reports an error
    let put = runtime.block_on(client.put(&Path::from("limits/small.json"), PutPayload::from(vec![b'a'; 10])));
    // Print the outcome - Purpose: Record it for the Completion document
    println!("LIMIT adapter write straight to the testbench: {} (object stored: {})", match &put { Ok(_) => "worked".to_string(), Err(failure) => format!("client error {}", failure) }, bucket.object_names().contains(&"limits/small.json".to_string()));
    // Try the adapter delete - Purpose: The testbench answers the XML-style delete with 405, so a failure here is the emulator's limit; the ledger itself never deletes
    let deleted = runtime.block_on(client.delete(&Path::from("limits/small.json")));
    // Print the outcome - Purpose: Record it for the Completion document
    println!("LIMIT adapter delete on the testbench: {}", match &deleted { Ok(_) => "worked".to_string(), Err(failure) => format!("failed ({}) - documented limit of the emulator; cleanup uses the JSON interface", failure) });
    // Try a large put - Purpose: Past the adapter's multipart threshold the XML-style resumable upload is needed, which the testbench answers with 501
    let large = runtime.block_on(client.put(&Path::from("limits/large.bin"), PutPayload::from(vec![b'z'; 12 * 1024 * 1024])));
    // Print the outcome - Purpose: Record it for the Completion document
    println!("LIMIT adapter large upload on the testbench: {}", match &large { Ok(_) => "worked".to_string(), Err(failure) => format!("failed ({}) - documented limit of the emulator; ledger objects are small and never need it", failure) });
}

// Test the adapter write against the testbench - Purpose: Write then read back byte for byte, exists, listing, and create-only behaviour
#[cfg(feature = "google_cloud")]
// Mark it as a test - Purpose: Let the test runner find it
#[test]
// Define the test - Purpose: Run the scenario when the testbench is available
fn google_testbench_write_read_and_create_only() { if testbench_enabled("google_testbench::round_trip") { testbench_round_trip(); } }

// Test the failure paths against the testbench - Purpose: Missing gives exit three and oversized is refused
#[cfg(feature = "google_cloud")]
// Mark it as a test - Purpose: Let the test runner find it
#[test]
// Define the test - Purpose: Run the scenario when the testbench is available
fn google_testbench_missing_and_oversized() { if testbench_enabled("google_testbench::missing_and_oversized") { testbench_missing_and_oversized(); } }

// Test the headline commands against the testbench - Purpose: The writing commands and the reading commands both work on a gs location
#[cfg(feature = "google_cloud")]
// Mark it as a test - Purpose: Let the test runner find it
#[test]
// Define the test - Purpose: Run the scenario when the testbench is available
fn google_testbench_headline_commands_match_the_local_folder() { if testbench_enabled("google_testbench::headline") { testbench_headline(); } }

// Test the documented limits - Purpose: Record what the testbench cannot do
#[cfg(feature = "google_cloud")]
// Mark it as a test - Purpose: Let the test runner find it
#[test]
// Define the test - Purpose: Run the scenario when the testbench is available
fn google_testbench_documented_limits_are_recorded() { if testbench_enabled("google_testbench::limits") { testbench_documented_limits(); } }
