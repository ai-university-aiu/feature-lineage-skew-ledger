// Import the Ed25519 types - Purpose: Sign and verify with the standard algorithm
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
// Import the JSON value type and macro - Purpose: Build and read the signature object
use serde_json::{json, Value};
// Import hexadecimal decoding - Purpose: Read keys and signatures
use crate::content_addressing::content_addressing_decode_hex;
// Import the error types - Purpose: Report bad keys
use crate::error_model::{error_model_new, ErrorKind, LedgerResult};

// Define a function called digital_signature_signing_key with parameter seed_hex - Purpose: Turn a 64-character hexadecimal seed into a signing key
fn digital_signature_signing_key(seed_hex: &str) -> LedgerResult<SigningKey> {
    // Create a byte list called bytes decoded from the seed - Purpose: Read the raw seed
    let bytes = content_addressing_decode_hex(seed_hex.trim()).unwrap_or_default();
    // Create a fixed array called seed from the bytes - Purpose: Check the seed has exactly 32 bytes
    let seed: Result<[u8; 32], _> = bytes.try_into();
    // Conditional block: Match on the conversion result - Purpose: Fail without printing the seed
    match seed {
        // Arm for a good seed - Purpose: Build the signing key
        Ok(seed) => Ok(SigningKey::from_bytes(&seed)),
        // Arm for a bad seed - Purpose: Report a configuration error that never shows the seed
        Err(_) => Err(error_model_new(ErrorKind::ConfigurationError, "the signing key must be 64 hexadecimal characters", "signing_key")),
    }
}

// Define a function called digital_signature_public_key with parameter seed_hex - Purpose: Give the public key that matches a signing seed
pub fn digital_signature_public_key(seed_hex: &str) -> LedgerResult<String> {
    // Create the signing key - Purpose: Derive the public half from it
    let key = digital_signature_signing_key(seed_hex)?;
    // Return the public key as hexadecimal text - Purpose: Let verifiers be given the key
    Ok(key.verifying_key().to_bytes().iter().map(|byte| format!("{:02x}", byte)).collect::<String>())
}

// Define a function called digital_signature_sign with parameters text and seed_hex - Purpose: Sign text and return the signature object of the Specification
pub fn digital_signature_sign(text: &str, seed_hex: &str) -> LedgerResult<Value> {
    // Create the signing key - Purpose: Use it to sign
    let key = digital_signature_signing_key(seed_hex)?;
    // Create the signature over the text bytes - Purpose: Prove who wrote the text
    let signature = key.sign(text.as_bytes());
    // Create the public key text - Purpose: Let anyone verify without a lookup
    let public_key = digital_signature_public_key(seed_hex)?;
    // Return the signature object - Purpose: Attach the proof to the record
    Ok(json!({"signer_public_key": public_key, "signature_value": signature.to_bytes().iter().map(|byte| format!("{:02x}", byte)).collect::<String>()}))
}

// Define a function called digital_signature_verify with parameters text and signature - Purpose: Check a signature object against the text it should cover
pub fn digital_signature_verify(text: &str, signature: &Value) -> bool {
    // Create byte lists for the public key and the signature value - Purpose: Decode the stored hexadecimal text
    let key_bytes = content_addressing_decode_hex(signature.get("signer_public_key").and_then(|value| value.as_str()).unwrap_or("")).unwrap_or_default();
    // Create the signature bytes list - Purpose: Decode the stored hexadecimal text
    let value_bytes = content_addressing_decode_hex(signature.get("signature_value").and_then(|value| value.as_str()).unwrap_or("")).unwrap_or_default();
    // Create fixed arrays from both lists - Purpose: Reject wrong lengths
    let (key_array, value_array): (Result<[u8; 32], _>, Result<[u8; 64], _>) = (key_bytes.try_into(), value_bytes.try_into());
    // Conditional block: If both lists have the right length - Purpose: Only then attempt the verification
    if let (Ok(key_array), Ok(value_array)) = (key_array, value_array) {
        // Conditional block: If the key bytes form a valid public key - Purpose: Only then check the signature
        if let Ok(public_key) = VerifyingKey::from_bytes(&key_array) {
            // Return whether the signature verifies - Purpose: Report the verdict
            return public_key.verify(text.as_bytes(), &Signature::from_bytes(&value_array)).is_ok();
        }
    }
    // Return false to the calling function - Purpose: Report an invalid signature
    false
}
