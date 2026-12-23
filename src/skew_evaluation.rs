// Define a constant list of the metric names - Purpose: Accept only the metrics the Specification names
pub const SKEW_EVALUATION_METRICS: [&str; 5] = ["population_stability_index", "kullback_leibler_divergence", "jensen_shannon_divergence", "infinity_norm_distance", "missing_rate_delta"];

// Define a function called skew_evaluation_is_valid_metric with parameter metric - Purpose: Check a metric name against the fixed list
pub fn skew_evaluation_is_valid_metric(metric: &str) -> bool {
    // Return whether the list contains the name - Purpose: Reject unknown metrics
    SKEW_EVALUATION_METRICS.contains(&metric)
}

// Define a function called skew_evaluation_decide_verdict with the four measured numbers - Purpose: Apply the verdict rule of the Specification
pub fn skew_evaluation_decide_verdict(metric: &str, baseline_value: f64, observed_value: f64, threshold: f64) -> &'static str {
    // Create a number variable called compared_value with initial value observed_value - Purpose: Most metrics compare the observed value directly
    let mut compared_value = observed_value;
    // Conditional block: If the metric is missing_rate_delta - Purpose: That metric compares the absolute change from the baseline
    if metric == "missing_rate_delta" {
        // Set compared_value to the absolute difference - Purpose: A drop and a rise are equally bad
        compared_value = (observed_value - baseline_value).abs();
    }
    // Conditional block: If compared_value is greater than threshold - Purpose: Equal to the threshold still passes
    if compared_value > threshold {
        // Return breach to the calling function - Purpose: Report the failure
        return "breach";
    }
    // Return pass to the calling function - Purpose: Report success
    "pass"
}
