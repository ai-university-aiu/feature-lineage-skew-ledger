// Import the JSON value type - Purpose: Records travel through the interface as JSON documents
use serde_json::Value;
// Import the family type and the error types - Purpose: Name chains and report failures
use crate::data_model::Family;
// Import the error types - Purpose: Report failures
use crate::error_model::{error_model_new, error_model_storage, ErrorKind, LedgerResult};
// Import the local directory adapter - Purpose: Open the open source baseline store
use crate::storage_local_directory::storage_local_directory_open;

// Define the capabilities structure - Purpose: Let the tool know what a store can promise
#[derive(Clone, Copy, Debug)]
// Declare the struct itself - Purpose: Name the type that reports capabilities
pub struct StoreCapabilities {
    // Field saying whether a position can be created only if absent - Purpose: This is what makes concurrent writers safe
    pub create_if_absent: bool,
    // Field saying whether the store proves write-once behavior - Purpose: Needed by require_write_once
    pub write_once: bool,
}

// Define the storage interface - Purpose: Hide where records live behind a stable, narrow set of operations
pub trait LedgerStore {
    // Declare reading the newest record of a chain - Purpose: Find the position to append after
    fn ledger_store_read_head(&self, family: Family, key: &str) -> LedgerResult<Option<Value>>;
    // Declare creating a record at a position only if the position is empty - Purpose: The one operation that makes writers safe; true means appended
    fn ledger_store_append_if_absent(&self, family: Family, key: &str, sequence: u64, record: &Value) -> LedgerResult<bool>;
    // Declare reading one record by position - Purpose: Let checkpoints compare a head
    fn ledger_store_read_record(&self, family: Family, key: &str, sequence: u64) -> LedgerResult<Option<Value>>;
    // Declare reading a whole chain in order - Purpose: Support verification, queries, and audits
    fn ledger_store_read_chain(&self, family: Family, key: &str) -> LedgerResult<Vec<Value>>;
    // Declare listing every chain sorted by family name and key - Purpose: Let checkpoints and verification visit every chain
    fn ledger_store_list_chains(&self) -> LedgerResult<Vec<(Family, String)>>;
    // Declare describing what the store can promise - Purpose: Enforce the write-once setting
    fn ledger_store_describe_capabilities(&self) -> StoreCapabilities;
    // Declare reading the ledger metadata - Purpose: Know whether a ledger exists here
    fn ledger_store_read_metadata(&self) -> LedgerResult<Option<Value>>;
    // Declare writing the ledger metadata only if absent - Purpose: Let initialize refuse an existing ledger
    fn ledger_store_write_metadata(&self, metadata: &Value) -> LedgerResult<bool>;
    // Define reading every record of every chain with a default - Purpose: Support exports and views for any adapter
    fn ledger_store_read_all_records(&self) -> LedgerResult<Vec<Value>> {
        // Create a list variable called records with initial value empty - Purpose: Collect every record
        let mut records = Vec::new();
        // Loop block: For each chain in the store - Purpose: Visit every chain once
        for (family, key) in self.ledger_store_list_chains()? {
            // Add the chain records to records - Purpose: Include them in the result
            records.extend(self.ledger_store_read_chain(family, &key)?);
        }
        // Return records to the calling function - Purpose: Hand back everything
        Ok(records)
    }
}

// Define a function called ledger_store_open with parameters location and create - Purpose: Open the store a location names, or refuse plainly when its adapter is not built
pub fn ledger_store_open(location: &str, create: bool) -> LedgerResult<Box<dyn LedgerStore>> {
    // Conditional block: If the location names a cloud or database form - Purpose: Say honestly that these adapters are not built
    if ["gs://", "s3://", "abfss://", "postgresql://"].iter().any(|prefix| location.starts_with(prefix)) {
        // Return a storage error - Purpose: Never pretend to support an adapter that is not built
        return Err(error_model_storage("this storage adapter is not built in version 0.1.0; use a local path", location.split("://").next().unwrap_or("")));
    }
    // Create the local store - Purpose: Use the open source baseline adapter
    let store = storage_local_directory_open(location, create)?;
    // Create a value called metadata read from the store - Purpose: Check the ledger exists and its write-once promise can be kept
    let metadata = store.ledger_store_read_metadata()?;
    // Conditional block: If no ledger exists and creation was not asked for - Purpose: Fail with a clear message instead of guessing
    if metadata.is_none() && !create {
        // Return a storage error - Purpose: Tell the person to run initialize
        return Err(error_model_storage("no ledger exists at this location; run initialize first", location));
    }
    // Conditional block: If the ledger needs write-once storage that cannot prove it - Purpose: Refuse to start rather than weaken the promise
    if metadata.as_ref().map(|value| value.get("require_write_once") == Some(&Value::Bool(true))).unwrap_or(false) && !store.ledger_store_describe_capabilities().write_once {
        // Return a configuration error - Purpose: Enforce retention_enforcement
        return Err(error_model_new(ErrorKind::StorageUnavailable, "this ledger requires write-once storage and the store cannot prove it", location));
    }
    // Return the store to the calling function - Purpose: Hand back the opened store
    Ok(Box::new(store))
}
