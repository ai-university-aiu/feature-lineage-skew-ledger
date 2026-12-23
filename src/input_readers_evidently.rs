// Import the JSON value type - Purpose: Walk the Evidently report
use serde_json::Value;
// Import the measurement builder - Purpose: Normalize each reading
use crate::input_readers::input_readers_measurement;
// Import the error types - Purpose: Report unreadable reports
use crate::error_model::{error_model_invalid_input, LedgerResult};

// Define a function called input_readers_evidently_metric with parameter test_name - Purpose: Map an Evidently statistical test name to a ledger metric
fn input_readers_evidently_metric(test_name: &str) -> Option<&'static str> {
    // Create a lowercase copy - Purpose: Compare names without case
    let lowered = test_name.to_lowercase();
    // Conditional block: Choose the metric by name - Purpose: Support the tests whose scores match a ledger metric
    if lowered.contains("psi") || lowered.contains("population") {
        // Return the population stability index - Purpose: Name the metric
        Some("population_stability_index")
    // Conditional block: Otherwise if it is a Jensen-Shannon test - Purpose: Support that metric
    } else if lowered.contains("jensen") {
        // Return the Jensen-Shannon divergence - Purpose: Name the metric
        Some("jensen_shannon_divergence")
    // Conditional block: Otherwise if it is a Kullback-Leibler test - Purpose: Support that metric
    } else if lowered.contains("kl") || lowered.contains("kullback") {
        // Return the Kullback-Leibler divergence - Purpose: Name the metric
        Some("kullback_leibler_divergence")
    // Conditional block: Otherwise - Purpose: Any other test has no matching ledger metric
    } else {
        // Return nothing - Purpose: Refuse to guess a mapping
        None
    }
}

// Define a function called input_readers_evidently_parse with parameters document and path - Purpose: Read the drift_by_columns part of an Evidently JSON report
pub fn input_readers_evidently_parse(document: &Value, path: &str) -> LedgerResult<Vec<Value>> {
    // Create a list called measurements - Purpose: Collect the readings
    let mut measurements: Vec<Value> = Vec::new();
    // Loop block: For each metric of the report - Purpose: Find the drift tables
    for metric in document.get("metrics").and_then(|value| value.as_array()).cloned().unwrap_or_default() {
        // Loop block: For each column in the drift table - Purpose: Read one reading per column
        for (column, details) in metric.get("result").and_then(|value| value.get("drift_by_columns")).and_then(|value| value.as_object()).cloned().unwrap_or_default() {
            // Create the metric and score - Purpose: Require both
            let (ledger_metric, score) = (input_readers_evidently_metric(details.get("stattest_name").and_then(|value| value.as_str()).unwrap_or("")), details.get("drift_score").and_then(|value| value.as_f64()));
            // Conditional block: If the test has no ledger metric or no score - Purpose: Refuse unreadable columns
            if ledger_metric.is_none() || score.is_none() {
                // Return an invalid input error - Purpose: Name the column
                return Err(error_model_invalid_input("an Evidently column uses a test the ledger does not map, or has no drift_score", &column));
            }
            // Add the measurement with a zero baseline - Purpose: Evidently reports one score, so the baseline is zero by convention
            measurements.push(input_readers_measurement(&column, ledger_metric.unwrap_or(""), 0.0, score.unwrap_or(0.0), details.get("stattest_threshold").and_then(|value| value.as_f64()), "evidently"));
        }
    }
    // Conditional block: If nothing was read - Purpose: An empty report is not evidence
    if measurements.is_empty() {
        // Return an invalid input error - Purpose: Say the report holds nothing usable
        return Err(error_model_invalid_input("the Evidently report holds no drift_by_columns readings", path));
    }
    // Return the measurements - Purpose: Hand back the list
    Ok(measurements)
}
