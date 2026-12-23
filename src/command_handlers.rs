// Import the JSON value type and macro - Purpose: Build outputs and requests
use serde_json::{json, Value};
// Import the audit policy loader - Purpose: Load the policy file
use crate::audit_policy::audit_policy_load;
// Import the checkpoint creator - Purpose: Append checkpoints
use crate::checkpoint::checkpoint_create;
// Import the command line helpers - Purpose: Read flags
use crate::command_line::{command_line_option, command_line_required, ParsedArguments};
// Import the configuration - Purpose: Know the output style
use crate::configuration::Configuration;
// Import the hash helpers - Purpose: Hash the manifest file and name the ledger
use crate::content_addressing::{content_addressing_compute_identifier, content_addressing_hash_text};
// Import the error types - Purpose: Report failures
use crate::error_model::{error_model_invalid_input, error_model_new, error_model_storage, ErrorKind, LedgerResult};
// Import the readers - Purpose: Read manifests and statistics
use crate::input_readers::{input_readers_read_limited_text, input_readers_read_manifest, input_readers_read_statistics};
// Import the store opener - Purpose: Create the ledger for initialize
use crate::ledger_store::{ledger_store_open, LedgerStore};
// Import the recording functions - Purpose: Do the real work
use crate::recording::{recording_record_features, recording_record_signoff, recording_record_skew, RecordingContext};
// Import the renderer - Purpose: Write JSON output
use crate::report_rendering::report_rendering_json;
// Import the secret resolver - Purpose: Read signing keys by reference
use crate::secret_resolution::secret_resolution_read_secret;

// Define the command outcome structure - Purpose: Carry the text to print and the exit code
pub struct CommandOutcome {
    // Field holding the text to print - Purpose: Show the result
    pub output: String,
    // Field holding the exit code - Purpose: Tell the shell how it ended
    pub exit_code: i32,
}

// Define a function called command_handlers_outcome with parameters value, configuration, and exit_code - Purpose: Turn a JSON value into an outcome
pub fn command_handlers_outcome(value: &Value, configuration: &Configuration, exit_code: i32) -> CommandOutcome {
    // Return the outcome with the JSON text and a newline - Purpose: Print canonical or pretty JSON
    CommandOutcome { output: report_rendering_json(value, configuration.pretty) + "\n", exit_code }
}

// Define a function called command_handlers_signing_seed with parameter parsed - Purpose: Read the signing key through a secret reference
pub fn command_handlers_signing_seed(parsed: &ParsedArguments) -> LedgerResult<Option<String>> {
    // Return the resolved secret when a reference is given - Purpose: Secrets are never taken as plain flags
    command_line_option(parsed, "signing-key").map(|reference| secret_resolution_read_secret(reference).map(|secret| secret.trim().to_string())).transpose()
}

// Define a function called command_handlers_context with parameters parsed and now - Purpose: Build the settings every recording shares
fn command_handlers_context(parsed: &ParsedArguments, now: &str, lineage_sources: Value) -> LedgerResult<RecordingContext> {
    // Create the defaults from the flags - Purpose: Fill fields the manifest leaves out
    let defaults = json!({"commit_hash": command_line_option(parsed, "commit-hash"), "artifact_location": command_line_option(parsed, "artifact-location"), "producer_job": command_line_option(parsed, "producer-job"), "consumer_model_identifier": command_line_option(parsed, "consumer-model-identifier")});
    // Return the context - Purpose: Hand back the shared settings
    Ok(RecordingContext { recorded_by: command_line_option(parsed, "recorded-by").map(|text| text.to_string()).or_else(|| std::env::var("FEATURE_LINEAGE_SKEW_LEDGER_PRINCIPAL").ok()).unwrap_or_else(|| "command_line".to_string()), now: now.to_string(), is_backfill: parsed.flags.contains("is-backfill"), force_new_entry: parsed.flags.contains("force-new-entry"), defaults, lineage_sources, policy: audit_policy_load(command_line_option(parsed, "policy"))?, signing_seed: command_handlers_signing_seed(parsed)? })
}

// Define a function called command_handlers_initialize with parameters parsed, configuration, location, and now - Purpose: Create a ledger with its metadata and genesis checkpoint
pub fn command_handlers_initialize(parsed: &ParsedArguments, configuration: &Configuration, location: &str, now: &str) -> LedgerResult<CommandOutcome> {
    // Create the retention days - Purpose: Read the number or use zero
    let days = command_line_option(parsed, "minimum-retention-days").map(|text| text.parse::<u64>().map_err(|_| error_model_invalid_input("minimum-retention-days must be a whole number", "minimum-retention-days"))).transpose()?.unwrap_or(0);
    // Create the store - Purpose: Make the folder tree
    let store = ledger_store_open(location, true)?;
    // Conditional block: If write-once is required but cannot be proven - Purpose: Refuse to start, as retention_enforcement says
    if parsed.flags.contains("require-write-once") && !store.ledger_store_describe_capabilities().write_once {
        // Return a storage error - Purpose: Exit code three
        return Err(error_model_storage("this store cannot prove write-once behavior", location));
    }
    // Create the metadata without its identifier - Purpose: Name the ledger by its content
    let mut metadata = json!({"ledger_identifier": "", "format_version": "1", "created_at": now, "minimum_retention_days": days, "require_write_once": parsed.flags.contains("require-write-once"), "signing_policy": "optional"});
    // Set the identifier - Purpose: Content-address the metadata
    metadata["ledger_identifier"] = json!(content_addressing_compute_identifier(&metadata, "ledger_identifier"));
    // Conditional block: If the metadata already exists - Purpose: Never overwrite an existing ledger
    if !store.ledger_store_write_metadata(&metadata)? {
        // Return a storage error - Purpose: Exit code three
        return Err(error_model_new(ErrorKind::StorageUnavailable, "a ledger already exists at this location", location));
    }
    // Create the genesis checkpoint - Purpose: Give later checkpoints a start
    let genesis = checkpoint_create(store.as_ref(), now, None)?;
    // Return the outcome - Purpose: Print both documents
    Ok(command_handlers_outcome(&json!({"ledger_metadata": metadata, "genesis_checkpoint": genesis}), configuration, 0))
}

// Define a function called command_handlers_record with parameters parsed, configuration, store, and now - Purpose: Record features and baseline skew
pub fn command_handlers_record(parsed: &ParsedArguments, configuration: &Configuration, store: &dyn LedgerStore, now: &str) -> LedgerResult<CommandOutcome> {
    // Conditional block: If an unbuilt reader is requested - Purpose: Say so honestly
    if command_line_option(parsed, "openlineage-events").is_some() || command_line_option(parsed, "dbt-artifacts").is_some() {
        // Return a configuration error - Purpose: Exit code two
        return Err(error_model_new(ErrorKind::ConfigurationError, "the OpenLineage and dbt readers are not built in version 0.1.0", "input"));
    }
    // Create the manifest path and features - Purpose: Read what to record
    let path = command_line_required(parsed, "feature-manifest")?;
    // Create the features - Purpose: Read the manifest
    let features = input_readers_read_manifest(path)?;
    // Create the measurements - Purpose: Read the statistics when given
    let measurements = command_line_option(parsed, "stats").map(input_readers_read_statistics).transpose()?.unwrap_or_default();
    // Create the lineage sources - Purpose: Remember where the manifest came from
    let sources = json!([{"source_kind": "feature_manifest", "source_location": path, "source_digest": content_addressing_hash_text(&input_readers_read_limited_text(path)?)}]);
    // Create the context - Purpose: Gather the shared settings
    let context = command_handlers_context(parsed, now, sources)?;
    // Create the written records - Purpose: Do the recording
    let written = recording_record_features(store, &features, &measurements, &context)?;
    // Return the outcome - Purpose: Print the records
    Ok(command_handlers_outcome(&json!({"records": written}), configuration, 0))
}

// Define a function called command_handlers_record_skew with parameters parsed, configuration, store, and now - Purpose: Record monitoring skew
pub fn command_handlers_record_skew(parsed: &ParsedArguments, configuration: &Configuration, store: &dyn LedgerStore, now: &str) -> LedgerResult<CommandOutcome> {
    // Create the measurements - Purpose: Read the statistics
    let measurements = input_readers_read_statistics(command_line_required(parsed, "stats")?)?;
    // Create the window - Purpose: Both ends or neither
    let window = match (command_line_option(parsed, "window-start"), command_line_option(parsed, "window-end")) {
        // Arm for both - Purpose: Use them
        (Some(start), Some(end)) => Some((start.to_string(), end.to_string())),
        // Arm for neither - Purpose: Use the measurement windows
        (None, None) => None,
        // Arm for one - Purpose: Refuse the half window
        _ => return Err(error_model_invalid_input("give both window-start and window-end, or neither", "window")),
    };
    // Create the context - Purpose: Gather the shared settings
    let context = command_handlers_context(parsed, now, json!([]))?;
    // Create the written records - Purpose: Do the recording
    let written = recording_record_skew(store, command_line_required(parsed, "feature")?, command_line_required(parsed, "feature-version")?, &measurements, window, &context)?;
    // Return the outcome - Purpose: Print the records
    Ok(command_handlers_outcome(&json!({"records": written}), configuration, 0))
}

// Define a function called command_handlers_record_signoff with parameters parsed, configuration, store, and now - Purpose: Record a signoff or waiver
pub fn command_handlers_record_signoff(parsed: &ParsedArguments, configuration: &Configuration, store: &dyn LedgerStore, now: &str) -> LedgerResult<CommandOutcome> {
    // Create the request from the flags - Purpose: Gather the signoff facts
    let request = json!({"model_identifier": command_line_option(parsed, "model-identifier"), "entry_identifier": command_line_option(parsed, "entry-identifier"), "reviewer": command_line_option(parsed, "reviewer"), "role": command_line_option(parsed, "role"), "scope": command_line_option(parsed, "scope"), "rationale": command_line_option(parsed, "rationale"), "expires_at": command_line_option(parsed, "expires-at"), "waived_finding_type": command_line_option(parsed, "waived-finding-type")});
    // Create the context - Purpose: Gather the shared settings
    let context = command_handlers_context(parsed, now, json!([]))?;
    // Return the outcome - Purpose: Print the signoff
    Ok(command_handlers_outcome(&json!({"records": [{"status": "appended", "family": "approval_signoff", "record": recording_record_signoff(store, &request, &context)?}]}), configuration, 0))
}

// Define a function called command_handlers_create_checkpoint with parameters parsed, configuration, store, and now - Purpose: Append a checkpoint
pub fn command_handlers_create_checkpoint(parsed: &ParsedArguments, configuration: &Configuration, store: &dyn LedgerStore, now: &str) -> LedgerResult<CommandOutcome> {
    // Create the checkpoint - Purpose: Record every chain head
    let checkpoint = checkpoint_create(store, now, command_handlers_signing_seed(parsed)?.as_deref())?;
    // Return the outcome - Purpose: Print the checkpoint
    Ok(command_handlers_outcome(&checkpoint, configuration, 0))
}
