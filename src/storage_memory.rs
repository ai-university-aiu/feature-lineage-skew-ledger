// Import the ordered map and the lock - Purpose: Hold records in memory safely across threads
use std::collections::BTreeMap;
// Import the lock - Purpose: Share the maps safely across writer threads
use std::sync::Mutex;
// Import the JSON value type - Purpose: Records are JSON documents
use serde_json::Value;
// Import the family helpers - Purpose: Sort chains by family name
use crate::data_model::{data_model_family_name, Family};
// Import the result type - Purpose: Match the interface signatures
use crate::error_model::LedgerResult;
// Import the interface and capabilities - Purpose: Implement the store interface
use crate::ledger_store::{LedgerStore, StoreCapabilities};

// Define the in-memory store structure - Purpose: A real store used by tests and as a fast reference implementation
#[derive(Default)]
// Declare the struct itself - Purpose: Name the in-memory store type
pub struct MemoryStore {
    // Field holding every chain keyed by family name and key - Purpose: Keep chains sorted
    chains: Mutex<BTreeMap<(String, String), BTreeMap<u64, Value>>>,
    // Field holding the metadata - Purpose: Mimic the metadata file
    metadata: Mutex<Option<Value>>,
}

// Define a function called storage_memory_new - Purpose: Create an empty in-memory store
pub fn storage_memory_new() -> MemoryStore {
    // Return a default store - Purpose: Start with nothing recorded
    MemoryStore::default()
}

// Implement the store interface for the memory store - Purpose: Let every module run against memory in tests
impl LedgerStore for MemoryStore {
    // Define reading the head - Purpose: Return the highest position
    fn ledger_store_read_head(&self, family: Family, key: &str) -> LedgerResult<Option<Value>> {
        // Lock the chains - Purpose: Read consistently
        let chains = self.chains.lock().unwrap();
        // Return the last record of the chain if any - Purpose: Give the head
        Ok(chains.get(&(data_model_family_name(family).to_string(), key.to_string())).and_then(|chain| chain.values().last().cloned()))
    }
    // Define create-if-absent - Purpose: Mimic the object store precondition
    fn ledger_store_append_if_absent(&self, family: Family, key: &str, sequence: u64, record: &Value) -> LedgerResult<bool> {
        // Lock the chains - Purpose: Make the check and the insert one step
        let mut chains = self.chains.lock().unwrap();
        // Find or create the chain - Purpose: Hold the new record
        let chain = chains.entry((data_model_family_name(family).to_string(), key.to_string())).or_default();
        // Conditional block: If the position is taken - Purpose: Report already exists
        if chain.contains_key(&sequence) {
            // Return false - Purpose: Tell the caller it lost the race
            return Ok(false);
        }
        // Insert the record - Purpose: Append it
        chain.insert(sequence, record.clone());
        // Return true - Purpose: Tell the caller it won
        Ok(true)
    }
    // Define reading one record - Purpose: Let checkpoints compare a head
    fn ledger_store_read_record(&self, family: Family, key: &str, sequence: u64) -> LedgerResult<Option<Value>> {
        // Lock the chains - Purpose: Read consistently
        let chains = self.chains.lock().unwrap();
        // Return the record at the position - Purpose: Give the stored value
        Ok(chains.get(&(data_model_family_name(family).to_string(), key.to_string())).and_then(|chain| chain.get(&sequence).cloned()))
    }
    // Define reading a chain - Purpose: Give records in order
    fn ledger_store_read_chain(&self, family: Family, key: &str) -> LedgerResult<Vec<Value>> {
        // Lock the chains - Purpose: Read consistently
        let chains = self.chains.lock().unwrap();
        // Return the records in position order - Purpose: Give the whole chain
        Ok(chains.get(&(data_model_family_name(family).to_string(), key.to_string())).map(|chain| chain.values().cloned().collect()).unwrap_or_default())
    }
    // Define listing chains - Purpose: Let verification visit every chain
    fn ledger_store_list_chains(&self) -> LedgerResult<Vec<(Family, String)>> {
        // Lock the chains - Purpose: Read consistently
        let chains = self.chains.lock().unwrap();
        // Return the chains in sorted order - Purpose: Keep output deterministic
        Ok(chains.keys().filter_map(|(name, key)| crate::data_model::data_model_family_from_name(name).map(|family| (family, key.clone()))).collect())
    }
    // Define describing capabilities - Purpose: Say what memory can promise
    fn ledger_store_describe_capabilities(&self) -> StoreCapabilities {
        // Return the capabilities - Purpose: Memory has create-if-absent but is not write-once
        StoreCapabilities { create_if_absent: true, write_once: false }
    }
    // Define reading metadata - Purpose: Know whether the ledger exists
    fn ledger_store_read_metadata(&self) -> LedgerResult<Option<Value>> {
        // Return a copy of the metadata - Purpose: Give the stored value
        Ok(self.metadata.lock().unwrap().clone())
    }
    // Define writing metadata - Purpose: Refuse to overwrite
    fn ledger_store_write_metadata(&self, metadata: &Value) -> LedgerResult<bool> {
        // Lock the metadata - Purpose: Make the check and the write one step
        let mut slot = self.metadata.lock().unwrap();
        // Conditional block: If metadata already exists - Purpose: Never overwrite
        if slot.is_some() {
            // Return false - Purpose: Report that it exists
            return Ok(false);
        }
        // Store the metadata - Purpose: Create the ledger
        *slot = Some(metadata.clone());
        // Return true - Purpose: Report success
        Ok(true)
    }
}
