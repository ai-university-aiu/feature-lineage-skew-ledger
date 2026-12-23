// Import the JSON value type - Purpose: Signoffs are JSON records
use serde_json::Value;
// Import the clock helpers - Purpose: Compare times and limit waiver length
use crate::clock_source::{clock_source_add_days, clock_source_parse_timestamp};
// Import the record helpers - Purpose: Read signoff fields
use crate::data_model::data_model_text;
// Import the error types - Purpose: Report invalid waivers
use crate::error_model::{error_model_new, ErrorKind, LedgerResult};

// Define a constant list of the finding types a waiver may cover - Purpose: Tamper evidence is never waivable
pub const WAIVER_WAIVABLE_TYPES: [&str; 4] = ["missing_transform_hash", "missing_baseline_skew_record", "baseline_breach", "missing_signoff"];

// Define a function called waiver_matches with parameters signoff, entry_identifier, and finding_type - Purpose: Check that a signoff is a waiver for this finding and this place
fn waiver_matches(signoff: &Value, entry_identifier: Option<&str>, finding_type: &str) -> bool {
    // Create the entry the waiver names - Purpose: A waiver may name no entry, meaning every entry of the model
    let named = data_model_text(signoff, "entry_identifier");
    // Return whether it is an exception for this finding type that covers this place - Purpose: Apply the matching rule of the Specification
    data_model_text(signoff, "scope") == "exception" && data_model_text(signoff, "waived_finding_type") == finding_type && (named.is_empty() || Some(named) == entry_identifier)
}

// Define a function called waiver_find_valid with parameters signoffs, entry_identifier, finding_type, and as_of - Purpose: Find a waiver that is valid at the given time
pub fn waiver_find_valid(signoffs: &[Value], entry_identifier: Option<&str>, finding_type: &str, as_of: &str) -> Option<Value> {
    // Create the as-of time in seconds - Purpose: Compare times as numbers
    let as_of_seconds = clock_source_parse_timestamp(as_of)?;
    // Return the first waiver that matches, was recorded by then, and has not expired - Purpose: A waiver counts only while valid
    signoffs.iter().find(|signoff| waiver_matches(signoff, entry_identifier, finding_type) && clock_source_parse_timestamp(data_model_text(signoff, "recorded_at")).map(|time| time <= as_of_seconds).unwrap_or(false) && clock_source_parse_timestamp(data_model_text(signoff, "expires_at")).map(|time| time > as_of_seconds).unwrap_or(false)).cloned()
}

// Define a function called waiver_has_expired with the same parameters - Purpose: Tell whether a matching waiver exists but has run out
pub fn waiver_has_expired(signoffs: &[Value], entry_identifier: Option<&str>, finding_type: &str, as_of: &str) -> bool {
    // Create the as-of time in seconds - Purpose: Compare times as numbers
    let as_of_seconds = clock_source_parse_timestamp(as_of).unwrap_or(0);
    // Return whether any matching waiver has an expiry at or before the time - Purpose: Add the waiver_expired finding
    signoffs.iter().any(|signoff| waiver_matches(signoff, entry_identifier, finding_type) && clock_source_parse_timestamp(data_model_text(signoff, "expires_at")).map(|time| time <= as_of_seconds).unwrap_or(false))
}

// Define a function called waiver_validate_request with parameters request, now, and maximum_days - Purpose: Enforce the waiver rules before a waiver is recorded
pub fn waiver_validate_request(request: &Value, now: &str, maximum_days: i64) -> LedgerResult<()> {
    // Create a helper that builds the error - Purpose: Report every failure the same way
    let fail = |message: &str, detail: &str| Err(error_model_new(ErrorKind::InvalidWaiver, message, detail));
    // Conditional block: If the reviewer, role, rationale, or finding type is missing - Purpose: A waiver must say who, why, and what
    for field in ["reviewer", "role", "rationale", "waived_finding_type"] {
        // Conditional block: If the field is empty - Purpose: Name the missing field
        if data_model_text(request, field).is_empty() {
            // Return the failure - Purpose: Refuse the waiver
            return fail("a waiver needs a reviewer, a role, a rationale, and a waived_finding_type", field);
        }
    }
    // Conditional block: If the finding type is not waivable - Purpose: Tamper evidence is never waivable
    if !WAIVER_WAIVABLE_TYPES.contains(&data_model_text(request, "waived_finding_type")) {
        // Return the failure - Purpose: Refuse the waiver
        return fail("this finding type cannot be waived", data_model_text(request, "waived_finding_type"));
    }
    // Create the expiry seconds and the limits - Purpose: Check the expiry window
    let (expiry, now_seconds) = (clock_source_parse_timestamp(data_model_text(request, "expires_at")), clock_source_parse_timestamp(now));
    // Create the latest allowed expiry - Purpose: Limit how long a waiver may last
    let latest = clock_source_add_days(now, maximum_days).and_then(|text| clock_source_parse_timestamp(&text));
    // Conditional block: If the expiry is missing, not later than now, or too far away - Purpose: Waivers are time-limited
    if expiry.is_none() || expiry <= now_seconds || expiry > latest {
        // Return the failure - Purpose: Refuse the waiver
        return fail("a waiver must expire after now and within maximum_waiver_days", "expires_at");
    }
    // Return success - Purpose: The waiver may be recorded
    Ok(())
}
