// Declare the shared helper module - Purpose: Reuse the runner
mod common;
// Import the JSON value type - Purpose: Read outputs and schemas
use serde_json::Value;
// Import the parts under test - Purpose: Check readers and schemas with real files
use feature_lineage_skew_ledger::error_model::{error_model_code, error_model_to_response};
// Import the readers - Purpose: Check every statistics format
use feature_lineage_skew_ledger::input_readers::{input_readers_read_manifest, input_readers_read_statistics};
// Import the schema publication - Purpose: Check every schema file
use feature_lineage_skew_ledger::schema_publication::{schema_publication_get, schema_publication_names};

// Define a function called matches_schema with parameters value and schema - Purpose: A small validator for the schema keywords the published schemas use
fn matches_schema(value: &Value, schema: &Value) -> bool {
    // Conditional block: If the schema has anyOf - Purpose: Accept when any branch accepts
    if let Some(branches) = schema.get("anyOf").and_then(|branches| branches.as_array()) {
        // Return whether any branch matches - Purpose: Support nullable fields
        return branches.iter().any(|branch| matches_schema(value, branch));
    }
    // Conditional block: If the schema has const - Purpose: Require the exact value
    if let Some(expected) = schema.get("const") {
        // Return the comparison - Purpose: Check the constant
        return value == expected;
    }
    // Conditional block: If the schema has enum - Purpose: Require one of the listed values
    if let Some(options) = schema.get("enum").and_then(|options| options.as_array()) {
        // Return whether the value is listed - Purpose: Check the enumeration
        return options.contains(value);
    }
    // Create the type check - Purpose: Check the JSON type
    let type_ok = match schema.get("type").and_then(|kind| kind.as_str()) {
        // Arm for object - Purpose: Check the type
        Some("object") => value.is_object(),
        // Arm for array - Purpose: Check the type
        Some("array") => value.is_array(),
        // Arm for string - Purpose: Check the type
        Some("string") => value.is_string(),
        // Arm for number - Purpose: Check the type
        Some("number") => value.is_number(),
        // Arm for integer - Purpose: Check the type
        Some("integer") => value.is_u64() || value.is_i64(),
        // Arm for boolean - Purpose: Check the type
        Some("boolean") => value.is_boolean(),
        // Arm for null - Purpose: Check the type
        Some("null") => value.is_null(),
        // Arm for no type - Purpose: Accept anything
        _ => true,
    };
    // Conditional block: If the type is wrong - Purpose: Stop early
    if !type_ok {
        // Return false - Purpose: Reject
        return false;
    }
    // Create the required fields check - Purpose: Every required field must be present
    let required_ok = schema.get("required").and_then(|list| list.as_array()).map(|list| list.iter().all(|name| value.get(name.as_str().unwrap()).is_some())).unwrap_or(true);
    // Create the properties check - Purpose: Every present property must match its schema
    let properties_ok = schema.get("properties").and_then(|map| map.as_object()).map(|map| map.iter().all(|(name, inner)| value.get(name).map(|present| matches_schema(present, inner)).unwrap_or(true))).unwrap_or(true);
    // Create the items check - Purpose: Every list item must match
    let items_ok = schema.get("items").map(|inner| value.as_array().map(|list| list.iter().all(|item| matches_schema(item, inner))).unwrap_or(true)).unwrap_or(true);
    // Return the combined result - Purpose: All checks must hold
    required_ok && properties_ok && items_ok
}

// Define a function called schema_named with parameter name - Purpose: Load a published schema as JSON
fn schema_named(name: &str) -> Value {
    // Return the parsed schema - Purpose: Validate against it
    serde_json::from_str(&schema_publication_get(name).unwrap()).unwrap()
}

// Define a function called run_json with parameter arguments - Purpose: Run a command and parse its output as JSON
fn run_json(arguments: &[&str]) -> Value {
    // Run the command - Purpose: Get its output
    let (_, output, _) = common::common_run(arguments);
    // Return the parsed output - Purpose: Validate it
    serde_json::from_str(&output).unwrap()
}

// Declare a test - Purpose: Check the manifest reader
#[test]
// Define the test of manifest errors - Purpose: Empty, duplicate, and unreadable manifests are refused
fn bad_manifests_are_refused() {
    // Create a temporary folder - Purpose: Hold test files
    let folder = tempfile::tempdir().unwrap();
    // Create an empty manifest - Purpose: No features
    let empty = folder.path().join("empty.json");
    // Write it - Purpose: Make the file
    std::fs::write(&empty, "{\"features\":[]}").unwrap();
    // Check the refusal - Purpose: An empty manifest records nothing
    assert!(input_readers_read_manifest(empty.to_str().unwrap()).is_err());
    // Create a duplicate manifest - Purpose: The same feature twice
    let duplicate = folder.path().join("duplicate.json");
    // Write it - Purpose: Make the file
    std::fs::write(&duplicate, "{\"features\":[{\"feature_identifier\":\"a\",\"feature_version\":\"1.0.0\"},{\"feature_identifier\":\"a\",\"feature_version\":\"1.0.1\"}]}").unwrap();
    // Check the refusal - Purpose: Duplicates are ambiguous
    assert!(input_readers_read_manifest(duplicate.to_str().unwrap()).is_err());
    // Check a missing file - Purpose: Unreadable input exits three
    assert_eq!(common::common_run(&["record", "--ledger", "/nowhere", "--feature-manifest", "/nowhere.json"]).0, 3);
}

// Declare a test - Purpose: Check every statistics format
#[test]
// Define the test of statistics readers - Purpose: Neutral, Evidently, and TensorFlow text give normalized measurements
fn every_statistics_format_is_read_into_the_same_shape() {
    // Read the neutral file - Purpose: The neutral format
    let neutral = input_readers_read_statistics("conformance/inputs/statistics_neutral.json").unwrap();
    // Check the count and source - Purpose: Three measurements from neutral JSON
    assert!(neutral.len() == 3 && neutral[0]["statistics_source"] == "neutral_json");
    // Read the Evidently file - Purpose: The Evidently format
    let evidently = input_readers_read_statistics("conformance/inputs/statistics_evidently.json").unwrap();
    // Check the mapped metrics - Purpose: Test names become ledger metrics
    assert_eq!(evidently.iter().map(|item| item["metric"].as_str().unwrap().to_string()).collect::<Vec<String>>(), vec!["jensen_shannon_divergence", "kullback_leibler_divergence", "population_stability_index"]);
    // Read the TensorFlow text - Purpose: The anomalies text format
    let tensorflow = input_readers_read_statistics("conformance/inputs/statistics_tensorflow.txt").unwrap();
    // Check the numbers - Purpose: Observed and threshold come from the sentence
    assert!((tensorflow[0]["observed_value"].as_f64().unwrap() - 0.0204).abs() < 1e-12 && tensorflow[0]["threshold"] == 0.01 && tensorflow[0]["metric"] == "infinity_norm_distance");
    // Check an opaque file is refused - Purpose: Never record a guess
    assert!(input_readers_read_statistics("conformance/inputs/manifest_v1.json").is_err());
}

// Declare a test - Purpose: Check schemas
#[test]
// Define the test of published schemas - Purpose: Every schema parses and every command output validates
fn every_schema_parses_and_outputs_validate() {
    // Check the schema count - Purpose: All seventeen are published
    assert_eq!(schema_publication_names().len(), 17);
    // Loop block: For each schema - Purpose: Check it parses
    for name in schema_publication_names() {
        // Check it parses and names itself - Purpose: A usable schema file
        assert_eq!(schema_named(name)["title"], name);
    }
    // Create a ledger - Purpose: Produce real outputs
    let folder = tempfile::tempdir().unwrap();
    // Create the ledger path - Purpose: Use it in commands
    let ledger = folder.path().to_str().unwrap();
    // Initialize it - Purpose: Check the metadata and checkpoint outputs
    let initialized = run_json(&["initialize", "--ledger", ledger, "--as-of", "2026-12-23T09:00:00Z"]);
    // Validate the metadata - Purpose: It matches its schema
    assert!(matches_schema(&initialized["ledger_metadata"], &schema_named("ledger_metadata")));
    // Validate the checkpoint - Purpose: It matches its schema
    assert!(matches_schema(&initialized["genesis_checkpoint"], &schema_named("ledger_checkpoint")));
    // Record the sample - Purpose: Produce entries and skew records
    let recorded = run_json(&["record", "--ledger", ledger, "--as-of", "2026-12-23T10:00:00Z", "--feature-manifest", "conformance/inputs/manifest_v1.json", "--stats", "conformance/inputs/statistics_neutral.json", "--consumer-model-identifier", "churn_v4"]);
    // Loop block: For each written record - Purpose: Validate by family
    for item in recorded["records"].as_array().unwrap() {
        // Validate the record - Purpose: It matches its family schema
        assert!(matches_schema(&item["record"], &schema_named(item["family"].as_str().unwrap())), "{}", item);
    }
    // Validate the audit - Purpose: Reports match their schema
    assert!(matches_schema(&run_json(&["audit", "--ledger", ledger, "--model-identifier", "churn_v4", "--as-of", "2026-12-23T11:00:00Z"]), &schema_named("audit_report")));
    // Validate the history - Purpose: Responses match their schema
    assert!(matches_schema(&run_json(&["query", "--ledger", ledger, "--feature", "user_age"]), &schema_named("history_response")));
    // Validate the correlation - Purpose: Reports match their schema
    assert!(matches_schema(&run_json(&["correlate", "--ledger", ledger, "--model-identifier", "churn_v4", "--regressed-at", "2026-12-30T00:00:00Z"]), &schema_named("correlation_report")));
    // Validate the verification - Purpose: Reports match their schema
    assert!(matches_schema(&run_json(&["verify_chain", "--ledger", ledger]), &schema_named("verification_report")));
    // Validate the bundle manifest - Purpose: Manifests match their schema
    assert!(matches_schema(&run_json(&["export_bundle", "--ledger", ledger, "--out", folder.path().join("b").to_str().unwrap()]), &schema_named("bundle_manifest")));
    // Validate an error - Purpose: Errors match their schema
    let error = feature_lineage_skew_ledger::error_model::error_model_new(feature_lineage_skew_ledger::error_model::ErrorKind::InvalidInput, "m", "d");
    // Check the code and schema - Purpose: Stable error bodies
    assert!(error_model_code(error.kind) == "invalid_input" && matches_schema(&error_model_to_response(&error), &schema_named("error_response")));
}
