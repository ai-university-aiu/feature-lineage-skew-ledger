// Import the JSON value type and macro - Purpose: Read documents and build the SARIF document
use serde_json::{json, Value};
// Import the canonical text maker - Purpose: Write nested cells and JSON output reproducibly
use crate::canonical_json::canonical_json_serialize;
// Import the record helpers - Purpose: Read fields
use crate::data_model::data_model_text;

// Define a function called report_rendering_json with parameters value and pretty - Purpose: Write a value as canonical JSON or as indented JSON
pub fn report_rendering_json(value: &Value, pretty: bool) -> String {
    // Return the pretty or canonical text - Purpose: Both have sorted keys, so both are deterministic
    if pretty { serde_json::to_string_pretty(value).unwrap_or_default() } else { canonical_json_serialize(value) }
}

// Define a function called report_rendering_cell with parameter value - Purpose: Turn a JSON value into the text of one table or CSV cell
pub fn report_rendering_cell(value: &Value) -> String {
    // Conditional block: Match on the kind of value - Purpose: Show text plainly and everything else canonically
    match value {
        // Arm for null - Purpose: Show an empty cell
        Value::Null => String::new(),
        // Arm for text - Purpose: Show the text itself
        Value::String(text) => text.clone(),
        // Arm for everything else - Purpose: Show the canonical form
        other => canonical_json_serialize(other),
    }
}

// Define a function called report_rendering_csv_line with parameter cells - Purpose: Join cells into one CSV line with quoting
pub fn report_rendering_csv_line(cells: &[String]) -> String {
    // Return the quoted cells joined by commas - Purpose: Follow the CSV quoting rules
    cells.iter().map(|cell| if cell.contains(',') || cell.contains('"') || cell.contains('\n') { format!("\"{}\"", cell.replace('"', "\"\"")) } else { cell.clone() }).collect::<Vec<String>>().join(",")
}

// Define a function called report_rendering_records_csv with parameters records and columns - Purpose: Write records as CSV with a fixed column order
pub fn report_rendering_records_csv(records: &[Value], columns: &[&str]) -> String {
    // Create a list called lines starting with the header - Purpose: Name the columns
    let mut lines: Vec<String> = vec![report_rendering_csv_line(&columns.iter().map(|column| column.to_string()).collect::<Vec<String>>())];
    // Loop block: For each record - Purpose: Write one line each
    for record in records {
        // Add the line - Purpose: Include the record
        lines.push(report_rendering_csv_line(&columns.iter().map(|column| report_rendering_cell(record.get(*column).unwrap_or(&Value::Null))).collect::<Vec<String>>()));
    }
    // Return the lines joined with a trailing newline - Purpose: Give a complete CSV file
    lines.join("\n") + "\n"
}

// Define a function called report_rendering_audit_table with parameter report - Purpose: Write an audit report as plain text lines
pub fn report_rendering_audit_table(report: &Value) -> String {
    // Create a list called lines - Purpose: Collect the lines
    let mut lines: Vec<String> = vec![format!("model: {}", data_model_text(report, "model_identifier")), format!("as_of: {}", data_model_text(report, "as_of")), format!("verdict: {}", data_model_text(report, "verdict"))];
    // Loop block: For each finding - Purpose: Write one line each
    for finding in report.get("findings").and_then(|value| value.as_array()).cloned().unwrap_or_default() {
        // Add the line - Purpose: Show severity, type, feature, and message
        lines.push(format!("{} | {} | {} | {}", data_model_text(&finding, "severity"), data_model_text(&finding, "finding_type"), data_model_text(&finding, "feature_identifier"), data_model_text(&finding, "message")));
    }
    // Return the lines joined - Purpose: Give the table text
    lines.join("\n") + "\n"
}

// Define a function called report_rendering_render_sarif with parameter report - Purpose: Write audit findings as a SARIF document
pub fn report_rendering_render_sarif(report: &Value) -> Value {
    // Create the results - Purpose: One result per finding
    let results: Vec<Value> = report.get("findings").and_then(|value| value.as_array()).cloned().unwrap_or_default().iter().map(|finding| json!({"ruleId": data_model_text(finding, "finding_type"), "level": match data_model_text(finding, "severity") { "blocker" => "error", "warning" => "warning", _ => "note" }, "message": {"text": data_model_text(finding, "message")}, "properties": {"feature_identifier": data_model_text(finding, "feature_identifier")}})).collect();
    // Return the SARIF document - Purpose: Give an open format that other tools read
    json!({"version": "2.1.0", "$schema": "https://json.schemastore.org/sarif-2.1.0.json", "runs": [{"tool": {"driver": {"name": "feature_lineage_skew_ledger", "version": "0.1.0"}}, "results": results}]})
}

// Define a function called report_rendering_history_table with parameter history - Purpose: Write a history response as plain text lines
pub fn report_rendering_history_table(history: &Value) -> String {
    // Create a list called lines - Purpose: Collect the lines
    let mut lines: Vec<String> = vec![format!("feature: {}", data_model_text(history, "feature_identifier"))];
    // Loop block: For each item - Purpose: Write one line each
    for item in history.get("entries").and_then(|value| value.as_array()).cloned().unwrap_or_default() {
        // Add the line - Purpose: Show version, time, backfill tag, breaches, and latest verdict
        lines.push(format!("{} | {} | backfill={} | breaches={} | latest={}", data_model_text(&item["entry"], "feature_version"), data_model_text(&item["entry"], "recorded_at"), item["entry"]["is_backfill"], item["summary"]["breach_count"], report_rendering_cell(&item["summary"]["latest_verdict"])));
    }
    // Return the lines joined - Purpose: Give the table text
    lines.join("\n") + "\n"
}

// Define a function called report_rendering_history_csv with parameter history - Purpose: Write a history response as CSV
pub fn report_rendering_history_csv(history: &Value) -> String {
    // Create the rows - Purpose: Flatten each item
    let rows: Vec<Value> = history.get("entries").and_then(|value| value.as_array()).cloned().unwrap_or_default().iter().map(|item| json!({"feature_identifier": item["entry"]["feature_identifier"], "feature_version": item["entry"]["feature_version"], "entry_identifier": item["entry"]["entry_identifier"], "recorded_at": item["entry"]["recorded_at"], "commit_hash": item["entry"]["commit_hash"], "transform_hash": item["entry"]["transform_hash"], "is_backfill": item["entry"]["is_backfill"], "monitoring_count": item["summary"]["monitoring_count"], "breach_count": item["summary"]["breach_count"], "latest_verdict": item["summary"]["latest_verdict"]})).collect();
    // Return the CSV - Purpose: Give the open format
    report_rendering_records_csv(&rows, &["feature_identifier", "feature_version", "entry_identifier", "recorded_at", "commit_hash", "transform_hash", "is_backfill", "monitoring_count", "breach_count", "latest_verdict"])
}

// Define a function called report_rendering_history_dot with parameter history - Purpose: Write the lineage graph as DOT with entries as nodes and chain links as arrows
pub fn report_rendering_history_dot(history: &Value) -> String {
    // Create a list called lines starting the graph - Purpose: Collect the lines
    let mut lines: Vec<String> = vec![format!("digraph \"{}\" {{", data_model_text(history, "feature_identifier").replace('"', ""))];
    // Loop block: For each item - Purpose: Write its node and its arrow
    for item in history.get("entries").and_then(|value| value.as_array()).cloned().unwrap_or_default() {
        // Add the node - Purpose: Show the version as the label
        lines.push(format!("  \"{}\" [label=\"{}\"];", data_model_text(&item["entry"], "entry_identifier"), data_model_text(&item["entry"], "feature_version")));
        // Conditional block: If the entry has a previous record - Purpose: Draw the chain link
        if !data_model_text(&item["entry"], "previous_record_identifier").is_empty() {
            // Add the arrow - Purpose: Point from the older entry to the newer one
            lines.push(format!("  \"{}\" -> \"{}\";", data_model_text(&item["entry"], "previous_record_identifier"), data_model_text(&item["entry"], "entry_identifier")));
        }
    }
    // Add the closing brace - Purpose: End the graph
    lines.push("}".to_string());
    // Return the lines joined - Purpose: Give the DOT text
    lines.join("\n") + "\n"
}

// Define a function called report_rendering_correlation_table with parameter report - Purpose: Write a correlation report as plain text lines
pub fn report_rendering_correlation_table(report: &Value) -> String {
    // Create a list called lines - Purpose: Collect the lines
    let mut lines: Vec<String> = vec![format!("model: {}", data_model_text(report, "model_identifier")), format!("caution: {}", data_model_text(report, "caution"))];
    // Loop block: For each candidate - Purpose: Write one line each
    for candidate in report.get("candidates").and_then(|value| value.as_array()).cloned().unwrap_or_default() {
        // Add the line - Purpose: Show rank, feature, versions, hash change, and breaches
        lines.push(format!("{} | {} | {} -> {} | transform_hash_changed={} | breaches={}", candidate["rank"], data_model_text(&candidate, "feature_identifier"), data_model_text(&candidate, "from_version"), data_model_text(&candidate, "to_version"), candidate["transform_hash_changed"], candidate["breach_count"]));
    }
    // Return the lines joined - Purpose: Give the table text
    lines.join("\n") + "\n"
}

// Define a function called report_rendering_correlation_csv with parameter report - Purpose: Write a correlation report as CSV
pub fn report_rendering_correlation_csv(report: &Value) -> String {
    // Return the candidates as CSV - Purpose: Give the open format
    report_rendering_records_csv(&report.get("candidates").and_then(|value| value.as_array()).cloned().unwrap_or_default(), &["rank", "feature_identifier", "from_version", "to_version", "commit_hash", "transform_hash_changed", "breach_count", "recorded_at"])
}
