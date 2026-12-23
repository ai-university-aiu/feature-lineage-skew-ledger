// Import the JSON value type and the json macro - Purpose: Build and read records as JSON documents
use serde_json::{json, Value};

// Define the enumeration of record families - Purpose: Name the four kinds of chain the ledger keeps
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
// Declare the enum itself - Purpose: Name the type that holds every family
pub enum Family {
    // Variant for feature version entries - Purpose: Chain per feature
    LedgerEntry,
    // Variant for skew measurements - Purpose: Chain per feature
    SkewRecord,
    // Variant for approval signoffs and waivers - Purpose: Chain per model
    ApprovalSignoff,
    // Variant for checkpoints - Purpose: One chain for the whole ledger
    LedgerCheckpoint,
}

// Define a constant list of the families in fixed order - Purpose: Iterate the families the same way every time
pub const DATA_MODEL_FAMILIES: [Family; 4] = [Family::ApprovalSignoff, Family::LedgerCheckpoint, Family::LedgerEntry, Family::SkewRecord];

// Define a function called data_model_family_name with parameter family - Purpose: Give the stable text name of a family
pub fn data_model_family_name(family: Family) -> &'static str {
    // Conditional block: Match on the family - Purpose: Pick its name
    match family {
        // Arm for entries - Purpose: Return the name
        Family::LedgerEntry => "ledger_entry",
        // Arm for skew records - Purpose: Return the name
        Family::SkewRecord => "skew_record",
        // Arm for signoffs - Purpose: Return the name
        Family::ApprovalSignoff => "approval_signoff",
        // Arm for checkpoints - Purpose: Return the name
        Family::LedgerCheckpoint => "ledger_checkpoint",
    }
}

// Define a function called data_model_family_from_name with parameter name - Purpose: Read a family from its text name
pub fn data_model_family_from_name(name: &str) -> Option<Family> {
    // Return the family whose name matches - Purpose: Support folder names and bundle files
    DATA_MODEL_FAMILIES.iter().copied().find(|family| data_model_family_name(*family) == name)
}

// Define a function called data_model_identifier_field with parameter family - Purpose: Name the field that holds the record identifier
pub fn data_model_identifier_field(family: Family) -> &'static str {
    // Conditional block: Match on the family - Purpose: Pick the identifier field
    match family {
        // Arm for entries - Purpose: Return the field
        Family::LedgerEntry => "entry_identifier",
        // Arm for skew records - Purpose: Return the field
        Family::SkewRecord => "skew_record_identifier",
        // Arm for signoffs - Purpose: Return the field
        Family::ApprovalSignoff => "signoff_identifier",
        // Arm for checkpoints - Purpose: Return the field
        Family::LedgerCheckpoint => "checkpoint_identifier",
    }
}

// Define a function called data_model_previous_field with parameter family - Purpose: Name the field that links to the previous record
pub fn data_model_previous_field(family: Family) -> &'static str {
    // Return the checkpoint link name or the common link name - Purpose: Follow the Specification field names
    if family == Family::LedgerCheckpoint { "previous_checkpoint_identifier" } else { "previous_record_identifier" }
}

// Define a function called data_model_time_field with parameter family - Purpose: Name the field that holds the record time
pub fn data_model_time_field(family: Family) -> &'static str {
    // Return the checkpoint time name or the common time name - Purpose: Follow the Specification field names
    if family == Family::LedgerCheckpoint { "created_at" } else { "recorded_at" }
}

// Define a function called data_model_text with parameters record and field - Purpose: Read a text field, giving an empty text when it is absent
pub fn data_model_text<'a>(record: &'a Value, field: &str) -> &'a str {
    // Return the field as text or the empty text - Purpose: Avoid failures on absent optional fields
    record.get(field).and_then(|value| value.as_str()).unwrap_or("")
}

// Define a function called data_model_number with parameters record and field - Purpose: Read a whole-number field, giving zero when it is absent
pub fn data_model_number(record: &Value, field: &str) -> u64 {
    // Return the field as a number or zero - Purpose: Read sequence numbers safely
    record.get(field).and_then(|value| value.as_u64()).unwrap_or(0)
}

// Define a function called data_model_flag with parameters record and field - Purpose: Read a true or false field, giving false when it is absent
pub fn data_model_flag(record: &Value, field: &str) -> bool {
    // Return the field as a flag or false - Purpose: Read the backfill marker safely
    record.get(field).and_then(|value| value.as_bool()).unwrap_or(false)
}

// Define a function called data_model_is_semantic_version with parameter text - Purpose: Check a three-part version label such as 2.1.0, with optional suffixes
pub fn data_model_is_semantic_version(text: &str) -> bool {
    // Create a text variable called core with any suffix removed - Purpose: Check only the three numbers
    let core = text.split(['-', '+']).next().unwrap_or("");
    // Create a list variable called parts split at dots - Purpose: Find major, minor, and patch
    let parts: Vec<&str> = core.split('.').collect();
    // Return whether there are exactly three parts and all are digits - Purpose: Enforce the semantic version shape
    parts.len() == 3 && parts.iter().all(|part| !part.is_empty() && part.chars().all(|character| character.is_ascii_digit()))
}

// Define a function called data_model_problem with the problem facts - Purpose: Build one verification problem the same way everywhere
pub fn data_model_problem(problem_type: &str, family: Family, key: &str, sequence: u64, identifier: &str, message: &str) -> Value {
    // Return the problem object - Purpose: Name the record that is wrong and why
    json!({"problem_type": problem_type, "chain_family": data_model_family_name(family), "chain_key": key, "sequence_number": sequence, "record_identifier": identifier, "message": message})
}
