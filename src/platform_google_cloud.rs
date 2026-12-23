// Import the shared pointer - Purpose: Hand the client back as one neutral store
use std::sync::Arc;
// Import the Google client builder and the neutral store trait - Purpose: Build the client from the standard credential search
use object_store::gcp::GoogleCloudStorageBuilder;
// Import the neutral store trait - Purpose: Name the common client type
use object_store::ObjectStore;
// Import the error helper - Purpose: Report a failure to build with exit code three
use crate::error_model::{error_model_storage, LedgerResult};
// Import the location types - Purpose: Read the bucket from the parsed location
use crate::location_parsing::{location_parsing_describe, CloudLocation};

// Define a function called platform_google_cloud_open with parameter location - Purpose: Build a Google Cloud Storage client that finds credentials in the standard places only
pub fn platform_google_cloud_open(location: &CloudLocation) -> LedgerResult<Arc<dyn ObjectStore>> {
    // Create the client from the environment - Purpose: The standard search reads GOOGLE_APPLICATION_CREDENTIALS, GOOGLE_SERVICE_ACCOUNT, and the attached service identity, so the core never sees a credential
    let built = GoogleCloudStorageBuilder::from_env().with_bucket_name(&location.container).build();
    // Return the client or a secret-free storage error - Purpose: Never echo the builder failure text, which could name credential settings
    built.map(|client| Arc::new(client) as Arc<dyn ObjectStore>).map_err(|_| error_model_storage("cannot set up the Google Cloud Storage client: no usable credentials or settings were found", &location_parsing_describe(location)))
}
