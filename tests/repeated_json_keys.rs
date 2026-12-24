// Declare the shared helper module - Purpose: Reuse the command runner
mod common;
// Import the file system - Purpose: Write input files and tamper with stored records
use std::fs;
// Import the path type - Purpose: Pass file locations around
use std::path::Path;
// Import the JSON value type - Purpose: Read outputs
use serde_json::Value;

// Define the standard times - Purpose: Keep every command on the fixed clock
const SETUP: &str = "2026-12-23T09:00:00Z";
// Define the record time - Purpose: Keep every command on the fixed clock
const RECORD: &str = "2026-12-23T10:00:00Z";

// Define a function called splice with parameters text and extra - Purpose: Put extra members at the end of the top level object
fn splice(text: &str, extra: &str) -> String {
    // Find the last closing brace - Purpose: The end of the top level object
    let end = text.rfind('}').unwrap();
    // Return the text with the extra members inserted - Purpose: Build the variant
    format!("{}{}{}", &text[..end], extra, &text[end..])
}

// Define a function called fresh_ledger with parameter folder - Purpose: Create an initialized ledger
fn fresh_ledger(folder: &Path) -> String {
    // Create the location text - Purpose: Commands take text
    let ledger = folder.join("ledger").to_str().unwrap().to_string();
    // Initialize it - Purpose: Give the commands a ledger to work on
    assert_eq!(common::common_run(&["initialize", "--ledger", &ledger, "--as-of", SETUP]).0, 0);
    // Return the location - Purpose: Hand it to the caller
    ledger
}

// Define a function called filled_ledger with parameter folder - Purpose: Create a ledger holding records and a checkpoint
fn filled_ledger(folder: &Path) -> String {
    // Create the ledger - Purpose: Start empty
    let ledger = fresh_ledger(folder);
    // Record features and measurements - Purpose: Add chains to tamper with
    assert_eq!(common::common_run(&["record", "--ledger", &ledger, "--as-of", RECORD, "--feature-manifest", "conformance/inputs/manifest_v1.json", "--stats", "conformance/inputs/statistics_neutral.json", "--consumer-model-identifier", "churn_v4"]).0, 0);
    // Create a checkpoint - Purpose: Add a checkpoint chain
    assert_eq!(common::common_run(&["create_checkpoint", "--ledger", &ledger, "--as-of", "2026-12-23T11:00:00Z"]).0, 0);
    // Return the location - Purpose: Hand it to the caller
    ledger
}

// Define a function called run_manifest with parameter file - Purpose: Record a manifest file into a fresh ledger
fn run_manifest(file: &str) -> (i32, String, String) {
    // Create the folder - Purpose: Isolate the run
    let folder = tempfile::tempdir().unwrap();
    // Create the ledger - Purpose: Give record somewhere to write
    let ledger = fresh_ledger(folder.path());
    // Run the command - Purpose: Exercise the manifest entry point
    let (code, out, err) = common::common_run(&["record", "--ledger", &ledger, "--as-of", RECORD, "--feature-manifest", file, "--stats", "conformance/inputs/statistics_neutral.json", "--consumer-model-identifier", "churn_v4"]);
    // Return the results without the folder name - Purpose: Make runs comparable
    (code, out.replace(&ledger, "L"), err.replace(&ledger, "L"))
}

// Define a function called run_statistics with parameter file - Purpose: Record a statistics file into a fresh ledger
fn run_statistics(file: &str) -> (i32, String, String) {
    // Create the folder - Purpose: Isolate the run
    let folder = tempfile::tempdir().unwrap();
    // Create the ledger - Purpose: Give record somewhere to write
    let ledger = fresh_ledger(folder.path());
    // Run the command - Purpose: Exercise the statistics entry point
    let (code, out, err) = common::common_run(&["record", "--ledger", &ledger, "--as-of", RECORD, "--feature-manifest", "conformance/inputs/manifest_v1.json", "--stats", file, "--consumer-model-identifier", "churn_v4"]);
    // Return the results without the folder name - Purpose: Make runs comparable
    (code, out.replace(&ledger, "L"), err.replace(&ledger, "L"))
}

// Define a function called run_policy with parameter file - Purpose: Audit with a policy file
fn run_policy(file: &str) -> (i32, String, String) {
    // Create the folder - Purpose: Isolate the run
    let folder = tempfile::tempdir().unwrap();
    // Create the ledger - Purpose: Give audit something to read
    let ledger = filled_ledger(folder.path());
    // Run the command - Purpose: Exercise the policy entry point
    let (code, out, err) = common::common_run(&["audit", "--ledger", &ledger, "--model-identifier", "churn_v4", "--policy", file, "--as-of", "2026-12-23T12:00:00Z"]);
    // Return the results without the folder name - Purpose: Make runs comparable
    (code, out.replace(&ledger, "L"), err.replace(&ledger, "L"))
}

// Define a function called run_inputs with parameter file - Purpose: Audit with an inputs file
fn run_inputs(file: &str) -> (i32, String, String) {
    // Create the folder - Purpose: Isolate the run
    let folder = tempfile::tempdir().unwrap();
    // Create the ledger - Purpose: Give audit something to read
    let ledger = filled_ledger(folder.path());
    // Run the command - Purpose: Exercise the inputs entry point
    let (code, out, err) = common::common_run(&["audit", "--ledger", &ledger, "--model-identifier", "churn_v4", "--inputs", file, "--as-of", "2026-12-23T12:00:00Z"]);
    // Return the results without the folder name - Purpose: Make runs comparable
    (code, out.replace(&ledger, "L"), err.replace(&ledger, "L"))
}

// Define a function called run_configuration with parameter file - Purpose: Run a command with a configuration file
fn run_configuration(file: &str) -> (i32, String, String) {
    // Run the command - Purpose: Exercise the configuration entry point
    common::common_run(&["show_schema", "ledger_entry", "--configuration", file])
}

// Define a function called check_entry_point with parameters name, original, and run - Purpose: Apply the same seven checks to one input entry point
fn check_entry_point(name: &str, original: &str, run: &dyn Fn(&str) -> (i32, String, String)) {
    // Create a folder for the input files - Purpose: Write each variant to disk
    let folder = tempfile::tempdir().unwrap();
    // Create a helper that writes a variant and runs the entry point - Purpose: Keep each check short
    let attempt = |label: &str, text: &str| -> (i32, String, String) {
        // Create the file path - Purpose: One file per variant
        let path = folder.path().join(format!("{}.json", label));
        // Write the file - Purpose: Give the entry point real input
        fs::write(&path, text).unwrap();
        // Run the entry point - Purpose: Get the real behaviour
        run(path.to_str().unwrap())
    };
    // Create the baseline - Purpose: The behaviour of a document with distinct keys
    let baseline = attempt("baseline", original);
    // Check the baseline is not a refusal - Purpose: The valid document must be accepted
    assert!(baseline.0 != 2, "{} baseline refused: {:?}", name, baseline);
    // Loop block: For each refused variant - Purpose: Top level, nested, array and escaped repeats
    for (label, extra, key) in [("top", ",\"zz_dup\":1,\"zz_dup\":2", "zz_dup"), ("nested", ",\"zz_nested\":{\"a\":1,\"a\":2}", "\"a\""), ("array", ",\"zz_array\":[{\"b\":1},{\"c\":1,\"c\":2}]", "\"c\""), ("escaped", ",\"zz\":1,\"\\u007a\\u007a\":2", "zz")] {
        // Run the variant - Purpose: Get its refusal
        let (code, out, err) = attempt(label, &splice(original, extra));
        // Check the exit code is the invalid input code - Purpose: Same category as other refusals
        assert_eq!(code, 2, "{} {}: {} {}", name, label, out, err);
        // Check the message names the key and the position - Purpose: The user can find the repeat
        assert!(err.contains(key) && err.contains("line") && err.contains("column"), "{} {}: {}", name, label, err);
        // Check nothing was printed to standard output - Purpose: No partial output
        assert!(out.is_empty(), "{} {}: {}", name, label, out);
    }
    // Check the same key in two different objects is accepted - Purpose: Sibling objects and arrays may share keys
    assert!(!attempt("siblings", &splice(original, ",\"zz_one\":{\"a\":1},\"zz_two\":{\"a\":1}")).2.contains("appears twice"), "{} siblings", name);
    // Check malformed JSON reports the old error - Purpose: The checker must not change malformed handling
    let malformed = attempt("malformed", &splice(original, ",\"zz\":1,\"zz\":2,oops").replace('}', ""));
    // Check the exit code and the old message - Purpose: Unchanged error text
    assert!(malformed.0 != 0 && !malformed.2.contains("appears twice"), "{} malformed: {:?}", name, malformed);
}

// Test the manifest entry point - Purpose: The feature manifest refuses repeated keys
#[test]
// Define the test called the manifest refuses repeated keys - Purpose: Hold the checks of this one behaviour
fn the_manifest_refuses_repeated_keys() {
    // Run the seven checks - Purpose: Cover the entry point
    check_entry_point("manifest", &fs::read_to_string("conformance/inputs/manifest_v1.json").unwrap(), &run_manifest);
}

// Test the statistics entry point - Purpose: The neutral statistics file refuses repeated keys
#[test]
// Define the test called the statistics file refuses repeated keys - Purpose: Hold the checks of this one behaviour
fn the_statistics_file_refuses_repeated_keys() {
    // Run the seven checks - Purpose: Cover the entry point
    check_entry_point("statistics", &fs::read_to_string("conformance/inputs/statistics_neutral.json").unwrap(), &run_statistics);
}

// Test the policy entry point - Purpose: The audit policy refuses repeated keys
#[test]
// Define the test called the policy refuses repeated keys - Purpose: Hold the checks of this one behaviour
fn the_policy_refuses_repeated_keys() {
    // Run the seven checks - Purpose: Cover the entry point
    check_entry_point("policy", "{\"required_scopes\":[\"pre_production\"],\"metric_thresholds\":{\"population_stability_index\":0.2}}", &run_policy);
}

// Test the inputs entry point - Purpose: The audit inputs file refuses repeated keys
#[test]
// Define the test called the inputs file refuses repeated keys - Purpose: Hold the checks of this one behaviour
fn the_inputs_file_refuses_repeated_keys() {
    // Run the seven checks - Purpose: Cover the entry point
    check_entry_point("inputs", &fs::read_to_string("conformance/inputs/inputs_plan.json").unwrap(), &run_inputs);
}

// Test the configuration entry point - Purpose: The configuration file refuses repeated keys
#[test]
// Define the test called the configuration refuses repeated keys - Purpose: Hold the checks of this one behaviour
fn the_configuration_refuses_repeated_keys() {
    // Run the seven checks - Purpose: Cover the entry point
    check_entry_point("configuration", "{\"output_format\":\"pretty\"}", &run_configuration);
}

// Define a function called find_record_file with parameter ledger - Purpose: Find one stored record file to tamper with
fn find_record_file(ledger: &str) -> std::path::PathBuf {
    // Create the list of files - Purpose: Walk the records folder
    let mut stack = vec![Path::new(ledger).join("records")];
    // Loop block: While folders remain - Purpose: Find the first json file
    while let Some(folder) = stack.pop() {
        // Loop block: For each item - Purpose: Descend or return
        for item in fs::read_dir(&folder).unwrap().flatten() {
            // Conditional block: If a folder - Purpose: Look inside it
            if item.path().is_dir() {
                // Remember the folder - Purpose: Visit it later
                stack.push(item.path());
            // Conditional block: If a json file - Purpose: Choose it
            } else if item.path().extension().map(|extension| extension == "json").unwrap_or(false) {
                // Return the file - Purpose: This is the record to tamper with
                return item.path();
            }
        }
    }
    // Fail the test - Purpose: A filled ledger must hold records
    panic!("no record file");
}

// Define a function called tamper with parameters file and replacement - Purpose: Replace the first opening brace of a stored file
fn tamper(file: &Path, replacement: &str) {
    // Create the permissions - Purpose: Play an attacker who can write
    let mut permissions = fs::metadata(file).unwrap().permissions();
    // Allow the lint that warns about making a file writable - Purpose: The attacker has file access
    #[allow(clippy::permissions_set_readonly_false)]
    // Allow writing - Purpose: Simulate an attacker with file access
    permissions.set_readonly(false);
    // Apply the permissions - Purpose: Make the change real
    fs::set_permissions(file, permissions).unwrap();
    // Rewrite the file - Purpose: Insert the repeated pair after the first brace
    fs::write(file, fs::read_to_string(file).unwrap().replacen('{', replacement, 1)).unwrap();
}

// Test a stored record with a repeated key - Purpose: Tampered storage must make verification fail clearly
#[test]
// Define the test called a stored record with a repeated key fails verification - Purpose: Hold the checks of this one behaviour
fn a_stored_record_with_a_repeated_key_fails_verification() {
    // Create the ledger - Purpose: Fill a real local ledger
    let folder = tempfile::tempdir().unwrap();
    // Create the location - Purpose: Name the ledger
    let ledger = filled_ledger(folder.path());
    // Check the ledger verifies before tampering - Purpose: A clean baseline
    assert_eq!(common::common_run(&["verify_chain", "--ledger", &ledger]).0, 0);
    // Tamper with one record - Purpose: Repeat a key
    tamper(&find_record_file(&ledger), "{\"zz_tamper\":1,\"zz_tamper\":2,");
    // Verify - Purpose: Must fail clearly
    let (code, out, err) = common::common_run(&["verify_chain", "--ledger", &ledger]);
    // Check the failure - Purpose: Exit code three, the key and the position named, no pass verdict
    assert_eq!(code, 3, "{} {}", out, err);
    // Check the message - Purpose: Name the key and the position
    assert!(err.contains("zz_tamper") && err.contains("line 1") && err.contains("column"), "{}", err);
    // Check nothing passed - Purpose: A skipped record must never read as a pass
    assert!(!out.contains("\"pass\""));
    // Check an ordinary read also refuses - Purpose: Every read path is covered, not only verification
    assert_eq!(common::common_run(&["audit", "--ledger", &ledger, "--model-identifier", "churn_v4", "--as-of", "2026-12-23T12:00:00Z"]).0, 3);
}

// Test a stored record that is merely garbage - Purpose: The old unreadable record report is unchanged
#[test]
// Define the test called a garbled stored record still reports unreadable - Purpose: Hold the checks of this one behaviour
fn a_garbled_stored_record_still_reports_unreadable() {
    // Create the ledger - Purpose: Fill a real local ledger
    let folder = tempfile::tempdir().unwrap();
    // Create the location - Purpose: Name the ledger
    let ledger = filled_ledger(folder.path());
    // Tamper with one record - Purpose: Break the JSON
    tamper(&find_record_file(&ledger), "{{ broken ");
    // Verify - Purpose: The old behaviour is a failing verdict
    let (code, out, _) = common::common_run(&["verify_chain", "--ledger", &ledger]);
    // Check the old result - Purpose: Exit one with an unreadable record problem
    assert!(code == 1 && out.contains("unreadable_record"), "{} {}", code, out);
}

// Test the metadata file - Purpose: The ledger metadata refuses repeated keys
#[test]
// Define the test called metadata with a repeated key is refused - Purpose: Hold the checks of this one behaviour
fn metadata_with_a_repeated_key_is_refused() {
    // Create the ledger - Purpose: Fill a real local ledger
    let folder = tempfile::tempdir().unwrap();
    // Create the location - Purpose: Name the ledger
    let ledger = filled_ledger(folder.path());
    // Tamper with the metadata - Purpose: Repeat a key
    tamper(&Path::new(&ledger).join("metadata.json"), "{\"zz_meta\":1,\"zz_meta\":2,");
    // Run a read command - Purpose: Opening the ledger reads the metadata
    let (code, _, err) = common::common_run(&["verify_chain", "--ledger", &ledger]);
    // Check the refusal - Purpose: Exit three naming the key
    assert!(code == 3 && err.contains("zz_meta"), "{} {}", code, err);
}

// Test the bundle files - Purpose: Bundle verification refuses repeated keys and does not skip them
#[test]
// Define the test called a bundle with a repeated key is refused - Purpose: Hold the checks of this one behaviour
fn a_bundle_with_a_repeated_key_is_refused() {
    // Create the ledger - Purpose: Fill a real local ledger
    let folder = tempfile::tempdir().unwrap();
    // Create the location - Purpose: Name the ledger
    let ledger = filled_ledger(folder.path());
    // Create the bundle location - Purpose: Name where to export
    let bundle = folder.path().join("bundle").to_str().unwrap().to_string();
    // Export the bundle - Purpose: Make a real bundle
    assert_eq!(common::common_run(&["export_bundle", "--ledger", &ledger, "--out", &bundle, "--format", "both"]).0, 0);
    // Check it verifies - Purpose: A clean baseline
    assert_eq!(common::common_run(&["verify_bundle", "--bundle", &bundle]).0, 0);
    // Loop block: For each file kind - Purpose: Manifest, checkpoint and record files all count
    for name in ["manifest.json", "checkpoint.json", "entries.json"] {
        // Tamper with the file - Purpose: Repeat a key
        let file = Path::new(&bundle).join(name);
        // Read the original - Purpose: Restore it afterwards
        let original = fs::read_to_string(&file).unwrap();
        // Insert the repeat - Purpose: Break the rule in this one file
        fs::write(&file, if original.starts_with('[') { original.replacen('[', "[{\"zz_bundle\":1,\"zz_bundle\":2},", 1) } else { original.replacen('{', "{\"zz_bundle\":1,\"zz_bundle\":2,", 1) }).unwrap();
        // Verify - Purpose: Must fail clearly
        let (code, out, err) = common::common_run(&["verify_bundle", "--bundle", &bundle]);
        // Check the refusal - Purpose: Exit three naming the key, and no pass
        assert!(code == 3 && err.contains("zz_bundle") && !out.contains("\"pass\""), "{} {} {} {}", name, code, out, err);
        // Restore the file - Purpose: Test the next file alone
        fs::write(&file, original).unwrap();
    }
    // Check the restored bundle verifies again - Purpose: Only the repeat caused the failures
    assert_eq!(common::common_run(&["verify_bundle", "--bundle", &bundle]).0, 0);
    // Check the output is valid JSON for a clean bundle - Purpose: Nothing else changed
    assert!(serde_json::from_str::<Value>(&common::common_run(&["verify_bundle", "--bundle", &bundle]).1).is_ok());
}
