// Import the property test tools - Purpose: Check the checker against many generated documents
use proptest::prelude::*;
// Import the JSON value type - Purpose: Compare parsed values before and after
use serde_json::Value;
// Import the checker under test - Purpose: Exercise the real strict checker
use feature_lineage_skew_ledger::repeated_key_checking::{repeated_key_checking_check_bytes, repeated_key_checking_check_text};

// Define a function called refused_key with parameter text - Purpose: Give the repeated key the checker names, or nothing when accepted
fn refused_key(text: &str) -> Option<(String, usize, usize)> {
    // Return the key and its position when refused - Purpose: Let each test compare them
    repeated_key_checking_check_text(text).err().map(|refusal| (refusal.key, refusal.line, refusal.column))
}

// Test that a top level repeat is refused - Purpose: The simplest tampering case
#[test]
// Define the test called a repeated key at the top level is refused - Purpose: Hold the checks of this one behaviour
fn a_repeated_key_at_the_top_level_is_refused() {
    // Check the refusal names the key and a line and column - Purpose: Chicago style check of the result
    let (key, line, column) = refused_key("{\"a\": 1,\n \"b\": 2, \"a\": 3}").unwrap();
    // Check the key - Purpose: The message must name the repeated key
    assert_eq!(key, "a");
    // Check the line - Purpose: The repeat is on the second line
    assert_eq!(line, 2);
    // Check the column is set - Purpose: A position must be given
    assert!(column > 0);
}

// Test that a nested repeat is refused - Purpose: Objects inside objects are walked
#[test]
// Define the test called a repeated key in a nested object is refused - Purpose: Hold the checks of this one behaviour
fn a_repeated_key_in_a_nested_object_is_refused() {
    // Check the refusal - Purpose: The inner object repeats x
    assert_eq!(refused_key("{\"outer\": {\"x\": 1, \"x\": 2}}").unwrap().0, "x");
}

// Test that a repeat inside an array of objects is refused - Purpose: Arrays are walked
#[test]
// Define the test called a repeated key inside an object inside an array is refused - Purpose: Hold the checks of this one behaviour
fn a_repeated_key_inside_an_object_inside_an_array_is_refused() {
    // Check the refusal - Purpose: The second array item repeats y
    assert_eq!(refused_key("{\"list\": [{\"y\": 1}, {\"y\": 1, \"y\": 2}]}").unwrap().0, "y");
}

// Test that the same key in different objects is accepted - Purpose: Only one object counts
#[test]
// Define the test called the same key in two different objects is accepted - Purpose: Hold the checks of this one behaviour
fn the_same_key_in_two_different_objects_is_accepted() {
    // Check acceptance - Purpose: Siblings and nesting levels do not clash
    assert!(refused_key("{\"a\": {\"a\": 1}, \"b\": [{\"a\": 1}, {\"a\": 2}]}").is_none());
}

// Test that distinct keys are accepted - Purpose: Valid documents pass
#[test]
// Define the test called a document with distinct keys is accepted - Purpose: Hold the checks of this one behaviour
fn a_document_with_distinct_keys_is_accepted() {
    // Check acceptance of scalars and containers - Purpose: Every value kind is walked
    assert!(refused_key("{\"a\": 1, \"b\": -2.5e3, \"c\": null, \"d\": true, \"e\": \"text\", \"f\": [], \"g\": {}}").is_none());
    // Check acceptance of a bare scalar document - Purpose: Not every document is an object
    assert!(refused_key("42").is_none());
}

// Test that malformed text passes through - Purpose: The existing parser keeps reporting its usual error
#[test]
// Define the test called malformed json is passed through even with a repeat before the fault - Purpose: Hold the checks of this one behaviour
fn malformed_json_is_passed_through_even_with_a_repeat_before_the_fault() {
    // Check a plain syntax error - Purpose: Not the checker's business
    assert!(refused_key("{\"a\": 1,").is_none());
    // Check a repeat followed by a syntax error - Purpose: The document is malformed so the original error must win
    assert!(refused_key("{\"a\": 1, \"a\": 2, oops}").is_none());
    // Check trailing characters after a repeat - Purpose: Malformed as a whole
    assert!(refused_key("{\"a\": 1, \"a\": 2} extra").is_none());
    // Check non JSON text - Purpose: The text format statistics file is not JSON
    assert!(refused_key("anomaly_info { key: \"a\" key: \"a\" }").is_none());
}

// Test that an escaped equal key is refused - Purpose: Keys are compared decoded
#[test]
// Define the test called an escaped equal key pair is refused - Purpose: Hold the checks of this one behaviour
fn an_escaped_equal_key_pair_is_refused() {
    // Check the refusal - Purpose: The escape and the plain letter are the same key
    assert_eq!(refused_key("{\"a\": 1, \"\\u0061\": 2}").unwrap().0, "a");
}

// Test that bytes and text agree - Purpose: Stored records are read as bytes
#[test]
// Define the test called the byte form agrees with the text form - Purpose: Hold the checks of this one behaviour
fn the_byte_form_agrees_with_the_text_form() {
    // Check refusal of bytes - Purpose: Same rule for ledger records
    assert!(repeated_key_checking_check_bytes(b"{\"k\": 1, \"k\": 2}").is_err());
    // Check acceptance of bytes - Purpose: Same rule for ledger records
    assert!(repeated_key_checking_check_bytes(b"{\"k\": 1, \"j\": 2}").is_ok());
    // Check bytes that are not text pass through - Purpose: Malformed content is left to the parser
    assert!(repeated_key_checking_check_bytes(&[0xff, 0xfe, 0x7b]).is_ok());
}

// Test the message wording - Purpose: Name the key and the position and nothing else
#[test]
// Define the test called the message names the key line and column - Purpose: Hold the checks of this one behaviour
fn the_message_names_the_key_line_and_column() {
    // Create the message - Purpose: See the wording
    let message = repeated_key_checking_check_text("{\"secret_value_here\": 1,\n\"dup\": 1, \"dup\": 2}").unwrap_err().to_string();
    // Check the parts - Purpose: Key, line and column all appear
    assert!(message.contains("\"dup\"") && message.contains("line 2") && message.contains("column"), "{}", message);
    // Check nothing else leaks - Purpose: Never print more of the file than the key
    assert!(!message.contains("secret_value_here"));
}

// Define a strategy for documents with distinct keys - Purpose: Generate valid documents
fn distinct_documents() -> impl Strategy<Value = Value> {
    // Build leaf values - Purpose: Scalars at the bottom
    let leaf = prop_oneof![Just(Value::Null), any::<bool>().prop_map(Value::from), any::<i32>().prop_map(Value::from), "[a-z ]{0,6}".prop_map(Value::from)];
    // Build nested values - Purpose: Objects from maps already have distinct keys
    leaf.prop_recursive(4, 32, 4, |inner| prop_oneof![prop::collection::vec(inner.clone(), 0..4).prop_map(Value::Array), prop::collection::hash_map("[a-c]{1,2}", inner, 0..4).prop_map(|map| Value::Object(map.into_iter().collect()))])
}

// Run the property test - Purpose: Any valid distinct key document passes and parses to the same value
proptest! {
    // Declare a test - Purpose: Mark the law as a test
    #[test]
    // Define the test called any distinct key document passes and parses the same - Purpose: Hold the checks of this one behaviour
    fn any_distinct_key_document_passes_and_parses_the_same(document in distinct_documents()) {
        // Create the text - Purpose: Serialize the document
        let text = serde_json::to_string(&document).unwrap();
        // Check the checker accepts it - Purpose: No repeats exist
        prop_assert!(repeated_key_checking_check_text(&text).is_ok());
        // Check the parse is unchanged - Purpose: The checker never alters parsing
        prop_assert_eq!(serde_json::from_str::<Value>(&text).unwrap(), document);
    }
}
