// Import the error types - Purpose: Report unknown schema names
use crate::error_model::{error_model_new, ErrorKind, LedgerResult};

// Define the table of published schemas - Purpose: Embed every schema file in the program so show_schema needs no files
const SCHEMA_PUBLICATION_TABLE: [(&str, &str); 17] = [
    // Entry for the approval_signoff schema - Purpose: Publish it through show_schema
    ("approval_signoff", include_str!("../schemas/approval_signoff.json")),
    // Entry for the audit_finding schema - Purpose: Publish it through show_schema
    ("audit_finding", include_str!("../schemas/audit_finding.json")),
    // Entry for the audit_policy schema - Purpose: Publish it through show_schema
    ("audit_policy", include_str!("../schemas/audit_policy.json")),
    // Entry for the audit_report schema - Purpose: Publish it through show_schema
    ("audit_report", include_str!("../schemas/audit_report.json")),
    // Entry for the bundle_manifest schema - Purpose: Publish it through show_schema
    ("bundle_manifest", include_str!("../schemas/bundle_manifest.json")),
    // Entry for the configuration schema - Purpose: Publish it through show_schema
    ("configuration", include_str!("../schemas/configuration.json")),
    // Entry for the correlation_report schema - Purpose: Publish it through show_schema
    ("correlation_report", include_str!("../schemas/correlation_report.json")),
    // Entry for the error_response schema - Purpose: Publish it through show_schema
    ("error_response", include_str!("../schemas/error_response.json")),
    // Entry for the feature_manifest schema - Purpose: Publish it through show_schema
    ("feature_manifest", include_str!("../schemas/feature_manifest.json")),
    // Entry for the history_response schema - Purpose: Publish it through show_schema
    ("history_response", include_str!("../schemas/history_response.json")),
    // Entry for the ledger_checkpoint schema - Purpose: Publish it through show_schema
    ("ledger_checkpoint", include_str!("../schemas/ledger_checkpoint.json")),
    // Entry for the ledger_entry schema - Purpose: Publish it through show_schema
    ("ledger_entry", include_str!("../schemas/ledger_entry.json")),
    // Entry for the ledger_metadata schema - Purpose: Publish it through show_schema
    ("ledger_metadata", include_str!("../schemas/ledger_metadata.json")),
    // Entry for the regression_event schema - Purpose: Publish it through show_schema
    ("regression_event", include_str!("../schemas/regression_event.json")),
    // Entry for the skew_record schema - Purpose: Publish it through show_schema
    ("skew_record", include_str!("../schemas/skew_record.json")),
    // Entry for the skew_statistics schema - Purpose: Publish it through show_schema
    ("skew_statistics", include_str!("../schemas/skew_statistics.json")),
    // Entry for the verification_report schema - Purpose: Publish it through show_schema
    ("verification_report", include_str!("../schemas/verification_report.json")),
];

// Define a function called schema_publication_names - Purpose: List every published schema name in sorted order
pub fn schema_publication_names() -> Vec<&'static str> {
    // Return the names from the table - Purpose: Let tests and people see what exists
    SCHEMA_PUBLICATION_TABLE.iter().map(|(name, _)| *name).collect()
}

// Define a function called schema_publication_get with parameter name - Purpose: Return the JSON schema text of a name, or exit code two when it is unknown
pub fn schema_publication_get(name: &str) -> LedgerResult<String> {
    // Return the schema text or an unknown schema error - Purpose: Match the Specification for show_schema
    SCHEMA_PUBLICATION_TABLE.iter().find(|(candidate, _)| *candidate == name).map(|(_, text)| text.to_string()).ok_or_else(|| error_model_new(ErrorKind::UnknownSchema, "no schema has that name", name))
}
