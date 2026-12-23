// Import the JSON value type and the json macro - Purpose: Build the machine-readable error response
use serde_json::{json, Value};

// Define the enumeration of error kinds - Purpose: Give every failure one stable, named category
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
// Declare the enum itself - Purpose: Name the type that holds every error kind
pub enum ErrorKind {
    // Variant for input that is malformed or fails a rule - Purpose: Map to exit code two
    InvalidInput,
    // Variant for a measurement that has no threshold anywhere - Purpose: Map to exit code two
    MissingThreshold,
    // Variant for a waiver that breaks the waiver rules - Purpose: Map to exit code two
    InvalidWaiver,
    // Variant for a schema name that does not exist - Purpose: Map to exit code two
    UnknownSchema,
    // Variant for a bad or missing setting - Purpose: Map to exit code two
    ConfigurationError,
    // Variant for storage or files that cannot be reached - Purpose: Map to exit code three
    StorageUnavailable,
    // Variant for two writers that collided on one chain position - Purpose: Map to exit code three
    ChainConflict,
    // Variant for a clock earlier than the previous record - Purpose: Map to exit code three
    ClockWentBackwards,
    // Variant for a bug inside the tool - Purpose: Map to exit code four
    InternalError,
}

// Define the error structure - Purpose: Carry a kind, a plain message, and the field involved
#[derive(Clone, Debug)]
// Declare the struct itself - Purpose: Name the type that carries one error
pub struct LedgerError {
    // Field holding the kind - Purpose: Decide the exit code and the stable code text
    pub kind: ErrorKind,
    // Field holding the plain message - Purpose: Tell the person what went wrong, never with a secret
    pub message: String,
    // Field holding the record or field involved - Purpose: Point the person at the exact place
    pub detail: String,
}

// Define the result alias used everywhere - Purpose: Keep every function signature short and uniform
pub type LedgerResult<T> = Result<T, LedgerError>;

// Define a function called error_model_new with parameters kind, message, and detail - Purpose: Build an error in one place
pub fn error_model_new(kind: ErrorKind, message: &str, detail: &str) -> LedgerError {
    // Return a new error holding the three parts - Purpose: Hand the finished error to the caller
    LedgerError { kind, message: message.to_string(), detail: detail.to_string() }
}

// Define a function called error_model_invalid_input with parameters message and detail - Purpose: Shorten the most common error
pub fn error_model_invalid_input(message: &str, detail: &str) -> LedgerError {
    // Return an invalid input error - Purpose: Hand the finished error to the caller
    error_model_new(ErrorKind::InvalidInput, message, detail)
}

// Define a function called error_model_storage with parameters message and detail - Purpose: Shorten the storage error
pub fn error_model_storage(message: &str, detail: &str) -> LedgerError {
    // Return a storage unavailable error - Purpose: Hand the finished error to the caller
    error_model_new(ErrorKind::StorageUnavailable, message, detail)
}

// Define a function called error_model_code with parameter kind - Purpose: Give each kind its stable code text
pub fn error_model_code(kind: ErrorKind) -> &'static str {
    // Conditional block: Match on the kind - Purpose: Pick the code text for that kind
    match kind {
        // Arm for invalid input - Purpose: Return its code text
        ErrorKind::InvalidInput => "invalid_input",
        // Arm for missing threshold - Purpose: Return its code text
        ErrorKind::MissingThreshold => "missing_threshold",
        // Arm for invalid waiver - Purpose: Return its code text
        ErrorKind::InvalidWaiver => "invalid_waiver",
        // Arm for unknown schema - Purpose: Return its code text
        ErrorKind::UnknownSchema => "unknown_schema",
        // Arm for configuration error - Purpose: Return its code text
        ErrorKind::ConfigurationError => "configuration_error",
        // Arm for storage unavailable - Purpose: Return its code text
        ErrorKind::StorageUnavailable => "storage_unavailable",
        // Arm for chain conflict - Purpose: Return its code text
        ErrorKind::ChainConflict => "chain_conflict",
        // Arm for clock went backwards - Purpose: Return its code text
        ErrorKind::ClockWentBackwards => "clock_went_backwards",
        // Arm for internal error - Purpose: Return its code text
        ErrorKind::InternalError => "internal_error",
    }
}

// Define a function called error_model_exit_code with parameter kind - Purpose: Map a kind to the process exit code
pub fn error_model_exit_code(kind: ErrorKind) -> i32 {
    // Conditional block: Match on the kind - Purpose: Pick the exit code for that kind
    match kind {
        // Arm for the input and configuration kinds - Purpose: Return exit code two
        ErrorKind::InvalidInput | ErrorKind::MissingThreshold | ErrorKind::InvalidWaiver | ErrorKind::UnknownSchema | ErrorKind::ConfigurationError => 2,
        // Arm for the storage kinds - Purpose: Return exit code three
        ErrorKind::StorageUnavailable | ErrorKind::ChainConflict | ErrorKind::ClockWentBackwards => 3,
        // Arm for the internal kind - Purpose: Return exit code four
        ErrorKind::InternalError => 4,
    }
}

// Define a function called error_model_web_status with parameter kind - Purpose: Map a kind to the web status the service would use
pub fn error_model_web_status(kind: ErrorKind) -> i32 {
    // Conditional block: Match on the kind - Purpose: Pick the web status for that kind
    match kind {
        // Arm for unknown schema - Purpose: Return not found
        ErrorKind::UnknownSchema => 404,
        // Arm for the other input kinds - Purpose: Return unprocessable
        ErrorKind::InvalidInput | ErrorKind::MissingThreshold | ErrorKind::InvalidWaiver | ErrorKind::ConfigurationError => 422,
        // Arm for chain conflict - Purpose: Return conflict
        ErrorKind::ChainConflict => 409,
        // Arm for storage kinds - Purpose: Return service unavailable
        ErrorKind::StorageUnavailable | ErrorKind::ClockWentBackwards => 503,
        // Arm for internal error - Purpose: Return server error
        ErrorKind::InternalError => 500,
    }
}

// Define a function called error_model_to_response with parameter error - Purpose: Build the error_response JSON document
pub fn error_model_to_response(error: &LedgerError) -> Value {
    // Return the response object - Purpose: Give programs a stable, secret-free error body
    json!({"code": error_model_code(error.kind), "message": error.message, "detail": error.detail, "exit_code": error_model_exit_code(error.kind)})
}
