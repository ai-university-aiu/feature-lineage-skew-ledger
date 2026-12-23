// Allow unused helpers - Purpose: Each test file uses a different part of the shared helpers
#![allow(dead_code)]
// Import the JSON value type and macro - Purpose: Build test documents
use serde_json::{json, Value};
// Import the recording types - Purpose: Record test data through the real code
use feature_lineage_skew_ledger::recording::{recording_record_features, RecordingContext};
// Import the hash helper - Purpose: Make valid transform hashes
use feature_lineage_skew_ledger::content_addressing::content_addressing_hash_text;
// Import the audit policy default - Purpose: Give contexts a policy
use feature_lineage_skew_ledger::audit_policy::audit_policy_default;
// Import the memory store - Purpose: Use a real in-memory ledger store
use feature_lineage_skew_ledger::storage_memory::{storage_memory_new, MemoryStore};

// Define a function called common_context with parameter now - Purpose: Build a recording context for a fixed time
pub fn common_context(now: &str) -> RecordingContext {
    // Return the context - Purpose: Use test defaults everywhere
    RecordingContext { recorded_by: "tester".to_string(), now: now.to_string(), is_backfill: false, force_new_entry: false, defaults: json!({}), lineage_sources: json!([]), policy: audit_policy_default(), signing_seed: None }
}

// Define a function called common_feature with parameters identifier, version, label, and model - Purpose: Build one manifest feature with a valid transform hash
pub fn common_feature(identifier: &str, version: &str, label: &str, model: &str) -> Value {
    // Return the feature - Purpose: Provide a valid manifest item
    json!({"feature_identifier": identifier, "feature_version": version, "transform_hash": content_addressing_hash_text(label), "commit_hash": format!("commit_{}", label), "consumer_model_identifier": model})
}

// Define a function called common_measurement with the measurement facts - Purpose: Build one neutral measurement
pub fn common_measurement(feature: &str, metric: &str, observed: f64, threshold: f64) -> Value {
    // Return the measurement - Purpose: Provide a valid reading
    json!({"feature_identifier": feature, "feature_version": null, "metric": metric, "baseline_value": 0.0, "observed_value": observed, "threshold": threshold, "window_start": "2026-12-01T00:00:00Z", "window_end": "2026-12-02T00:00:00Z", "statistics_source": "neutral_json"})
}

// Define a function called common_ledger with no parameters - Purpose: Build an in-memory ledger holding two features of churn_v4, each with a passing baseline
pub fn common_ledger() -> MemoryStore {
    // Create the store - Purpose: Start empty
    let store = storage_memory_new();
    // Create the features - Purpose: Two features for one model
    let features = vec![common_feature("user_age", "1.0.0", "age_one", "churn_v4"), common_feature("plan_type", "1.0.0", "plan_one", "churn_v4")];
    // Create the measurements - Purpose: Two passing baselines
    let measurements = vec![common_measurement("user_age", "population_stability_index", 0.02, 0.1), common_measurement("plan_type", "infinity_norm_distance", 0.001, 0.01)];
    // Record them - Purpose: Fill the ledger through the real recording code
    recording_record_features(&store, &features, &measurements, &common_context("2026-12-23T10:00:00Z")).unwrap();
    // Return the store - Purpose: Hand back the ledger
    store
}

// Import the command line types - Purpose: Run the real program entry point in tests
use feature_lineage_skew_ledger::command_line::{command_line_run, OutputSink};

// Define the capturing sink structure - Purpose: A hand-written fake of the output boundary that records what was printed
#[derive(Default)]
// Declare the struct itself - Purpose: Name the fake
pub struct CaptureSink {
    // Field holding standard output text - Purpose: Check what was printed
    pub standard: String,
    // Field holding standard error text - Purpose: Check error messages
    pub error: String,
}

// Implement the sink interface for the fake - Purpose: Let the real code print into it
impl OutputSink for CaptureSink {
    // Define writing to standard output - Purpose: Remember the text
    fn command_line_write_standard(&mut self, text: &str) {
        // Append the text - Purpose: Keep everything printed
        self.standard.push_str(text);
    }
    // Define writing to standard error - Purpose: Remember the text
    fn command_line_write_error(&mut self, text: &str) {
        // Append the text - Purpose: Keep everything printed
        self.error.push_str(text);
    }
}

// Define a function called common_run with parameter arguments - Purpose: Run one command and return its exit code, output, and error text
pub fn common_run(arguments: &[&str]) -> (i32, String, String) {
    // Create the sink - Purpose: Capture the printing
    let mut sink = CaptureSink::default();
    // Create the owned arguments - Purpose: The entry point takes text values
    let owned: Vec<String> = arguments.iter().map(|text| text.to_string()).collect();
    // Run the command - Purpose: Use the real code path
    let code = command_line_run(&owned, &mut sink);
    // Return the three results - Purpose: Let tests assert on them
    (code, sink.standard, sink.error)
}
