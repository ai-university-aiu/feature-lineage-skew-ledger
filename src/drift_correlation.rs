// Import the JSON value type and macro - Purpose: Build the correlation report
use serde_json::{json, Value};
// Import the clock helpers - Purpose: Compute the lookback window
use crate::clock_source::{clock_source_add_days, clock_source_parse_timestamp};
// Import the record helpers - Purpose: Read fields
use crate::data_model::{data_model_flag, data_model_text, Family};
// Import the error types - Purpose: Report bad input
use crate::error_model::{error_model_invalid_input, LedgerResult};
// Import the store interface - Purpose: Read entries and skew records
use crate::ledger_store::LedgerStore;

// Define a constant for the caution text - Purpose: Every report says the list holds candidates and not proven causes
pub const DRIFT_CORRELATION_CAUTION: &str = "These transitions are candidates that happened before the regression. They are not proven causes.";

// Define the candidate tuple alias - Purpose: Carry sort keys beside the candidate document
type DriftCandidate = (bool, u64, i64, String, Value);

// Define a function called drift_correlation_chain_candidates with the chain facts - Purpose: Build the candidates of one feature chain inside the window
fn drift_correlation_chain_candidates(entries: &[Value], skews: &[Value], key: &str, start: i64, end: i64) -> Vec<DriftCandidate> {
    // Create a list called candidates - Purpose: Collect the transitions
    let mut candidates: Vec<DriftCandidate> = Vec::new();
    // Loop block: For each pair of neighboring entries - Purpose: Each pair is one transition
    for pair in entries.windows(2) {
        // Create the earlier and later entries - Purpose: Compare them
        let (earlier, later) = (&pair[0], &pair[1]);
        // Create the later time - Purpose: Place the transition in the window
        let time = clock_source_parse_timestamp(data_model_text(later, "recorded_at")).unwrap_or(0);
        // Conditional block: If the later entry is a backfill or outside the window - Purpose: Only live recent changes are candidates
        if data_model_flag(later, "is_backfill") || time < start || time > end {
            // Skip to the next pair - Purpose: Ignore it
            continue;
        }
        // Create the breach count - Purpose: Count live breaches of the later entry in the window
        let breaches = skews.iter().filter(|skew| data_model_text(skew, "entry_identifier") == data_model_text(later, "entry_identifier") && data_model_text(skew, "verdict") == "breach" && !data_model_flag(skew, "is_backfill") && clock_source_parse_timestamp(data_model_text(skew, "recorded_at")).map(|moment| moment >= start && moment <= end).unwrap_or(false)).count() as u64;
        // Create whether the transform hash changed - Purpose: The strongest sign
        let changed = data_model_text(earlier, "transform_hash") != data_model_text(later, "transform_hash");
        // Add the candidate - Purpose: Keep it for ranking
        candidates.push((changed, breaches, time, key.to_string(), json!({"feature_identifier": key, "from_version": data_model_text(earlier, "feature_version"), "to_version": data_model_text(later, "feature_version"), "from_entry_identifier": data_model_text(earlier, "entry_identifier"), "to_entry_identifier": data_model_text(later, "entry_identifier"), "commit_hash": later.get("commit_hash"), "transform_hash_changed": changed, "breach_count": breaches, "recorded_at": data_model_text(later, "recorded_at")})));
    }
    // Return the candidates - Purpose: Hand back the list
    candidates
}

// Define a function called drift_correlation_correlate with parameters store, model, regressed_at, and lookback_days - Purpose: Rank feature version transitions that came just before a regression
pub fn drift_correlation_correlate(store: &dyn LedgerStore, model: &str, regressed_at: &str, lookback_days: i64) -> LedgerResult<Value> {
    // Create the regression and window start seconds - Purpose: Define the lookback window
    let (end, start) = (clock_source_parse_timestamp(regressed_at), clock_source_add_days(regressed_at, -lookback_days).and_then(|text| clock_source_parse_timestamp(&text)));
    // Conditional block: If the time is invalid - Purpose: Refuse unusable input
    if end.is_none() || start.is_none() {
        // Return an invalid input error - Purpose: Name the field
        return Err(error_model_invalid_input("regressed_at must be in the form YYYY-MM-DDTHH:MM:SSZ", "regressed_at"));
    }
    // Create a list called candidates - Purpose: Collect the transitions
    let mut candidates: Vec<DriftCandidate> = Vec::new();
    // Loop block: For each chain - Purpose: Look at entry chains of the model
    for (family, key) in store.ledger_store_list_chains()? {
        // Create the entries of the chain - Purpose: Walk neighboring pairs
        let entries: Vec<Value> = store.ledger_store_read_chain(Family::LedgerEntry, &key)?.into_iter().filter(|entry| entry.is_object()).collect();
        // Conditional block: If the chain is not an entry chain of this model - Purpose: Only the model's features count
        if family != Family::LedgerEntry || entries.last().map(|entry| data_model_text(entry, "consumer_model_identifier") != model).unwrap_or(true) {
            // Skip to the next chain - Purpose: Ignore it
            continue;
        }
        // Add the chain candidates - Purpose: Include them
        candidates.extend(drift_correlation_chain_candidates(&entries, &store.ledger_store_read_chain(Family::SkewRecord, &key)?, &key, start.unwrap_or(0), end.unwrap_or(0)));
    }
    // Sort by changed transform hash, breaches, recency, then feature name - Purpose: Apply the fixed ranking rule
    candidates.sort_by(|left, right| right.0.cmp(&left.0).then(right.1.cmp(&left.1)).then(right.2.cmp(&left.2)).then(left.3.cmp(&right.3)));
    // Create the ranked list - Purpose: Add a rank to each candidate
    let ranked: Vec<Value> = candidates.into_iter().enumerate().map(|(position, (_, _, _, _, mut candidate))| { candidate["rank"] = json!(position + 1); candidate }).collect();
    // Return the report - Purpose: Give candidates with the caution text
    Ok(json!({"model_identifier": model, "regressed_at": regressed_at, "lookback_days": lookback_days, "candidates": ranked, "caution": DRIFT_CORRELATION_CAUTION}))
}
