//! WF-07 Spec v1 (contracts §11.11) and its validator. The validator only reads the spec and the
//! trigger pair's facts; it never calls a provider.

use std::{collections::BTreeSet, str::FromStr};

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use utoipa::ToSchema;
use uuid::Uuid;

use super::library::{self, Entry, KINDS};

/// Condition operators (R-26).
pub const OPS: [&str; 7] = ["eq", "ne", "gt", "gte", "lt", "lte", "exists"];
const MAX_STEPS: usize = 30;
const TEXT_MAX: usize = 2000;

/// The whole spec.
#[derive(Debug, Clone, Deserialize)]
pub struct Spec {
    pub v: i64,
    pub title: String,
    pub steps: Vec<SpecStep>,
}

/// One step as drafted.
#[derive(Debug, Clone, Deserialize)]
pub struct SpecStep {
    pub key: String,
    pub kind: String,
    #[serde(default)]
    pub library: Option<String>,
    #[serde(default)]
    pub params: Map<String, Value>,
    #[serde(default)]
    pub condition: Option<Condition>,
    #[serde(default)]
    pub instructions: Option<String>,
}

/// `left op right`; `left` = `<earlier step key>.output.<declared output>`.
#[derive(Debug, Clone, Deserialize)]
pub struct Condition {
    pub left: String,
    pub op: String,
    #[serde(default)]
    pub right: Option<String>,
}

impl Condition {
    /// `(step key, output name)` of `left`.
    pub fn source(&self) -> Option<(&str, &str)> {
        let (step, rest) = self.left.split_once(".output.")?;
        Some((step, rest))
    }
}

impl SpecStep {
    /// The library entry (`None` for a condition step or an unknown key).
    pub fn entry(&self) -> Option<&'static Entry> {
        self.library.as_deref().and_then(library::find)
    }

    /// The system that owns the step: `params.system` for multi-system steps, else the only one.
    pub fn system(&self) -> &str {
        match self.entry() {
            Some(e) if e.systems.len() == 1 => e.systems[0].0,
            Some(_) => self
                .params
                .get("system")
                .and_then(Value::as_str)
                .unwrap_or(""),
            None => "flow",
        }
    }

    /// `params.pair_id` of the trigger.
    pub fn pair_id(&self) -> Option<Uuid> {
        self.params
            .get("pair_id")
            .and_then(Value::as_str)
            .and_then(|s| Uuid::parse_str(s).ok())
    }
}

/// One problem.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
pub struct ValidationIssue {
    /// Step key, or `spec` for the whole spec.
    pub step: String,
    /// `unknown_capability`, `missing_field`, `side_effect_without_approval` or `capability_unavailable`.
    pub code: String,
    pub message: String,
}

/// What a step does and who owns it.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ValidationStep {
    pub step: String,
    /// `odoo`, `netsuite` or `flow`.
    pub owner_system: String,
    /// Changes data in another system.
    pub dangerous: bool,
    #[schema(required = true)]
    pub gate: Option<String>,
    pub gate_passed: bool,
}

/// Validation report (contracts §11.11).
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
pub struct ValidationReport {
    pub ok: bool,
    pub errors: Vec<ValidationIssue>,
    pub steps: Vec<ValidationStep>,
}

impl ValidationReport {
    /// D-73: a side-effect step whose live gate has not passed.
    pub fn gate_blocked(&self) -> bool {
        self.steps.iter().any(|s| s.dangerous && !s.gate_passed)
    }
}

/// Facts about the trigger's pair the validator needs.
#[derive(Debug, Clone, Default)]
pub struct PairFacts {
    pub workflow_key: String,
    /// Capability keys a connection's last probe reported as failed.
    pub failed: Vec<String>,
    /// WF-04 (`wf04_stock`) pairs of the workspace, for `check_stock`.
    pub stock_pairs: Vec<Uuid>,
    /// WF-06 (`wf06_replenish`) pairs of the workspace, for `request_purchasing`.
    pub replenish_pairs: Vec<Uuid>,
}

fn issue(r: &mut ValidationReport, step: &str, code: &str, message: impl Into<String>) {
    r.errors.push(ValidationIssue {
        step: step.to_owned(),
        code: code.to_owned(),
        message: message.into(),
    });
}

fn key_ok(k: &str) -> bool {
    let b = k.as_bytes();
    (1..=64).contains(&b.len())
        && b[0].is_ascii_lowercase()
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'_')
}

/// Parse a spec, or the reason it cannot be read.
pub fn parse(spec: &Value) -> Result<Spec, String> {
    serde_json::from_value::<Spec>(spec.clone())
        .map_err(|e| format!("The workflow description is incomplete: {e}."))
}

/// The trigger pair a spec names, if any.
pub fn trigger_pair(spec: &Value) -> Option<Uuid> {
    parse(spec).ok()?.steps.first()?.pair_id()
}

/// Validate `spec` against the step library and the trigger pair's facts (`None` = no such pair
/// in this workspace).
pub fn validate(spec: &Value, pair: Option<&PairFacts>) -> ValidationReport {
    let mut r = ValidationReport::default();
    let s = match parse(spec) {
        Ok(s) => s,
        Err(m) => {
            issue(&mut r, "spec", "missing_field", m);
            return r;
        }
    };
    if s.v != 1 {
        issue(
            &mut r,
            "spec",
            "missing_field",
            "Only workflow format version 1 is supported.",
        );
    }
    if !(1..=200).contains(&s.title.trim().chars().count()) {
        issue(
            &mut r,
            "spec",
            "missing_field",
            "Give the workflow a title of up to 200 characters.",
        );
    }
    if s.steps.is_empty() || s.steps.len() > MAX_STEPS {
        issue(
            &mut r,
            "spec",
            "missing_field",
            "A workflow has 1 to 30 steps.",
        );
        return r;
    }
    let mut keys = BTreeSet::new();
    let trigger_system = s.steps[0].system().to_owned();
    let mut approved = false;
    for (i, st) in s.steps.iter().enumerate() {
        step(
            &mut r,
            &s.steps[..i],
            st,
            i,
            &trigger_system,
            pair,
            &mut keys,
            &mut approved,
        );
    }
    r.ok = r.errors.is_empty();
    r
}

#[allow(clippy::too_many_arguments)]
fn step(
    r: &mut ValidationReport,
    earlier: &[SpecStep],
    st: &SpecStep,
    i: usize,
    trigger_system: &str,
    pair: Option<&PairFacts>,
    keys: &mut BTreeSet<String>,
    approved: &mut bool,
) {
    let k = st.key.as_str();
    if !key_ok(k) {
        issue(
            r,
            k,
            "missing_field",
            "A step key is 1 to 64 lowercase letters, digits or _, starting with a letter.",
        );
    } else if !keys.insert(k.to_owned()) {
        issue(r, k, "missing_field", "Each step needs its own key.");
    }
    if !KINDS.contains(&st.kind.as_str()) {
        issue(
            r,
            k,
            "missing_field",
            format!("Unknown step kind \"{}\".", st.kind),
        );
        return;
    }
    if (i == 0) != (st.kind == "trigger") {
        issue(
            r,
            k,
            "missing_field",
            "The first step, and only the first, is the trigger.",
        );
    }
    let entry = if st.kind == "condition" {
        if st.library.is_some() {
            issue(r, k, "missing_field", "A condition step has no step type.");
        }
        if st.condition.is_none() {
            issue(r, k, "missing_field", "A condition step needs a condition.");
        }
        None
    } else {
        match (st.library.as_deref(), st.entry()) {
            (_, Some(e)) if e.kind == st.kind => Some(e),
            (_, Some(e)) => {
                issue(
                    r,
                    k,
                    "missing_field",
                    format!(
                        "\"{}\" is a {} step, not a {} step.",
                        e.key, e.kind, st.kind
                    ),
                );
                return;
            }
            (Some(l), None) => {
                issue(
                    r,
                    k,
                    "unknown_capability",
                    format!("There is no step type \"{l}\"."),
                );
                return;
            }
            (None, None) => {
                issue(r, k, "missing_field", "Choose a step type.");
                return;
            }
        }
    };
    let system = st.system();
    if let Some(e) = entry {
        if !e.systems.iter().any(|(s, _)| *s == system) {
            issue(
                r,
                k,
                "missing_field",
                "Choose the system for this step: odoo, netsuite or zoho_inventory.",
            );
        }
        params(r, st, e, i, system, trigger_system, pair);
    }
    if st.kind != "approval" && st.kind != "manual_handoff" && st.instructions.is_some() {
        issue(
            r,
            k,
            "missing_field",
            "Only approval and hand-off steps take instructions.",
        );
    }
    if let Some(c) = &st.condition {
        condition(r, k, c, earlier, i);
    }
    let dangerous = entry.is_some_and(|e| e.side_effect);
    if st.kind == "approval" {
        *approved = true;
    }
    if dangerous {
        if !*approved {
            issue(
                r,
                k,
                "side_effect_without_approval",
                "A step that changes data needs its own approval step before it.",
            );
        }
        *approved = false;
        let cap = entry.and_then(|e| e.capability).unwrap_or_default();
        if pair.is_some_and(|p| p.failed.iter().any(|f| f == cap)) {
            issue(
                r,
                k,
                "capability_unavailable",
                "The connection's last check says this action is not available.",
            );
        }
    }
    let gate = entry.and_then(|e| library::gate(e, system));
    r.steps.push(ValidationStep {
        step: k.to_owned(),
        owner_system: system.to_owned(),
        dangerous,
        gate: gate.map(str::to_owned),
        gate_passed: library::passed(gate),
    });
}

fn params(
    r: &mut ValidationReport,
    st: &SpecStep,
    e: &Entry,
    i: usize,
    system: &str,
    trigger_system: &str,
    pair: Option<&PairFacts>,
) {
    let k = st.key.as_str();
    let facts = pair;
    match e.key {
        "sales_order_created" => match (st.pair_id(), pair) {
            (Some(_), Some(p)) if p.workflow_key == "wf07_custom" => {}
            _ => issue(
                r,
                k,
                "missing_field",
                "Choose a workflow connection pair (Odoo and NetSuite).",
            ),
        },
        "wait_fulfillment" => {
            let h = st.params.get("deadline_hours").and_then(Value::as_i64);
            if !h.is_some_and(|h| (1..=720).contains(&h)) {
                issue(r, k, "missing_field", "Give a deadline of 1 to 720 hours.");
            }
        }
        "check_stock" => {
            let pair = st
                .params
                .get("stock_pair_id")
                .and_then(Value::as_str)
                .and_then(|s| Uuid::parse_str(s).ok());
            if !pair.is_some_and(|p| facts.is_some_and(|f| f.stock_pairs.contains(&p))) {
                issue(
                    r,
                    k,
                    "missing_field",
                    "Choose the stock check (Odoo and NetSuite locations) to read.",
                );
            }
            if trigger_system != "odoo" {
                issue(
                    r,
                    k,
                    "capability_unavailable",
                    "Checking stock needs a workflow that starts from an Odoo sales order.",
                );
            }
        }
        "request_purchasing" => {
            let pair = st
                .params
                .get("replenish_pair_id")
                .and_then(Value::as_str)
                .and_then(|s| Uuid::parse_str(s).ok());
            if !pair.is_some_and(|p| facts.is_some_and(|f| f.replenish_pairs.contains(&p))) {
                issue(
                    r,
                    k,
                    "missing_field",
                    "Choose the replenishment setup (Odoo reorder rules) to ask.",
                );
            }
        }
        "invoice_after_fulfillment" if trigger_system != "netsuite" => issue(
            r,
            k,
            "capability_unavailable",
            "Invoicing a NetSuite sales order needs a workflow that starts from a NetSuite sales order.",
        ),
        "manual_handoff" => {
            let n = st
                .instructions
                .as_deref()
                .map_or(0, |t| t.trim().chars().count());
            if !(1..=TEXT_MAX).contains(&n) {
                issue(
                    r,
                    k,
                    "missing_field",
                    "Write instructions (up to 2000 characters) for the person.",
                );
            }
        }
        "approval" => {
            let p = st.params.get("permission").and_then(Value::as_str);
            if p.is_some_and(|p| p != "integration.approve" && p != "integration.approve_high") {
                issue(
                    r,
                    k,
                    "missing_field",
                    "Approval needs integration.approve or integration.approve_high.",
                );
            }
            if st
                .instructions
                .as_deref()
                .is_some_and(|t| t.chars().count() > TEXT_MAX)
            {
                issue(
                    r,
                    k,
                    "missing_field",
                    "Instructions are at most 2000 characters.",
                );
            }
        }
        _ => {}
    }
    if i > 0 && e.systems.len() > 1 && system != trigger_system {
        issue(
            r,
            k,
            "capability_unavailable",
            format!("This step reads {system}, but the order comes from {trigger_system}."),
        );
    }
}

fn condition(r: &mut ValidationReport, k: &str, c: &Condition, earlier: &[SpecStep], i: usize) {
    if i == 0 {
        issue(
            r,
            k,
            "missing_field",
            "The trigger cannot have a condition.",
        );
        return;
    }
    let known = c.source().and_then(|(step, out)| {
        let e = earlier.iter().find(|s| s.key == step)?.entry()?;
        e.outputs.contains(&out).then_some(())
    });
    if known.is_none() {
        issue(
            r,
            k,
            "missing_field",
            "A condition compares a number from an earlier step (<step>.output.<name>).",
        );
    }
    if !OPS.contains(&c.op.as_str()) {
        issue(
            r,
            k,
            "missing_field",
            "Compare with eq, ne, gt, gte, lt, lte or exists.",
        );
        return;
    }
    let right_ok = match (c.op.as_str(), c.right.as_deref()) {
        ("exists", r) => r.is_none(),
        (_, Some(v)) => Decimal::from_str(v.trim()).is_ok(),
        (_, None) => false,
    };
    if !right_ok {
        issue(
            r,
            k,
            "missing_field",
            "Compare with a number, written as text (for example \"0\").",
        );
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const PAIR: &str = "0190f000-0000-7000-8000-000000000001";
    const STOCK: &str = "0190f000-0000-7000-8000-000000000002";
    const REPLENISH: &str = "0190f000-0000-7000-8000-000000000003";

    fn facts() -> PairFacts {
        PairFacts {
            workflow_key: "wf07_custom".into(),
            failed: vec![],
            stock_pairs: vec![Uuid::parse_str(STOCK).unwrap()],
            replenish_pairs: vec![Uuid::parse_str(REPLENISH).unwrap()],
        }
    }

    fn trig(system: &str) -> Value {
        json!({"key":"so","kind":"trigger","library":"sales_order_created",
               "params":{"pair_id":PAIR,"system":system}})
    }

    fn spec(steps: Vec<Value>) -> Value {
        json!({"v":1,"title":"Wholesale order","steps":steps})
    }

    fn codes(r: &ValidationReport) -> Vec<(String, String)> {
        r.errors
            .iter()
            .map(|e| (e.step.clone(), e.code.clone()))
            .collect()
    }

    /// D-71: wholesale example on the v1 library (Odoo trigger, hand-off instead of invoicing).
    pub fn wholesale() -> Value {
        spec(vec![
            trig("odoo"),
            json!({"key":"artwork","kind":"approval","library":"approval","instructions":"Check the artwork."}),
            json!({"key":"stock","kind":"action","library":"check_stock","params":{"stock_pair_id":STOCK}}),
            json!({"key":"shipped","kind":"wait_until","library":"wait_fulfillment",
                   "params":{"system":"odoo","deadline_hours":72}}),
            json!({"key":"invoice","kind":"manual_handoff","library":"manual_handoff",
                   "instructions":"Create the invoice in NetSuite."}),
        ])
    }

    #[test]
    fn wholesale_example_is_valid_and_labelled() {
        let r = validate(&wholesale(), Some(&facts()));
        assert!(r.ok, "{:?}", r.errors);
        let owners: Vec<&str> = r.steps.iter().map(|s| s.owner_system.as_str()).collect();
        assert_eq!(owners, ["odoo", "flow", "odoo", "odoo", "flow"]);
        assert_eq!(r.steps[0].gate.as_deref(), Some("L11"));
        // L11 passed live (README): Odoo reads are checked; nothing here changes data.
        assert!(r.steps[0].gate_passed && !r.gate_blocked());
    }

    #[test]
    fn wf07_validate_unknown_capability_blocks() {
        let r = validate(
            &spec(vec![
                trig("odoo"),
                json!({"key":"pay","kind":"action","library":"pay_vendor"}),
            ]),
            Some(&facts()),
        );
        assert!(!r.ok);
        assert_eq!(codes(&r), [("pay".into(), "unknown_capability".into())]);
    }

    #[test]
    fn wf07_side_effect_without_approval_refused() {
        let inv = json!({"key":"inv","kind":"action","library":"invoice_after_fulfillment"});
        let r = validate(&spec(vec![trig("netsuite"), inv.clone()]), Some(&facts()));
        assert_eq!(
            codes(&r),
            [("inv".into(), "side_effect_without_approval".into())]
        );
        // One approval covers one side effect only (R-27).
        let ok = json!({"key":"ok","kind":"approval","library":"approval"});
        let inv2 = json!({"key":"inv2","kind":"action","library":"invoice_after_fulfillment"});
        let r = validate(&spec(vec![trig("netsuite"), ok, inv, inv2]), Some(&facts()));
        assert_eq!(
            codes(&r),
            [("inv2".into(), "side_effect_without_approval".into())]
        );
        assert!(r.gate_blocked(), "L14 open");
    }

    #[test]
    fn side_effect_unavailable_on_probe() {
        let f = PairFacts {
            failed: vec!["invoice.create_from_sales_order".into()],
            ..facts()
        };
        let r = validate(
            &spec(vec![
                trig("netsuite"),
                json!({"key":"ok","kind":"approval","library":"approval"}),
                json!({"key":"inv","kind":"action","library":"invoice_after_fulfillment"}),
            ]),
            Some(&f),
        );
        assert_eq!(codes(&r), [("inv".into(), "capability_unavailable".into())]);
    }

    #[test]
    fn request_purchasing_needs_a_replenish_pair_and_approval() {
        let buy = |pair: &str| json!({"key":"buy","kind":"action","library":"request_purchasing","params":{"replenish_pair_id":pair}});
        let ok = json!({"key":"ok","kind":"approval","library":"approval"});
        let r = validate(
            &spec(vec![trig("odoo"), ok.clone(), buy(REPLENISH)]),
            Some(&facts()),
        );
        assert!(r.ok, "{:?}", r.errors);
        assert!(!r.gate_blocked(), "L12 passed");
        let r = validate(&spec(vec![trig("odoo"), ok, buy(STOCK)]), Some(&facts()));
        assert_eq!(codes(&r), [("buy".into(), "missing_field".into())]);
        let r = validate(&spec(vec![trig("odoo"), buy(REPLENISH)]), Some(&facts()));
        assert_eq!(
            codes(&r),
            [("buy".into(), "side_effect_without_approval".into())]
        );
    }

    #[test]
    fn check_stock_needs_a_stock_pair_and_odoo_trigger() {
        let stock = |pair: &str| json!({"key":"stock","kind":"action","library":"check_stock","params":{"stock_pair_id":pair}});
        assert!(validate(&spec(vec![trig("odoo"), stock(STOCK)]), Some(&facts())).ok);
        let r = validate(&spec(vec![trig("odoo"), stock(PAIR)]), Some(&facts()));
        assert_eq!(codes(&r), [("stock".into(), "missing_field".into())]);
        let r = validate(&spec(vec![trig("netsuite"), stock(STOCK)]), Some(&facts()));
        assert_eq!(
            codes(&r),
            [("stock".into(), "capability_unavailable".into())]
        );
    }

    #[test]
    fn invoice_needs_netsuite_trigger_and_wait_same_system() {
        let r = validate(
            &spec(vec![
                trig("odoo"),
                json!({"key":"w","kind":"wait_until","library":"wait_fulfillment",
                       "params":{"system":"netsuite","deadline_hours":1}}),
                json!({"key":"ok","kind":"approval","library":"approval"}),
                json!({"key":"inv","kind":"action","library":"invoice_after_fulfillment"}),
            ]),
            Some(&facts()),
        );
        assert_eq!(
            codes(&r),
            [
                ("w".into(), "capability_unavailable".into()),
                ("inv".into(), "capability_unavailable".into())
            ]
        );
    }

    #[test]
    fn shape_errors_are_missing_field() {
        let r = validate(&json!({"v":1}), None);
        assert_eq!(codes(&r), [("spec".into(), "missing_field".into())]);
        let r = validate(
            &spec(vec![
                json!({"key":"so","kind":"trigger","library":"sales_order_created","params":{"system":"odoo"}}),
                json!({"key":"so","kind":"wait_until","library":"wait_fulfillment","params":{"system":"odoo"}}),
                json!({"key":"h","kind":"manual_handoff","library":"manual_handoff"}),
                json!({"key":"t","kind":"trigger","library":"sales_order_created","params":{"system":"odoo","pair_id":PAIR}}),
                json!({"key":"x","kind":"action","library":"approval"}),
            ]),
            None,
        );
        let c = codes(&r);
        for want in [("so", 3), ("h", 1), ("t", 2), ("x", 1)] {
            assert_eq!(
                c.iter().filter(|(s, _)| s == want.0).count(),
                want.1,
                "{c:?}"
            );
        }
        assert!(c.iter().all(|(_, code)| code == "missing_field"));
        // A pair of another workflow is not a WF-07 pair.
        let other = PairFacts {
            workflow_key: "wf01_purchase".into(),
            ..PairFacts::default()
        };
        assert!(!validate(&spec(vec![trig("odoo")]), Some(&other)).ok);
    }

    #[test]
    fn conditions_read_declared_outputs_only() {
        let wait = json!({"key":"w","kind":"wait_until","library":"wait_fulfillment",
                          "params":{"system":"odoo","deadline_hours":1}});
        let c = |left: &str, op: &str, right: Value| {
            spec(vec![
                trig("odoo"),
                wait.clone(),
                json!({"key":"c","kind":"condition","condition":{"left":left,"op":op,"right":right}}),
            ])
        };
        assert!(
            validate(
                &c("w.output.done_deliveries", "gt", json!("0")),
                Some(&facts())
            )
            .ok
        );
        assert!(
            validate(
                &c("so.output.amount", "gte", json!("1000.50")),
                Some(&facts())
            )
            .ok
        );
        assert!(
            validate(
                &c("w.output.done_deliveries", "exists", Value::Null),
                Some(&facts())
            )
            .ok
        );
        for (l, op, rt) in [
            ("w.output.state", "eq", json!("0")),
            ("c.output.amount", "eq", json!("0")),
            ("so.output.amount", "like", json!("0")),
            ("so.output.amount", "gt", json!("ten")),
            ("so.output.amount", "exists", json!("1")),
            ("so.output.amount", "gt", Value::Null),
        ] {
            assert!(
                !validate(&c(l, op, rt.clone()), Some(&facts())).ok,
                "{l} {op} {rt}"
            );
        }
    }
}
