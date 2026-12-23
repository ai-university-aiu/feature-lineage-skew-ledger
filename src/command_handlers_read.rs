// Import the JSON value type and macro - Purpose: Build outputs
use serde_json::Value;
// Import the audit gate - Purpose: Run the Audit Completeness Gate
use crate::audit_gate::audit_gate_audit_model;
// Import the bundle functions - Purpose: Export and verify bundles
use crate::audit_bundle::{audit_bundle_export, BundleFilters};
// Import the bundle verifier - Purpose: Verify bundles offline
use crate::audit_bundle_verification::audit_bundle_verify;
// Import the policy helpers - Purpose: Load the policy and read its numbers
use crate::audit_policy::{audit_policy_load, audit_policy_number, audit_policy_required_scopes};
// Import the command line helpers - Purpose: Read flags
use crate::command_line::{command_line_option, command_line_required, ParsedArguments};
// Import the handler helpers - Purpose: Build outcomes
use crate::command_handlers::{command_handlers_outcome, CommandOutcome};
// Import the configuration - Purpose: Know the output style
use crate::configuration::Configuration;
// Import the correlation function - Purpose: Rank candidates
use crate::drift_correlation::drift_correlation_correlate;
// Import the error types - Purpose: Report failures
use crate::error_model::{error_model_invalid_input, LedgerResult};
// Import the history function - Purpose: Query histories
use crate::history_query::{history_query_query_feature, HistoryFilters};
// Import the reader - Purpose: Read the inputs file
use crate::input_readers::input_readers_read_json_file;
// Import the store interface - Purpose: Read the ledger
use crate::ledger_store::LedgerStore;
// Import the verification function - Purpose: Verify every chain
use crate::ledger_verification::ledger_verification_verify_all;
// Import the renderers - Purpose: Write each output format
use crate::report_rendering::{report_rendering_audit_table, report_rendering_correlation_csv, report_rendering_correlation_table, report_rendering_history_csv, report_rendering_history_dot, report_rendering_history_table, report_rendering_render_sarif};
// Import the schema publisher - Purpose: Print schemas
use crate::schema_publication::schema_publication_get;

// Define a function called command_handlers_read_text_outcome with parameter text - Purpose: Wrap plain text output as an outcome with exit code zero
fn command_handlers_read_text_outcome(text: String) -> CommandOutcome {
    // Return the outcome - Purpose: Print the text as is
    CommandOutcome { output: text, exit_code: 0 }
}

// Define a function called command_handlers_read_query with parameters parsed, configuration, and store - Purpose: Print the history of a feature
pub fn command_handlers_read_query(parsed: &ParsedArguments, configuration: &Configuration, store: &dyn LedgerStore) -> LedgerResult<CommandOutcome> {
    // Create the filters - Purpose: Read the query options
    let filters = HistoryFilters { version: command_line_option(parsed, "version").map(|text| text.to_string()), since: command_line_option(parsed, "since").map(|text| text.to_string()), until: command_line_option(parsed, "until").map(|text| text.to_string()), include_backfill: parsed.flags.contains("include-backfill") };
    // Create the history - Purpose: Run the query
    let history = history_query_query_feature(store, command_line_required(parsed, "feature")?, &filters)?;
    // Conditional block: Match on the format - Purpose: Render the chosen format
    match command_line_option(parsed, "format").unwrap_or("json") {
        // Arm for JSON - Purpose: Print the document
        "json" => Ok(command_handlers_outcome(&history, configuration, 0)),
        // Arm for table - Purpose: Print plain lines
        "table" => Ok(command_handlers_read_text_outcome(report_rendering_history_table(&history))),
        // Arm for CSV - Purpose: Print the open table format
        "csv" => Ok(command_handlers_read_text_outcome(report_rendering_history_csv(&history))),
        // Arm for DOT - Purpose: Print the lineage graph
        "dot" => Ok(command_handlers_read_text_outcome(report_rendering_history_dot(&history))),
        // Arm for anything else - Purpose: Refuse unknown formats
        other => Err(error_model_invalid_input("the format must be table, json, csv, or dot", other)),
    }
}

// Define a function called command_handlers_read_correlate with parameters parsed, configuration, and store - Purpose: Print a correlation report
pub fn command_handlers_read_correlate(parsed: &ParsedArguments, configuration: &Configuration, store: &dyn LedgerStore) -> LedgerResult<CommandOutcome> {
    // Create the policy - Purpose: Supply the default lookback
    let policy = audit_policy_load(command_line_option(parsed, "policy"))?;
    // Create the lookback days - Purpose: Read the flag or use the policy default
    let days = command_line_option(parsed, "lookback-days").map(|text| text.parse::<i64>().map_err(|_| error_model_invalid_input("lookback-days must be a whole number", "lookback-days"))).transpose()?.unwrap_or_else(|| audit_policy_number(&policy, "lookback_days_default", 30));
    // Create the report - Purpose: Rank the candidates
    let report = drift_correlation_correlate(store, command_line_required(parsed, "model-identifier")?, command_line_required(parsed, "regressed-at")?, days)?;
    // Conditional block: Match on the format - Purpose: Render the chosen format
    match command_line_option(parsed, "format").unwrap_or("json") {
        // Arm for JSON - Purpose: Print the document
        "json" => Ok(command_handlers_outcome(&report, configuration, 0)),
        // Arm for table - Purpose: Print plain lines
        "table" => Ok(command_handlers_read_text_outcome(report_rendering_correlation_table(&report))),
        // Arm for CSV - Purpose: Print the open table format
        "csv" => Ok(command_handlers_read_text_outcome(report_rendering_correlation_csv(&report))),
        // Arm for anything else - Purpose: Refuse unknown formats
        other => Err(error_model_invalid_input("the format must be table, json, or csv", other)),
    }
}

// Define a function called command_handlers_read_audit with parameters parsed, configuration, store, and now - Purpose: Run the gate and exit zero to allow or one to block
pub fn command_handlers_read_audit(parsed: &ParsedArguments, configuration: &Configuration, store: &dyn LedgerStore, now: &str) -> LedgerResult<CommandOutcome> {
    // Create the policy - Purpose: Supply scopes and signature rules
    let policy = audit_policy_load(command_line_option(parsed, "policy"))?;
    // Create the inputs file - Purpose: Pin versions when given
    let inputs: Option<Value> = command_line_option(parsed, "inputs").map(input_readers_read_json_file).transpose()?;
    // Create the required scopes - Purpose: Use the flag or the policy
    let scopes: Vec<String> = command_line_option(parsed, "required-scope").map(|text| text.split(',').map(|part| part.trim().to_string()).collect()).unwrap_or_else(|| audit_policy_required_scopes(&policy));
    // Create the report - Purpose: Run the gate
    let report = audit_gate_audit_model(store, command_line_required(parsed, "model-identifier")?, inputs.as_ref(), &policy, parsed.flags.contains("require-signoff") || command_line_option(parsed, "required-scope").is_some(), &scopes, now)?;
    // Create the exit code - Purpose: Zero to allow, one to block
    let exit_code = if report["verdict"] == "block" { 1 } else { 0 };
    // Conditional block: Match on the format - Purpose: Render the chosen format
    match command_line_option(parsed, "format").unwrap_or("json") {
        // Arm for JSON - Purpose: Print the document
        "json" => Ok(command_handlers_outcome(&report, configuration, exit_code)),
        // Arm for table - Purpose: Print plain lines
        "table" => Ok(CommandOutcome { output: report_rendering_audit_table(&report), exit_code }),
        // Arm for SARIF - Purpose: Print the open findings format
        "sarif" => Ok(command_handlers_outcome(&report_rendering_render_sarif(&report), configuration, exit_code)),
        // Arm for anything else - Purpose: Refuse unknown formats
        other => Err(error_model_invalid_input("the format must be table, json, or sarif", other)),
    }
}

// Define a function called command_handlers_read_verify_chain with parameters configuration and store - Purpose: Verify every chain and the latest checkpoint
pub fn command_handlers_read_verify_chain(configuration: &Configuration, store: &dyn LedgerStore) -> LedgerResult<CommandOutcome> {
    // Create the report - Purpose: Walk everything
    let report = ledger_verification_verify_all(store)?;
    // Return the outcome - Purpose: Exit one when anything is wrong
    Ok(command_handlers_outcome(&report, configuration, if report["verdict"] == "pass" { 0 } else { 1 }))
}

// Define a function called command_handlers_read_export_bundle with parameters parsed, configuration, and store - Purpose: Write a compliance bundle
pub fn command_handlers_read_export_bundle(parsed: &ParsedArguments, configuration: &Configuration, store: &dyn LedgerStore) -> LedgerResult<CommandOutcome> {
    // Create the filters - Purpose: Read the export options
    let filters = BundleFilters { since: command_line_option(parsed, "since").map(|text| text.to_string()), until: command_line_option(parsed, "until").map(|text| text.to_string()), feature: command_line_option(parsed, "feature").map(|text| text.to_string()), model: command_line_option(parsed, "model-identifier").map(|text| text.to_string()), format: command_line_option(parsed, "format").unwrap_or("json").to_string() };
    // Return the outcome - Purpose: Print the manifest
    Ok(command_handlers_outcome(&audit_bundle_export(store, command_line_required(parsed, "out")?, &filters)?, configuration, 0))
}

// Define a function called command_handlers_read_verify_bundle with parameters parsed and configuration - Purpose: Verify a bundle without the ledger
pub fn command_handlers_read_verify_bundle(parsed: &ParsedArguments, configuration: &Configuration) -> LedgerResult<CommandOutcome> {
    // Create the public key text - Purpose: Accept a hexadecimal key or a file holding one
    let key = command_line_option(parsed, "public-key").map(|text| std::fs::read_to_string(text).map(|content| content.trim().to_string()).unwrap_or_else(|_| text.trim().to_string()));
    // Create the report - Purpose: Verify the bundle
    let report = audit_bundle_verify(command_line_required(parsed, "bundle")?, key.as_deref())?;
    // Return the outcome - Purpose: Exit one when anything is wrong
    Ok(command_handlers_outcome(&report, configuration, if report["verdict"] == "pass" { 0 } else { 1 }))
}

// Define a function called command_handlers_read_show_schema with parameter parsed - Purpose: Print one published schema
pub fn command_handlers_read_show_schema(parsed: &ParsedArguments) -> LedgerResult<CommandOutcome> {
    // Create the name - Purpose: Read the schema name
    let name = parsed.positionals.first().cloned().unwrap_or_default();
    // Return the schema text - Purpose: Exit code two comes from an unknown name
    Ok(command_handlers_read_text_outcome(schema_publication_get(&name)?))
}
