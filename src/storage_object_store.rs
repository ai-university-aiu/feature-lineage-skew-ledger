// Import the shared pointer - Purpose: Hold one object store client that the platform adapters hand over
use std::sync::Arc;
// Import the stream helper - Purpose: Collect the pages of a listing into one list
use futures::TryStreamExt;
// Import the object store types - Purpose: Talk to any object store through one neutral interface
use object_store::path::Path;
// Import the object store trait and options - Purpose: Name the store, the create-only write mode, and the extension methods
use object_store::{ObjectStore, ObjectStoreExt, PutMode, PutOptions, PutPayload};
// Import the JSON value type - Purpose: Records are JSON documents
use serde_json::Value;
// Import the canonical text maker - Purpose: Write records in their canonical form, identical to the local adapter
use crate::canonical_json::canonical_json_serialize;
// Import the family helpers - Purpose: Name folders after families
use crate::data_model::{data_model_family_from_name, data_model_family_name, Family};
// Import the error types - Purpose: Report failures with exit code three
use crate::error_model::{error_model_storage, LedgerError, LedgerResult};
// Import the repeated key checker - Purpose: Refuse a stored record that repeats a key, since tampered storage must fail loudly
use crate::repeated_key_checking::repeated_key_checking_check_bytes;
// Import the store interface - Purpose: Implement it
use crate::ledger_store::{LedgerStore, StoreCapabilities};

// Define the object store ledger structure - Purpose: Hold one client, a small runtime, the folder prefix, and the location text for messages
pub struct ObjectStoreLedger {
    // Field holding the client - Purpose: Every request goes through it
    store: Arc<dyn ObjectStore>,
    // Field holding the small current-thread runtime - Purpose: Run the asynchronous client from synchronous code
    runtime: tokio::runtime::Runtime,
    // Field holding the folder prefix inside the container - Purpose: Put the ledger under one folder
    prefix: String,
    // Field holding the location text - Purpose: Name the location in every error message, never a secret
    location_text: String,
    // Field holding the largest object size accepted - Purpose: Refuse to read a huge object into memory
    maximum_object_bytes: u64,
}

// Define a function called storage_object_store_new with the client, prefix, location text, and size limit - Purpose: Wrap a client as a ledger store
pub fn storage_object_store_new(store: Arc<dyn ObjectStore>, prefix: &str, location_text: &str, maximum_object_bytes: u64) -> LedgerResult<ObjectStoreLedger> {
    // Create the small runtime - Purpose: Drive the asynchronous client one request at a time
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|_| error_model_storage("cannot start the request runtime", location_text))?;
    // Return the ledger - Purpose: Hand back the wrapped store
    Ok(ObjectStoreLedger { store, runtime, prefix: prefix.trim_matches('/').to_string(), location_text: location_text.to_string(), maximum_object_bytes })
}

// Define a function called storage_object_store_encode_key with parameter key - Purpose: Make a chain key safe as one object path segment
pub fn storage_object_store_encode_key(key: &str) -> String {
    // Return the key with unsafe bytes written as a dot and two hexadecimal digits - Purpose: Keep object names portable and reversible on all three clouds
    key.bytes().map(|byte| if byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-' { (byte as char).to_string() } else { format!(".{:02X}", byte) }).collect::<String>()
}

// Define a function called storage_object_store_decode_key with parameter name - Purpose: Reverse the object name encoding
pub fn storage_object_store_decode_key(name: &str) -> String {
    // Create a byte list called bytes - Purpose: Rebuild the original bytes
    let mut bytes: Vec<u8> = Vec::new();
    // Create the name bytes - Purpose: Walk them by position
    let source = name.as_bytes();
    // Create a number variable called position - Purpose: Walk through the name
    let mut position = 0;
    // Loop block: While position is inside the name - Purpose: Decode every byte
    while position < source.len() {
        // Conditional block: If this is a dot code with two hexadecimal digits - Purpose: Decode the byte
        if source[position] == b'.' && name.get(position + 1..position + 3).is_some() {
            // Decode the two characters after the dot - Purpose: Recover the byte
            bytes.push(u8::from_str_radix(&name[position + 1..position + 3], 16).unwrap_or(b'?'));
            // Advance by three - Purpose: Skip the code
            position += 3;
        // Conditional block: Otherwise - Purpose: Copy the plain byte
        } else {
            // Copy the byte - Purpose: Keep plain characters
            bytes.push(source[position]);
            // Advance by one - Purpose: Move on
            position += 1;
        }
    }
    // Return the bytes as text - Purpose: Give the original key
    String::from_utf8_lossy(&bytes).to_string()
}

// Implement the helper operations - Purpose: Share request code among the interface methods
impl ObjectStoreLedger {
    // Define a function called storage_object_store_map_error with parameters failure and action - Purpose: Turn a client failure into a secret-free storage error that names the location
    fn storage_object_store_map_error(&self, failure: &object_store::Error, action: &str) -> LedgerError {
        // Create the plain reason from the failure kind only - Purpose: Never copy the client text, which could echo request details
        let reason = match failure {
            // Arm for a missing object - Purpose: Say it was not found
            object_store::Error::NotFound { .. } => "the object was not found",
            // Arm for denied access - Purpose: Say permission was denied
            object_store::Error::PermissionDenied { .. } => "permission was denied",
            // Arm for missing or rejected credentials - Purpose: Say sign-in failed without guessing other credentials
            object_store::Error::Unauthenticated { .. } => "no valid credentials were found by the standard credential search",
            // Arm for everything else - Purpose: Say the location was unreachable or the request failed
            _ => "the location is unreachable or the request failed",
        };
        // Return the storage error - Purpose: Exit code three naming the action and the location
        error_model_storage(&format!("cannot {}: {}", action, reason), &self.location_text)
    }
    // Define a function called storage_object_store_path with parameter tail - Purpose: Build the object path under the ledger folder
    fn storage_object_store_path(&self, tail: &str) -> LedgerResult<Path> {
        // Create the full text - Purpose: Join the prefix and the tail with one slash
        let full = if self.prefix.is_empty() { tail.to_string() } else { format!("{}/{}", self.prefix, tail) };
        // Return the parsed path or a storage error - Purpose: Refuse any path the client would reject
        Path::parse(&full).map_err(|_| error_model_storage("the object path is not valid", &self.location_text))
    }
    // Define a function called storage_object_store_chain_tail with parameters family and key - Purpose: Build the folder tail of one chain
    fn storage_object_store_chain_tail(family: Family, key: &str) -> String {
        // Return the tail - Purpose: One folder per chain
        format!("records/{}/{}", data_model_family_name(family), storage_object_store_encode_key(key))
    }
    // Define a function called storage_object_store_read_bytes with parameter path - Purpose: Read one object after checking its size first
    fn storage_object_store_read_bytes(&self, path: &Path) -> LedgerResult<Option<Vec<u8>>> {
        // Ask for the object size first - Purpose: Refuse a large object before reading it into memory
        let head = match self.runtime.block_on(self.store.head(path)) {
            // Arm for a found object - Purpose: Keep its facts
            Ok(found) => found,
            // Arm for a missing object - Purpose: Report none
            Err(object_store::Error::NotFound { .. }) => return Ok(None),
            // Arm for any other failure - Purpose: Map it to a storage error
            Err(failure) => return Err(self.storage_object_store_map_error(&failure, "read an object")),
        };
        // Conditional block: If the object is larger than the limit - Purpose: Never load an oversized object
        if head.size > self.maximum_object_bytes {
            // Return a storage error - Purpose: Exit code three naming the location
            return Err(error_model_storage("an object is larger than the size limit and was not read", &self.location_text));
        }
        // Read the object body - Purpose: Fetch the bytes after the size check passed
        let body = self.runtime.block_on(async { self.store.get(path).await?.bytes().await });
        // Return the bytes or the mapped failure - Purpose: Hand back the content
        match body {
            // Arm for success - Purpose: Give the bytes
            Ok(bytes) => Ok(Some(bytes.to_vec())),
            // Arm for a missing object that vanished - Purpose: Report none
            Err(object_store::Error::NotFound { .. }) => Ok(None),
            // Arm for any other failure - Purpose: Map it to a storage error
            Err(failure) => Err(self.storage_object_store_map_error(&failure, "read an object")),
        }
    }
    // Define a function called storage_object_store_read_value with parameter tail - Purpose: Read one object as a JSON document, giving null when it cannot be parsed
    fn storage_object_store_read_value(&self, tail: &str) -> LedgerResult<Option<Value>> {
        // Create the object path - Purpose: Know which object to read
        let path = self.storage_object_store_path(tail)?;
        // Read the object bytes or report a missing object as none - Purpose: Check the exact stored bytes before any parsing
        let Some(bytes) = self.storage_object_store_read_bytes(&path)? else { return Ok(None) };
        // Conditional block: If the record repeats a key - Purpose: Never let the last copy silently win in a hash chained ledger
        if let Err(refusal) = repeated_key_checking_check_bytes(&bytes) {
            // Return a storage error - Purpose: Make verification and every read fail clearly, naming the key and the place
            return Err(error_model_storage(&format!("a stored record is refused: {}", refusal), tail));
        }
        // Return the parsed document or null - Purpose: Unparseable records stay null as before so verification can report them
        Ok(Some(serde_json::from_slice(&bytes).unwrap_or(Value::Null)))
    }
    // Define a function called storage_object_store_list_tails with parameter tail - Purpose: List the object paths under a folder as sorted text, relative to the ledger folder
    fn storage_object_store_list_tails(&self, tail: &str) -> LedgerResult<Vec<String>> {
        // Create the folder path - Purpose: Know which folder to list
        let folder = self.storage_object_store_path(tail)?;
        // List every object under the folder - Purpose: Collect all pages of the listing
        let listing = self.runtime.block_on(async { self.store.list(Some(&folder)).try_collect::<Vec<_>>().await }).map_err(|failure| self.storage_object_store_map_error(&failure, "list objects"))?;
        // Create the length of the ledger folder prefix - Purpose: Strip it so callers see paths relative to the ledger
        let skip = if self.prefix.is_empty() { 0 } else { self.prefix.len() + 1 };
        // Create the relative names - Purpose: Hide where in the container the ledger lives
        let mut names: Vec<String> = listing.iter().map(|item| item.location.as_ref().get(skip..).unwrap_or("").to_string()).collect();
        // Sort the names - Purpose: Give deterministic order whatever order the cloud returns
        names.sort();
        // Return the names - Purpose: Hand back the sorted list
        Ok(names)
    }
    // Define a function called storage_object_store_create_only with parameters tail and text - Purpose: Write an object only if absent, saying whether this call created it
    fn storage_object_store_create_only(&self, tail: &str, text: String) -> LedgerResult<bool> {
        // Create the object path - Purpose: Know where to write
        let path = self.storage_object_store_path(tail)?;
        // Create the create-only options - Purpose: Use the cloud precondition so exactly one writer wins
        let options = PutOptions { mode: PutMode::Create, ..PutOptions::default() };
        // Send the write - Purpose: Make the object only if it does not exist
        let outcome = self.runtime.block_on(self.store.put_opts(&path, PutPayload::from(text.into_bytes()), options));
        // Conditional block: Match on the outcome - Purpose: Turn the lost race into false and real failures into errors
        match outcome {
            // Arm for success - Purpose: Report the win
            Ok(_) => Ok(true),
            // Arm for an existing object or a failed precondition - Purpose: Report the lost race
            Err(object_store::Error::AlreadyExists { .. }) | Err(object_store::Error::Precondition { .. }) => Ok(false),
            // Arm for any other failure - Purpose: Map it to a storage error
            Err(failure) => Err(self.storage_object_store_map_error(&failure, "write an object")),
        }
    }
    // Define a function called storage_object_store_sequences with parameters family and key - Purpose: List the position numbers of one chain in order
    fn storage_object_store_sequences(&self, family: Family, key: &str) -> LedgerResult<Vec<u64>> {
        // Create the folder tail - Purpose: Know which chain to list
        let folder = Self::storage_object_store_chain_tail(family, key);
        // Create the positions - Purpose: Pick out record objects by name and ignore anything else
        let mut positions: Vec<u64> = self.storage_object_store_list_tails(&folder)?.iter().filter_map(|name| name.strip_prefix(&format!("{}/", folder))).filter_map(|file| file.strip_suffix(".json")).filter(|digits| digits.len() == 12 && digits.bytes().all(|byte| byte.is_ascii_digit())).filter_map(|digits| digits.parse::<u64>().ok()).collect();
        // Sort the positions - Purpose: Give records in chain order
        positions.sort();
        // Return the positions - Purpose: Hand back the ordered list
        Ok(positions)
    }
}

// Implement the store interface for the object store ledger - Purpose: Make any object store a ledger store
impl LedgerStore for ObjectStoreLedger {
    // Define reading the head - Purpose: Read only the newest object
    fn ledger_store_read_head(&self, family: Family, key: &str) -> LedgerResult<Option<Value>> {
        // Create the last position - Purpose: Find the newest record
        let last = self.storage_object_store_sequences(family, key)?.last().copied();
        // Return the newest record or none - Purpose: Give the head
        match last {
            // Arm for a chain with records - Purpose: Read the newest one
            Some(sequence) => self.ledger_store_read_record(family, key, sequence),
            // Arm for an empty chain - Purpose: Report none
            None => Ok(None),
        }
    }
    // Define create-if-absent - Purpose: Append safely even when writers race
    fn ledger_store_append_if_absent(&self, family: Family, key: &str, sequence: u64, record: &Value) -> LedgerResult<bool> {
        // Create the object tail - Purpose: Name the object by chain and zero-padded position
        let tail = format!("{}/{:012}.json", Self::storage_object_store_chain_tail(family, key), sequence);
        // Return the create-only result - Purpose: True means this writer appended
        self.storage_object_store_create_only(&tail, canonical_json_serialize(record))
    }
    // Define reading one record - Purpose: Let checkpoints compare a head
    fn ledger_store_read_record(&self, family: Family, key: &str, sequence: u64) -> LedgerResult<Option<Value>> {
        // Return the parsed object when it exists - Purpose: Give the stored record
        self.storage_object_store_read_value(&format!("{}/{:012}.json", Self::storage_object_store_chain_tail(family, key), sequence))
    }
    // Define reading a chain - Purpose: Give records in order
    fn ledger_store_read_chain(&self, family: Family, key: &str) -> LedgerResult<Vec<Value>> {
        // Create the records list - Purpose: Collect the chain
        let mut records = Vec::new();
        // Loop block: For each position in order - Purpose: Read every record
        for sequence in self.storage_object_store_sequences(family, key)? {
            // Add the record or null when it cannot be parsed - Purpose: Let verification report problems
            records.push(self.ledger_store_read_record(family, key, sequence)?.unwrap_or(Value::Null));
        }
        // Return the records - Purpose: Hand back the chain
        Ok(records)
    }
    // Define listing chains - Purpose: Let verification visit every chain
    fn ledger_store_list_chains(&self) -> LedgerResult<Vec<(Family, String)>> {
        // Create a list called chains - Purpose: Collect them
        let mut chains: Vec<(Family, String)> = Vec::new();
        // Loop block: For each object name under the records folder - Purpose: Pick out the family and the encoded key
        for name in self.storage_object_store_list_tails("records")? {
            // Split the name into parts - Purpose: Read the family and key segments
            let parts: Vec<&str> = name.split('/').collect();
            // Conditional block: If the name has a known family and a key segment - Purpose: Ignore stray objects
            if let (Some(family), true) = (parts.get(1).and_then(|text| data_model_family_from_name(text)), parts.len() >= 4) {
                // Create the chain - Purpose: Pair the family with the decoded key
                let chain = (family, storage_object_store_decode_key(parts[2]));
                // Conditional block: If the chain is new - Purpose: List each chain once
                if !chains.contains(&chain) {
                    // Add the chain - Purpose: Include it
                    chains.push(chain);
                }
            }
        }
        // Sort the chains by family name then key - Purpose: Keep output deterministic and identical to the local adapter
        chains.sort_by(|left, right| (data_model_family_name(left.0), &left.1).cmp(&(data_model_family_name(right.0), &right.1)));
        // Return the chains - Purpose: Hand back the list
        Ok(chains)
    }
    // Define describing capabilities - Purpose: Say what an object store can promise
    fn ledger_store_describe_capabilities(&self) -> StoreCapabilities {
        // Return the capabilities - Purpose: Create-if-absent is available, but write-once locks are not checked, so the promise is not made
        StoreCapabilities { create_if_absent: true, write_once: false }
    }
    // Define reading metadata - Purpose: Know whether the ledger exists
    fn ledger_store_read_metadata(&self) -> LedgerResult<Option<Value>> {
        // Return the parsed metadata object when it exists - Purpose: Give the stored metadata
        self.storage_object_store_read_value("metadata.json")
    }
    // Define writing metadata - Purpose: Refuse to overwrite
    fn ledger_store_write_metadata(&self, metadata: &Value) -> LedgerResult<bool> {
        // Return the create-only result - Purpose: False means a ledger already exists
        self.storage_object_store_create_only("metadata.json", canonical_json_serialize(metadata))
    }
}
