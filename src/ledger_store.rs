// Import the JSON value type - Purpose: Records travel through the interface as JSON documents
use serde_json::Value;
// Import the family type and the error types - Purpose: Name chains and report failures
use crate::data_model::Family;
// Import the error types - Purpose: Report failures
use crate::error_model::{error_model_new, error_model_storage, ErrorKind, LedgerError, LedgerResult};
// Import the location parser - Purpose: Tell local folders from cloud locations once, up front
use crate::location_parsing::{location_parsing_describe, location_parsing_parse, CloudLocation, CloudPlatform, ParsedLocation};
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

// Define the largest object size a cloud ledger will read - Purpose: Apply the tool's existing input size limit before reading into memory
#[cfg(feature = "object_store_adapter")]
// Declare the constant itself - Purpose: Name the size limit for cloud objects
pub const LEDGER_STORE_MAXIMUM_OBJECT_BYTES: u64 = crate::input_readers::INPUT_READERS_MAXIMUM_BYTES;

// Define a function called ledger_store_not_built with parameter location - Purpose: Say plainly that an adapter is not in this build, exactly as version 0.1.0 did
fn ledger_store_not_built(location: &str) -> LedgerError {
    // Return a storage error - Purpose: Never pretend to support an adapter that is not built
    error_model_storage("this storage adapter is not built in version 0.1.0; use a local path", location.split("://").next().unwrap_or(""))
}

// Define a function called ledger_store_open_google with parameters location and text - Purpose: Open a Google Cloud Storage ledger when that feature is built in
#[cfg(feature = "google_cloud")]
// Define the function itself - Purpose: Provide this feature variant of the opener
fn ledger_store_open_google(location: &CloudLocation, text: &str) -> LedgerResult<Box<dyn LedgerStore>> {
    // Return the wrapped client - Purpose: Use the Google platform adapter
    Ok(Box::new(crate::storage_object_store::storage_object_store_new(crate::platform_google_cloud::platform_google_cloud_open(location)?, &location.path, text, LEDGER_STORE_MAXIMUM_OBJECT_BYTES)?))
}
// Define the same function for builds without the feature - Purpose: Refuse exactly as before
#[cfg(not(feature = "google_cloud"))]
// Define the function itself - Purpose: Provide this feature variant of the opener
fn ledger_store_open_google(_location: &CloudLocation, text: &str) -> LedgerResult<Box<dyn LedgerStore>> {
    // Return the not built error - Purpose: Keep the default build unchanged
    Err(ledger_store_not_built(text))
}

// Define a function called ledger_store_open_amazon with parameters location and text - Purpose: Open an Amazon S3 ledger when that feature is built in
#[cfg(feature = "amazon_web_services")]
// Define the function itself - Purpose: Provide this feature variant of the opener
fn ledger_store_open_amazon(location: &CloudLocation, text: &str) -> LedgerResult<Box<dyn LedgerStore>> {
    // Return the wrapped client - Purpose: Use the Amazon platform adapter
    Ok(Box::new(crate::storage_object_store::storage_object_store_new(crate::platform_amazon_web_services::platform_amazon_web_services_open(location)?, &location.path, text, LEDGER_STORE_MAXIMUM_OBJECT_BYTES)?))
}
// Define the same function for builds without the feature - Purpose: Refuse exactly as before
#[cfg(not(feature = "amazon_web_services"))]
// Define the function itself - Purpose: Provide this feature variant of the opener
fn ledger_store_open_amazon(_location: &CloudLocation, text: &str) -> LedgerResult<Box<dyn LedgerStore>> {
    // Return the not built error - Purpose: Keep the default build unchanged
    Err(ledger_store_not_built(text))
}

// Define a function called ledger_store_open_azure with parameters location and text - Purpose: Open an Azure Blob Storage ledger when that feature is built in
#[cfg(feature = "microsoft_azure")]
// Define the function itself - Purpose: Provide this feature variant of the opener
fn ledger_store_open_azure(location: &CloudLocation, text: &str) -> LedgerResult<Box<dyn LedgerStore>> {
    // Return the wrapped client - Purpose: Use the Azure platform adapter
    Ok(Box::new(crate::storage_object_store::storage_object_store_new(crate::platform_microsoft_azure::platform_microsoft_azure_open(location)?, &location.path, text, LEDGER_STORE_MAXIMUM_OBJECT_BYTES)?))
}
// Define the same function for builds without the feature - Purpose: Refuse exactly as before
#[cfg(not(feature = "microsoft_azure"))]
// Define the function itself - Purpose: Provide this feature variant of the opener
fn ledger_store_open_azure(_location: &CloudLocation, text: &str) -> LedgerResult<Box<dyn LedgerStore>> {
    // Return the not built error - Purpose: Keep the default build unchanged
    Err(ledger_store_not_built(text))
}

// Define a function called ledger_store_open_cloud with parameters location and text - Purpose: Pick the platform adapter for a parsed cloud location
fn ledger_store_open_cloud(location: &CloudLocation, text: &str) -> LedgerResult<Box<dyn LedgerStore>> {
    // Conditional block: Match on the platform - Purpose: Send each location to its own adapter
    match location.platform {
        // Arm for Google - Purpose: Use the Google adapter
        CloudPlatform::GoogleCloud => ledger_store_open_google(location, text),
        // Arm for Amazon - Purpose: Use the Amazon adapter
        CloudPlatform::AmazonWebServices => ledger_store_open_amazon(location, text),
        // Arm for Azure - Purpose: Use the Azure adapter
        CloudPlatform::MicrosoftAzure => ledger_store_open_azure(location, text),
    }
}

// Define a function called ledger_store_open with parameters location and create - Purpose: Open the store a location names, or refuse plainly when its adapter is not built
pub fn ledger_store_open(location: &str, create: bool) -> LedgerResult<Box<dyn LedgerStore>> {
    // Conditional block: If the location names a database form - Purpose: Say honestly that this adapter is not built
    if location.starts_with("postgresql://") {
        // Return a storage error - Purpose: Never pretend to support an adapter that is not built
        return Err(ledger_store_not_built(location));
    }
    // Create the store from the parsed location - Purpose: Use a cloud adapter or the local folder adapter
    let store: Box<dyn LedgerStore> = match location_parsing_parse(location)? {
        // Arm for a cloud location - Purpose: Use the platform adapter, or refuse when it is not built in
        ParsedLocation::Cloud(cloud) => ledger_store_open_cloud(&cloud, &location_parsing_describe(&cloud))?,
        // Arm for a local path - Purpose: Use the open source baseline adapter
        ParsedLocation::LocalPath(path) => Box::new(storage_local_directory_open(&path, create)?),
    };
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
    Ok(store)
}
