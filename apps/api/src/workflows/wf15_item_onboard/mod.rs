//! WF-15 new item onboarding into every ERP (WAVE2-PLAN §4.7, contracts §16.9-§16.15): one
//! proposal with fields resolved per entity from its item template, a dry-run read per target
//! (required fields, existing code), one approval → one execution per target (Y6), each at most
//! once (W1) with its own X4 expectation; after verify, Y2 item links and pair `product` mappings.
//! An existing code is linked, never created again. Prices are never set (D-W14).

pub mod dto;
pub mod erp;
pub mod execute;
#[cfg(test)]
pub mod fake;
mod handlers;
pub mod repo;
pub mod routes;
mod service;
#[cfg(test)]
mod tests;

use serde_json::{Map, Value, json};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::{
    error::AppError,
    jobs::repo as jobs,
    workflows::{fanout, wf07_custom::library},
};

/// `workflow_key` of WF-15 requests, executions, expectations and `ext_read_runs.purpose`.
pub const WORKFLOW_KEY: &str = "wf15_item_onboard";
/// `workflow_executions.target_step` of every WF-15 execution.
pub const STEP: &str = "item_create";
/// Live gate every ERP target waits for (README W2-L10); Sayla Office is native (no gate).
pub const GATE: &str = "W2-L10";

/// The gate a provider's target needs.
pub fn gate(provider: &str) -> Option<&'static str> {
    (provider != "office").then_some(GATE)
}

/// Whether writing to `provider` for WF-15 passed its gate.
pub fn gate_passed(provider: &str) -> bool {
    library::passed(gate(provider))
}

/// Fields a provider's create needs (facts R5 G7): ERPNext also `item_group` and `stock_uom`.
pub fn required(provider: &str) -> &'static [&'static str] {
    match provider {
        "erpnext" => &["name", "code", "category", "uom"],
        _ => &["name", "code"],
    }
}

/// One entity's fields: the proposal's `uom` / `category` / `tax` over the template defaults,
/// `name` = the label, `code` = the template's `code_rule` with `{code}` replaced (else as typed).
pub fn resolve(label: &str, fields: &Map<String, Value>, defaults: &Value) -> Value {
    let text = |m: &Value, k: &str| {
        m.get(k)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    let f = Value::Object(fields.clone());
    let code = text(&f, "code").map(|c| match text(defaults, "code_rule") {
        Some(rule) if rule.contains("{code}") => rule.replace("{code}", &c),
        _ => c,
    });
    let mut out = json!({"name": label, "code": code});
    for k in ["uom", "category", "tax"] {
        out[k] = json!(text(&f, k).or_else(|| text(defaults, k)));
    }
    out
}

/// Required fields missing from resolved `fields` (`missing_field:<name>`).
pub fn missing(provider: &str, fields: &Value) -> Vec<String> {
    required(provider)
        .iter()
        .filter(|k| fields[**k].as_str().is_none_or(str::is_empty))
        .map(|k| format!("missing_field:{k}"))
        .collect()
}

/// Dispatch arm (contracts §16.9): on approve the decide's execution gets the first pending
/// target and one execution is inserted per other target (same transaction); a retried execution
/// re-opens only its own target. Each execution gets its `wf15_execute` job.
pub async fn enqueue(tx: &mut PgConnection, ws: Uuid, execution: Uuid) -> Result<(), AppError> {
    let e = sqlx::query!(
        "SELECT approval_request_id, target_entity_id FROM workflow_executions
         WHERE workspace_id = $1 AND id = $2",
        ws,
        execution
    )
    .fetch_one(&mut *tx)
    .await?;
    let ids = if e.target_entity_id.is_none() {
        let targets = repo::pending_targets(&mut *tx, ws, e.approval_request_id).await?;
        let ids = fanout::assign(tx, ws, execution, &targets, STEP).await?;
        repo::start_targets(&mut *tx, ws, e.approval_request_id).await?;
        ids
    } else {
        repo::restart_target(&mut *tx, ws, execution).await?;
        vec![execution]
    };
    for id in ids {
        jobs::enqueue(tx, &execute::job(ws, id)).await?;
    }
    Ok(())
}

/// Reject or return of the request: its proposal is `rejected`.
pub async fn declined(tx: &mut PgConnection, ws: Uuid, request: Uuid) -> Result<(), AppError> {
    sqlx::query!(
        "UPDATE item_proposals SET status = 'rejected', updated_at = now()
         WHERE workspace_id = $1 AND approval_request_id = $2 AND status = 'pending_approval'",
        ws,
        request
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

#[cfg(test)]
mod unit {
    use super::*;

    #[test]
    fn template_rule_and_defaults_fill_one_entity() {
        let fields = json!({"code": "MF-2KG", "uom": "Bag"});
        let fields = fields.as_object().unwrap();
        let tpl = json!({"code_rule": "RT-{code}", "uom": "Units", "category": "Food"});
        let r = resolve("Maize flour 2 kg", fields, &tpl);
        assert_eq!(
            r,
            json!({"name": "Maize flour 2 kg", "code": "RT-MF-2KG", "uom": "Bag",
                   "category": "Food", "tax": null})
        );
        assert!(missing("erpnext", &r).is_empty());
        let bare = resolve("x", fields, &json!({}));
        assert_eq!(bare["code"], "MF-2KG");
        assert_eq!(missing("erpnext", &bare), vec!["missing_field:category"]);
        assert!(missing("odoo", &bare).is_empty());
        assert_eq!(gate("office"), None);
        assert_eq!(gate("zoho_inventory"), Some("W2-L10"));
    }
}
