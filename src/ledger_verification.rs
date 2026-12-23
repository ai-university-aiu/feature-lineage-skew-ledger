// Import the JSON value type and macro - Purpose: Build the verification report
use serde_json::{json, Value};
// Import the checkpoint helpers - Purpose: Check the latest checkpoint
use crate::checkpoint::{checkpoint_latest, checkpoint_verify};
// Import the record helpers - Purpose: Sort and read problems
use crate::data_model::{data_model_number, data_model_text};
// Import the error type - Purpose: Report failures
use crate::error_model::LedgerResult;
// Import the chain verifier - Purpose: Check every chain
use crate::hash_chain::hash_chain_verify_chain;
// Import the store interface - Purpose: Read chains
use crate::ledger_store::LedgerStore;

// Define a function called ledger_verification_build_report with parameters problems, chains_checked, and records_checked - Purpose: Build a verification_report the same way for ledgers and bundles
pub fn ledger_verification_build_report(mut problems: Vec<Value>, chains_checked: usize, records_checked: usize) -> Value {
    // Sort the problems by family, key, position, and type - Purpose: Keep the report deterministic
    problems.sort_by(|left, right| (data_model_text(left, "chain_family"), data_model_text(left, "chain_key"), data_model_number(left, "sequence_number"), data_model_text(left, "problem_type"), data_model_text(left, "message")).cmp(&(data_model_text(right, "chain_family"), data_model_text(right, "chain_key"), data_model_number(right, "sequence_number"), data_model_text(right, "problem_type"), data_model_text(right, "message"))));
    // Return the report - Purpose: A pass has no problems
    json!({"verdict": if problems.is_empty() { "pass" } else { "fail" }, "chains_checked": chains_checked, "records_checked": records_checked, "problems": problems})
}

// Define a function called ledger_verification_verify_all with parameter store - Purpose: Walk every chain, check every hash and link, and check the latest checkpoint
pub fn ledger_verification_verify_all(store: &dyn LedgerStore) -> LedgerResult<Value> {
    // Create a list called problems - Purpose: Collect every problem
    let mut problems: Vec<Value> = Vec::new();
    // Create the chains - Purpose: Visit each one
    let chains = store.ledger_store_list_chains()?;
    // Create a number variable called records_checked - Purpose: Count the records walked
    let mut records_checked = 0;
    // Loop block: For each chain - Purpose: Verify it
    for (family, key) in &chains {
        // Add the chain problems - Purpose: Include them
        problems.extend(hash_chain_verify_chain(store, *family, key)?);
        // Add the chain length - Purpose: Keep the count honest
        records_checked += store.ledger_store_read_chain(*family, key)?.len();
    }
    // Conditional block: If a checkpoint exists - Purpose: Check that no chain was cut short
    if let Some(latest) = checkpoint_latest(store)?.filter(|value| value.is_object()) {
        // Add the checkpoint problems - Purpose: Include them
        problems.extend(checkpoint_verify(store, &latest)?);
    }
    // Return the report - Purpose: Give the verdict
    Ok(ledger_verification_build_report(problems, chains.len(), records_checked))
}
