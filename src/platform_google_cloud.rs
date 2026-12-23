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

// Define a function called platform_google_cloud_emulator_url with no parameters - Purpose: Read the standard emulator variable that Google's own tools use, and turn it into a web address
pub fn platform_google_cloud_emulator_url() -> Option<String> {
    // Read the variable - Purpose: STORAGE_EMULATOR_HOST is the documented convention for storage emulators, such as 127.0.0.1:4443
    let host = std::env::var("STORAGE_EMULATOR_HOST").ok()?;
    // Trim it - Purpose: An empty value means no emulator
    let trimmed = host.trim().trim_end_matches('/');
    // Conditional block: If the value is empty - Purpose: Use the real service
    if trimmed.is_empty() {
        // Return nothing - Purpose: No emulator is named
        return None;
    }
    // Return the address with a scheme - Purpose: The emulator convention allows a bare host and port, which means plain http
    Some(if trimmed.contains("://") { trimmed.to_string() } else { format!("http://{}", trimmed) })
}

// Define a function called platform_google_cloud_open with parameter location - Purpose: Build a Google Cloud Storage client that finds credentials in the standard places only
pub fn platform_google_cloud_open(location: &CloudLocation) -> LedgerResult<Arc<dyn ObjectStore>> {
    // Create the client builder from the environment - Purpose: The standard search reads GOOGLE_APPLICATION_CREDENTIALS, GOOGLE_SERVICE_ACCOUNT, and the attached service identity, so the core never sees a credential
    let mut builder = GoogleCloudStorageBuilder::from_env().with_bucket_name(&location.container);
    // Conditional block: If an emulator is named - Purpose: Talk to that address with no credentials, and never ask the cloud metadata address for a token
    if let Some(address) = platform_google_cloud_emulator_url() {
        // Point at the emulator - Purpose: Send every request to the named address with an empty token, so no token request is ever made
        builder = builder.with_base_url(&address).with_skip_signature(true).with_credentials(Arc::new(object_store::StaticCredentialProvider::new(object_store::gcp::GcpCredential { bearer: String::new() })));
    }
    // Create the built client - Purpose: Check the settings are complete
    let built = builder.build();
    // Return the client or a secret-free storage error - Purpose: Never echo the builder failure text, which could name credential settings
    built.map(|client| Arc::new(client) as Arc<dyn ObjectStore>).map_err(|_| error_model_storage("cannot set up the Google Cloud Storage client: no usable credentials or settings were found", &location_parsing_describe(location)))
}
