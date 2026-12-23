// Import the ordered collections - Purpose: Hold parsed options and flags
use std::collections::{BTreeMap, BTreeSet};
// Import the clock types - Purpose: Choose the real or the fixed clock
use crate::clock_source::{clock_source_parse_timestamp, Clock, FixedClock, SystemClock};
// Import the configuration - Purpose: Merge flags, environment, and file settings
use crate::configuration::{configuration_resolve, Configuration};
// Import the error types - Purpose: Report failures with exit codes
use crate::error_model::{error_model_exit_code, error_model_invalid_input, error_model_new, error_model_to_response, ErrorKind, LedgerError, LedgerResult};
// Import the handlers - Purpose: Run each command
use crate::command_handlers::{command_handlers_create_checkpoint, command_handlers_initialize, command_handlers_record, command_handlers_record_signoff, command_handlers_record_skew, CommandOutcome};
// Import the read handlers - Purpose: Run each read-only command
use crate::command_handlers_read::{command_handlers_read_audit, command_handlers_read_correlate, command_handlers_read_export_bundle, command_handlers_read_query, command_handlers_read_show_schema, command_handlers_read_verify_bundle, command_handlers_read_verify_chain};
// Import the store opener - Purpose: Open the ledger for commands that need it
use crate::ledger_store::{ledger_store_open, LedgerStore};
// Import the renderer - Purpose: Print errors as JSON when asked
use crate::report_rendering::report_rendering_json;

// Define the output sink interface - Purpose: Let tests replace the console with a recording fake
pub trait OutputSink {
    // Declare writing to standard output - Purpose: Print results
    fn command_line_write_standard(&mut self, text: &str);
    // Declare writing to standard error - Purpose: Print short error messages
    fn command_line_write_error(&mut self, text: &str);
}

// Define the console sink structure - Purpose: Print to the real console
pub struct ConsoleSink;

// Implement the sink for the console - Purpose: Make the real program print
impl OutputSink for ConsoleSink {
    // Define writing to standard output - Purpose: Print results without adding anything
    fn command_line_write_standard(&mut self, text: &str) {
        // Write the text and ignore a closed pipe - Purpose: Never print a stack trace when the reader goes away
        let _ = std::io::Write::write_all(&mut std::io::stdout(), text.as_bytes());
    }
    // Define writing to standard error - Purpose: Print error messages
    fn command_line_write_error(&mut self, text: &str) {
        // Write the text to standard error and ignore failures - Purpose: Keep errors out of the result stream without panicking
        let _ = std::io::Write::write_all(&mut std::io::stderr(), text.as_bytes());
    }
}

// Define the parsed arguments structure - Purpose: Hold what the person typed in an easy form
pub struct ParsedArguments {
    // Field holding the command word - Purpose: Choose the handler
    pub command: String,
    // Field holding words that are not flags - Purpose: Carry the schema name for show_schema
    pub positionals: Vec<String>,
    // Field holding flags that take a value - Purpose: Look up settings by name
    pub options: BTreeMap<String, String>,
    // Field holding flags without a value - Purpose: Look up switches by name
    pub flags: BTreeSet<String>,
}

// Define a function called command_line_allowed with parameter command - Purpose: List the value flags and switches each command accepts
fn command_line_allowed(command: &str) -> Option<(Vec<&'static str>, Vec<&'static str>)> {
    // Conditional block: Match on the command - Purpose: Give each command its own flag list
    match command {
        // Arm for initialize - Purpose: Its flags
        "initialize" => Some((vec!["minimum-retention-days"], vec!["require-write-once"])),
        // Arm for record - Purpose: Its flags
        "record" => Some((vec!["feature-manifest", "stats", "commit-hash", "artifact-location", "producer-job", "consumer-model-identifier", "policy", "openlineage-events", "dbt-artifacts"], vec!["is-backfill", "force-new-entry"])),
        // Arm for record_skew - Purpose: Its flags
        "record_skew" => Some((vec!["feature", "feature-version", "stats", "window-start", "window-end", "policy"], vec!["is-backfill"])),
        // Arm for record_signoff - Purpose: Its flags
        "record_signoff" => Some((vec!["model-identifier", "entry-identifier", "reviewer", "role", "scope", "rationale", "expires-at", "waived-finding-type", "signing-key", "policy"], vec![])),
        // Arm for query - Purpose: Its flags
        "query" => Some((vec!["feature", "version", "since", "until", "format"], vec!["include-backfill"])),
        // Arm for correlate - Purpose: Its flags
        "correlate" => Some((vec!["model-identifier", "regressed-at", "lookback-days", "format", "policy"], vec![])),
        // Arm for audit - Purpose: Its flags
        "audit" => Some((vec!["model-identifier", "inputs", "required-scope", "policy", "format"], vec!["require-signoff"])),
        // Arm for verify_chain - Purpose: It takes no extra flags
        "verify_chain" => Some((vec![], vec![])),
        // Arm for create_checkpoint - Purpose: Its flags
        "create_checkpoint" => Some((vec!["signing-key"], vec![])),
        // Arm for export_bundle - Purpose: Its flags
        "export_bundle" => Some((vec!["out", "since", "until", "feature", "model-identifier", "format"], vec![])),
        // Arm for verify_bundle - Purpose: Its flags
        "verify_bundle" => Some((vec!["bundle", "public-key"], vec![])),
        // Arm for show_schema - Purpose: It takes a schema name
        "show_schema" => Some((vec![], vec![])),
        // Arm for the commands that are not built - Purpose: Accept their flags so the refusal is clear
        "publish_views" | "serve" => Some((vec!["target", "listen-address", "tls-certificate"], vec![])),
        // Arm for anything else - Purpose: Unknown command
        _ => None,
    }
}

// Define a function called command_line_parse with parameter arguments - Purpose: Turn the words typed into a parsed structure, refusing unknown flags
pub fn command_line_parse(arguments: &[String]) -> LedgerResult<ParsedArguments> {
    // Create the command word - Purpose: The first word names the command
    let command = arguments.first().cloned().unwrap_or_default();
    // Create the allowed flag lists - Purpose: Refuse typos instead of ignoring them
    let (values, switches) = command_line_allowed(&command).ok_or_else(|| error_model_invalid_input("unknown command; commands are initialize, record, record_skew, record_signoff, query, correlate, audit, verify_chain, create_checkpoint, export_bundle, verify_bundle, show_schema", &command))?;
    // Create the parsed structure - Purpose: Fill it from the words
    let mut parsed = ParsedArguments { command: command.clone(), positionals: Vec::new(), options: BTreeMap::new(), flags: BTreeSet::new() };
    // Create a position counter - Purpose: Walk the words
    let mut position = 1;
    // Loop block: While words remain - Purpose: Read each word
    while position < arguments.len() {
        // Create the word - Purpose: Inspect it
        let word = &arguments[position];
        // Conditional block: If the word is a flag - Purpose: Read its name and maybe its value
        if let Some(name) = word.strip_prefix("--") {
            // Conditional block: If it is a switch - Purpose: Switches take no value
            if switches.contains(&name) {
                // Remember the switch - Purpose: Record that it was given
                parsed.flags.insert(name.to_string());
            // Conditional block: Otherwise if it is a value flag - Purpose: Read the next word as its value
            } else if values.contains(&name) || ["ledger", "output-format", "configuration", "as-of", "recorded-by"].contains(&name) {
                // Create the value word - Purpose: The value must follow
                let value = arguments.get(position + 1).ok_or_else(|| error_model_invalid_input("this flag needs a value", name))?;
                // Remember the option - Purpose: Record its value
                parsed.options.insert(name.to_string(), value.clone());
                // Advance past the value - Purpose: Do not read it as a flag
                position += 1;
            // Conditional block: Otherwise - Purpose: The flag is not allowed for this command
            } else {
                // Return an invalid input error - Purpose: Fail closed on typos
                return Err(error_model_invalid_input("this command does not accept that flag", name));
            }
        // Conditional block: Otherwise - Purpose: A plain word is a positional
        } else {
            // Remember the positional - Purpose: Carry the schema name
            parsed.positionals.push(word.clone());
        }
        // Advance to the next word - Purpose: Keep walking
        position += 1;
    }
    // Return the parsed arguments - Purpose: Hand back the structure
    Ok(parsed)
}

// Define a function called command_line_option with parameters parsed and name - Purpose: Read an option value
pub fn command_line_option<'a>(parsed: &'a ParsedArguments, name: &str) -> Option<&'a str> {
    // Return the value if given - Purpose: One place for option lookups
    parsed.options.get(name).map(|value| value.as_str())
}

// Define a function called command_line_required with parameters parsed and name - Purpose: Read an option that must be present
pub fn command_line_required<'a>(parsed: &'a ParsedArguments, name: &str) -> LedgerResult<&'a str> {
    // Return the value or an invalid input error - Purpose: Say which flag is missing
    command_line_option(parsed, name).ok_or_else(|| error_model_invalid_input("a required flag is missing", name))
}

// Define a function called command_line_dispatch with parameters parsed, configuration, store, and clock - Purpose: Run the handler that matches the command
fn command_line_dispatch(parsed: &ParsedArguments, configuration: &Configuration, store: &dyn LedgerStore, now: &str) -> LedgerResult<CommandOutcome> {
    // Conditional block: Match on the command - Purpose: Call the right handler
    match parsed.command.as_str() {
        // Arm for record - Purpose: Append entries and baselines
        "record" => command_handlers_record(parsed, configuration, store, now),
        // Arm for record_skew - Purpose: Append monitoring records
        "record_skew" => command_handlers_record_skew(parsed, configuration, store, now),
        // Arm for record_signoff - Purpose: Append a signoff
        "record_signoff" => command_handlers_record_signoff(parsed, configuration, store, now),
        // Arm for create_checkpoint - Purpose: Append a checkpoint
        "create_checkpoint" => command_handlers_create_checkpoint(parsed, configuration, store, now),
        // Arm for query - Purpose: Print a feature history
        "query" => command_handlers_read_query(parsed, configuration, store),
        // Arm for correlate - Purpose: Print a correlation report
        "correlate" => command_handlers_read_correlate(parsed, configuration, store),
        // Arm for audit - Purpose: Run the gate
        "audit" => command_handlers_read_audit(parsed, configuration, store, now),
        // Arm for verify_chain - Purpose: Verify every chain
        "verify_chain" => command_handlers_read_verify_chain(configuration, store),
        // Arm for export_bundle - Purpose: Write a bundle
        "export_bundle" => command_handlers_read_export_bundle(parsed, configuration, store),
        // Arm for anything else - Purpose: Cannot happen because parsing checked the command
        _ => Err(error_model_new(ErrorKind::InternalError, "no handler for this command", &parsed.command)),
    }
}

// Define a function called command_line_report_error with parameters error and sink - Purpose: Print a short error message and return the exit code
fn command_line_report_error(error: &LedgerError, sink: &mut dyn OutputSink) -> i32 {
    // Print the message - Purpose: Tell the person what went wrong, with no stack trace and no secret
    sink.command_line_write_error(&format!("error: {}: {} ({})\n", crate::error_model::error_model_code(error.kind), error.message, error.detail));
    // Conditional block: If the environment asks for JSON errors - Purpose: Support programs that read the error_response
    if std::env::var("FEATURE_LINEAGE_SKEW_LEDGER_JSON_ERRORS").is_ok() {
        // Print the response body - Purpose: Give the error_response document
        sink.command_line_write_error(&(report_rendering_json(&error_model_to_response(error), false) + "\n"));
    }
    // Return the exit code - Purpose: Tell the shell how it ended
    error_model_exit_code(error.kind)
}

// Define a function called command_line_execute with parameters arguments and sink - Purpose: Run one command and return its outcome or an error
fn command_line_execute(arguments: &[String]) -> LedgerResult<CommandOutcome> {
    // Create the parsed arguments - Purpose: Read the command and its flags
    let parsed = command_line_parse(arguments)?;
    // Create the configuration - Purpose: Merge flags, environment, and file
    let configuration = configuration_resolve(&parsed.options)?;
    // Conditional block: If the command needs no ledger - Purpose: Run schema and bundle commands directly
    if ["show_schema", "verify_bundle"].contains(&parsed.command.as_str()) {
        // Return the matching handler result - Purpose: These work without a ledger
        return if parsed.command == "show_schema" { command_handlers_read_show_schema(&parsed) } else { command_handlers_read_verify_bundle(&parsed, &configuration) };
    }
    // Conditional block: If the command is not built - Purpose: Say so honestly
    if ["serve", "publish_views"].contains(&parsed.command.as_str()) {
        // Return a configuration error - Purpose: Exit code two with a plain message
        return Err(error_model_new(ErrorKind::ConfigurationError, "this command is not built in version 0.1.0", &parsed.command));
    }
    // Create the location - Purpose: Every other command needs a ledger
    let location = configuration.ledger.clone().ok_or_else(|| error_model_new(ErrorKind::ConfigurationError, "no ledger location: use --ledger or FEATURE_LINEAGE_SKEW_LEDGER_LOCATION", "ledger"))?;
    // Create the clock - Purpose: Use the fixed time when given, else the real clock
    let clock: Box<dyn Clock> = match &configuration.as_of {
        // Arm for a fixed time - Purpose: Check it first, then use it
        Some(text) if clock_source_parse_timestamp(text).is_some() => Box::new(FixedClock { text: text.clone() }),
        // Arm for a bad fixed time - Purpose: Refuse it
        Some(text) => return Err(error_model_invalid_input("as-of must be in the form YYYY-MM-DDTHH:MM:SSZ", text)),
        // Arm for no fixed time - Purpose: Use the real clock
        None => Box::new(SystemClock),
    };
    // Conditional block: If the command is initialize - Purpose: Create the ledger instead of opening an existing one
    if parsed.command == "initialize" {
        // Return the initialize result - Purpose: Initialize creates the folder and metadata
        return command_handlers_initialize(&parsed, &configuration, &location, &clock.clock_source_now_text());
    }
    // Create the store - Purpose: Open the existing ledger
    let store = ledger_store_open(&location, false)?;
    // Return the dispatch result - Purpose: Run the command
    command_line_dispatch(&parsed, &configuration, store.as_ref(), &clock.clock_source_now_text())
}

// Define a function called command_line_run with parameters arguments and sink - Purpose: Run the whole program and return its exit code
pub fn command_line_run(arguments: &[String], sink: &mut dyn OutputSink) -> i32 {
    // Conditional block: Match on the outcome - Purpose: Print the result or the error
    match command_line_execute(arguments) {
        // Arm for success or a failed gate - Purpose: Print the output and return its exit code
        Ok(outcome) => {
            // Print the output - Purpose: Show the result
            sink.command_line_write_standard(&outcome.output);
            // Return the exit code - Purpose: Zero or one
            outcome.exit_code
        }
        // Arm for an error - Purpose: Print the short message
        Err(error) => command_line_report_error(&error, sink),
    }
}
