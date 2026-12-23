// Import the SHA-256 hasher - Purpose: Compute the fingerprint that names every record
use sha2::{Digest, Sha256};
// Import the JSON value type - Purpose: Accept any record
use serde_json::Value;
// Import the canonical text maker - Purpose: Hash reproducible bytes
use crate::canonical_json::canonical_json_serialize;

// Define a function called content_addressing_sha256_hex with parameter bytes - Purpose: Hash raw bytes and return 64 lowercase hexadecimal characters
pub fn content_addressing_sha256_hex(bytes: &[u8]) -> String {
    // Create a hasher called hasher - Purpose: Prepare to digest the bytes
    let mut hasher = Sha256::new();
    // Feed bytes into hasher - Purpose: Include the content in the fingerprint
    hasher.update(bytes);
    // Return the digest as lowercase hexadecimal text - Purpose: Give the readable fingerprint
    hasher.finalize().iter().map(|byte| format!("{:02x}", byte)).collect::<String>()
}

// Define a function called content_addressing_hash_text with parameter text - Purpose: Produce a sha256 prefixed hash of text
pub fn content_addressing_hash_text(text: &str) -> String {
    // Return the prefix, a colon, and the hexadecimal digest - Purpose: Use the one hash spelling the Specification fixes
    format!("sha256:{}", content_addressing_sha256_hex(text.as_bytes()))
}

// Define a function called content_addressing_compute_identifier with parameters record and identifier_field - Purpose: Name a record by the hash of its canonical JSON without its identifier
pub fn content_addressing_compute_identifier(record: &Value, identifier_field: &str) -> String {
    // Create a copy called trimmed with the identifier field removed - Purpose: Avoid hashing the name into itself
    let mut trimmed = record.clone();
    // Conditional block: If the copy is an object - Purpose: Only objects can lose a field
    if let Some(map) = trimmed.as_object_mut() {
        // Remove the identifier field from the map - Purpose: Leave only the content to be hashed
        map.remove(identifier_field);
    }
    // Return the hash of the canonical text - Purpose: Give the content address
    content_addressing_hash_text(&canonical_json_serialize(&trimmed))
}

// Define a function called content_addressing_is_valid_hash with parameter text - Purpose: Check the sha256 colon 64 hexadecimal characters form
pub fn content_addressing_is_valid_hash(text: &str) -> bool {
    // Conditional block: If the text starts with the sha256 prefix - Purpose: Check the digits only after the prefix is right
    if let Some(digits) = text.strip_prefix("sha256:") {
        // Return whether there are 64 lowercase hexadecimal characters - Purpose: Reject every other spelling
        return digits.len() == 64 && digits.chars().all(|character| matches!(character, '0'..='9' | 'a'..='f'));
    }
    // Return false to the calling function - Purpose: Report that the prefix is wrong
    false
}

// Define a function called content_addressing_decode_hex with parameter text - Purpose: Turn hexadecimal text into bytes, or nothing when it is malformed
pub fn content_addressing_decode_hex(text: &str) -> Option<Vec<u8>> {
    // Conditional block: If the length is odd or the text is not ASCII - Purpose: Reject text that cannot be bytes
    if !text.len().is_multiple_of(2) || !text.is_ascii() {
        // Return nothing to the calling function - Purpose: Report the malformed text
        return None;
    }
    // Return the bytes parsed two characters at a time - Purpose: Decode the key or signature
    (0..text.len()).step_by(2).map(|start| u8::from_str_radix(&text[start..start + 2], 16).ok()).collect()
}
