// Import the JSON value type - Purpose: Return normalized measurements
use serde_json::Value;
// Import the measurement builder - Purpose: Normalize each reading
use crate::input_readers::input_readers_measurement;
// Import the error types - Purpose: Report unreadable text
use crate::error_model::{error_model_invalid_input, LedgerResult};

// Define a function called input_readers_tensorflow_number_after with parameters text and marker - Purpose: Read the number that follows a marker phrase
fn input_readers_tensorflow_number_after(text: &str, marker: &str) -> Option<f64> {
    // Create the text after the marker - Purpose: Start reading right after it
    let rest = text.split(marker).nth(1)?;
    // Create the number text - Purpose: Take the leading characters that can belong to a number
    let number: String = rest.trim_start().chars().take_while(|character| character.is_ascii_digit() || matches!(character, '.' | '-' | 'e' | 'E' | '+')).collect();
    // Return the number parsed after removing a trailing full stop - Purpose: Handle a number at the end of a sentence
    number.trim_end_matches('.').parse::<f64>().ok()
}

// Define a function called input_readers_tensorflow_parse with parameters text and path - Purpose: Read TensorFlow Data Validation anomalies in text format
pub fn input_readers_tensorflow_parse(text: &str, path: &str) -> LedgerResult<Vec<Value>> {
    // Create a list called measurements - Purpose: Collect the readings
    let mut measurements: Vec<Value> = Vec::new();
    // Create a value called current_key with initial value nothing - Purpose: Remember the feature name of the block being read
    let mut current_key: Option<String> = None;
    // Loop block: For each line of the text - Purpose: Find each anomaly's key and description
    for line in text.lines() {
        // Create the trimmed line - Purpose: Ignore indentation
        let trimmed = line.trim();
        // Conditional block: If the line names a key - Purpose: Remember the feature
        if let Some(name) = trimmed.strip_prefix("key: \"").and_then(|rest| rest.strip_suffix('"')) {
            // Remember the name - Purpose: The next description belongs to it
            current_key = Some(name.to_string());
        // Conditional block: Otherwise if the line is a description of a skew distance - Purpose: Read the numbers out of the sentence
        } else if let (Some(feature), true) = (current_key.clone(), trimmed.starts_with("description:") && trimmed.contains(" between training and serving is ")) {
            // Create the metric from the sentence - Purpose: Map the TensorFlow wording to a ledger metric
            let metric = if trimmed.contains("Linfty") || trimmed.contains("L-infinity") { Some("infinity_norm_distance") } else if trimmed.contains("Jensen-Shannon") { Some("jensen_shannon_divergence") } else { None };
            // Create the observed value and threshold - Purpose: Read the two numbers of the sentence
            let (observed, threshold) = (input_readers_tensorflow_number_after(trimmed, " between training and serving is "), input_readers_tensorflow_number_after(trimmed, "above the threshold "));
            // Conditional block: If anything is unreadable - Purpose: Refuse rather than guess
            if metric.is_none() || observed.is_none() {
                // Return an invalid input error - Purpose: Name the feature
                return Err(error_model_invalid_input("a TensorFlow Data Validation anomaly description cannot be read", &feature));
            }
            // Add the measurement with a zero baseline - Purpose: The anomaly reports one distance, so the baseline is zero by convention
            measurements.push(input_readers_measurement(&feature, metric.unwrap_or(""), 0.0, observed.unwrap_or(0.0), threshold, "tensorflow_data_validation"));
        }
    }
    // Conditional block: If nothing was read - Purpose: An opaque file is not evidence
    if measurements.is_empty() {
        // Return an invalid input error - Purpose: Say the file holds nothing readable
        return Err(error_model_invalid_input("no readable skew distance was found in the anomalies text", path));
    }
    // Return the measurements - Purpose: Hand back the list
    Ok(measurements)
}
