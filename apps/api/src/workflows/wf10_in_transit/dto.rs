//! WF-10 bodies (contracts §16.11 `InTransitRule`, `InTransitRun`). Quantities are decimal strings
//! computed in SQL.

use std::collections::HashSet;

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::{
    http::json::{Rules, Validate},
    integrations::group_runs::GroupRunSource,
};

/// Line states, in display order of the counts.
pub const STATES: [&str; 6] = [
    "open",
    "partly_received",
    "received",
    "over_received",
    "unlinked",
    "ambiguous",
];
/// How a receipt names the shipment it books.
pub const LINK_RULES: [&str; 3] = ["erpnext_reference", "ref_template", "sayla_link"];

/// One direction: what `entity_id` ships to `counterparty_entity_id`, and how the receipt names it.
#[derive(Serialize, ToSchema, Debug)]
pub struct InTransitRule {
    pub id: Uuid,
    /// The shipping entity.
    pub entity_id: Uuid,
    /// The receiving entity (cases open here).
    pub counterparty_entity_id: Uuid,
    /// `erpnext_reference`, `ref_template` or `sayla_link`.
    pub link_rule: String,
    /// For `ref_template`: the receipt reference, with `{shipment}` for the shipment number.
    #[schema(required = true, example = "IC {shipment}")]
    pub template: Option<String>,
    /// Days a shipment may travel before a case opens (default 7).
    #[schema(example = 7)]
    pub window_days: i16,
}

#[derive(Deserialize, ToSchema)]
pub struct InTransitRuleInput {
    #[schema(value_type = Uuid)]
    entity_id: Option<String>,
    #[schema(value_type = Uuid)]
    counterparty_entity_id: Option<String>,
    #[schema(value_type = String)]
    link_rule: Option<String>,
    #[schema(value_type = Option<String>, max_length = 200)]
    template: Option<String>,
    #[schema(value_type = Option<i64>, minimum = 1, maximum = 365)]
    window_days: Option<Value>,
}

/// Full replace of the workspace's in-transit rules; directions left out are removed.
#[derive(Deserialize, ToSchema)]
pub struct InTransitRulesInput {
    rules: Option<Vec<InTransitRuleInput>>,
}

/// One valid rule.
#[derive(Debug, PartialEq)]
pub struct RuleInput {
    pub entity_id: Uuid,
    pub counterparty_entity_id: Uuid,
    pub link_rule: String,
    pub template: Option<String>,
    pub window_days: i16,
}

fn uuid_field(r: &mut Rules, f: &str, v: Option<String>) -> Option<Uuid> {
    r.required(f, v).and_then(|s| {
        Uuid::parse_str(s.trim())
            .map_err(|_| r.add(f, "The entity must be a valid id."))
            .ok()
    })
}

impl Validate for InTransitRulesInput {
    type Valid = Vec<RuleInput>;

    fn validate(self, r: &mut Rules) -> Option<Vec<RuleInput>> {
        let Some(list) = self.rules else {
            r.missing("rules");
            return None;
        };
        r.check("rules", list.len() <= 100, "At most 100 rules.");
        let mut seen = HashSet::new();
        let mut out = Vec::with_capacity(list.len());
        for (i, x) in list.into_iter().enumerate() {
            let f = |k: &str| format!("rules.{i}.{k}");
            let a = uuid_field(r, &f("entity_id"), x.entity_id);
            let b = uuid_field(r, &f("counterparty_entity_id"), x.counterparty_entity_id);
            if let (Some(a), Some(b)) = (a, b) {
                r.check(
                    &f("counterparty_entity_id"),
                    a != b,
                    "The receiving entity must be another entity.",
                );
                r.check(
                    &f("counterparty_entity_id"),
                    seen.insert((a, b)),
                    "This direction is listed twice.",
                );
            }
            let link = r.required(&f("link_rule"), x.link_rule);
            if let Some(l) = &link {
                r.check(
                    &f("link_rule"),
                    LINK_RULES.contains(&l.as_str()),
                    "The selected link rule is invalid.",
                );
            }
            let template = r.opt_text(&f("template"), x.template, 200);
            let wants = link.as_deref() == Some("ref_template");
            r.check(
                &f("template"),
                template.is_some() == wants,
                if wants {
                    "Give the receipt reference, with {shipment} for the shipment number."
                } else {
                    "A template is only used with the reference template rule."
                },
            );
            if let Some(t) = &template {
                r.check(
                    &f("template"),
                    t.contains("{shipment}"),
                    "The template must contain {shipment}.",
                );
            }
            let days = match x.window_days {
                Some(v) => r.integer(&f("window_days"), &v, 1, 365),
                None => Some(7),
            };
            if let (Some(a), Some(b), Some(l), Some(d)) = (a, b, link, days) {
                out.push(RuleInput {
                    entity_id: a,
                    counterparty_entity_id: b,
                    link_rule: l,
                    template,
                    window_days: i16::try_from(d).unwrap_or(7),
                });
            }
        }
        Some(out)
    }
}

#[derive(Deserialize, ToSchema)]
pub struct InTransitRunRequest {
    /// Only the rules this entity ships or receives on; none = every rule.
    #[schema(value_type = Option<Uuid>)]
    entity_id: Option<String>,
    /// Cut-off date `YYYY-MM-DD` (e.g. a period end); none = today. Documents dated later are
    /// left out, whenever they were read.
    #[schema(value_type = Option<String>, format = Date)]
    as_of: Option<String>,
}

/// Valid run request.
#[derive(Debug, PartialEq)]
pub struct RunInput {
    pub entity_id: Option<Uuid>,
    pub as_of: Option<NaiveDate>,
}

impl Validate for InTransitRunRequest {
    type Valid = RunInput;

    fn validate(self, r: &mut Rules) -> Option<RunInput> {
        let entity_id = crate::http::list::id(r, "entity_id", self.entity_id.as_deref());
        let as_of = match self
            .as_of
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            None => None,
            Some(s) => Some(
                NaiveDate::parse_from_str(s, "%Y-%m-%d")
                    .map_err(|_| r.add("as_of", "The date must be YYYY-MM-DD."))
                    .ok()?,
            ),
        };
        Some(RunInput { entity_id, as_of })
    }
}

#[derive(Serialize, ToSchema)]
#[schema(description = "The in-transit run answering this request.")]
pub struct InTransitRunCreated {
    pub group_run_id: Uuid,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct InTransitRunQuery {
    /// Only lines in this state.
    pub state: Option<String>,
}

/// Lines per state.
#[derive(Serialize, ToSchema, Default, Debug)]
pub struct InTransitCounts {
    pub open: i64,
    pub partly_received: i64,
    pub received: i64,
    pub over_received: i64,
    pub unlinked: i64,
    pub ambiguous: i64,
}

/// One shipped line and what the receiving entity booked against it.
#[derive(Serialize, ToSchema, Debug)]
pub struct InTransitLine {
    /// Shipping entity.
    pub entity_id: Uuid,
    /// Receiving entity.
    pub counterparty_entity_id: Uuid,
    #[schema(example = "WH/OUT/00021")]
    pub shipment_label: String,
    #[schema(example = "Maize flour 2kg")]
    pub item_label: String,
    /// The group item this line is linked to; null = not linked across the two ERPs.
    #[schema(required = true)]
    pub item_party_id: Option<Uuid>,
    pub shipped_on: NaiveDate,
    #[schema(example = "10")]
    pub shipped_qty: String,
    #[schema(example = "6")]
    pub received_qty: String,
    #[schema(example = "4")]
    pub open_qty: String,
    /// Days from shipping to the run's cut-off date.
    #[schema(example = 9)]
    pub days_in_transit: i32,
    /// Open or partly received past the rule's window.
    pub late: bool,
    /// `open`, `partly_received`, `received`, `over_received`, `unlinked` or `ambiguous`.
    pub state: String,
    /// The latest review case of this shipment, if one was opened.
    #[schema(required = true)]
    pub case_id: Option<Uuid>,
}

#[derive(Serialize, ToSchema)]
#[schema(description = "One in-transit check (WF-10); shown while running too.")]
pub struct InTransitRun {
    pub group_run_id: Uuid,
    /// `running`, `succeeded`, `partial` or `failed`.
    pub status: String,
    /// The cut-off date.
    pub as_of: NaiveDate,
    /// Each entity's data age and why it is missing, if it is.
    pub sources: Vec<GroupRunSource>,
    pub counts: InTransitCounts,
    /// Up to 500 lines, late first.
    pub lines: Vec<InTransitLine>,
}

#[derive(Serialize, ToSchema)]
pub struct InTransitRunSummary {
    pub group_run_id: Uuid,
    pub status: String,
    pub as_of: NaiveDate,
    /// Lines past their window.
    pub late: i64,
    pub created_at: DateTime<Utc>,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn rules(v: Value) -> (Option<Vec<RuleInput>>, String) {
        let i: InTransitRulesInput = serde_json::from_value(v).unwrap();
        let mut r = Rules::default();
        let out = i.validate(&mut r);
        (
            out,
            r.into_result()
                .err()
                .map(|e| e.to_string())
                .unwrap_or_default(),
        )
    }

    #[test]
    fn wf10_rules_input_rules() {
        let (a, b) = (Uuid::now_v7(), Uuid::now_v7());
        let (ok, e) = rules(json!({"rules": [
            {"entity_id": a, "counterparty_entity_id": b, "link_rule": "ref_template", "template": "IC {shipment}"},
            {"entity_id": b, "counterparty_entity_id": a, "link_rule": "erpnext_reference", "window_days": 14}]}));
        assert!(e.is_empty(), "{e}");
        let ok = ok.unwrap();
        assert_eq!((ok[0].window_days, ok[1].window_days), (7, 14));
        assert_eq!(ok[0].template.as_deref(), Some("IC {shipment}"));
        for bad in [
            json!({"entity_id": a, "counterparty_entity_id": a, "link_rule": "sayla_link"}),
            json!({"entity_id": a, "counterparty_entity_id": b, "link_rule": "ref_template"}),
            json!({"entity_id": a, "counterparty_entity_id": b, "link_rule": "ref_template", "template": "IC"}),
            json!({"entity_id": a, "counterparty_entity_id": b, "link_rule": "sayla_link", "template": "{shipment}"}),
            json!({"entity_id": a, "counterparty_entity_id": b, "link_rule": "guess"}),
            json!({"entity_id": a, "counterparty_entity_id": b, "link_rule": "sayla_link", "window_days": 0}),
            json!({"entity_id": "x", "counterparty_entity_id": b, "link_rule": "sayla_link"}),
        ] {
            let (_, e) = rules(json!({ "rules": [bad.clone()] }));
            assert!(!e.is_empty(), "{bad}");
        }
        let twice = json!({"entity_id": a, "counterparty_entity_id": b, "link_rule": "sayla_link"});
        let (_, e) = rules(json!({ "rules": [twice.clone(), twice] }));
        assert!(!e.is_empty());
        let (_, e) = rules(json!({}));
        assert!(!e.is_empty());
    }

    #[test]
    fn wf10_run_input_rules() {
        let v = |j: Value| {
            let i: InTransitRunRequest = serde_json::from_value(j).unwrap();
            let mut r = Rules::default();
            let out = i.validate(&mut r);
            (out, r.into_result().is_ok())
        };
        assert_eq!(
            v(json!({})),
            (
                Some(RunInput {
                    entity_id: None,
                    as_of: None
                }),
                true
            )
        );
        let d = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
        assert_eq!(v(json!({"as_of": "2026-11-30"})).0.unwrap().as_of, Some(d));
        assert!(!v(json!({"as_of": "30/11/2026"})).1);
        assert!(!v(json!({"entity_id": "nope"})).1);
    }
}
