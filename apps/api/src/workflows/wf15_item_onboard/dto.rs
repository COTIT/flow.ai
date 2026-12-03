//! WF-15 bodies (contracts §16.11 `ItemProposal`, item templates). No prices anywhere (D-W14).

use std::collections::HashSet;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::{
    http::json::{Rules, Validate},
    modules::approvals::dto::{BlockedReason, ExecutionSummary, Person},
};

/// Proposal statuses (`?status=`).
pub const STATUSES: [&str; 9] = [
    "draft",
    "blocked",
    "pending_approval",
    "approved",
    "executing",
    "done",
    "partially_done",
    "failed",
    "rejected",
];

/// Most entities one proposal may target.
const MAX_TARGETS: usize = 20;
/// Largest `fields` / `defaults` object (bytes of JSON).
const MAX_JSON: usize = 16 * 1024;
/// Keys a proposal's `fields` may hold.
const FIELD_KEYS: [&str; 4] = ["code", "uom", "category", "tax"];
/// Keys a template's `defaults` may hold.
const DEFAULT_KEYS: [&str; 4] = ["code_rule", "uom", "category", "tax"];

/// Text values only, from `allowed` keys, each at most 100 characters.
fn text_object(r: &mut Rules, field: &str, m: &Map<String, Value>, allowed: &[&str]) {
    r.check(
        field,
        serde_json::to_vec(m).is_ok_and(|b| b.len() <= MAX_JSON),
        "Too large.",
    );
    for (k, v) in m {
        let f = format!("{field}.{k}");
        if !allowed.contains(&k.as_str()) {
            r.add(&f, "This field is not known.");
            continue;
        }
        match v {
            Value::Null => {}
            Value::String(s) => r.max_chars(&f, s, 100),
            _ => r.add(&f, "Must be text."),
        }
    }
}

/// POST /workflows/item-onboarding.
#[derive(Deserialize, ToSchema)]
pub struct ItemProposalInput {
    /// The item's name in every ERP.
    #[schema(example = "Maize flour 2 kg", max_length = 200)]
    label: Option<String>,
    /// `code` (required: the item code, per-entity `code_rule` applied), optional `uom`,
    /// `category`, `tax` (ERP ids or names as each ERP takes them). Prices are never set.
    #[schema(value_type = Object, example = json!({"code": "MF-2KG", "uom": "Units"}))]
    fields: Option<Map<String, Value>>,
    /// Group entities to create the item in (1 to 20).
    target_entity_ids: Option<Vec<Uuid>>,
}

/// Validated create.
pub struct Create {
    pub label: String,
    pub fields: Map<String, Value>,
    pub target_entity_ids: Vec<Uuid>,
}

fn entity_ids(r: &mut Rules, ids: Option<Vec<Uuid>>) -> Vec<Uuid> {
    let Some(ids) = ids else {
        r.missing("target_entity_ids");
        return vec![];
    };
    r.check(
        "target_entity_ids",
        (1..=MAX_TARGETS).contains(&ids.len()),
        "Choose between 1 and 20 entities.",
    );
    let mut seen = HashSet::new();
    r.check(
        "target_entity_ids",
        ids.iter().all(|i| seen.insert(*i)),
        "An entity is listed twice.",
    );
    ids
}

impl Validate for ItemProposalInput {
    type Valid = Create;

    fn validate(self, r: &mut Rules) -> Option<Create> {
        let label = r.text("label", self.label, 200);
        let fields = self.fields.unwrap_or_default();
        text_object(r, "fields", &fields, &FIELD_KEYS);
        match fields.get("code").and_then(Value::as_str).map(str::trim) {
            Some(c) if !c.is_empty() => r.check(
                "fields.code",
                c.chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || "-_./ ".contains(ch)),
                "Use letters, digits, spaces, - _ . or / only.",
            ),
            _ => r.add("fields.code", "The item code is required."),
        }
        let target_entity_ids = entity_ids(r, self.target_entity_ids);
        Some(Create {
            label,
            fields,
            target_entity_ids,
        })
    }
}

/// POST …/{proposal}/submit: the caller repeats the entities it saw (contracts §16.10 W-12).
#[derive(Deserialize, ToSchema)]
pub struct ItemSubmitInput {
    /// The entities that will get the item: every target not blocked.
    target_entity_ids: Option<Vec<Uuid>>,
}

impl Validate for ItemSubmitInput {
    type Valid = Vec<Uuid>;

    fn validate(self, r: &mut Rules) -> Option<Vec<Uuid>> {
        Some(entity_ids(r, self.target_entity_ids))
    }
}

/// POST /group/entities/{entity}/item-template.
#[derive(Deserialize, ToSchema)]
pub struct ItemTemplateInput {
    /// `code_rule` (text with `{code}`, e.g. `RT-{code}`), `uom`, `category`, `tax`.
    #[schema(value_type = Object, example = json!({"code_rule": "RT-{code}", "uom": "Units"}))]
    defaults: Option<Map<String, Value>>,
}

impl Validate for ItemTemplateInput {
    type Valid = Map<String, Value>;

    fn validate(self, r: &mut Rules) -> Option<Map<String, Value>> {
        let Some(d) = self.defaults else {
            r.missing("defaults");
            return None;
        };
        text_object(r, "defaults", &d, &DEFAULT_KEYS);
        if let Some(rule) = d.get("code_rule").and_then(Value::as_str) {
            r.check(
                "defaults.code_rule",
                rule.contains("{code}"),
                "The code rule must contain {code}.",
            );
        }
        Some(d)
    }
}

/// `?status=&page=&page_size=`.
#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListQuery {
    /// One of the proposal statuses.
    pub status: Option<String>,
    pub page: Option<String>,
    pub page_size: Option<String>,
}

/// The live gate of a target's ERP (`id` null: Sayla Office, nothing to wait for).
#[derive(Serialize, ToSchema)]
pub struct ItemGate {
    #[schema(example = "W2-L10")]
    pub id: Option<String>,
    pub passed: bool,
}

/// One entity of a proposal.
#[derive(Serialize, ToSchema)]
pub struct ItemTarget {
    pub entity_id: Uuid,
    pub entity_label: String,
    /// `odoo`, `netsuite`, `erpnext`, `zoho_inventory` or `office`.
    pub provider: String,
    /// Fields resolved for this entity (`name`, `code`, `uom`, `category`, `tax`).
    #[schema(value_type = Object)]
    pub fields: Value,
    /// pending, blocked, executing, done, linked (code already there) or failed.
    pub status: String,
    /// `missing_field` (entity = the field), `connection_inactive`.
    pub blocked_reasons: Vec<BlockedReason>,
    pub gate: ItemGate,
    pub execution: Option<ExecutionSummary>,
    /// The record in that ERP: found by the dry-run read (pending), or made / linked.
    pub result_ext_id: Option<String>,
}

/// ItemProposal (contracts §16.11).
#[derive(Serialize, ToSchema)]
pub struct ItemProposal {
    pub id: Uuid,
    pub label: String,
    #[schema(value_type = Object)]
    pub fields: Value,
    /// draft, blocked, pending_approval, approved, executing, done, partially_done, failed,
    /// rejected.
    pub status: String,
    pub approval_request_id: Option<Uuid>,
    pub requested_by: Person,
    /// The group item (Y2) once a target is verified.
    pub item_party_id: Option<Uuid>,
    pub targets: Vec<ItemTarget>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// One entity's item template (empty `defaults` and no `updated_at` until saved).
#[derive(Serialize, ToSchema)]
pub struct ItemTemplate {
    pub entity_id: Uuid,
    #[schema(value_type = Object)]
    pub defaults: Value,
    pub updated_at: Option<DateTime<Utc>>,
}
