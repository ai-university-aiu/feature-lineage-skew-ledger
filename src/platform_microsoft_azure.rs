// Import the shared pointer - Purpose: Hand the client back as one neutral store
use std::sync::Arc;
// Import the Azure client builder and the neutral store trait - Purpose: Build the client from the standard credential search
use object_store::azure::MicrosoftAzureBuilder;
// Import the neutral store trait - Purpose: Name the common client type
use object_store::ObjectStore;
// Import the error helper - Purpose: Report a failure to build with exit code three
use crate::error_model::{error_model_storage, LedgerResult};
// Import the location types - Purpose: Read the container and account from the parsed location
use crate::location_parsing::{location_parsing_describe, CloudLocation};

// Define a function called platform_microsoft_azure_open with parameter location - Purpose: Build an Azure Blob Storage client that finds credentials in the standard places only
pub fn platform_microsoft_azure_open(location: &CloudLocation) -> LedgerResult<Arc<dyn ObjectStore>> {
    // Create the client from the environment - Purpose: The standard search reads the AZURE_ variables and the attached identity, so the core never sees a credential
    let builder = MicrosoftAzureBuilder::from_env().with_container_name(&location.container).with_account(location.account.clone().unwrap_or_default());
    // Create the built client - Purpose: Check the settings are complete
    let built = builder.build();
    // Return the client or a secret-free storage error - Purpose: Never echo the builder failure text, which could name credential settings
    built.map(|client| Arc::new(client) as Arc<dyn ObjectStore>).map_err(|_| error_model_storage("cannot set up the Azure Blob Storage client: no usable credentials or settings were found", &location_parsing_describe(location)))
}
