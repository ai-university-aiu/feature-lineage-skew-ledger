// Import the file system and path types - Purpose: Store each record as one read-only file
use std::fs;
// Import the path types - Purpose: Build file locations
use std::path::{Path, PathBuf};
// Import the JSON value type - Purpose: Records are JSON documents
use serde_json::Value;
// Import the canonical text maker - Purpose: Write records in their canonical form
use crate::canonical_json::canonical_json_serialize;
// Import family helpers - Purpose: Name folders after families
use crate::data_model::{data_model_family_name, Family, DATA_MODEL_FAMILIES};
// Import the error types - Purpose: Report failures
use crate::error_model::{error_model_storage, LedgerResult};
// Import the repeated key checker - Purpose: Refuse a stored record that repeats a key, since tampered storage must fail loudly
use crate::repeated_key_checking::repeated_key_checking_check_bytes;
// Import the store interface - Purpose: Implement it
use crate::ledger_store::{LedgerStore, StoreCapabilities};

// Define the local store structure - Purpose: Hold the root folder of one ledger
pub struct LocalDirectoryStore {
    // Field holding the root folder - Purpose: Every file lives under it
    root: PathBuf,
}

// Define a function called storage_local_directory_open with parameters location and create - Purpose: Open a ledger folder, creating it when asked
pub fn storage_local_directory_open(location: &str, create: bool) -> LedgerResult<LocalDirectoryStore> {
    // Create a path variable called root - Purpose: Name the folder
    let root = PathBuf::from(location);
    // Conditional block: If creation is asked for - Purpose: Make the folder tree if needed
    if create {
        // Create the records folder tree - Purpose: Give records a place to live
        fs::create_dir_all(root.join("records")).map_err(|failure| error_model_storage(&format!("cannot create the ledger folder: {}", failure), location))?;
    }
    // Return the store - Purpose: Hand back the opened store
    Ok(LocalDirectoryStore { root })
}

// Define a function called storage_local_directory_encode_key with parameter key - Purpose: Make a chain key safe to use as a folder name
pub fn storage_local_directory_encode_key(key: &str) -> String {
    // Return the key with unsafe bytes written as percent codes - Purpose: Keep folder names portable and reversible
    key.bytes().map(|byte| if byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-' { (byte as char).to_string() } else { format!("%{:02X}", byte) }).collect::<String>()
}

// Define a function called storage_local_directory_decode_key with parameter name - Purpose: Reverse the folder name encoding
fn storage_local_directory_decode_key(name: &str) -> String {
    // Create a byte list called bytes - Purpose: Rebuild the original bytes
    let mut bytes: Vec<u8> = Vec::new();
    // Create a list of the name bytes - Purpose: Walk them by position
    let source = name.as_bytes();
    // Create a number variable called position - Purpose: Walk through the name
    let mut position = 0;
    // Loop block: While position is inside the name - Purpose: Decode every byte
    while position < source.len() {
        // Conditional block: If this is a percent code - Purpose: Decode the two hexadecimal digits
        if source[position] == b'%' && position + 2 < source.len() {
            // Decode the two characters after the percent sign - Purpose: Recover the byte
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

// Implement the local directory operations - Purpose: Share path building among the interface methods
impl LocalDirectoryStore {
    // Define a function called storage_local_directory_chain_folder - Purpose: Build the folder of one chain
    fn storage_local_directory_chain_folder(&self, family: Family, key: &str) -> PathBuf {
        // Return the folder path - Purpose: One folder per chain
        self.root.join("records").join(data_model_family_name(family)).join(storage_local_directory_encode_key(key))
    }
    // Define a function called storage_local_directory_sequence_files - Purpose: List the position files of a chain in order
    fn storage_local_directory_sequence_files(&self, family: Family, key: &str) -> Vec<(u64, PathBuf)> {
        // Create a list called files - Purpose: Collect positions and paths
        let mut files: Vec<(u64, PathBuf)> = Vec::new();
        // Conditional block: If the folder can be listed - Purpose: Missing folders mean an empty chain
        if let Ok(listing) = fs::read_dir(self.storage_local_directory_chain_folder(family, key)) {
            // Loop block: For each file in the folder - Purpose: Pick out record files by name
            for item in listing.flatten() {
                // Create a text variable called name - Purpose: Read the file name
                let name = item.file_name().to_string_lossy().to_string();
                // Conditional block: If the name is digits followed by .json - Purpose: Skip temporary files
                if let Some(digits) = name.strip_suffix(".json").filter(|digits| digits.len() == 12 && digits.chars().all(|character| character.is_ascii_digit())) {
                    // Add the position and path - Purpose: Include this record
                    files.push((digits.parse::<u64>().unwrap_or(0), item.path()));
                }
            }
        }
        // Sort the files by position - Purpose: Give records in chain order
        files.sort();
        // Return the files - Purpose: Hand back the ordered list
        files
    }
}

// Define a function called storage_local_directory_read_file with parameter path - Purpose: Read one record file, giving null when it cannot be parsed and an error when it repeats a key
fn storage_local_directory_read_file(path: &Path) -> LedgerResult<Value> {
    // Create the file bytes - Purpose: Unreadable files stay null as before so verification can report them
    let Ok(bytes) = fs::read(path) else { return Ok(Value::Null) };
    // Conditional block: If the record repeats a key - Purpose: Never let the last copy silently win in a hash chained ledger
    if let Err(refusal) = repeated_key_checking_check_bytes(&bytes) {
        // Return a storage error - Purpose: Make verification and every read fail clearly, naming the key and the place
        return Err(error_model_storage(&format!("a stored record is refused: {}", refusal), &path.to_string_lossy()));
    }
    // Return the parsed file or null - Purpose: Let verification report unreadable records instead of crashing
    Ok(serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

// Implement the store interface for the local directory - Purpose: Make the folder a ledger store
impl LedgerStore for LocalDirectoryStore {
    // Define reading the head - Purpose: Read only the newest file
    fn ledger_store_read_head(&self, family: Family, key: &str) -> LedgerResult<Option<Value>> {
        // Return the last file parsed - Purpose: Give the head
        self.storage_local_directory_sequence_files(family, key).last().map(|(_, path)| storage_local_directory_read_file(path)).transpose()
    }
    // Define create-if-absent - Purpose: Append safely even when writers race
    fn ledger_store_append_if_absent(&self, family: Family, key: &str, sequence: u64, record: &Value) -> LedgerResult<bool> {
        // Create the chain folder path - Purpose: Know where to write
        let folder = self.storage_local_directory_chain_folder(family, key);
        // Create the folder - Purpose: Make sure it exists
        fs::create_dir_all(&folder).map_err(|failure| error_model_storage(&format!("cannot create a chain folder: {}", failure), key))?;
        // Create the final and temporary paths - Purpose: Write fully first, then publish atomically
        let final_path = folder.join(format!("{:012}.json", sequence));
        // Create the temporary path with a name no reader lists - Purpose: Keep half-written files invisible
        let temporary_path = folder.join(format!(".pending_{}_{}", std::process::id(), format!("{:?}", std::thread::current().id()).replace(|character: char| !character.is_ascii_alphanumeric(), "")));
        // Write the canonical text to the temporary file - Purpose: Hold the complete record before it becomes visible
        fs::write(&temporary_path, canonical_json_serialize(record)).map_err(|failure| error_model_storage(&format!("cannot write a record: {}", failure), key))?;
        // Link the temporary file to the final name - Purpose: Succeed only if the position is empty, atomically
        let linked = fs::hard_link(&temporary_path, &final_path);
        // Remove the temporary name - Purpose: Leave only the final file
        let _ = fs::remove_file(&temporary_path);
        // Conditional block: If linking worked - Purpose: Mark the record read-only and report the win
        if linked.is_ok() {
            // Read the file permissions - Purpose: Make them read-only
            if let Ok(metadata) = fs::metadata(&final_path) {
                // Create a permissions value set to read-only - Purpose: Discourage edits
                let mut permissions = metadata.permissions();
                // Set read-only - Purpose: Mark the record as write-once
                permissions.set_readonly(true);
                // Apply the permissions - Purpose: Make the mark real
                let _ = fs::set_permissions(&final_path, permissions);
            }
            // Return true - Purpose: Report the win
            return Ok(true);
        }
        // Conditional block: If the final file exists - Purpose: Report a lost race rather than an error
        if final_path.exists() {
            // Return false - Purpose: Report already exists
            return Ok(false);
        }
        // Return a storage error - Purpose: Report a real failure
        Err(error_model_storage("cannot publish a record", key))
    }
    // Define reading one record - Purpose: Let checkpoints compare a head
    fn ledger_store_read_record(&self, family: Family, key: &str, sequence: u64) -> LedgerResult<Option<Value>> {
        // Create the path of the position - Purpose: Know which file to read
        let path = self.storage_local_directory_chain_folder(family, key).join(format!("{:012}.json", sequence));
        // Return the parsed file when it exists - Purpose: Give the stored record
        if path.exists() { storage_local_directory_read_file(&path).map(Some) } else { Ok(None) }
    }
    // Define reading a chain - Purpose: Give records in order
    fn ledger_store_read_chain(&self, family: Family, key: &str) -> LedgerResult<Vec<Value>> {
        // Return every file parsed in position order - Purpose: Give the whole chain
        self.storage_local_directory_sequence_files(family, key).iter().map(|(_, path)| storage_local_directory_read_file(path)).collect()
    }
    // Define listing chains - Purpose: Let verification visit every chain
    fn ledger_store_list_chains(&self) -> LedgerResult<Vec<(Family, String)>> {
        // Create a list called chains - Purpose: Collect them
        let mut chains: Vec<(Family, String)> = Vec::new();
        // Loop block: For each family - Purpose: Look in its folder
        for family in DATA_MODEL_FAMILIES {
            // Conditional block: If the family folder can be listed - Purpose: Missing folders mean no chains
            if let Ok(listing) = fs::read_dir(self.root.join("records").join(data_model_family_name(family))) {
                // Loop block: For each chain folder - Purpose: Decode its key
                for item in listing.flatten() {
                    // Add the family and decoded key - Purpose: Include the chain
                    chains.push((family, storage_local_directory_decode_key(&item.file_name().to_string_lossy())));
                }
            }
        }
        // Sort the chains by family name then key - Purpose: Keep output deterministic
        chains.sort_by(|left, right| (data_model_family_name(left.0), &left.1).cmp(&(data_model_family_name(right.0), &right.1)));
        // Return the chains - Purpose: Hand back the list
        Ok(chains)
    }
    // Define describing capabilities - Purpose: Say what a local folder can promise
    fn ledger_store_describe_capabilities(&self) -> StoreCapabilities {
        // Return the capabilities - Purpose: Read-only file marks count as write-once here, which is weak against the folder owner
        StoreCapabilities { create_if_absent: true, write_once: true }
    }
    // Define reading metadata - Purpose: Know whether the ledger exists
    fn ledger_store_read_metadata(&self) -> LedgerResult<Option<Value>> {
        // Create the metadata path - Purpose: Know which file to read
        let path = self.root.join("metadata.json");
        // Return the parsed file when it exists - Purpose: Give the stored metadata
        if path.exists() { storage_local_directory_read_file(&path).map(Some) } else { Ok(None) }
    }
    // Define writing metadata - Purpose: Refuse to overwrite
    fn ledger_store_write_metadata(&self, metadata: &Value) -> LedgerResult<bool> {
        // Create the metadata path - Purpose: Know where to write
        let path = self.root.join("metadata.json");
        // Open the file only if it does not exist - Purpose: Never overwrite an existing ledger
        let opened = fs::OpenOptions::new().write(true).create_new(true).open(&path);
        // Conditional block: Match on the open result - Purpose: Write or report that it exists
        match opened {
            // Arm for a new file - Purpose: Write the metadata
            Ok(mut file) => {
                // Write the canonical text - Purpose: Store the metadata
                std::io::Write::write_all(&mut file, canonical_json_serialize(metadata).as_bytes()).map_err(|failure| error_model_storage(&format!("cannot write metadata: {}", failure), "metadata"))?;
                // Return true - Purpose: Report success
                Ok(true)
            }
            // Arm for an existing file - Purpose: Report that it exists
            Err(_) => Ok(false),
        }
    }
}
