// Import the JSON value type and macro - Purpose: Build and read the policy document
use serde_json::{json, Value};
// Import the file reader and error types - Purpose: Load the policy file
use crate::error_model::{error_model_invalid_input, LedgerResult};
// Import the JSON reader - Purpose: Load the policy file
use crate::input_readers::input_readers_read_json_file;
// Import the metric check - Purpose: Validate policy thresholds
use crate::skew_evaluation::skew_evaluation_is_valid_metric;

// Define a function called audit_policy_default - Purpose: Give the policy used when no file is supplied
pub fn audit_policy_default() -> Value {
    // Return the default policy - Purpose: Require a pre_production signoff, allow ninety day waivers, and look back thirty days
    json!({"required_scopes": ["pre_production"], "metric_thresholds": {}, "maximum_waiver_days": 90, "lookback_days_default": 30, "require_signature": false})
}

// Define a function called audit_policy_load with parameter path - Purpose: Load a policy file over the defaults, or use the defaults
pub fn audit_policy_load(path: Option<&str>) -> LedgerResult<Value> {
    // Create the policy starting from the defaults - Purpose: Fill any field the file leaves out
    let mut policy = audit_policy_default();
    // Conditional block: If a path is given - Purpose: Read and merge it
    if let Some(path) = path {
        // Create the file document - Purpose: Read the policy
        let document = input_readers_read_json_file(path)?;
        // Conditional block: If the file is not an object - Purpose: Refuse unusable policies
        if !document.is_object() {
            // Return an invalid input error - Purpose: Name the file
            return Err(error_model_invalid_input("the audit policy must be a JSON object", path));
        }
        // Loop block: For each field in the file - Purpose: Override the defaults
        for (field, value) in document.as_object().cloned().unwrap_or_default() {
            // Conditional block: If the field is not a known policy field - Purpose: Fail closed on typos
            if policy.get(&field).is_none() {
                // Return an invalid input error - Purpose: Name the unknown field
                return Err(error_model_invalid_input("the audit policy has an unknown field", &field));
            }
            // Set the field - Purpose: Apply the override
            policy[&field] = value;
        }
        // Conditional block: If any threshold names an unknown metric or is not a number - Purpose: Fail closed on typos
        if policy["metric_thresholds"].as_object().map(|map| map.iter().any(|(metric, value)| !skew_evaluation_is_valid_metric(metric) || !value.is_number())).unwrap_or(true) {
            // Return an invalid input error - Purpose: Name the field
            return Err(error_model_invalid_input("metric_thresholds must map known metric names to numbers", path));
        }
    }
    // Return the policy - Purpose: Hand back the merged policy
    Ok(policy)
}

// Define a function called audit_policy_threshold with parameters policy and metric - Purpose: Find the policy threshold of a metric
pub fn audit_policy_threshold(policy: &Value, metric: &str) -> Option<f64> {
    // Return the threshold number if present - Purpose: Fall back to the policy when a measurement has none
    policy.get("metric_thresholds").and_then(|map| map.get(metric)).and_then(|value| value.as_f64())
}

// Define a function called audit_policy_required_scopes with parameter policy - Purpose: List the signoff scopes the policy requires
pub fn audit_policy_required_scopes(policy: &Value) -> Vec<String> {
    // Return the scopes as text - Purpose: Drive the signoff check
    policy.get("required_scopes").and_then(|value| value.as_array()).map(|items| items.iter().filter_map(|item| item.as_str().map(|text| text.to_string())).collect()).unwrap_or_default()
}

// Define a function called audit_policy_number with parameters policy, field, and default - Purpose: Read a whole-number policy field
pub fn audit_policy_number(policy: &Value, field: &str, default: i64) -> i64 {
    // Return the field as a number or the default - Purpose: Read maximum_waiver_days and lookback_days_default
    policy.get(field).and_then(|value| value.as_i64()).unwrap_or(default)
}
