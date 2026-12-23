// Import the JSON value type and macro - Purpose: Build and read checkpoints
use serde_json::{json, Value};
// Import the record helpers - Purpose: Read and describe records
use crate::data_model::{data_model_family_from_name, data_model_family_name, data_model_identifier_field, data_model_number, data_model_problem, data_model_text, Family};
// Import the error types - Purpose: Report failures
use crate::error_model::LedgerResult;
// Import the append function - Purpose: Add the checkpoint to its chain
use crate::hash_chain::hash_chain_append;
// Import the store interface - Purpose: Read chain heads
use crate::ledger_store::LedgerStore;

// Define a constant for the checkpoint chain key - Purpose: There is one checkpoint chain per ledger
pub const CHECKPOINT_CHAIN_KEY: &str = "ledger";

// Define a function called checkpoint_create with parameters store, created_at, and signing_seed - Purpose: Record the head of every chain in a new checkpoint
pub fn checkpoint_create(store: &dyn LedgerStore, created_at: &str, signing_seed: Option<&str>) -> LedgerResult<Value> {
    // Create a list variable called chain_heads with initial value empty - Purpose: Collect one item per chain
    let mut chain_heads: Vec<Value> = Vec::new();
    // Create a number variable called total with initial value zero - Purpose: Count every record covered
    let mut total: u64 = 0;
    // Loop block: For each chain in sorted order - Purpose: Note its head
    for (family, key) in store.ledger_store_list_chains()? {
        // Conditional block: If the chain is the checkpoint chain - Purpose: Checkpoints do not cover themselves
        if family == Family::LedgerCheckpoint {
            // Skip to the next chain - Purpose: Leave it out
            continue;
        }
        // Conditional block: If the chain has a readable head - Purpose: Only chains with records have a head
        if let Some(head) = store.ledger_store_read_head(family, &key)?.filter(|value| value.is_object()) {
            // Create the record count from the head position - Purpose: Know how long the chain is
            let count = data_model_number(&head, "sequence_number");
            // Add the head item - Purpose: Record the head so cutting the tail is detected
            chain_heads.push(json!({"chain_family": data_model_family_name(family), "chain_key": key, "head_identifier": data_model_text(&head, data_model_identifier_field(family)), "record_count": count}));
            // Add the count to the total - Purpose: Keep the total in step
            total += count;
        }
    }
    // Create the checkpoint record - Purpose: Build it before linking and naming
    let record = json!({"schema_version": "1", "created_at": created_at, "chain_heads": chain_heads, "total_record_count": total, "checkpoint_identifier": "", "previous_checkpoint_identifier": null, "sequence_number": 0});
    // Return the appended checkpoint - Purpose: Link, sign, name, and store it
    hash_chain_append(store, Family::LedgerCheckpoint, CHECKPOINT_CHAIN_KEY, &record, signing_seed)
}

// Define a function called checkpoint_latest with parameter store - Purpose: Find the newest checkpoint, if any
pub fn checkpoint_latest(store: &dyn LedgerStore) -> LedgerResult<Option<Value>> {
    // Return the head of the checkpoint chain - Purpose: The newest checkpoint is the head
    store.ledger_store_read_head(Family::LedgerCheckpoint, CHECKPOINT_CHAIN_KEY)
}

// Define a function called checkpoint_verify with parameters store and checkpoint - Purpose: Check that every chain still reaches the head the checkpoint recorded
pub fn checkpoint_verify(store: &dyn LedgerStore, checkpoint: &Value) -> LedgerResult<Vec<Value>> {
    // Create a list variable called problems with initial value empty - Purpose: Collect every problem
    let mut problems: Vec<Value> = Vec::new();
    // Loop block: For each head listed in the checkpoint - Purpose: Check each chain
    for head in checkpoint.get("chain_heads").and_then(|value| value.as_array()).cloned().unwrap_or_default() {
        // Create the family, key, count, and expected identifier - Purpose: Name what the checkpoint promised
        let (name, key, count, expected) = (data_model_text(&head, "chain_family"), data_model_text(&head, "chain_key"), data_model_number(&head, "record_count"), data_model_text(&head, "head_identifier"));
        // Create the family from its name - Purpose: Look in the right chain
        let family = data_model_family_from_name(name).unwrap_or(Family::LedgerEntry);
        // Create the record found at the promised position - Purpose: Compare it with the promise
        let found = store.ledger_store_read_record(family, key, count)?;
        // Conditional block: Match on what was found - Purpose: Report a missing or different head
        match found {
            // Arm for no record - Purpose: The tail was cut off
            None => problems.push(data_model_problem("chain_truncated", family, key, count, expected, "the checkpoint expected a record that is no longer there")),
            // Arm for a different record - Purpose: The head no longer matches the promise
            Some(record) if data_model_text(&record, data_model_identifier_field(family)) != expected => problems.push(data_model_problem("checkpoint_mismatch", family, key, count, expected, "the record at the checkpoint position differs from the checkpoint")),
            // Arm for a matching record - Purpose: Nothing to report
            Some(_) => {}
        }
    }
    // Return problems to the calling function - Purpose: Hand back the findings
    Ok(problems)
}
