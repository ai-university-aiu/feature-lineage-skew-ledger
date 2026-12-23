// Import the JSON value and number types - Purpose: Walk any JSON document
use serde_json::{Number, Value};

// Define a function called canonical_json_serialize with parameter value - Purpose: Turn any JSON value into reproducible text with sorted keys and no spaces
pub fn canonical_json_serialize(value: &Value) -> String {
    // Create a text variable called output with initial value empty - Purpose: Collect the pieces of the canonical text
    let mut output = String::new();
    // Call canonical_json_write_value with value and output - Purpose: Fill the output with the canonical form
    canonical_json_write_value(value, &mut output);
    // Return output to the calling function - Purpose: Hand back the canonical text
    output
}

// Define a function called canonical_json_write_value with parameters value and output - Purpose: Append the canonical text of one value, recursively
fn canonical_json_write_value(value: &Value, output: &mut String) {
    // Conditional block: Match on the kind of value - Purpose: Write each kind of value in its one fixed form
    match value {
        // Arm for null - Purpose: Write the word null
        Value::Null => output.push_str("null"),
        // Arm for a boolean - Purpose: Write true or false
        Value::Bool(flag) => output.push_str(if *flag { "true" } else { "false" }),
        // Arm for a number - Purpose: Write the number in its single canonical spelling
        Value::Number(number) => output.push_str(&canonical_json_number_text(number)),
        // Arm for text - Purpose: Write the quoted and escaped text
        Value::String(text) => output.push_str(&serde_json::to_string(text).unwrap_or_default()),
        // Arm for a list - Purpose: Write the items in their given order inside brackets
        Value::Array(items) => canonical_json_write_array(items, output),
        // Arm for an object - Purpose: Write the members sorted by key
        Value::Object(map) => canonical_json_write_object(map, output),
    }
}

// Define a function called canonical_json_write_array with parameters items and output - Purpose: Append a list in its given order
fn canonical_json_write_array(items: &[Value], output: &mut String) {
    // Add an opening bracket to output - Purpose: Start the list
    output.push('[');
    // Loop block: For each item with its position - Purpose: Write every item and separate them with commas
    for (position, item) in items.iter().enumerate() {
        // Conditional block: If this is not the first item - Purpose: Put a comma only between items
        if position > 0 {
            // Add a comma to output - Purpose: Separate the items
            output.push(',');
        }
        // Call canonical_json_write_value on the item - Purpose: Write the nested value
        canonical_json_write_value(item, output);
    }
    // Add a closing bracket to output - Purpose: End the list
    output.push(']');
}

// Define a function called canonical_json_write_object with parameters map and output - Purpose: Append an object with its keys sorted
fn canonical_json_write_object(map: &serde_json::Map<String, Value>, output: &mut String) {
    // Create a list variable called keys holding every key - Purpose: Prepare to sort the keys
    let mut keys: Vec<&String> = map.keys().collect();
    // Sort keys by their UTF-16 code units - Purpose: Follow the key order that RFC 8785 fixes
    keys.sort_by_key(|key| key.encode_utf16().collect::<Vec<u16>>());
    // Add an opening brace to output - Purpose: Start the object
    output.push('{');
    // Loop block: For each key with its position - Purpose: Write every member in sorted order
    for (position, key) in keys.iter().enumerate() {
        // Conditional block: If this is not the first member - Purpose: Put a comma only between members
        if position > 0 {
            // Add a comma to output - Purpose: Separate the members
            output.push(',');
        }
        // Add the quoted key and a colon to output - Purpose: Write the member name
        output.push_str(&format!("{}:", serde_json::to_string(key).unwrap_or_default()));
        // Call canonical_json_write_value on the member value - Purpose: Write the nested value
        canonical_json_write_value(&map[*key], output);
    }
    // Add a closing brace to output - Purpose: End the object
    output.push('}');
}

// Define a function called canonical_json_number_text with parameter number - Purpose: Spell a number in the shortest exact form so equal numbers give equal bytes
pub fn canonical_json_number_text(number: &Number) -> String {
    // Conditional block: If the number is a whole number that fits in i64 - Purpose: Print integers without a decimal point
    if let Some(whole) = number.as_i64() {
        // Return the whole number as text - Purpose: Give the integer spelling
        return whole.to_string();
    }
    // Conditional block: If the number is a whole number that fits in u64 - Purpose: Print large integers without a decimal point
    if let Some(whole) = number.as_u64() {
        // Return the whole number as text - Purpose: Give the integer spelling
        return whole.to_string();
    }
    // Create a number variable called floating with the value as a float - Purpose: Handle fractions and very large values
    let floating = number.as_f64().unwrap_or(0.0);
    // Conditional block: If the float has no fraction and is small enough to be exact - Purpose: Print 1.0 as 1 so equal values match
    if floating.fract() == 0.0 && floating.abs() < 1e15 {
        // Return the float cast to a whole number as text - Purpose: Give the integer spelling
        return (floating as i64).to_string();
    }
    // Create a text variable called shortest with the shortest round-trip text - Purpose: Start from the shortest exact digits
    let shortest = number.to_string();
    // Conditional block: If the text has an exponent without a sign - Purpose: Add the plus sign that RFC 8785 requires
    if shortest.contains('e') && !shortest.contains("e-") && !shortest.contains("e+") {
        // Return the text with a plus sign after the e - Purpose: Match the canonical exponent spelling
        return shortest.replace('e', "e+");
    }
    // Return shortest to the calling function - Purpose: Hand back the plain spelling
    shortest
}
