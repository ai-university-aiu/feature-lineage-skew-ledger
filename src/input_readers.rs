// Import the file system - Purpose: Read input files with a size limit
use std::fs;
// Import the JSON value type and macro - Purpose: Parse and rebuild measurements
use serde_json::{json, Value};
// Import the other readers - Purpose: Dispatch by statistics format
use crate::input_readers_evidently::input_readers_evidently_parse;
// Import the TensorFlow Data Validation reader - Purpose: Dispatch to the text-format reader
use crate::input_readers_tensorflow::input_readers_tensorflow_parse;
// Import the error types - Purpose: Report unreadable and invalid inputs
use crate::error_model::{error_model_invalid_input, error_model_storage, LedgerResult};
// Import the record helpers - Purpose: Read fields of the parsed documents
use crate::data_model::data_model_text;
// Import the repeated key checker - Purpose: Refuse a JSON object that repeats a key before anything is parsed
use crate::repeated_key_checking::repeated_key_checking_check_text;
// Import the metric check - Purpose: Reject unknown metrics at the door
use crate::skew_evaluation::skew_evaluation_is_valid_metric;

// Define a constant for the largest input size - Purpose: Put a limit on every input as the security design asks
pub const INPUT_READERS_MAXIMUM_BYTES: u64 = 64 * 1024 * 1024;

// Define a function called input_readers_read_limited_text with parameter path - Purpose: Read a text file only when it is within the size limit
pub fn input_readers_read_limited_text(path: &str) -> LedgerResult<String> {
    // Create the file information - Purpose: Check the size before reading
    let information = fs::metadata(path).map_err(|failure| error_model_storage(&format!("cannot read the input: {}", failure), path))?;
    // Conditional block: If the file is too large - Purpose: Refuse oversized inputs
    if information.len() > INPUT_READERS_MAXIMUM_BYTES {
        // Return an invalid input error - Purpose: Explain the limit
        return Err(error_model_invalid_input("the input file is larger than the 64 megabyte limit", path));
    }
    // Return the file text - Purpose: Hand back the content
    fs::read_to_string(path).map_err(|failure| error_model_storage(&format!("cannot read the input as text: {}", failure), path))
}

// Define a function called input_readers_refuse_repeated_keys with parameters text and path - Purpose: Refuse JSON text whose object repeats a key, with the same error category as other invalid JSON
pub fn input_readers_refuse_repeated_keys(text: &str, path: &str) -> LedgerResult<()> {
    // Return the checked result - Purpose: Name the repeated key and its position, and let malformed text reach the usual parser
    repeated_key_checking_check_text(text).map_err(|refusal| error_model_invalid_input(&format!("the file is not valid JSON: {}", refusal), path))
}

// Define a function called input_readers_read_json_file with parameter path - Purpose: Read and parse a JSON file
pub fn input_readers_read_json_file(path: &str) -> LedgerResult<Value> {
    // Create the file text - Purpose: Read it once within the size limit
    let text = input_readers_read_limited_text(path)?;
    // Refuse repeated keys - Purpose: A repeated key is a mistake or tampering, never silently resolved
    input_readers_refuse_repeated_keys(&text, path)?;
    // Return the parsed JSON or an invalid input error - Purpose: Never guess at unreadable content
    serde_json::from_str(&text).map_err(|failure| error_model_invalid_input(&format!("the file is not valid JSON: {}", failure), path))
}

// Define a function called input_readers_read_manifest with parameter path - Purpose: Read the feature manifest and check its shape
pub fn input_readers_read_manifest(path: &str) -> LedgerResult<Vec<Value>> {
    // Create the parsed document - Purpose: Read the JSON
    let document = input_readers_read_json_file(path)?;
    // Create the list of features - Purpose: Find the features array
    let features = document.get("features").and_then(|value| value.as_array()).cloned().unwrap_or_default();
    // Conditional block: If there are no features - Purpose: An empty manifest records nothing and is an error
    if features.is_empty() {
        // Return an invalid input error - Purpose: Explain what is missing
        return Err(error_model_invalid_input("the feature manifest lists no features", path));
    }
    // Create a list of seen identifiers - Purpose: Detect duplicate features
    let mut seen: Vec<String> = Vec::new();
    // Loop block: For each feature - Purpose: Check the required fields
    for feature in &features {
        // Create the identifier text - Purpose: Name the feature in errors
        let identifier = data_model_text(feature, "feature_identifier").to_string();
        // Conditional block: If the identifier or version is missing - Purpose: A feature without a name or version cannot be recorded
        if identifier.is_empty() || data_model_text(feature, "feature_version").is_empty() {
            // Return an invalid input error - Purpose: Name the problem
            return Err(error_model_invalid_input("every feature needs a feature_identifier and a feature_version", path));
        }
        // Conditional block: If the identifier was seen already - Purpose: A duplicate feature is ambiguous
        if seen.contains(&identifier) {
            // Return an invalid input error - Purpose: Name the duplicate
            return Err(error_model_invalid_input("the feature manifest names a feature twice", &identifier));
        }
        // Remember the identifier - Purpose: Detect later duplicates
        seen.push(identifier);
    }
    // Return the features - Purpose: Hand back the checked list
    Ok(features)
}

// Define a function called input_readers_measurement with the measurement facts - Purpose: Build one normalized measurement the same way for every format
pub fn input_readers_measurement(feature: &str, metric: &str, baseline: f64, observed: f64, threshold: Option<f64>, source: &str) -> Value {
    // Return the measurement object - Purpose: One shape for every statistics format
    json!({"feature_identifier": feature, "feature_version": null, "metric": metric, "baseline_value": baseline, "observed_value": observed, "threshold": threshold, "window_start": null, "window_end": null, "statistics_source": source})
}

// Define a function called input_readers_parse_neutral with parameter document - Purpose: Read the neutral skew_statistics JSON format
pub fn input_readers_parse_neutral(document: &Value, path: &str) -> LedgerResult<Vec<Value>> {
    // Create a list called measurements - Purpose: Collect the normalized items
    let mut measurements: Vec<Value> = Vec::new();
    // Loop block: For each item in the measurements array - Purpose: Check and copy each one
    for item in document.get("measurements").and_then(|value| value.as_array()).cloned().unwrap_or_default() {
        // Create the numbers - Purpose: Require the three numbers
        let (baseline, observed) = (item.get("baseline_value").and_then(|value| value.as_f64()), item.get("observed_value").and_then(|value| value.as_f64()));
        // Conditional block: If a number or the metric is unusable - Purpose: Never record a guess
        if baseline.is_none() || observed.is_none() || data_model_text(&item, "feature_identifier").is_empty() || !skew_evaluation_is_valid_metric(data_model_text(&item, "metric")) {
            // Return an invalid input error - Purpose: Name the file
            return Err(error_model_invalid_input("a measurement lacks a feature_identifier, a known metric, a baseline_value, or an observed_value", path));
        }
        // Create the measurement - Purpose: Normalize the item
        let mut measurement = input_readers_measurement(data_model_text(&item, "feature_identifier"), data_model_text(&item, "metric"), baseline.unwrap_or(0.0), observed.unwrap_or(0.0), item.get("threshold").and_then(|value| value.as_f64()), "neutral_json");
        // Copy the optional fields - Purpose: Keep the version and window when given
        for field in ["feature_version", "window_start", "window_end"] {
            // Conditional block: If the field is given - Purpose: Copy only what exists
            if let Some(value) = item.get(field).filter(|value| value.is_string()) {
                // Set the field - Purpose: Preserve the supplied fact
                measurement[field] = value.clone();
            }
        }
        // Add the measurement - Purpose: Include it in the result
        measurements.push(measurement);
    }
    // Conditional block: If there are no measurements - Purpose: An empty statistics file is not evidence
    if measurements.is_empty() {
        // Return an invalid input error - Purpose: Say the file holds nothing usable
        return Err(error_model_invalid_input("the statistics file holds no measurements", path));
    }
    // Return the measurements - Purpose: Hand back the list
    Ok(measurements)
}

// Define a function called input_readers_read_statistics with parameter path - Purpose: Detect the statistics format and read it
pub fn input_readers_read_statistics(path: &str) -> LedgerResult<Vec<Value>> {
    // Create the file text - Purpose: Inspect it to detect the format
    let text = input_readers_read_limited_text(path)?;
    // Refuse repeated keys - Purpose: Statistics are evidence and a repeated key could hide a measurement
    input_readers_refuse_repeated_keys(&text, path)?;
    // Conditional block: If the text parses as JSON - Purpose: Choose between the neutral and Evidently readers
    if let Ok(document) = serde_json::from_str::<Value>(&text) {
        // Conditional block: If the document says it is neutral JSON - Purpose: Use the neutral reader
        if data_model_text(&document, "statistics_source") == "neutral_json" {
            // Return the neutral parse - Purpose: Read the neutral format
            return input_readers_parse_neutral(&document, path);
        }
        // Conditional block: If the document has a metrics array - Purpose: Use the Evidently reader
        if document.get("metrics").map(|value| value.is_array()).unwrap_or(false) {
            // Return the Evidently parse - Purpose: Read the Evidently format
            return input_readers_evidently_parse(&document, path);
        }
    }
    // Conditional block: If the text has TensorFlow Data Validation anomalies - Purpose: Use the text-format reader
    if text.contains("anomaly_info") {
        // Return the TensorFlow parse - Purpose: Read the text format
        return input_readers_tensorflow_parse(&text, path);
    }
    // Return an invalid input error - Purpose: Opaque statistics are refused, never guessed
    Err(error_model_invalid_input("the statistics file is not neutral JSON, Evidently JSON, or TensorFlow Data Validation anomalies text", path))
}
