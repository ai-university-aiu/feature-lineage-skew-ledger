// Import the cell type - Purpose: Let the walker note which key repeated without changing serde signatures
use std::cell::RefCell;
// Import the set type - Purpose: Remember the keys already seen in one object
use std::collections::HashSet;
// Import the display trait - Purpose: Give the refusal a readable message
use std::fmt;
// Import the serde traits - Purpose: Walk a whole JSON document and discard the values
use serde::de::{DeserializeSeed, Deserializer, Error as DeserializeError, IgnoredAny, MapAccess, SeqAccess, Visitor};

// Define the refusal structure - Purpose: Name the repeated key and where the second copy was found
#[derive(Clone, Debug, PartialEq, Eq)]
// Declare the structure itself - Purpose: Give the next line its own plain-English description
pub struct RepeatedKeyRefusal {
    // Field holding the decoded key - Purpose: Say which key was repeated
    pub key: String,
    // Field holding the line number - Purpose: Let the reader find the repeat
    pub line: usize,
    // Field holding the column number - Purpose: Let the reader find the repeat
    pub column: usize,
}

// Implement the display trait for the refusal - Purpose: Give one plain message that names only the key and the position
impl fmt::Display for RepeatedKeyRefusal {
    // Define the formatting function - Purpose: Write the message
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Create the shortened key - Purpose: Never print a huge key from a hostile file
        let shown: String = self.key.chars().take(80).collect();
        // Write the message - Purpose: Name the key as text, the line and the column
        write!(formatter, "the key {:?} appears twice in one JSON object at line {} column {}", shown, self.line, self.column)
    }
}

// Define the walker structure - Purpose: Visit every value of the document while tracking object keys
struct Walker<'a> {
    // Field holding the place to note the repeated key - Purpose: Carry the key out of the serde error
    found: &'a RefCell<Option<String>>,
}

// Implement the seed trait for the walker - Purpose: Let objects and arrays hand each child back to the same walker
impl<'de, 'a> DeserializeSeed<'de> for Walker<'a> {
    // Declare the output type - Purpose: Nothing is kept from the values
    type Value = ();
    // Define the seed function - Purpose: Walk one child value
    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        // Walk the child - Purpose: Recurse into nested containers
        deserializer.deserialize_any(self)
    }
}

// Implement the visitor trait for the walker - Purpose: React to each kind of JSON value
impl<'de, 'a> Visitor<'de> for Walker<'a> {
    // Declare the output type - Purpose: Nothing is kept from the values
    type Value = ();
    // Define the expectation text - Purpose: Required by serde for error messages
    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Write the text - Purpose: Name what is expected
        formatter.write_str("any JSON value")
    }
    // Define the boolean case - Purpose: Accept it and move on
    fn visit_bool<E: DeserializeError>(self, _value: bool) -> Result<(), E> {
        // Return success - Purpose: Scalars cannot repeat keys
        Ok(())
    }
    // Define the signed integer case - Purpose: Accept it and move on
    fn visit_i64<E: DeserializeError>(self, _value: i64) -> Result<(), E> {
        // Return success - Purpose: Scalars cannot repeat keys
        Ok(())
    }
    // Define the unsigned integer case - Purpose: Accept it and move on
    fn visit_u64<E: DeserializeError>(self, _value: u64) -> Result<(), E> {
        // Return success - Purpose: Scalars cannot repeat keys
        Ok(())
    }
    // Define the floating point case - Purpose: Accept it and move on
    fn visit_f64<E: DeserializeError>(self, _value: f64) -> Result<(), E> {
        // Return success - Purpose: Scalars cannot repeat keys
        Ok(())
    }
    // Define the text case - Purpose: Accept it and move on
    fn visit_str<E: DeserializeError>(self, _value: &str) -> Result<(), E> {
        // Return success - Purpose: Scalars cannot repeat keys
        Ok(())
    }
    // Define the null case - Purpose: Accept it and move on
    fn visit_unit<E: DeserializeError>(self) -> Result<(), E> {
        // Return success - Purpose: Scalars cannot repeat keys
        Ok(())
    }
    // Define the array case - Purpose: Walk every element, since objects may sit inside arrays
    fn visit_seq<A: SeqAccess<'de>>(self, mut sequence: A) -> Result<(), A::Error> {
        // Loop block: While elements remain - Purpose: Walk each one with a fresh walker
        while sequence.next_element_seed(Walker { found: self.found })?.is_some() {}
        // Return success - Purpose: No repeat was found in this array
        Ok(())
    }
    // Define the object case - Purpose: Track the keys of this one object
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        // Create the set of seen keys - Purpose: Each object has its own set
        let mut seen: HashSet<String> = HashSet::new();
        // Loop block: While keys remain - Purpose: Check each decoded key
        while let Some(key) = map.next_key::<String>()? {
            // Conditional block: If the key was seen already - Purpose: Raise the refusal through serde so it carries the position
            if seen.contains(&key) {
                // Note the key - Purpose: Hand it to the caller
                *self.found.borrow_mut() = Some(key);
                // Return a custom error - Purpose: Stop the walk at the first repeat
                return Err(A::Error::custom("repeated key"));
            }
            // Remember the key - Purpose: Catch a later repeat
            seen.insert(key);
            // Walk the value - Purpose: Nested objects are checked too
            map.next_value_seed(Walker { found: self.found })?;
        }
        // Return success - Purpose: This object has distinct keys
        Ok(())
    }
}

// Define a function called repeated_key_checking_finish with parameters outcome, found, and well_formed - Purpose: Turn the walk result into the refusal or acceptance
fn repeated_key_checking_finish(outcome: Result<(), serde_json::Error>, found: &RefCell<Option<String>>, well_formed: impl Fn() -> bool) -> Result<(), RepeatedKeyRefusal> {
    // Conditional block: If the walk failed with a noted key and the whole document is well formed - Purpose: Only a real repeat in a valid document is refused
    if let (Err(failure), Some(key)) = (&outcome, found.borrow().clone()) {
        // Conditional block: If the document is valid JSON apart from the repeat - Purpose: Malformed text must reach the existing parser unchanged
        if well_formed() {
            // Return the refusal - Purpose: Name the key and the position serde recorded
            return Err(RepeatedKeyRefusal { key, line: failure.line(), column: failure.column() });
        }
    }
    // Return success - Purpose: Accept distinct keys and pass malformed text through
    Ok(())
}

// Define a function called repeated_key_checking_check_text with parameter text - Purpose: Refuse JSON text in which one object repeats a key
pub fn repeated_key_checking_check_text(text: &str) -> Result<(), RepeatedKeyRefusal> {
    // Create the note for a repeated key - Purpose: Carry the key out of the walk
    let found = RefCell::new(None);
    // Walk the document - Purpose: Check every object at every depth
    let outcome = Walker { found: &found }.deserialize(&mut serde_json::Deserializer::from_str(text));
    // Return the verdict - Purpose: Check well-formedness only when a repeat was seen
    repeated_key_checking_finish(outcome, &found, || serde_json::from_str::<IgnoredAny>(text).is_ok())
}

// Define a function called repeated_key_checking_check_bytes with parameter bytes - Purpose: Refuse stored JSON bytes in which one object repeats a key
pub fn repeated_key_checking_check_bytes(bytes: &[u8]) -> Result<(), RepeatedKeyRefusal> {
    // Create the note for a repeated key - Purpose: Carry the key out of the walk
    let found = RefCell::new(None);
    // Walk the document - Purpose: Check every object at every depth
    let outcome = Walker { found: &found }.deserialize(&mut serde_json::Deserializer::from_slice(bytes));
    // Return the verdict - Purpose: Check well-formedness only when a repeat was seen
    repeated_key_checking_finish(outcome, &found, || serde_json::from_slice::<IgnoredAny>(bytes).is_ok())
}
