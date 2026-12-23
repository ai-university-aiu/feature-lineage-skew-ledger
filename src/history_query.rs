// Import the JSON value type and macro - Purpose: Build the history response
use serde_json::{json, Value};
// Import the clock helper - Purpose: Filter by time
use crate::clock_source::clock_source_parse_timestamp;
// Import the record helpers - Purpose: Read fields
use crate::data_model::{data_model_flag, data_model_text, Family};
// Import the error type - Purpose: Report failures
use crate::error_model::LedgerResult;
// Import the store interface - Purpose: Read records
use crate::ledger_store::LedgerStore;

// Define the filters structure - Purpose: Carry the query options
pub struct HistoryFilters {
    // Field for an exact version - Purpose: Narrow to one version
    pub version: Option<String>,
    // Field for the earliest time - Purpose: Narrow by time
    pub since: Option<String>,
    // Field for the latest time - Purpose: Narrow by time
    pub until: Option<String>,
    // Field for including backfills - Purpose: Backfills are hidden by default
    pub include_backfill: bool,
}

// Define a function called history_query_query_feature with parameters store, feature, and filters - Purpose: Return the ordered history of a feature with its skew summary
pub fn history_query_query_feature(store: &dyn LedgerStore, feature: &str, filters: &HistoryFilters) -> LedgerResult<Value> {
    // Create the time limits - Purpose: Compare record times as numbers
    let (since, until) = (filters.since.as_deref().and_then(clock_source_parse_timestamp), filters.until.as_deref().and_then(clock_source_parse_timestamp));
    // Create the skew records - Purpose: Summarize them per entry
    let skews: Vec<Value> = store.ledger_store_read_chain(Family::SkewRecord, feature)?.into_iter().filter(|skew| skew.is_object() && (filters.include_backfill || !data_model_flag(skew, "is_backfill"))).collect();
    // Create a list called items - Purpose: Collect the summarized entries
    let mut items: Vec<Value> = Vec::new();
    // Loop block: For each entry - Purpose: Filter it and summarize it
    for entry in store.ledger_store_read_chain(Family::LedgerEntry, feature)?.into_iter().filter(|entry| entry.is_object()) {
        // Create the entry time - Purpose: Apply the time filters
        let time = clock_source_parse_timestamp(data_model_text(&entry, "recorded_at")).unwrap_or(0);
        // Conditional block: If the entry is filtered out - Purpose: Respect version, time, and backfill filters
        if (data_model_flag(&entry, "is_backfill") && !filters.include_backfill) || since.map(|limit| time < limit).unwrap_or(false) || until.map(|limit| time > limit).unwrap_or(false) || filters.version.as_deref().map(|version| version != data_model_text(&entry, "feature_version")).unwrap_or(false) {
            // Skip to the next entry - Purpose: Leave it out
            continue;
        }
        // Create the entry skew records - Purpose: Summarize them
        let own: Vec<&Value> = skews.iter().filter(|skew| data_model_text(skew, "entry_identifier") == data_model_text(&entry, "entry_identifier")).collect();
        // Create the monitoring records - Purpose: Count them
        let monitoring: Vec<&&Value> = own.iter().filter(|skew| data_model_text(skew, "record_kind") == "monitoring").collect();
        // Add the item - Purpose: Include the entry with its summary
        items.push(json!({"entry": entry, "summary": {"baseline_record": own.iter().find(|skew| data_model_text(skew, "record_kind") == "baseline"), "monitoring_count": monitoring.len(), "breach_count": own.iter().filter(|skew| data_model_text(skew, "verdict") == "breach").count(), "latest_verdict": own.last().map(|skew| data_model_text(skew, "verdict"))}}));
    }
    // Return the response - Purpose: Give the ordered history
    Ok(json!({"feature_identifier": feature, "include_backfill": filters.include_backfill, "entries": items}))
}
