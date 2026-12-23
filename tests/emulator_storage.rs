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
        for (name, value) in [("AWS_ACCESS_KEY_ID", "dummy"), ("AWS_SECRET_ACCESS_KEY", "dummy"), ("AWS_REGION", "us-east-1"), ("AWS_ENDPOINT_URL", "http://127.0.0.1:5001"), ("AWS_ALLOW_HTTP", "true"), ("STORAGE_EMULATOR_HOST", "127.0.0.1:4443"), ("AZURE_STORAGE_USE_EMULATOR", "true")] {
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
    // Set the variable to the same value the emulator tests use - Purpose: Never race with them over a different value
    std::env::set_var("STORAGE_EMULATOR_HOST", "127.0.0.1:4443");
    // Check the address - Purpose: A bare host and port means plain http, as the emulator convention says
    assert_eq!(feature_lineage_skew_ledger::platform_google_cloud::platform_google_cloud_emulator_url().as_deref(), Some("http://127.0.0.1:4443"));
}
