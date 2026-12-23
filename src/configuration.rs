// Import the ordered map - Purpose: Hold parsed command line options
use std::collections::BTreeMap;
// Import the JSON value type - Purpose: Read the configuration file
use serde_json::Value;
// Import the file reader - Purpose: Read the configuration file
use crate::input_readers::input_readers_read_json_file;
// Import the error types - Purpose: Report bad settings
use crate::error_model::{error_model_new, ErrorKind, LedgerResult};

// Define the configuration structure - Purpose: Hold the settings every command shares
pub struct Configuration {
    // Field holding the ledger location - Purpose: Say where the ledger lives
    pub ledger: Option<String>,
    // Field saying whether output is indented - Purpose: Choose canonical or pretty JSON
    pub pretty: bool,
    // Field holding the fixed time - Purpose: Make expiry checks and recorded times reproducible
    pub as_of: Option<String>,
}

// Define a function called configuration_resolve with parameter options - Purpose: Combine flags, environment variables, and the configuration file, in that order of priority
pub fn configuration_resolve(options: &BTreeMap<String, String>) -> LedgerResult<Configuration> {
    // Create the file settings - Purpose: Read the file only when one is named
    let file: Value = match options.get("configuration") {
        // Arm for a named file - Purpose: Read it
        Some(path) => input_readers_read_json_file(path)?,
        // Arm for no file - Purpose: Use no file settings
        None => Value::Null,
    };
    // Create a helper that picks flag, then environment variable, then file - Purpose: Apply the priority order in one place
    let pick = |flag: &str, variable: &str, field: &str| -> Option<String> { options.get(flag).cloned().or_else(|| std::env::var(variable).ok()).or_else(|| file.get(field).and_then(|value| value.as_str()).map(|text| text.to_string())) };
    // Create the output format - Purpose: Only json and pretty exist
    let format = pick("output-format", "FEATURE_LINEAGE_SKEW_LEDGER_OUTPUT_FORMAT", "output_format").unwrap_or_else(|| "json".to_string());
    // Conditional block: If the format is unknown - Purpose: Refuse unknown formats
    if format != "json" && format != "pretty" {
        // Return a configuration error - Purpose: Exit code two
        return Err(error_model_new(ErrorKind::ConfigurationError, "the output format must be json or pretty", "output-format"));
    }
    // Return the configuration - Purpose: Hand back the merged settings
    Ok(Configuration { ledger: pick("ledger", "FEATURE_LINEAGE_SKEW_LEDGER_LOCATION", "ledger"), pretty: format == "pretty", as_of: pick("as-of", "FEATURE_LINEAGE_SKEW_LEDGER_AS_OF", "as_of") })
}
