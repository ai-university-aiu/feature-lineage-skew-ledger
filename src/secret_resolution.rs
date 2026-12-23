// Import the error types - Purpose: Report bad references without showing secrets
use crate::error_model::{error_model_new, ErrorKind, LedgerResult};

// Define the interface to where secrets live - Purpose: Let tests replace the environment and the file system
pub trait SecretSource {
    // Declare the method that reads an environment variable - Purpose: Support the environment reference form
    fn secret_resolution_environment_value(&self, name: &str) -> Option<String>;
    // Declare the method that reads a file - Purpose: Support the file reference form
    fn secret_resolution_file_text(&self, path: &str) -> Option<String>;
}

// Define the real source structure - Purpose: Read the real environment and files
pub struct RealSecretSource;

// Implement the interface for the real source - Purpose: Make it usable by the resolver
impl SecretSource for RealSecretSource {
    // Define the environment read - Purpose: Return the variable when it is set
    fn secret_resolution_environment_value(&self, name: &str) -> Option<String> {
        // Return the variable value - Purpose: Hand back the secret
        std::env::var(name).ok()
    }
    // Define the file read - Purpose: Return the file text when it is readable
    fn secret_resolution_file_text(&self, path: &str) -> Option<String> {
        // Return the file text - Purpose: Hand back the secret
        std::fs::read_to_string(path).ok()
    }
}

// Define a function called secret_resolution_read_secret_from with parameters source and reference - Purpose: Turn a secret reference into the secret text using a given source
pub fn secret_resolution_read_secret_from(source: &dyn SecretSource, reference: &str) -> LedgerResult<String> {
    // Create a list called parts split from the reference - Purpose: Separate the form from the name
    let parts: Vec<&str> = reference.splitn(3, ':').collect();
    // Conditional block: If the reference does not start with the word secret and a form - Purpose: Refuse literal secrets so they are never stored or logged
    if parts.len() != 3 || parts[0] != "secret" || parts[2].is_empty() {
        // Return a configuration error that does not echo the value - Purpose: Never print something that might be a secret
        return Err(error_model_new(ErrorKind::ConfigurationError, "a secret must be given as a reference such as secret:environment:NAME", "signing_key"));
    }
    // Conditional block: Match on the reference form - Purpose: Ask the right provider
    match parts[1] {
        // Arm for the environment form - Purpose: Read the named variable
        "environment" => source.secret_resolution_environment_value(parts[2]).ok_or_else(|| error_model_new(ErrorKind::ConfigurationError, "the named environment secret is not set", parts[2])),
        // Arm for the file form - Purpose: Read the named file
        "file" => source.secret_resolution_file_text(parts[2]).ok_or_else(|| error_model_new(ErrorKind::ConfigurationError, "the named secret file cannot be read", parts[2])),
        // Arm for the cloud forms - Purpose: Say plainly that they are not built
        "google" | "amazon" | "azure" => Err(error_model_new(ErrorKind::ConfigurationError, "this cloud secret provider is not built in version 0.1.0", parts[1])),
        // Arm for any other form - Purpose: Refuse unknown forms
        _ => Err(error_model_new(ErrorKind::ConfigurationError, "unknown secret reference form", parts[1])),
    }
}

// Define a function called secret_resolution_read_secret with parameter reference - Purpose: Resolve a reference using the real environment and files
pub fn secret_resolution_read_secret(reference: &str) -> LedgerResult<String> {
    // Return the result of the resolver with the real source - Purpose: Give production behavior
    secret_resolution_read_secret_from(&RealSecretSource, reference)
}
