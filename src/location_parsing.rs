// Import the error helper and the result type - Purpose: Report bad locations as storage errors, exit code three, naming the location
use crate::error_model::{error_model_storage, LedgerResult};

// Define the cloud platform enumeration - Purpose: Name the three platforms a location can point at without importing any vendor code
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
// Declare the enum itself - Purpose: Give the platform a closed set of values
pub enum CloudPlatform {
    // Variant for Google Cloud Storage - Purpose: Used by gs:// locations
    GoogleCloud,
    // Variant for Amazon Simple Storage Service - Purpose: Used by s3:// locations
    AmazonWebServices,
    // Variant for Azure Data Lake Storage - Purpose: Used by abfss:// locations
    MicrosoftAzure,
}

// Define the cloud location structure - Purpose: Hold the platform, the container, the optional account, and the path inside the container
#[derive(Clone, Debug, PartialEq, Eq)]
// Declare the struct itself - Purpose: Name the parsed form that nothing after parsing needs to re-read as text
pub struct CloudLocation {
    // Field holding the platform - Purpose: Pick the right adapter
    pub platform: CloudPlatform,
    // Field holding the bucket or container name - Purpose: Say which container holds the ledger
    pub container: String,
    // Field holding the storage account name for Azure only - Purpose: Azure addresses a container through an account
    pub account: Option<String>,
    // Field holding the folder path inside the container without leading or trailing slashes - Purpose: Say where the ledger root is
    pub path: String,
}

// Define the parsed location enumeration - Purpose: Tell the caller whether to use the local folder adapter or a cloud adapter
#[derive(Clone, Debug, PartialEq, Eq)]
// Declare the enum itself - Purpose: Give the two outcomes of parsing
pub enum ParsedLocation {
    // Variant for a local folder path - Purpose: Keep the original text for the local adapter
    LocalPath(String),
    // Variant for a cloud location - Purpose: Carry the parsed parts
    Cloud(CloudLocation),
}

// Define a function called location_parsing_parse with parameter text - Purpose: Turn location text into a local path or a cloud location, refusing bad forms
pub fn location_parsing_parse(text: &str) -> LedgerResult<ParsedLocation> {
    // Conditional block: If the text starts with gs:// - Purpose: Parse a Google Cloud Storage location
    if let Some(rest) = text.strip_prefix("gs://") {
        // Return the parsed bucket form - Purpose: Hand back the Google location
        return location_parsing_bucket_form(rest, CloudPlatform::GoogleCloud, text);
    }
    // Conditional block: If the text starts with s3:// - Purpose: Parse an Amazon location
    if let Some(rest) = text.strip_prefix("s3://") {
        // Return the parsed bucket form - Purpose: Hand back the Amazon location
        return location_parsing_bucket_form(rest, CloudPlatform::AmazonWebServices, text);
    }
    // Conditional block: If the text starts with abfss:// - Purpose: Parse an Azure location
    if let Some(rest) = text.strip_prefix("abfss://") {
        // Return the parsed Azure form - Purpose: Hand back the Azure location
        return location_parsing_azure_form(rest, text);
    }
    // Return the text as a local path - Purpose: Every other text is a folder on this computer
    Ok(ParsedLocation::LocalPath(text.to_string()))
}

// Define a function called location_parsing_bucket_form with parameters rest, platform, and original - Purpose: Parse bucket/path for the Google and Amazon forms
fn location_parsing_bucket_form(rest: &str, platform: CloudPlatform, original: &str) -> LedgerResult<ParsedLocation> {
    // Split the text at the first slash - Purpose: Separate the bucket from the path
    let (bucket, path) = rest.split_once('/').unwrap_or((rest, ""));
    // Conditional block: If the bucket name is not valid - Purpose: Refuse a location that names no real container
    if !location_parsing_valid_container(bucket) {
        // Return a storage error naming the location - Purpose: Exit code three with a plain message
        return Err(error_model_storage("the location must be gs://bucket/path or s3://bucket/path with a valid bucket name", original));
    }
    // Create the cleaned path - Purpose: Remove trailing slashes and refuse dotted segments
    let clean = location_parsing_clean_path(path, original)?;
    // Return the cloud location - Purpose: Hand back the parsed parts
    Ok(ParsedLocation::Cloud(CloudLocation { platform, container: bucket.to_string(), account: None, path: clean }))
}

// Define a function called location_parsing_azure_form with parameters rest and original - Purpose: Parse container@account.dfs.core.windows.net/path
fn location_parsing_azure_form(rest: &str, original: &str) -> LedgerResult<ParsedLocation> {
    // Split the text at the first slash - Purpose: Separate the authority from the path
    let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
    // Split the authority at the at sign - Purpose: Separate the container from the account host
    let (container, host) = authority.split_once('@').unwrap_or(("", ""));
    // Create the account name by removing the standard host suffix - Purpose: Azure names the account in the host
    let account = host.strip_suffix(".dfs.core.windows.net").unwrap_or("");
    // Conditional block: If the container or account is not valid - Purpose: Refuse the short container-only form, which the Specification does not define
    if !location_parsing_valid_container(container) || account.is_empty() || !account.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit()) {
        // Return a storage error naming the location - Purpose: Exit code three with a plain message
        return Err(error_model_storage("the location must be abfss://container@account.dfs.core.windows.net/path", original));
    }
    // Create the cleaned path - Purpose: Remove trailing slashes and refuse dotted segments
    let clean = location_parsing_clean_path(path, original)?;
    // Return the cloud location - Purpose: Hand back the parsed parts
    Ok(ParsedLocation::Cloud(CloudLocation { platform: CloudPlatform::MicrosoftAzure, container: container.to_string(), account: Some(account.to_string()), path: clean }))
}

// Define a function called location_parsing_valid_container with parameter name - Purpose: Check a bucket or container name uses only safe characters
fn location_parsing_valid_container(name: &str) -> bool {
    // Return whether the name is non-empty and made of letters, digits, dots, dashes, and underscores - Purpose: Refuse names that could smuggle path syntax
    !name.is_empty() && name != "." && name != ".." && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'.' || byte == b'-' || byte == b'_')
}

// Define a function called location_parsing_clean_path with parameters path and original - Purpose: Strip trailing slashes and refuse empty, dotted, percent, or control segments
fn location_parsing_clean_path(path: &str, original: &str) -> LedgerResult<String> {
    // Create the trimmed path - Purpose: A trailing slash means the same folder
    let trimmed = path.trim_end_matches('/');
    // Conditional block: If nothing is left - Purpose: An empty path means the container root
    if trimmed.is_empty() {
        // Return the empty path - Purpose: Put the ledger at the container root
        return Ok(String::new());
    }
    // Loop block: For each segment of the path - Purpose: Check every segment for traversal or odd characters
    for segment in trimmed.split('/') {
        // Create a flag saying the segment is unsafe - Purpose: Gather the refusal rules in one place
        let unsafe_segment = segment.is_empty() || segment == "." || segment == ".." || segment.bytes().any(|byte| byte == b'%' || byte == b'\\' || byte < 0x20 || byte == 0x7f);
        // Conditional block: If the segment is unsafe - Purpose: Refuse path traversal and ambiguous forms
        if unsafe_segment {
            // Return a storage error naming the location - Purpose: Exit code three with a plain message
            return Err(error_model_storage("the location path must not hold empty, dotted, percent-coded, backslash, or control segments", original));
        }
    }
    // Return the trimmed path - Purpose: Hand back the clean path
    Ok(trimmed.to_string())
}

// Define a function called location_parsing_describe with parameter location - Purpose: Write a cloud location back as text for messages
pub fn location_parsing_describe(location: &CloudLocation) -> String {
    // Create the path suffix - Purpose: Add a slash only when there is a path
    let suffix = if location.path.is_empty() { String::new() } else { format!("/{}", location.path) };
    // Conditional block: Match on the platform - Purpose: Pick the right scheme text
    match location.platform {
        // Arm for Google - Purpose: Write gs://bucket/path
        CloudPlatform::GoogleCloud => format!("gs://{}{}", location.container, suffix),
        // Arm for Amazon - Purpose: Write s3://bucket/path
        CloudPlatform::AmazonWebServices => format!("s3://{}{}", location.container, suffix),
        // Arm for Azure - Purpose: Write abfss://container@account.dfs.core.windows.net/path
        CloudPlatform::MicrosoftAzure => format!("abfss://{}@{}.dfs.core.windows.net{}", location.container, location.account.clone().unwrap_or_default(), suffix),
    }
}
