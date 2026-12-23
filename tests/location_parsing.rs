// Import the parser and its types - Purpose: Check location parsing with real code, the Chicago style
use feature_lineage_skew_ledger::location_parsing::{location_parsing_describe, location_parsing_parse, CloudLocation, CloudPlatform, ParsedLocation};

// Define a function called cloud with parameter text - Purpose: Parse a text that must be a good cloud location
fn cloud(text: &str) -> CloudLocation {
    // Conditional block: Match on the parse result - Purpose: Fail the test with the text when parsing is wrong
    match location_parsing_parse(text) {
        // Arm for a cloud location - Purpose: Hand it to the test
        Ok(ParsedLocation::Cloud(found)) => found,
        // Arm for anything else - Purpose: Stop the test
        other => panic!("expected a cloud location for {} but got {:?}", text, other),
    }
}

// Define a test for the Google form - Purpose: Show gs://bucket/path maps to the Google platform
#[test]
// Define the item the attribute applies to - Purpose: Give the next line its own plain-English description
fn google_form_maps_to_platform_container_and_path() {
    // Parse the location - Purpose: Get the parts
    let found = cloud("gs://example-bucket/ledgers/main");
    // Check the platform - Purpose: Google
    assert_eq!(found.platform, CloudPlatform::GoogleCloud);
    // Check the container and path - Purpose: Exact parts
    assert_eq!((found.container.as_str(), found.path.as_str(), found.account.clone()), ("example-bucket", "ledgers/main", None));
}

// Define a test for the Amazon form - Purpose: Show s3://bucket/path maps to the Amazon platform
#[test]
// Define the item the attribute applies to - Purpose: Give the next line its own plain-English description
fn amazon_form_maps_to_platform_container_and_path() {
    // Parse the location - Purpose: Get the parts
    let found = cloud("s3://example-bucket/a/b/c");
    // Check the parts - Purpose: Exact parts
    assert_eq!((found.platform, found.container.as_str(), found.path.as_str()), (CloudPlatform::AmazonWebServices, "example-bucket", "a/b/c"));
}

// Define a test for the Azure form - Purpose: Show abfss://container@account.dfs.core.windows.net/path keeps the account
#[test]
// Define the item the attribute applies to - Purpose: Give the next line its own plain-English description
fn azure_form_maps_to_platform_container_account_and_path() {
    // Parse the location - Purpose: Get the parts
    let found = cloud("abfss://ledgers@exampleaccount.dfs.core.windows.net/team/one");
    // Check the parts - Purpose: Exact parts including the account
    assert_eq!((found.platform, found.container.as_str(), found.account.as_deref(), found.path.as_str()), (CloudPlatform::MicrosoftAzure, "ledgers", Some("exampleaccount"), "team/one"));
}

// Define a test for trailing slashes and empty paths - Purpose: Show trailing slashes are removed and an empty path means the container root
#[test]
// Define the item the attribute applies to - Purpose: Give the next line its own plain-English description
fn trailing_slashes_are_removed_and_empty_path_is_the_root() {
    // Check a trailing slash - Purpose: Same folder as without it
    assert_eq!(cloud("gs://bucket/ledger/").path, "ledger");
    // Check several trailing slashes - Purpose: Same folder
    assert_eq!(cloud("s3://bucket/ledger///").path, "ledger");
    // Check a bare bucket - Purpose: Root path
    assert_eq!(cloud("gs://bucket").path, "");
    // Check a bucket with a slash only - Purpose: Root path
    assert_eq!(cloud("s3://bucket/").path, "");
    // Check an Azure root - Purpose: Root path
    assert_eq!(cloud("abfss://c@acct.dfs.core.windows.net").path, "");
}

// Define a test for path traversal - Purpose: Show dotted segments are refused in every form
#[test]
// Define the item the attribute applies to - Purpose: Give the next line its own plain-English description
fn dotted_segments_are_rejected() {
    // Loop block: For each bad location - Purpose: All must be refused with exit code three
    for bad in ["gs://bucket/a/../b", "gs://bucket/..", "s3://bucket/./a", "s3://bucket/a/./", "abfss://c@acct.dfs.core.windows.net/../x", "gs://bucket/a/%2e%2e/b", "gs://bucket/a//b", "s3://bucket/a\\b"] {
        // Parse the location - Purpose: Expect an error
        let failure = location_parsing_parse(bad).expect_err(bad);
        // Check the exit code kind - Purpose: Storage error maps to exit code three
        assert_eq!(feature_lineage_skew_ledger::error_model::error_model_exit_code(failure.kind), 3, "{}", bad);
        // Check the message names the location - Purpose: The person can see what was refused
        assert_eq!(failure.detail, bad);
    }
}

// Define a test for bad forms - Purpose: Show malformed cloud locations are refused
#[test]
// Define the item the attribute applies to - Purpose: Give the next line its own plain-English description
fn malformed_forms_are_rejected() {
    // Loop block: For each bad location - Purpose: All must be refused
    for bad in ["gs://", "s3:///path", "gs://bad bucket/x", "abfss://container/path", "abfss://c@acct.blob.core.windows.net/x", "abfss://@acct.dfs.core.windows.net/x", "abfss://c@.dfs.core.windows.net/x", "abfss://c@Acct.dfs.core.windows.net/x"] {
        // Check it is refused - Purpose: No guessing
        assert!(location_parsing_parse(bad).is_err(), "{}", bad);
    }
}

// Define a test for local paths - Purpose: Show every other text stays a local path unchanged
#[test]
// Define the item the attribute applies to - Purpose: Give the next line its own plain-English description
fn other_text_stays_a_local_path() {
    // Check a relative path - Purpose: Unchanged
    assert_eq!(location_parsing_parse("ledger_folder/../x").unwrap(), ParsedLocation::LocalPath("ledger_folder/../x".to_string()));
    // Check an absolute path - Purpose: Unchanged
    assert_eq!(location_parsing_parse("/var/data/ledger/").unwrap(), ParsedLocation::LocalPath("/var/data/ledger/".to_string()));
}

// Define a test for describing - Purpose: Show a parsed location writes back to its clean text
#[test]
// Define the item the attribute applies to - Purpose: Give the next line its own plain-English description
fn describe_writes_the_clean_form_back() {
    // Check each platform - Purpose: Round trip with trailing slash removed
    assert_eq!(location_parsing_describe(&cloud("gs://b/p/")), "gs://b/p");
    // Check Amazon with no path - Purpose: No trailing slash
    assert_eq!(location_parsing_describe(&cloud("s3://b")), "s3://b");
    // Check Azure - Purpose: Full host form
    assert_eq!(location_parsing_describe(&cloud("abfss://c@acct.dfs.core.windows.net/x/y")), "abfss://c@acct.dfs.core.windows.net/x/y");
}

// Define a test compiled only without any cloud feature - Purpose: Show the default build still refuses cloud forms exactly as version 0.1.0 did
#[cfg(not(any(feature = "google_cloud", feature = "amazon_web_services", feature = "microsoft_azure")))]
// Mark the item that follows with an attribute - Purpose: Switch on the test or feature behavior it names
#[test]
// Define the item the attribute applies to - Purpose: Give the next line its own plain-English description
fn default_build_refuses_cloud_locations_with_exit_code_three() {
    // Loop block: For each cloud location - Purpose: All refused as not built
    for text in ["gs://b/p", "s3://b/p", "abfss://c@a.dfs.core.windows.net/p"] {
        // Open the store - Purpose: Expect refusal
        let failure = match feature_lineage_skew_ledger::ledger_store::ledger_store_open(text, false) {
            // Arm for a store - Purpose: Wrong, so fail
            Ok(_) => panic!("{} must be refused", text),
            // Arm for the refusal - Purpose: Keep it
            Err(failure) => failure,
        };
        // Check the old message and the exit code - Purpose: Behavior is unchanged
        assert_eq!((failure.message.as_str(), feature_lineage_skew_ledger::error_model::error_model_exit_code(failure.kind)), ("this storage adapter is not built in version 0.1.0; use a local path", 3));
    }
}
