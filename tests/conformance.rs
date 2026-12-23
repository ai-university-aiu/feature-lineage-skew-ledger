// Import the file system and process types - Purpose: Run the real program on real folders
use std::fs;
// Import the path types - Purpose: Build file locations
use std::path::{Path, PathBuf};
// Import the process type - Purpose: Run the built program
use std::process::Command;
// Import the JSON value type - Purpose: Read the step lists
use serde_json::Value;
// Import the hash helper - Purpose: Hash expected outputs for the cross-platform comparison
use feature_lineage_skew_ledger::content_addressing::content_addressing_sha256_hex;

// Define a function called conformance_folder - Purpose: Find the conformance folder of this crate
fn conformance_folder() -> PathBuf {
    // Return the folder path - Purpose: Cases and inputs live there
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("conformance")
}

// Define a function called fill_placeholders with parameters text, ledger, and scratch - Purpose: Replace the {ledger} and {scratch} markers
fn fill_placeholders(text: &str, ledger: &Path, scratch: &Path) -> String {
    // Return the replaced text - Purpose: Point each step at this run's folders
    text.replace("{ledger}", ledger.to_str().unwrap()).replace("{scratch}", scratch.to_str().unwrap())
}

// Define a function called make_writable with parameter path - Purpose: Lift the read-only mark so the case can play the attacker
fn make_writable(path: &Path) {
    // Conditional block: If the file exists - Purpose: Only existing files have permissions
    if let Ok(metadata) = fs::metadata(path) {
        // Create the permissions - Purpose: Change them
        let mut permissions = metadata.permissions();
        // Allow the lint that warns about making a file writable - Purpose: The attacker has file access
        #[allow(clippy::permissions_set_readonly_false)]
        // Allow writing - Purpose: Simulate an attacker with file access
        permissions.set_readonly(false);
        // Apply the permissions - Purpose: Make the change real
        fs::set_permissions(path, permissions).unwrap();
    }
}

// Define a function called apply_mutation with parameters step, ledger, and scratch - Purpose: Carry out an edit, delete, or copy step and say whether the step was one
fn apply_mutation(step: &Value, ledger: &Path, scratch: &Path) -> bool {
    // Conditional block: If the step edits a file - Purpose: Play the attacker
    if let Some(edit) = step.get("edit") {
        // Create the file path - Purpose: Know which file to change
        let path = PathBuf::from(fill_placeholders(edit["file"].as_str().unwrap(), ledger, scratch));
        // Make it writable - Purpose: Allow the edit
        make_writable(&path);
        // Replace the text - Purpose: Change the file
        fs::write(&path, fs::read_to_string(&path).unwrap().replacen(edit["find"].as_str().unwrap(), edit["replace"].as_str().unwrap(), 1)).unwrap();
        // Return true - Purpose: The step was a mutation
        return true;
    }
    // Conditional block: If the step deletes a file - Purpose: Play the attacker
    if let Some(target) = step.get("delete") {
        // Create the file path - Purpose: Know which file to remove
        let path = PathBuf::from(fill_placeholders(target.as_str().unwrap(), ledger, scratch));
        // Make it writable - Purpose: Allow the deletion
        make_writable(&path);
        // Remove the file - Purpose: Cut the tail
        fs::remove_file(&path).unwrap();
        // Return true - Purpose: The step was a mutation
        return true;
    }
    // Conditional block: If the step copies a file - Purpose: Play the attacker inserting a record
    if let Some(copy) = step.get("copy") {
        // Copy the file - Purpose: Insert a forged copy
        fs::copy(fill_placeholders(copy["from"].as_str().unwrap(), ledger, scratch), fill_placeholders(copy["to"].as_str().unwrap(), ledger, scratch)).unwrap();
        // Return true - Purpose: The step was a mutation
        return true;
    }
    // Return false - Purpose: The step is a command
    false
}

// Define a function called run_case with parameters case_name and record_mode - Purpose: Run every step of one case and return the outputs of the compared steps
fn run_case(case_name: &str, record_mode: bool) -> Vec<(String, String)> {
    // Create the case folder - Purpose: Find its steps and expected outputs
    let case_folder = conformance_folder().join("cases").join(case_name);
    // Create the steps document - Purpose: Read what to run
    let document: Value = serde_json::from_str(&fs::read_to_string(case_folder.join("steps.json")).unwrap()).unwrap();
    // Create the scratch folder - Purpose: Hold the ledger and any bundle
    let scratch = tempfile::tempdir().unwrap();
    // Create the ledger path - Purpose: Name the ledger folder
    let ledger = scratch.path().join("ledger");
    // Create the list of outputs - Purpose: Return what was compared
    let mut outputs: Vec<(String, String)> = Vec::new();
    // Loop block: For each step with its position - Purpose: Run them in order
    for (position, step) in document["steps"].as_array().unwrap().iter().enumerate() {
        // Conditional block: If the step was an attack on files - Purpose: Mutations print nothing, so move on
        if apply_mutation(step, &ledger, scratch.path()) {
            // Go to the next step - Purpose: Nothing to compare
            continue;
        }
        // Create the arguments - Purpose: Fill in the markers
        let arguments: Vec<String> = step["args"].as_array().unwrap().iter().map(|text| fill_placeholders(text.as_str().unwrap(), &ledger, scratch.path())).collect();
        // Run the real program from the conformance folder - Purpose: Relative input paths resolve there
        let result = Command::new(env!("CARGO_BIN_EXE_feature_lineage_skew_ledger")).args(&arguments).current_dir(conformance_folder()).output().unwrap();
        // Check the exit code - Purpose: Exit codes are part of the contract
        assert_eq!(result.status.code(), step["exit"].as_i64().map(|code| code as i32), "case {} step {} {:?}", case_name, position, arguments);
        // Conditional block: If the step compares output - Purpose: Replay byte-exact output
        if step["compare_output"] == true {
            // Create the output text - Purpose: What the program printed
            let text = String::from_utf8(result.stdout).unwrap();
            // Create the expected file path - Purpose: One file per step
            let expected_path = case_folder.join("expected").join(format!("{:02}.txt", position));
            // Conditional block: If recording - Purpose: Write the expected file for review
            if record_mode {
                // Create the folder - Purpose: Make room
                fs::create_dir_all(case_folder.join("expected")).unwrap();
                // Write the expected output - Purpose: Capture it
                fs::write(&expected_path, &text).unwrap();
            // Conditional block: Otherwise - Purpose: Compare with the committed file
            } else {
                // Check byte-exact equality - Purpose: The conformance contract
                assert_eq!(text, fs::read_to_string(&expected_path).unwrap(), "case {} step {}", case_name, position);
            }
            // Remember the output - Purpose: Hash it and compare runs
            outputs.push((format!("{}/{:02}", case_name, position), text));
        }
    }
    // Return the outputs - Purpose: Hand back what was compared
    outputs
}

// Define a function called case_names - Purpose: List every case folder in sorted order
fn case_names() -> Vec<String> {
    // Create the names - Purpose: Read the folder listing
    let mut names: Vec<String> = fs::read_dir(conformance_folder().join("cases")).unwrap().flatten().map(|item| item.file_name().to_string_lossy().to_string()).collect();
    // Sort them - Purpose: Keep order deterministic
    names.sort();
    // Return the names - Purpose: Hand back the list
    names
}

// Declare a test - Purpose: Replay the whole suite
#[test]
// Define the replay test - Purpose: Every case matches its committed outputs and exit codes, and the hashes file matches
fn the_conformance_suite_replays_byte_for_byte() {
    // Create the record mode flag - Purpose: Allow regenerating the expected files for review
    let record_mode = std::env::var("CONFORMANCE_RECORD").is_ok();
    // Create the hash lines - Purpose: Build the cross-platform hash list
    let mut lines: Vec<String> = Vec::new();
    // Loop block: For each case - Purpose: Run it
    for name in case_names() {
        // Loop block: For each compared output - Purpose: Hash it
        for (label, text) in run_case(&name, record_mode) {
            // Add the line - Purpose: One hash per compared output
            lines.push(format!("{} {}", label, content_addressing_sha256_hex(text.as_bytes())));
        }
    }
    // Create the hash file text - Purpose: Compare or write it
    let hashes = lines.join("\n") + "\n";
    // Conditional block: If recording - Purpose: Write the hash file
    if record_mode {
        // Write the file - Purpose: Capture the hashes
        fs::write(conformance_folder().join("expected_output_hashes.txt"), &hashes).unwrap();
    // Conditional block: Otherwise - Purpose: Compare with the committed file
    } else {
        // Check equality - Purpose: Platforms compare these hashes
        assert_eq!(hashes, fs::read_to_string(conformance_folder().join("expected_output_hashes.txt")).unwrap());
    }
}

// Declare a test - Purpose: Check determinism
#[test]
// Define the determinism test - Purpose: Two full runs give byte-identical output
fn two_full_runs_give_identical_output() {
    // Loop block: For each case - Purpose: Run it twice
    for name in case_names() {
        // Check the two runs are equal - Purpose: Deterministic output
        assert_eq!(run_case(&name, false), run_case(&name, false));
    }
}
