// Import the JSON value type and macro - Purpose: Build findings and reports
use serde_json::{json, Value};
// Import the checkpoint helpers - Purpose: Verify the latest checkpoint
use crate::checkpoint::{checkpoint_latest, checkpoint_verify, CHECKPOINT_CHAIN_KEY};
// Import the clock helper - Purpose: Compare signoff times
use crate::clock_source::clock_source_parse_timestamp;
// Import the record helpers - Purpose: Read fields
use crate::data_model::{data_model_flag, data_model_text, Family};
// Import the content check - Purpose: Validate transform hashes
use crate::content_addressing::content_addressing_is_valid_hash;
// Import the error type - Purpose: Report failures
use crate::error_model::LedgerResult;
// Import the chain verifier - Purpose: Check the chains an audit touches
use crate::hash_chain::hash_chain_verify_chain;
// Import the store interface - Purpose: Read records
use crate::ledger_store::LedgerStore;
// Import the waiver rules - Purpose: Turn blocking findings into waived ones
use crate::waiver::{waiver_find_valid, waiver_has_expired, WAIVER_WAIVABLE_TYPES};

// Define a function called audit_gate_finding with the finding facts - Purpose: Build one finding the same way everywhere
fn audit_gate_finding(finding_type: &str, severity: &str, message: &str, feature: &str, entry: Option<&str>) -> Value {
    // Return the finding object - Purpose: Name what is wrong, where, and how serious it is
    json!({"finding_type": finding_type, "severity": severity, "message": message, "feature_identifier": feature, "entry_identifier": entry, "waiver_identifier": null})
}

// Define a function called audit_gate_resolve_entry with parameters store, feature, and version - Purpose: Find the pinned or latest non-backfill entry of a feature
fn audit_gate_resolve_entry(store: &dyn LedgerStore, feature: &str, version: Option<&str>) -> LedgerResult<Option<Value>> {
    // Return the newest matching non-backfill entry - Purpose: Backfills never become the current version
    Ok(store.ledger_store_read_chain(Family::LedgerEntry, feature)?.into_iter().rev().find(|entry| entry.is_object() && !data_model_flag(entry, "is_backfill") && version.map(|wanted| data_model_text(entry, "feature_version") == wanted).unwrap_or(true)))
}

// Define a function called audit_gate_check_feature with parameters store, feature, and version - Purpose: Find the findings for one input feature, and the entry examined
pub fn audit_gate_check_feature(store: &dyn LedgerStore, feature: &str, version: Option<&str>) -> LedgerResult<(Vec<Value>, Option<Value>)> {
    // Create a list called findings - Purpose: Collect the findings
    let mut findings: Vec<Value> = Vec::new();
    // Create the entry - Purpose: Examine the version in use
    let entry = audit_gate_resolve_entry(store, feature, version)?;
    // Conditional block: If there is no entry or its transform hash is unusable - Purpose: Fail closed on missing evidence
    if entry.as_ref().map(|found| !content_addressing_is_valid_hash(data_model_text(found, "transform_hash"))).unwrap_or(true) {
        // Add a missing_transform_hash blocker - Purpose: Block the model
        findings.push(audit_gate_finding("missing_transform_hash", "blocker", "no entry with a valid transform_hash exists for this feature", feature, entry.as_ref().map(|found| data_model_text(found, "entry_identifier"))));
        // Return the findings and the entry - Purpose: Nothing else can be checked
        return Ok((findings, entry));
    }
    // Create the entry identifier - Purpose: Match skew records to it
    let identifier = data_model_text(entry.as_ref().unwrap_or(&Value::Null), "entry_identifier").to_string();
    // Create the skew records of the entry that are not backfills - Purpose: Backfills never satisfy the baseline requirement
    let skews: Vec<Value> = store.ledger_store_read_chain(Family::SkewRecord, feature)?.into_iter().filter(|skew| skew.is_object() && data_model_text(skew, "entry_identifier") == identifier && !data_model_flag(skew, "is_backfill")).collect();
    // Create the baseline records - Purpose: Check the baseline evidence
    let baselines: Vec<&Value> = skews.iter().filter(|skew| data_model_text(skew, "record_kind") == "baseline").collect();
    // Conditional block: If there is no baseline - Purpose: Fail closed on missing evidence
    if baselines.is_empty() {
        // Add a missing_baseline_skew_record blocker - Purpose: Block the model
        findings.push(audit_gate_finding("missing_baseline_skew_record", "blocker", "the entry has no baseline skew record", feature, Some(&identifier)));
    // Conditional block: Otherwise if a baseline breached - Purpose: A model must not ship on a failed baseline
    } else if baselines.iter().any(|skew| data_model_text(skew, "verdict") == "breach") {
        // Add a baseline_breach blocker - Purpose: Block the model
        findings.push(audit_gate_finding("baseline_breach", "blocker", "a baseline skew record has the verdict breach", feature, Some(&identifier)));
    }
    // Conditional block: If any monitoring record breached - Purpose: Warn without blocking
    if skews.iter().any(|skew| data_model_text(skew, "record_kind") == "monitoring" && data_model_text(skew, "verdict") == "breach") {
        // Add a monitoring_breach warning - Purpose: Tell the reader about live skew
        findings.push(audit_gate_finding("monitoring_breach", "warning", "a monitoring skew record has the verdict breach", feature, Some(&identifier)));
    }
    // Return the findings and the entry - Purpose: Hand back the result
    Ok((findings, entry))
}

// Define a function called audit_gate_tamper_findings with parameters store, features, and model - Purpose: Verify the chains an audit touches and the latest checkpoint
fn audit_gate_tamper_findings(store: &dyn LedgerStore, features: &[String], model: &str) -> LedgerResult<Vec<Value>> {
    // Create a list called problems - Purpose: Collect verification problems
    let mut problems: Vec<Value> = Vec::new();
    // Loop block: For each chain the audit touches - Purpose: Verify it
    for (family, key) in features.iter().flat_map(|feature| [(Family::LedgerEntry, feature.as_str()), (Family::SkewRecord, feature.as_str())]).chain([(Family::ApprovalSignoff, model), (Family::LedgerCheckpoint, CHECKPOINT_CHAIN_KEY)]) {
        // Add the chain problems - Purpose: Include them
        problems.extend(hash_chain_verify_chain(store, family, key)?);
    }
    // Conditional block: If a checkpoint exists - Purpose: Check that no chain was cut short
    if let Some(latest) = checkpoint_latest(store)?.filter(|value| value.is_object()) {
        // Add the checkpoint problems - Purpose: Include them
        problems.extend(checkpoint_verify(store, &latest)?);
    }
    // Return the findings built from the problems - Purpose: Tamper evidence blocks and is never waivable
    Ok(problems.iter().map(|problem| audit_gate_finding(if ["chain_truncated", "checkpoint_mismatch"].contains(&data_model_text(problem, "problem_type")) { "checkpoint_mismatch" } else { "chain_broken" }, "blocker", &format!("{}: {} ({})", data_model_text(problem, "problem_type"), data_model_text(problem, "message"), data_model_text(problem, "record_identifier")), data_model_text(problem, "chain_key"), None)).collect())
}

// Define a function called audit_gate_resolve_references with parameters store, model, and inputs - Purpose: List the input features of a model, pinned by the inputs file or found by consumer name
fn audit_gate_resolve_references(store: &dyn LedgerStore, model: &str, inputs: Option<&Value>) -> LedgerResult<Vec<(String, Option<String>)>> {
    // Create a list called references - Purpose: Collect the features and versions
    let mut references: Vec<(String, Option<String>)> = Vec::new();
    // Conditional block: If an inputs file is given - Purpose: Pin the versions
    if let Some(pinned) = inputs {
        // Loop block: For each pinned feature - Purpose: Add its reference
        for item in pinned.get("features").and_then(|value| value.as_array()).cloned().unwrap_or_default() {
            // Add the reference - Purpose: Remember the pinned version
            references.push((data_model_text(&item, "feature_identifier").to_string(), Some(data_model_text(&item, "feature_version").to_string()).filter(|text| !text.is_empty())));
        }
        // Return the references - Purpose: The inputs file decides
        return Ok(references);
    }
    // Loop block: For each chain - Purpose: Find the entry chains whose current entry names the model
    for (family, key) in store.ledger_store_list_chains()? {
        // Conditional block: If the chain is an entry chain whose current entry names the model - Purpose: It is an input feature of the model
        if family == Family::LedgerEntry && audit_gate_resolve_entry(store, &key, None)?.map(|entry| data_model_text(&entry, "consumer_model_identifier") == model).unwrap_or(false) {
            // Add the reference - Purpose: Include the feature
            references.push((key, None));
        }
    }
    // Return the references - Purpose: Hand back the list
    Ok(references)
}

// Define a function called audit_gate_signoff_findings with the signoff facts - Purpose: Add a missing_signoff blocker for every required scope that has no valid signoff
fn audit_gate_signoff_findings(signoffs: &[Value], policy: &Value, required_scopes: &[String], as_of: &str) -> Vec<Value> {
    // Create the as-of seconds - Purpose: Compare times as numbers
    let as_of_seconds = clock_source_parse_timestamp(as_of).unwrap_or(0);
    // Return one finding per scope without a valid signoff - Purpose: Fail closed on missing signoffs
    required_scopes.iter().filter(|scope| !signoffs.iter().any(|signoff| data_model_text(signoff, "scope") == scope.as_str() && clock_source_parse_timestamp(data_model_text(signoff, "expires_at")).map(|time| time > as_of_seconds).unwrap_or(false) && clock_source_parse_timestamp(data_model_text(signoff, "recorded_at")).map(|time| time <= as_of_seconds).unwrap_or(false) && (!data_model_flag(policy, "require_signature") || signoff.get("signature").map(|signature| signature.is_object()).unwrap_or(false)))).map(|scope| audit_gate_finding("missing_signoff", "blocker", &format!("no valid signoff of scope {} exists", scope), "", None)).collect()
}

// Define a function called audit_gate_apply_waivers with parameters findings, signoffs, and as_of - Purpose: Turn waivable blockers into waived findings and flag expired waivers
fn audit_gate_apply_waivers(findings: Vec<Value>, signoffs: &[Value], as_of: &str) -> Vec<Value> {
    // Create the finding list after waivers - Purpose: Collect the final findings
    let mut final_findings: Vec<Value> = Vec::new();
    // Loop block: For each finding - Purpose: Waive it, flag an expired waiver, or keep it
    for mut finding in findings {
        // Create the type and entry - Purpose: Match waivers
        let (finding_type, entry) = (data_model_text(&finding, "finding_type").to_string(), finding.get("entry_identifier").and_then(|value| value.as_str()).map(|text| text.to_string()));
        // Conditional block: If the finding is a waivable blocker - Purpose: Only some blockers can be waived
        if data_model_text(&finding, "severity") == "blocker" && WAIVER_WAIVABLE_TYPES.contains(&finding_type.as_str()) {
            // Conditional block: If a valid waiver exists - Purpose: Mark the finding waived
            if let Some(waiver) = waiver_find_valid(signoffs, entry.as_deref(), &finding_type, as_of) {
                // Set the severity - Purpose: Show the finding is covered
                finding["severity"] = json!("waived");
                // Set the waiver identifier - Purpose: Trace the waiver
                finding["waiver_identifier"] = waiver["signoff_identifier"].clone();
            // Conditional block: Otherwise if a waiver expired - Purpose: Say that the waiver ran out
            } else if waiver_has_expired(signoffs, entry.as_deref(), &finding_type, as_of) {
                // Add a waiver_expired blocker - Purpose: The finding is blocking again
                final_findings.push(audit_gate_finding("waiver_expired", "blocker", &format!("a waiver for {} has expired", finding_type), data_model_text(&finding, "feature_identifier"), entry.as_deref()));
            }
        }
        // Add the finding - Purpose: Keep it in the report
        final_findings.push(finding);
    }
    // Return the final findings - Purpose: Hand back the list
    final_findings
}

// Define a function called audit_gate_audit_model with the audit facts - Purpose: Decide allow or block for a model
pub fn audit_gate_audit_model(store: &dyn LedgerStore, model: &str, inputs: Option<&Value>, policy: &Value, require_signoff: bool, required_scopes: &[String], as_of: &str) -> LedgerResult<Value> {
    // Create the input references - Purpose: Use the pinned file, else every feature that names the model
    let references = audit_gate_resolve_references(store, model, inputs)?;
    // Create the feature names - Purpose: Know which chains are touched
    let names: Vec<String> = references.iter().map(|(feature, _)| feature.clone()).collect();
    // Create the findings starting with tamper evidence - Purpose: Tamper evidence always counts
    let mut findings = audit_gate_tamper_findings(store, &names, model)?;
    // Create a list called input_features - Purpose: Report what was examined
    let mut input_features: Vec<Value> = Vec::new();
    // Conditional block: If there are no inputs - Purpose: A model with no inputs cannot be vouched for
    if references.is_empty() {
        // Add a no_input_features_found blocker - Purpose: Fail closed
        findings.push(audit_gate_finding("no_input_features_found", "blocker", "no input features were found for the model", "", None));
    }
    // Loop block: For each reference - Purpose: Check the feature
    for (feature, version) in &references {
        // Check the feature - Purpose: Get its findings and entry
        let (feature_findings, entry) = audit_gate_check_feature(store, feature, version.as_deref())?;
        // Add the findings - Purpose: Include them
        findings.extend(feature_findings);
        // Add the input description - Purpose: Report what was examined
        input_features.push(json!({"feature_identifier": feature, "feature_version": entry.as_ref().map(|found| data_model_text(found, "feature_version")), "entry_identifier": entry.as_ref().map(|found| data_model_text(found, "entry_identifier"))}));
    }
    // Create the signoffs of the model - Purpose: Check signoffs and waivers
    let signoffs: Vec<Value> = store.ledger_store_read_chain(Family::ApprovalSignoff, model)?.into_iter().filter(|signoff| signoff.is_object()).collect();
    // Conditional block: If signoffs are required - Purpose: Check every required scope
    if require_signoff {
        // Add the signoff findings - Purpose: Fail closed on missing signoffs
        findings.extend(audit_gate_signoff_findings(&signoffs, policy, required_scopes, as_of));
    }
    // Create the final findings - Purpose: Apply waivers
    let mut final_findings = audit_gate_apply_waivers(findings, &signoffs, as_of);
    // Sort the findings by feature, type, and message - Purpose: Keep the report deterministic
    final_findings.sort_by(|left, right| (data_model_text(left, "feature_identifier"), data_model_text(left, "finding_type"), data_model_text(left, "message")).cmp(&(data_model_text(right, "feature_identifier"), data_model_text(right, "finding_type"), data_model_text(right, "message"))));
    // Create the verdict - Purpose: Block when any blocker remains
    let verdict = if final_findings.iter().any(|finding| data_model_text(finding, "severity") == "blocker") { "block" } else { "allow" };
    // Return the audit report - Purpose: Give the pipeline its answer
    Ok(json!({"model_identifier": model, "as_of": as_of, "verdict": verdict, "findings": final_findings, "input_features": input_features}))
}
