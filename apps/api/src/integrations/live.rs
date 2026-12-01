//! LIVE smoke kit (PLAN REV 5, PLAN-WF02-07 §9): one `#[ignore]` test per gate L1–L6, L11, L12, L17,
//! run against real sandboxes through the real adapters. Missing `LIVE_*` env → SKIP (green).
//! NetSuite writes need `LIVE_NETSUITE_ENVIRONMENT=sandbox` + `LIVE_NETSUITE_CONFIRM_SANDBOX=yes`
//! (sandbox host form is UNVERIFIED, facts netsuite-rest.md l.27). Odoo is read only, except L12 and
//! L17 (local host in `LIVE_OUTBOUND_TRUSTED` only). Asserts = documented contract;
//! `=== OBSERVED ===` blocks = docs silent, copy into `docs/integrations/facts/*.md`.
//! Runbook: `docs/integrations/SANDBOX.md`; ERPNext gates E-L*: `docs/integrations/PLAN-ERPNEXT.md` §12.

use std::{str::FromStr, time::Duration};

use rust_decimal::Decimal;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::{
    integrations::{
        capability::{
            CapabilityCheck, ConnectionProbe, CreateOutcome, Cursor, NewPo, NewPoLine,
            ProviderError, PurchaseOrderSink, PurchaseRequest, PurchaseRequestSource, SourceState,
            TargetPo,
        },
        providers::{erpnext, netsuite, odoo, zoho},
    },
    outbound::Outbound,
};

/// JSON keys whose values are never printed.
const SECRET_KEYS: &[&str] = &[
    "access_token",
    "client_assertion",
    "authorization",
    "api_key",
    "private_key",
    "client_secret",
    "refresh_token",
    "api_secret",
];

/// Text with every known secret value and every `SECRET_KEYS` JSON value replaced.
fn redact(text: &str, secrets: &[String]) -> String {
    fn walk(v: &mut Value) {
        match v {
            Value::Object(m) => {
                for (k, val) in m.iter_mut() {
                    if SECRET_KEYS.contains(&k.to_ascii_lowercase().as_str()) {
                        *val = json!("[REDACTED]");
                    } else {
                        walk(val);
                    }
                }
            }
            Value::Array(a) => a.iter_mut().for_each(walk),
            _ => {}
        }
    }
    let mut out = match serde_json::from_str::<Value>(text) {
        Ok(mut v) => {
            walk(&mut v);
            serde_json::to_string_pretty(&v).unwrap_or_default()
        }
        Err(_) => text.to_owned(),
    };
    for s in secrets.iter().filter(|s| s.len() >= 8) {
        out = out.replace(s.as_str(), "[REDACTED]");
    }
    out
}

/// The only print path: a labelled, redacted block for the facts pack.
fn observe(gate: &str, title: &str, body: &str, secrets: &[String]) {
    println!(
        "=== OBSERVED {gate}: {title} ===\n{}\n=== END {gate} ===",
        redact(body, secrets)
    );
}

fn var(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
}

/// All `names` set, or None after a SKIP line naming the missing ones.
fn need(gate: &str, names: &[&str]) -> Option<Vec<String>> {
    let missing: Vec<&str> = names.iter().copied().filter(|n| var(n).is_none()).collect();
    if !missing.is_empty() {
        println!("SKIP {gate}: not set: {}", missing.join(", "));
        return None;
    }
    Some(names.iter().filter_map(|n| var(n)).collect())
}

/// Write guard: both sandbox switches, else SKIP.
fn sandbox_confirmed(gate: &str) -> bool {
    let env_ok = var("LIVE_NETSUITE_ENVIRONMENT").as_deref() == Some("sandbox");
    let confirm_ok = var("LIVE_NETSUITE_CONFIRM_SANDBOX").as_deref() == Some("yes");
    if !(env_ok && confirm_ok) {
        println!(
            "SKIP {gate}: writes to NetSuite need LIVE_NETSUITE_ENVIRONMENT=sandbox and \
             LIVE_NETSUITE_CONFIRM_SANDBOX=yes (sandbox host form is UNVERIFIED)"
        );
    }
    env_ok && confirm_ok
}

fn outbound() -> Outbound {
    Outbound::new(&trusted_hosts(var("LIVE_OUTBOUND_TRUSTED").as_deref())).expect("outbound client")
}

/// Exact hosts from `LIVE_OUTBOUND_TRUSTED` (comma list) that skip the inward-address guard, for a
/// sandbox on this machine (e.g. `127.0.0.1`). Unset → none, as before. Wildcard entries are dropped.
fn trusted_hosts(raw: Option<&str>) -> Vec<String> {
    raw.unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|h| !h.is_empty() && !h.contains('*'))
        .map(str::to_owned)
        .collect()
}

fn err_json(e: &ProviderError) -> Value {
    json!({"class": e.class, "code": e.code, "http_status": e.http_status, "detail": e.detail})
}

fn checks_json(checks: &[CapabilityCheck]) -> String {
    serde_json::to_string_pretty(checks).unwrap_or_default()
}

// ---------- Odoo (L1) ----------

fn state_name(s: &SourceState) -> String {
    match s {
        SourceState::Draft => "draft".into(),
        SourceState::Sent => "sent".into(),
        SourceState::ToApprove => "to approve".into(),
        SourceState::Confirmed => "confirmed".into(),
        SourceState::Cancelled => "cancelled".into(),
        SourceState::Other(o) => format!("other:{o}"),
    }
}

fn request_json(r: &PurchaseRequest) -> Value {
    json!({
        "id": r.id, "state": state_name(&r.state), "company_id": r.company_id,
        "vendor_id": r.vendor_id, "currency_id": r.currency_id, "currency_ref": r.currency_ref,
        "currency_decimals": r.currency_decimals, "buyer_id": r.buyer_id,
        "date_order": r.date_order, "amount_untaxed": r.amount_untaxed.to_string(),
        "amount_tax": r.amount_tax.to_string(), "amount_total": r.amount_total.to_string(),
        "labels": r.labels,
        "lines": r.lines.iter().map(|l| json!({
            "id": l.id, "product_id": l.product_id, "uom_id": l.uom_id,
            "quantity": l.quantity.to_string(), "price_unit": l.price_unit.to_string(),
            "subtotal": l.subtotal.to_string(), "tax_ids": l.tax_ids,
            "date_planned": l.date_planned,
        })).collect::<Vec<_>>(),
    })
}

/// L1: Odoo end-to-end read on a Custom-plan v19 instance (facts odoo-19.md O1, O2, O5).
#[tokio::test]
#[ignore = "LIVE L1: needs a real Odoo 19; see docs/integrations/SANDBOX.md"]
async fn live_l1_odoo_read() {
    let Some(v) = need(
        "L1",
        &[
            "LIVE_ODOO_BASE_URL",
            "LIVE_ODOO_API_KEY",
            "LIVE_ODOO_COMPANY_ID",
        ],
    ) else {
        return;
    };
    let (base, key, company) = (v[0].clone(), v[1].clone(), v[2].clone());
    let secrets = vec![key.clone()];
    let client = odoo::Client::with_key(
        outbound(),
        base.trim_end_matches('/').to_owned(),
        var("LIVE_ODOO_DATABASE"),
        &key,
        Duration::from_secs(30),
    );

    let checks = client.test().await;
    observe("L1", "capability checks", &checks_json(&checks), &secrets);
    assert!(
        checks.iter().all(|c| c.ok),
        "L1: every Odoo capability check must pass"
    );

    // O5 + SANDBOX.md: two_step with amount 0 is the WF-01 control.
    let controls = client
        .read_controls(std::slice::from_ref(&company))
        .await
        .expect("L1 read_controls");
    let shown: Vec<Value> = controls
        .iter()
        .map(|c| json!({"company_id": c.company_id, "two_step": c.two_step, "threshold_zero": c.threshold_zero}))
        .collect();
    observe(
        "L1",
        "res.company controls",
        &json!(shown).to_string(),
        &secrets,
    );
    assert_eq!(controls.len(), 1, "L1: company {company} must be readable");
    assert!(
        controls[0].two_step && controls[0].threshold_zero,
        "L1: company {company} must have po_double_validation=two_step and amount 0"
    );

    let epoch = Cursor {
        ts: chrono::DateTime::UNIX_EPOCH,
        id: String::new(),
    };
    let page = client
        .list_changed(std::slice::from_ref(&company), &epoch, 5)
        .await
        .expect("L1 list_changed");
    let changed: Vec<Value> = page
        .items
        .iter()
        .map(|r| json!({"id": r.id, "changed_at": r.changed_at.to_rfc3339()}))
        .collect();
    observe(
        "L1",
        "list_changed from epoch, limit 5 (write_date precision, O1)",
        &json!({"items": changed, "next": page.next.map(|c| json!({"ts": c.ts.to_rfc3339(), "id": c.id}))}).to_string(),
        &secrets,
    );

    let ids = client
        .list_eligible_ids(&company, "", 5)
        .await
        .expect("L1 list_eligible_ids");
    observe(
        "L1",
        "list_eligible_ids, limit 5",
        &json!(ids).to_string(),
        &secrets,
    );

    let Some(rfq) = var("LIVE_ODOO_RFQ_ID").or_else(|| ids.first().cloned()) else {
        println!("L1: no eligible RFQ found and LIVE_ODOO_RFQ_ID not set; read() not exercised");
        return;
    };
    let (found, gone) = client
        .read(std::slice::from_ref(&rfq))
        .await
        .expect("L1 read");
    let shown: Vec<Value> = found.iter().map(request_json).collect();
    observe(
        "L1",
        &format!("read RFQ {rfq} (many2one shape, decimals, O6 totals)"),
        &json!({"found": shown, "gone": gone}).to_string(),
        &secrets,
    );
    assert_eq!(found.len(), 1, "L1: RFQ {rfq} must be read");
    assert!(
        !found[0].lines.is_empty(),
        "L1: RFQ {rfq} must have at least one product line"
    );
}

// ---------- Odoo ops (L11, L12; PLAN-WF02-07 §9) ----------

fn odoo_client(base: &str, key: &str) -> odoo::Client {
    odoo::Client::with_key(
        outbound(),
        base.trim_end_matches('/').to_owned(),
        var("LIVE_ODOO_DATABASE"),
        key,
        Duration::from_secs(30),
    )
}

/// One JSON-2 `search_read`.
async fn sr(
    c: &odoo::Client,
    model: &str,
    domain: Value,
    fields: &[&str],
    order: &str,
    limit: usize,
) -> Result<Vec<Value>, ProviderError> {
    let v = c
        .call(
            model,
            "search_read",
            json!({"domain": domain, "fields": fields, "order": order, "limit": limit}),
        )
        .await?;
    Ok(v.as_array().cloned().unwrap_or_default())
}

/// `search_read` that must succeed with ≥ 1 row; prints the request and rows.
async fn must_read(
    gate: &str,
    c: &odoo::Client,
    secrets: &[String],
    model: &str,
    domain: Value,
    fields: &[&str],
    order: &str,
) -> Vec<Value> {
    let rows = sr(c, model, domain.clone(), fields, order, 20)
        .await
        .unwrap_or_else(|e| panic!("{gate}: {model} search_read refused: {}", err_json(&e)));
    observe(
        gate,
        &format!("{model} search_read {domain} fields {fields:?}"),
        &json!(rows).to_string(),
        secrets,
    );
    assert!(!rows.is_empty(), "{gate}: {model} must return ≥ 1 row");
    rows
}

fn m2o_id(v: &Value) -> Option<i64> {
    v.get(0).and_then(Value::as_i64)
}

fn ids_of(rows: &[Value], field: &str) -> Vec<i64> {
    let mut out: Vec<i64> = rows
        .iter()
        .flat_map(|r| match &r[field] {
            Value::Array(a) if a.len() == 2 && a[1].is_string() => {
                a[0].as_i64().into_iter().collect()
            }
            Value::Array(a) => a.iter().filter_map(Value::as_i64).collect::<Vec<_>>(),
            other => other.as_i64().into_iter().collect(),
        })
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// L11: the least-privilege read bot runs every Odoo read WF-02/04/05/06 makes (fields mirror
/// `wf02_match/read.rs`, `wf05_report/read.rs`, the WF-04 plan and PLAN-WF02-07 WF-06 rows).
/// Also Q1 (`purchase_method` via `product.product`), Q6 (receipt/bill bump PO `write_date`,
/// read-only timestamp evidence) and the `'|'` domain over JSON-2.
#[tokio::test]
#[ignore = "LIVE L11: needs a real Odoo 19 with seeded data; see docs/integrations/SANDBOX.md"]
async fn live_l11_odoo_ops_reads() {
    const G: &str = "L11";
    let Some(v) = need(G, &["LIVE_ODOO_BASE_URL", "LIVE_ODOO_API_KEY"]) else {
        return;
    };
    let secrets = vec![v[1].clone()];
    let c = odoo_client(&v[0], &v[1]);
    let s = &secrets;

    // --- WF-02 (wf02_match/read.rs PO_FIELDS, LINE_FIELDS, BILL_FIELDS, BILL_LINE_FIELDS) ---
    let po_fields = [
        "name",
        "state",
        "currency_id",
        "write_date",
        "invoice_ids",
        "picking_ids",
    ];
    let pos = must_read(
        G,
        &c,
        s,
        "purchase.order",
        json!([
            ["state", "=", "purchase"],
            ["picking_ids", "!=", false],
            ["invoice_ids", "!=", false]
        ]),
        &po_fields,
        "id desc",
    )
    .await;
    let po = &pos[0];
    let po_id = po["id"].as_i64().expect("L11: PO id");
    let lines = must_read(
        G,
        &c,
        s,
        "purchase.order.line",
        json!([["order_id", "=", po_id]]),
        &[
            "order_id",
            "display_type",
            "product_id",
            "product_qty",
            "product_uom_id",
            "qty_received",
            "qty_invoiced",
            "price_unit",
            "price_subtotal",
        ],
        "id asc",
    )
    .await;
    let products = ids_of(&lines, "product_id");
    let policies = must_read(
        G,
        &c,
        s,
        "product.product",
        json!([["id", "in", products]]),
        &["purchase_method"],
        "id asc",
    )
    .await;
    // Q1: template field reached through product.product delegation.
    assert!(
        policies
            .iter()
            .all(|p| matches!(p["purchase_method"].as_str(), Some("purchase" | "receive"))),
        "L11 Q1: product.product must return purchase_method purchase|receive"
    );
    let pickings = must_read(
        G,
        &c,
        s,
        "stock.picking",
        json!([["id", "in", ids_of(&pos[..1], "picking_ids")]]),
        &["name", "state", "date_done", "backorder_id", "return_id"],
        "id asc",
    )
    .await;
    must_read(
        G,
        &c,
        s,
        "account.move",
        json!([
            ["id", "in", ids_of(&pos[..1], "invoice_ids")],
            ["move_type", "in", ["in_invoice", "in_refund"]]
        ]),
        &["name", "move_type", "state", "payment_state", "currency_id"],
        "id asc",
    )
    .await;
    must_read(
        G,
        &c,
        s,
        "account.move.line",
        json!([["purchase_line_id.order_id", "=", po_id]]),
        &[
            "move_id",
            "purchase_line_id",
            "quantity",
            "price_unit",
            "price_subtotal",
            "currency_id",
            "display_type",
        ],
        "id asc",
    )
    .await;
    must_read(
        G,
        &c,
        s,
        "res.currency",
        json!([["id", "in", ids_of(&pos[..1], "currency_id")]]),
        &["name"],
        "id asc",
    )
    .await;
    let changed = must_read(
        G,
        &c,
        s,
        "purchase.order",
        json!([
            ["state", "=", "purchase"],
            ["write_date", ">", "1970-01-01 00:00:00"]
        ]),
        &["write_date"],
        "write_date asc, id asc",
    )
    .await;
    assert!(
        changed.iter().any(|r| r["id"].as_i64() == Some(po_id)),
        "L11: changed-PO scan must include PO {po_id}"
    );

    // --- Q6: PO write_date follows receipt and bill (read-only evidence; seed spaces steps ≥ 2 s) ---
    let po_t = must_read(
        G,
        &c,
        s,
        "purchase.order",
        json!([["id", "=", po_id]]),
        &["date_approve", "write_date"],
        "id asc",
    )
    .await;
    let bills_t = must_read(
        G,
        &c,
        s,
        "account.move",
        json!([["id", "in", ids_of(&pos[..1], "invoice_ids")]]),
        &["create_date", "write_date"],
        "id asc",
    )
    .await;
    // Odoo datetimes are "YYYY-MM-DD HH:MM:SS" UTC: text order = time order.
    let ts = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    let approve = ts(&po_t[0]["date_approve"]);
    let po_write = ts(&po_t[0]["write_date"]);
    let receipt = pickings
        .iter()
        .filter(|p| p["state"] == "done")
        .map(|p| ts(&p["date_done"]))
        .max()
        .expect("L11 Q6: PO needs a done receipt");
    let bill = bills_t
        .iter()
        .map(|b| ts(&b["create_date"]))
        .max()
        .expect("L11 Q6: PO needs a bill");
    observe(
        G,
        "Q6 timestamps",
        &json!({"po_date_approve": approve, "receipt_date_done": receipt, "bill_create_date": bill, "po_write_date": po_write}).to_string(),
        s,
    );
    assert!(
        approve < receipt && receipt <= po_write && bill <= po_write,
        "L11 Q6: PO write_date must be at or after the receipt and the bill, which follow confirm"
    );

    // --- WF-05 (wf05_report/read.rs odoo_deliveries, odoo_rfqs) ---
    let types = must_read(
        G,
        &c,
        s,
        "stock.picking.type",
        json!([["code", "=", "outgoing"]]),
        &["id"],
        "id asc",
    )
    .await;
    let picks = must_read(
        G,
        &c,
        s,
        "stock.picking",
        json!([
            ["picking_type_id", "in", ids_of(&types, "id")],
            ["state", "=", "done"],
            ["date_done", ">=", "1970-01-01 00:00:00"],
            ["date_done", "<", "2999-01-01 00:00:00"]
        ]),
        &["name", "sale_id", "date_done", "state", "write_date"],
        "id asc",
    )
    .await;
    let sales = ids_of(&picks, "sale_id");
    assert!(!sales.is_empty(), "L11: a done delivery must carry sale_id");
    must_read(
        G,
        &c,
        s,
        "sale.order",
        json!([["id", "in", sales]]),
        &[
            "name",
            "currency_id",
            "amount_untaxed",
            "date_order",
            "state",
            "write_date",
        ],
        "id asc",
    )
    .await;
    must_read(
        G,
        &c,
        s,
        "purchase.order",
        json!([
            ["state", "in", odoo::ELIGIBLE],
            ["write_date", ">=", "1970-01-01 00:00:00"],
            ["write_date", "<", "2999-01-01 00:00:00"]
        ]),
        &[
            "name",
            "currency_id",
            "amount_untaxed",
            "state",
            "write_date",
        ],
        "id asc",
    )
    .await;

    // --- WF-04 (b22 plan §1: product unit, locations, quants, '|' move lines) ---
    must_read(
        G,
        &c,
        s,
        "product.product",
        json!([["id", "in", products]]),
        &["uom_id"],
        "id asc",
    )
    .await;
    let whs = must_read(
        G,
        &c,
        s,
        "stock.warehouse",
        json!([]),
        &["lot_stock_id"],
        "id asc",
    )
    .await;
    let locs = ids_of(&whs, "lot_stock_id");
    must_read(
        G,
        &c,
        s,
        "stock.location",
        json!([["id", "in", locs]]),
        &["usage", "warehouse_id"],
        "id asc",
    )
    .await;
    must_read(
        G,
        &c,
        s,
        "stock.quant",
        json!([["location_id", "in", locs], ["product_id", "in", products]]),
        &["product_id", "location_id", "quantity", "in_date"],
        "id asc",
    )
    .await;
    let x = products[0];
    let ml_fields = [
        "date",
        "state",
        "is_inventory",
        "product_id",
        "location_id",
        "location_dest_id",
        "quantity",
    ];
    let or_rows = must_read(
        G,
        &c,
        s,
        "stock.move.line",
        json!([
            ["state", "=", "done"],
            ["product_id", "=", x],
            "|",
            ["location_id", "in", locs],
            ["location_dest_id", "in", locs]
        ]),
        &ml_fields,
        "date desc",
    )
    .await;
    let count = |d: Value| {
        let c = &c;
        async move {
            sr(c, "stock.move.line", d, &["id"], "id asc", 1000)
                .await
                .expect("L11 move line count")
                .len()
        }
    };
    let base = json!([["state", "=", "done"], ["product_id", "=", x]]);
    let with = |extra: Value| {
        let mut d = base.as_array().cloned().unwrap_or_default();
        d.extend(extra.as_array().cloned().unwrap_or_default());
        Value::Array(d)
    };
    let src = count(with(json!([["location_id", "in", locs]]))).await;
    let dst = count(with(json!([["location_dest_id", "in", locs]]))).await;
    let both = count(with(json!([
        ["location_id", "in", locs],
        ["location_dest_id", "in", locs]
    ])))
    .await;
    observe(
        G,
        "'|' domain counts",
        &json!({"or": or_rows.len(), "src_in_L": src, "dest_in_L": dst, "both": both}).to_string(),
        s,
    );
    assert!(
        src > 0 && dst > 0,
        "L11 '|': seed needs moves out of and into L"
    );
    assert_eq!(
        or_rows.len(),
        src + dst - both,
        "L11 '|': OR result must be the union of both sides"
    );
    assert!(
        or_rows.iter().all(|r| {
            m2o_id(&r["location_id"]).is_some_and(|l| locs.contains(&l))
                || m2o_id(&r["location_dest_id"]).is_some_and(|l| locs.contains(&l))
        }),
        "L11 '|': every row must touch L"
    );

    // --- WF-06 (PLAN-WF02-07 WF-06 field rows, R2-O8) ---
    must_read(
        G,
        &c,
        s,
        "stock.warehouse.orderpoint",
        json!([]),
        &[
            "trigger",
            "product_min_qty",
            "product_max_qty",
            "qty_forecast",
            "qty_to_order",
            "supplier_id",
            "route_id",
        ],
        "id asc",
    )
    .await;
    must_read(
        G,
        &c,
        s,
        "product.supplierinfo",
        json!([]),
        &[
            "partner_id",
            "min_qty",
            "price",
            "currency_id",
            "date_start",
            "date_end",
            "delay",
        ],
        "id asc",
    )
    .await;
}

/// Ids of every draft RFQ the bot sees.
async fn draft_ids(c: &odoo::Client) -> Vec<i64> {
    sr(
        c,
        "purchase.order",
        json!([["state", "=", "draft"]]),
        &["id"],
        "id asc",
        1000,
    )
    .await
    .expect("L12 draft RFQs")
    .iter()
    .filter_map(|r| r["id"].as_i64())
    .collect()
}

async fn rfq_lines(c: &odoo::Client, id: i64) -> Vec<Value> {
    sr(
        c,
        "purchase.order.line",
        json!([["order_id", "=", id]]),
        &["product_id", "product_qty"],
        "id asc",
        100,
    )
    .await
    .expect("L12 RFQ lines")
}

/// L12: `stock.warehouse.orderpoint.action_replenish` with the least-privilege write bot: first
/// call makes a draft RFQ, a second orderpoint of the same vendor merges into it (R2-O8).
/// Writes, so only against a local Odoo whose host is in `LIVE_OUTBOUND_TRUSTED`.
#[tokio::test]
#[ignore = "LIVE L12: needs a local Odoo 19 with seeded orderpoints; see docs/integrations/SANDBOX.md"]
async fn live_l12_odoo_action_replenish() {
    const G: &str = "L12";
    let Some(v) = need(
        G,
        &[
            "LIVE_ODOO_BASE_URL",
            "LIVE_ODOO_WRITE_API_KEY",
            "LIVE_ODOO_ORDERPOINT_IDS",
        ],
    ) else {
        return;
    };
    let host = reqwest::Url::parse(&v[0])
        .ok()
        .and_then(|u| u.host_str().map(str::to_owned));
    let trusted = trusted_hosts(var("LIVE_OUTBOUND_TRUSTED").as_deref());
    if !host.is_some_and(|h| trusted.contains(&h)) {
        println!(
            "SKIP L12: writes only to a local Odoo whose host is listed in LIVE_OUTBOUND_TRUSTED"
        );
        return;
    }
    let ops: Vec<i64> = v[2]
        .split(',')
        .filter_map(|s| s.trim().parse().ok())
        .collect();
    let [a, b] = ops[..] else {
        panic!("L12: LIVE_ODOO_ORDERPOINT_IDS must hold two ids");
    };
    let secrets = vec![v[1].clone()];
    let s = &secrets;
    let c = odoo_client(&v[0], &v[1]);

    let before = must_read(
        G,
        &c,
        s,
        "stock.warehouse.orderpoint",
        json!([["id", "in", [a, b]]]),
        &[
            "product_id",
            "qty_to_order",
            "trigger",
            "supplier_id",
            "route_id",
        ],
        "id asc",
    )
    .await;
    let product = |op: i64| {
        before
            .iter()
            .find(|r| r["id"].as_i64() == Some(op))
            .and_then(|r| m2o_id(&r["product_id"]))
            .expect("L12: orderpoint product")
    };
    let (pa, pb) = (product(a), product(b));
    let d0 = draft_ids(&c).await;

    let r1 = c
        .call(
            "stock.warehouse.orderpoint",
            "action_replenish",
            json!({"ids": [a]}),
        )
        .await;
    observe(
        G,
        &format!("action_replenish [{a}]"),
        &r1.as_ref().map_or_else(err_json, Clone::clone).to_string(),
        s,
    );
    assert!(
        r1.is_ok(),
        "L12: write bot must be allowed to call action_replenish"
    );
    let d1 = draft_ids(&c).await;
    let new: Vec<i64> = d1.iter().copied().filter(|i| !d0.contains(i)).collect();
    let [rfq] = new[..] else {
        panic!("L12: first replenish must create exactly one draft RFQ, got {new:?}");
    };
    let rfq_row = must_read(
        G,
        &c,
        s,
        "purchase.order",
        json!([["id", "=", rfq]]),
        &["name", "state", "origin", "partner_id", "create_uid"],
        "id asc",
    )
    .await;
    assert_eq!(rfq_row[0]["state"], "draft", "L12: RFQ must stay draft");
    let l1 = rfq_lines(&c, rfq).await;
    assert!(
        l1.iter().any(|l| m2o_id(&l["product_id"]) == Some(pa)),
        "L12: RFQ must hold orderpoint {a}'s product"
    );

    let r2 = c
        .call(
            "stock.warehouse.orderpoint",
            "action_replenish",
            json!({"ids": [b]}),
        )
        .await;
    observe(
        G,
        &format!("action_replenish [{b}]"),
        &r2.as_ref().map_or_else(err_json, Clone::clone).to_string(),
        s,
    );
    assert!(r2.is_ok(), "L12: second action_replenish must pass");
    let d2 = draft_ids(&c).await;
    assert_eq!(
        d2, d1,
        "L12: same-vendor replenish must merge, not open a new RFQ"
    );
    let l2 = rfq_lines(&c, rfq).await;
    observe(
        G,
        &format!("RFQ {rfq} lines after merge"),
        &json!(l2).to_string(),
        s,
    );
    assert_eq!(l2.len(), l1.len() + 1, "L12: merge must add one line");
    assert!(
        l2.iter().any(|l| m2o_id(&l["product_id"]) == Some(pb)),
        "L12: merged line must be orderpoint {b}'s product"
    );
    let after = sr(
        &c,
        "stock.warehouse.orderpoint",
        json!([["id", "in", [a, b]]]),
        &["qty_to_order"],
        "id asc",
        10,
    )
    .await
    .map_or_else(|e| err_json(&e), |r| json!(r));
    observe(G, "orderpoints after replenish", &after.to_string(), s);

    // ProcurementException shape (docs silent): orderpoint with no vendor.
    if let Some(c_id) = var("LIVE_ODOO_ORDERPOINT_NO_VENDOR_ID").and_then(|x| x.parse::<i64>().ok())
    {
        let r3 = c
            .call(
                "stock.warehouse.orderpoint",
                "action_replenish",
                json!({"ids": [c_id]}),
            )
            .await;
        observe(
            G,
            &format!("action_replenish [{c_id}] (no vendor)"),
            &r3.as_ref().map_or_else(err_json, Clone::clone).to_string(),
            s,
        );
        assert!(r3.is_err(), "L12: replenish without a vendor must fail");
    }
}

// ---------- Odoo dispatch (L17; PLAN-WF08-DISPATCH §8) ----------

/// L17: the WF-08 split on a seeded order (80 ordered, 56 on hand, 24 inbound): forecast fields,
/// `action_assign`, `action_split_transfer` (and its refusal on a second call), `message_post`
/// on the sale order and its `mail.message` read-back. Writes, so only against a local Odoo whose
/// host is in `LIVE_OUTBOUND_TRUSTED`.
#[tokio::test]
#[ignore = "LIVE L17: needs a local Odoo 19 with the dispatch seed; see docs/integrations/SANDBOX.md"]
async fn live_l17_odoo_dispatch_split() {
    const G: &str = "L17";
    let Some(v) = need(
        G,
        &[
            "LIVE_ODOO_BASE_URL",
            "LIVE_ODOO_DISPATCH_API_KEY",
            "LIVE_ODOO_DISPATCH_SO",
            "LIVE_ODOO_WAREHOUSE_ID",
        ],
    ) else {
        return;
    };
    let host = reqwest::Url::parse(&v[0])
        .ok()
        .and_then(|u| u.host_str().map(str::to_owned));
    if !host.is_some_and(|h| trusted_hosts(var("LIVE_OUTBOUND_TRUSTED").as_deref()).contains(&h)) {
        println!(
            "SKIP L17: writes only to a local Odoo whose host is listed in LIVE_OUTBOUND_TRUSTED"
        );
        return;
    }
    let wh: i64 = v[3].parse().expect("L17: LIVE_ODOO_WAREHOUSE_ID");
    let secrets = vec![v[1].clone()];
    let s = &secrets;
    let c = odoo_client(&v[0], &v[1]);

    let so = must_read(
        G,
        &c,
        s,
        "sale.order",
        json!([["name", "=", v[2]]]),
        &["name", "state", "commitment_date", "expected_date"],
        "id asc",
    )
    .await;
    let so_id = so[0]["id"].as_i64().expect("L17: sale order id");
    let picks = must_read(
        G,
        &c,
        s,
        "stock.picking",
        json!([
            ["sale_id", "=", so_id],
            ["state", "not in", ["done", "cancel"]]
        ]),
        &[
            "name",
            "state",
            "picking_type_id",
            "backorder_id",
            "move_type",
        ],
        "id asc",
    )
    .await;
    let [ref pick] = picks[..] else {
        panic!("L17: the seeded order must have one open delivery");
    };
    let pid = pick["id"].as_i64().unwrap();
    let moves = must_read(
        G,
        &c,
        s,
        "stock.move",
        json!([["picking_id", "=", pid]]),
        &[
            "product_id",
            "product_uom_qty",
            "product_qty",
            "quantity",
            "product_uom",
            "forecast_availability",
            "forecast_expected_date",
            "state",
        ],
        "id asc",
    )
    .await;
    let product = m2o_id(&moves[0]["product_id"]).expect("L17: move product");
    let free = c
        .call(
            "product.product",
            "read",
            json!({"ids": [product], "fields": ["free_qty", "qty_available", "virtual_available"],
                   "context": {"warehouse_id": wh}}),
        )
        .await;
    observe(
        G,
        "product.product read free_qty (warehouse context)",
        &free
            .as_ref()
            .map_or_else(err_json, Clone::clone)
            .to_string(),
        s,
    );
    assert!(free.is_ok(), "L17: dispatch bot must read free_qty");

    let assign = c
        .call("stock.picking", "action_assign", json!({"ids": [pid]}))
        .await;
    observe(
        G,
        &format!("action_assign [{pid}]"),
        &assign
            .as_ref()
            .map_or_else(err_json, Clone::clone)
            .to_string(),
        s,
    );
    assert!(
        assign.is_ok(),
        "L17: dispatch bot must be allowed to call action_assign"
    );
    let after = must_read(
        G,
        &c,
        s,
        "stock.move",
        json!([["picking_id", "=", pid]]),
        &["product_uom_qty", "quantity", "state"],
        "id asc",
    )
    .await;
    assert_eq!(
        after[0]["quantity"].as_f64(),
        Some(56.0),
        "L17: 56 reserved"
    );

    let split = c
        .call(
            "stock.picking",
            "action_split_transfer",
            json!({"ids": [pid]}),
        )
        .await;
    observe(
        G,
        &format!("action_split_transfer [{pid}]"),
        &split
            .as_ref()
            .map_or_else(err_json, Clone::clone)
            .to_string(),
        s,
    );
    assert!(split.is_ok(), "L17: split must pass");
    let bo = must_read(
        G,
        &c,
        s,
        "stock.picking",
        json!([["backorder_id", "=", pid]]),
        &["name", "state", "backorder_id"],
        "id asc",
    )
    .await;
    assert_eq!(bo.len(), 1, "L17: one backorder");
    let kept = must_read(
        G,
        &c,
        s,
        "stock.move",
        json!([["picking_id", "in", [pid, bo[0]["id"].clone()]]]),
        &["picking_id", "product_uom_qty", "quantity", "state"],
        "id asc",
    )
    .await;
    observe(G, "moves after split", &json!(kept).to_string(), s);

    let again = c
        .call(
            "stock.picking",
            "action_split_transfer",
            json!({"ids": [pid]}),
        )
        .await;
    observe(
        G,
        &format!("second action_split_transfer [{pid}]"),
        &again
            .as_ref()
            .map_or_else(err_json, Clone::clone)
            .to_string(),
        s,
    );
    assert!(again.is_err(), "L17: a second split must be refused");

    let marker = format!(
        "Ready for dispatch (L17 {})",
        chrono::Utc::now().timestamp()
    );
    let note = c
        .call(
            "sale.order",
            "message_post",
            json!({"ids": [so_id], "body": marker, "message_type": "comment",
                   "subtype_xmlid": "mail.mt_note"}),
        )
        .await;
    observe(
        G,
        &format!("sale.order message_post [{so_id}]"),
        &note
            .as_ref()
            .map_or_else(err_json, Clone::clone)
            .to_string(),
        s,
    );
    assert!(note.is_ok(), "L17: dispatch bot must post an internal note");
    let found = must_read(
        G,
        &c,
        s,
        "mail.message",
        json!([
            ["model", "=", "sale.order"],
            ["res_id", "=", so_id],
            ["body", "ilike", marker]
        ]),
        &["id", "message_type", "subtype_id", "body"],
        "id desc",
    )
    .await;
    assert_eq!(found.len(), 1, "L17: the note reads back once");
}

// ---------- NetSuite (L2–L6) ----------

/// NetSuite client from env, plus the values never to print.
fn netsuite_client(gate: &str) -> Option<(netsuite::Client, Vec<String>)> {
    let v = need(
        gate,
        &[
            "LIVE_NETSUITE_REST_DOMAIN",
            "LIVE_NETSUITE_CLIENT_ID",
            "LIVE_NETSUITE_CERTIFICATE_ID",
            "LIVE_NETSUITE_PRIVATE_KEY_PATH",
        ],
    )?;
    let pem = match std::fs::read_to_string(&v[3]) {
        Ok(p) => p,
        Err(e) => panic!("{gate}: LIVE_NETSUITE_PRIVATE_KEY_PATH unreadable: {e}"),
    };
    // Each key line on its own, so a partial echo is caught too.
    let mut secrets: Vec<String> = pem
        .lines()
        .map(str::trim)
        .filter(|l| !l.starts_with("-----"))
        .map(str::to_owned)
        .collect();
    secrets.push(pem.clone());
    let domain = v[0]
        .trim_start_matches("https://")
        .trim_end_matches('/')
        .to_owned();
    let client =
        netsuite::Client::with_pem(outbound(), &format!("https://{domain}"), &v[1], &v[2], pem);
    Some((client, secrets))
}

/// Ids a test PO is built from.
struct PoIds {
    vendor: String,
    subsidiary: String,
    currency: String,
    item: String,
    location: Option<String>,
}

/// Write-side setup: client, ids, sandbox guard; None = SKIP.
fn netsuite_writer(gate: &str) -> Option<(netsuite::Client, Vec<String>, PoIds)> {
    let v = need(
        gate,
        &[
            "LIVE_NETSUITE_VENDOR_ID",
            "LIVE_NETSUITE_SUBSIDIARY_ID",
            "LIVE_NETSUITE_CURRENCY_ID",
            "LIVE_NETSUITE_ITEM_ID",
        ],
    )?;
    let (client, secrets) = netsuite_client(gate)?;
    if !sandbox_confirmed(gate) {
        return None;
    }
    let ids = PoIds {
        vendor: v[0].clone(),
        subsidiary: v[1].clone(),
        currency: v[2].clone(),
        item: v[3].clone(),
        location: var("LIVE_NETSUITE_LOCATION_ID"),
    };
    Some((client, secrets, ids))
}

/// `VERZO-SMOKE-<gate>-<8 random hex of a v7 uuid>`: inside the documented eid charset (N2 l.194).
fn smoke_eid(gate: &str) -> String {
    format!(
        "VERZO-SMOKE-{gate}-{}",
        &Uuid::now_v7().simple().to_string()[24..]
    )
}

/// One-line PO: quantity 1 at rate 1.00.
fn new_po(eid: &str, ids: &PoIds, currency: &str, location: Option<String>) -> NewPo {
    NewPo {
        external_id: eid.to_owned(),
        vendor_id: ids.vendor.clone(),
        subsidiary_id: ids.subsidiary.clone(),
        currency_id: currency.to_owned(),
        location_id: location,
        lines: vec![NewPoLine {
            item_id: ids.item.clone(),
            unit_id: None,
            quantity: Decimal::ONE,
            rate: Decimal::from_str("1.00").expect("decimal"),
            date: None,
        }],
    }
}

fn outcome_json(o: &CreateOutcome) -> Value {
    match o {
        CreateOutcome::Created { id, location } => {
            json!({"outcome": "created", "id": id, "location": location})
        }
        CreateOutcome::Ambiguous(e) => json!({"outcome": "ambiguous", "error": err_json(e)}),
        CreateOutcome::Rejected(e) => json!({"outcome": "rejected", "error": err_json(e)}),
        CreateOutcome::Conflict(e) => json!({"outcome": "conflict", "error": err_json(e)}),
    }
}

/// Created id, printed for manual cleanup (adapters have no delete).
fn created_id(gate: &str, eid: &str, o: &CreateOutcome) -> Option<String> {
    match o {
        CreateOutcome::Created { id, .. } => {
            println!(
                "CLEANUP {gate}: purchaseOrder internal id {id}, external id {eid}; delete manually"
            );
            Some(id.clone())
        }
        CreateOutcome::Ambiguous(_) => {
            println!(
                "CLEANUP {gate}: create was ambiguous; search purchaseOrder externalId {eid} and delete manually"
            );
            None
        }
        _ => None,
    }
}

/// Create that must succeed; returns the internal id.
async fn create_ok(
    gate: &str,
    client: &netsuite::Client,
    po: &NewPo,
    secrets: &[String],
) -> String {
    let o = client.create(po).await;
    observe(gate, "create", &outcome_json(&o).to_string(), secrets);
    created_id(gate, &po.external_id, &o)
        .unwrap_or_else(|| panic!("{gate}: create must return 204 + Location (N1 l.115, l.125)"))
}

fn target_json(t: &TargetPo) -> Value {
    json!({
        "id": t.id, "external_id": t.external_id, "vendor_id": t.vendor_id,
        "subsidiary_id": t.subsidiary_id, "currency_id": t.currency_id,
        "untaxed": t.untaxed.map(|d| d.to_string()), "tax": t.tax.map(|d| d.to_string()),
        "lines": t.lines.iter().map(|l| json!({
            "item_id": l.item_id, "unit_id": l.unit_id,
            "quantity": l.quantity.to_string(), "rate": l.rate.to_string(),
        })).collect::<Vec<_>>(),
    })
}

/// Raw GET of one PO, body printed as is (redacted).
async fn raw_po(
    gate: &str,
    client: &netsuite::Client,
    path_id: &str,
    secrets: &[String],
) -> Result<Value, ProviderError> {
    let path = format!(
        "{}/purchaseOrder/{path_id}?expandSubResources=true",
        netsuite::RECORD_PATH
    );
    let r = client.get_json(&path).await;
    let body = match &r {
        Ok(v) => v.to_string(),
        Err(e) => err_json(e).to_string(),
    };
    observe(
        gate,
        &format!("GET purchaseOrder/{path_id}"),
        &body,
        secrets,
    );
    r
}

/// L2: create, find by externalId, then POST the same externalId again (N2, N3).
#[tokio::test]
#[ignore = "LIVE L2: writes to a NetSuite sandbox; see docs/integrations/SANDBOX.md"]
async fn live_l2_netsuite_create_and_duplicate_external_id() {
    let Some((client, secrets, ids)) = netsuite_writer("L2") else {
        return;
    };
    let eid = smoke_eid("L2");
    let po = new_po(&eid, &ids, &ids.currency, ids.location.clone());
    let first = create_ok("L2", &client, &po, &secrets).await;

    // q= read-after-write is UNVERIFIED (N2 l.206): try a few times, record how many.
    let mut found = None;
    for attempt in 1..=5 {
        match client.find_by_external_id(&eid).await {
            Ok(Some(t)) => {
                observe(
                    "L2",
                    &format!("find_by_external_id hit on attempt {attempt} (2 s apart)"),
                    &target_json(&t).to_string(),
                    &secrets,
                );
                found = Some(t);
                break;
            }
            Ok(None) => println!("L2: find_by_external_id attempt {attempt}: not found yet"),
            Err(e) => observe(
                "L2",
                &format!("find_by_external_id error on attempt {attempt}"),
                &err_json(&e).to_string(),
                &secrets,
            ),
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    let found = found.expect("L2: q=externalId IS must find the created PO (N2 l.195)");
    assert_eq!(found.id, first, "L2: lookup must return the created id");
    assert_eq!(found.external_id.as_deref(), Some(eid.as_str()));

    // N2 l.201: GET by eid: on purchaseOrder (RAB types {id} as int32).
    let _ = raw_po("L2", &client, &format!("eid:{eid}"), &secrets).await;

    // N3: POST again with the same externalId; docs are silent.
    let again = client.create(&po).await;
    observe(
        "L2",
        "N3 second POST with the same externalId",
        &outcome_json(&again).to_string(),
        &secrets,
    );
    if let CreateOutcome::Created { id: second, .. } = &again {
        println!(
            "DUPLICATE CREATED — delete manually: first purchaseOrder id {first}, second id {second}, external id {eid}"
        );
    }
}

/// L3: which purchaseOrder fields are required under this account's features (N1).
#[tokio::test]
#[ignore = "LIVE L3: writes to a NetSuite sandbox; see docs/integrations/SANDBOX.md"]
async fn live_l3_netsuite_required_fields() {
    let Some((client, secrets, ids)) = netsuite_writer("L3") else {
        return;
    };
    let eid = smoke_eid("L3");
    let po = new_po(&eid, &ids, &ids.currency, ids.location.clone());
    let id = create_ok("L3", &client, &po, &secrets).await;

    // Item sublist writability (N1 l.104-107): the documented sample writes it.
    let read = client.read(&id).await.expect("L3 read back");
    observe(
        "L3",
        "read back (normalised)",
        &target_json(&read).to_string(),
        &secrets,
    );
    assert_eq!(read.lines.len(), 1, "L3: the item line must be written");
    assert_eq!(read.lines[0].item_id, ids.item);
    let _ = raw_po("L3", &client, &id, &secrets).await;

    // Without location: required or not depends on features (N1 l.183).
    let eid2 = smoke_eid("L3");
    let o = client
        .create(&new_po(&eid2, &ids, &ids.currency, None))
        .await;
    observe(
        "L3",
        "create without location",
        &outcome_json(&o).to_string(),
        &secrets,
    );
    created_id("L3", &eid2, &o);
}

/// L4: approval routing on a REST-created PO (N4). Mandatory production gate.
#[tokio::test]
#[ignore = "LIVE L4: writes to a NetSuite sandbox; see docs/integrations/SANDBOX.md"]
async fn live_l4_netsuite_approval_routing() {
    let Some((client, secrets, ids)) = netsuite_writer("L4") else {
        return;
    };
    let eid = smoke_eid("L4");
    let po = new_po(&eid, &ids, &ids.currency, ids.location.clone());
    let id = create_ok("L4", &client, &po, &secrets).await;
    let raw = raw_po("L4", &client, &id, &secrets)
        .await
        .expect("L4: GET of the created PO must succeed");
    let fields = json!({
        "approvalStatus": raw.get("approvalStatus"),
        "nextApprover": raw.get("nextApprover"),
        "supervisorApproval": raw.get("supervisorApproval"),
        "status": raw.get("status"),
        "orderStatus": raw.get("orderStatus"),
    });
    observe(
        "L4",
        "N4 approval fields after REST create",
        &fields.to_string(),
        &secrets,
    );
    // RAB lists approvalStatus (N4 l.235); missing means routing can't be checked: FAIL.
    assert!(
        raw.get("approvalStatus").is_some(),
        "L4: approvalStatus missing on purchaseOrder {id}; approval routing is unproven"
    );
}

/// L5: M2M token and reads on the least-privilege role (JWT, N6). Read only.
#[tokio::test]
#[ignore = "LIVE L5: needs a NetSuite account; see docs/integrations/SANDBOX.md"]
async fn live_l5_netsuite_m2m_least_privilege() {
    let Some((client, secrets)) = netsuite_client("L5") else {
        return;
    };
    let checks = client.test().await;
    observe("L5", "capability checks", &checks_json(&checks), &secrets);
    assert!(
        checks.iter().all(|c| c.ok),
        "L5: token and purchaseOrder read must pass on the least-privilege role"
    );
    // Admin-only endpoint (N5 l.255): records the REST permission-failure shape (N6 l.287).
    let r = client
        .get_json("/services/rest/system/v1/governanceLimits")
        .await;
    let body = match &r {
        Ok(v) => v.to_string(),
        Err(e) => err_json(e).to_string(),
    };
    observe(
        "L5",
        "GET governanceLimits as non-admin (N6 permission error)",
        &body,
        &secrets,
    );
}

/// L6: currency the vendor is not set up for (docs silent).
#[tokio::test]
#[ignore = "LIVE L6: writes to a NetSuite sandbox; see docs/integrations/SANDBOX.md"]
async fn live_l6_netsuite_currency_vendor_restriction() {
    let Some(other) = need("L6", &["LIVE_NETSUITE_OTHER_CURRENCY_ID"]) else {
        return;
    };
    let Some((client, secrets, ids)) = netsuite_writer("L6") else {
        return;
    };
    let eid = smoke_eid("L6");
    let o = client
        .create(&new_po(&eid, &ids, &other[0], ids.location.clone()))
        .await;
    observe(
        "L6",
        "create with a currency not on the vendor",
        &outcome_json(&o).to_string(),
        &secrets,
    );
    created_id("L6", &eid, &o);
}

// ---------- Zoho Inventory (Z-L2, Z-L3, Z-L8, Z-L9, Z-L10, Z-L16; read only) ----------

const ZOHO_VARS: &[&str] = &[
    "LIVE_ZOHO_DATA_CENTRE",
    "LIVE_ZOHO_ORGANIZATION_ID",
    "LIVE_ZOHO_CLIENT_ID",
    "LIVE_ZOHO_CLIENT_SECRET",
    "LIVE_ZOHO_REFRESH_TOKEN",
];

/// Client from `LIVE_ZOHO_*` (contracts §12.7) and the secrets to redact, or SKIP.
fn zoho_client(gate: &str) -> Option<(zoho::Client, Vec<String>)> {
    let v = need(gate, ZOHO_VARS)?;
    let Some(endpoints) = zoho::dc::endpoints(&v[0]) else {
        println!(
            "SKIP {gate}: LIVE_ZOHO_DATA_CENTRE {} is not supported",
            v[0]
        );
        return None;
    };
    let blob = json!({"client_secret": v[3], "refresh_token": v[4]}).to_string();
    let client = zoho::Client::new(
        outbound(),
        endpoints,
        &v[1],
        &v[2],
        zoho::SecretSource::Plain(crate::modules::auth::token::PlainSecret::new(blob)),
    );
    Some((client, vec![v[3].clone(), v[4].clone()]))
}

fn zoho_result(r: &Result<Value, ProviderError>) -> String {
    match r {
        Ok(v) => v.to_string(),
        Err(e) => err_json(e).to_string(),
    }
}

/// JSON type of every `*_id` field in `v` (Z-L3: schema says string, examples are numbers).
fn id_types(v: &Value, out: &mut std::collections::BTreeMap<String, String>) {
    match v {
        Value::Object(m) => {
            for (k, val) in m {
                if k.ends_with("_id") && !val.is_object() && !val.is_array() {
                    let t = match val {
                        Value::String(_) => "string",
                        Value::Number(_) => "number",
                        Value::Null => "null",
                        _ => "other",
                    };
                    out.insert(k.clone(), t.into());
                } else {
                    id_types(val, out);
                }
            }
        }
        Value::Array(a) => a.iter().for_each(|x| id_types(x, out)),
        _ => {}
    }
}

/// Z-L2 (+ Z-L16 time zone): refresh grant and probe with READ scopes; org row as listed.
#[tokio::test]
#[ignore = "LIVE Z-L2: needs a Zoho Inventory org + Self Client; see docs/integrations/ZOHO-BROWSER-PROMPT.md"]
async fn live_zl2_zoho_self_client_refresh() {
    let Some((c, secrets)) = zoho_client("Z-L2") else {
        return;
    };
    let checks = c.test().await;
    observe("Z-L2", "probe checks", &checks_json(&checks), &secrets);
    let orgs = c.get_json("/organizations", &[]).await;
    observe("Z-L16", "GET /organizations", &zoho_result(&orgs), &secrets);
    assert!(checks.iter().all(|x| x.ok), "{}", checks_json(&checks));
}

/// Z-L3: wire type of every id in a PO list row and in the PO itself.
#[tokio::test]
#[ignore = "LIVE Z-L3: needs a Zoho org with at least one purchase order"]
async fn live_zl3_zoho_id_types() {
    let Some((c, secrets)) = zoho_client("Z-L3") else {
        return;
    };
    let list = c.get_json("/purchaseorders", &[("per_page", "1")]).await;
    let mut types = std::collections::BTreeMap::new();
    if let Ok(v) = &list {
        id_types(v, &mut types);
        if let Some(id) = zoho::num::id(&v["purchaseorders"][0]["purchaseorder_id"]) {
            let po = c.get_json(&format!("/purchaseorders/{id}"), &[]).await;
            if let Ok(p) = &po {
                id_types(p, &mut types);
            }
            observe(
                "Z-L3",
                "GET /purchaseorders/{id}",
                &zoho_result(&po),
                &secrets,
            );
        }
    }
    observe(
        "Z-L3",
        "id field types",
        &json!(types).to_string(),
        &secrets,
    );
    assert!(list.is_ok(), "{}", zoho_result(&list));
}

/// Z-L9: unknown id and wrong organization; Z-L10: a large `per_page`.
#[tokio::test]
#[ignore = "LIVE Z-L9/Z-L10: needs a Zoho org"]
async fn live_zl9_zoho_error_shapes() {
    let Some((c, secrets)) = zoho_client("Z-L9") else {
        return;
    };
    let unknown = c.get_json("/purchaseorders/1", &[]).await;
    observe(
        "Z-L9",
        "GET /purchaseorders/1 (unknown id)",
        &zoho_result(&unknown),
        &secrets,
    );
    let big = c.get_json("/bills", &[("per_page", "1000")]).await;
    let ctx = big.map(|v| v["page_context"].clone());
    observe(
        "Z-L10",
        "GET /bills?per_page=1000 page_context",
        &zoho_result(&ctx),
        &secrets,
    );
    let Some(v) = need("Z-L9", ZOHO_VARS) else {
        return;
    };
    let blob = json!({"client_secret": v[3], "refresh_token": v[4]}).to_string();
    let wrong = zoho::Client::new(
        outbound(),
        zoho::dc::endpoints(&v[0]).expect("checked above"),
        "1",
        &v[2],
        zoho::SecretSource::Plain(crate::modules::auth::token::PlainSecret::new(blob)),
    );
    let r = wrong.get_json("/bills", &[("per_page", "1")]).await;
    observe(
        "Z-L9",
        "GET /bills with organization_id=1",
        &zoho_result(&r),
        &secrets,
    );
}

/// Z-L8: 110 one-row reads inside a minute (per-minute limit is 100). Costs 110 of the daily
/// calls; run once, on purpose.
#[tokio::test]
#[ignore = "LIVE Z-L8: spends 110 Zoho API calls; run once"]
async fn live_zl8_zoho_rate_limits() {
    let Some((c, secrets)) = zoho_client("Z-L8") else {
        return;
    };
    for i in 1..=110 {
        if let Err(e) = c.get_json("/bills", &[("per_page", "1")]).await {
            observe(
                "Z-L8",
                &format!("call {i} refused"),
                &err_json(&e).to_string(),
                &secrets,
            );
            return;
        }
    }
    observe("Z-L8", "110 calls", "no 429 seen", &secrets);
}

// ---------- ERPNext (contracts §13.7, facts erpnext.md gates) ----------

const ERPNEXT_VARS: &[&str] = &[
    "LIVE_ERPNEXT_URL",
    "LIVE_ERPNEXT_API_KEY",
    "LIVE_ERPNEXT_API_SECRET",
    "LIVE_ERPNEXT_COMPANY",
];

fn erpnext_client(gate: &str) -> Option<(erpnext::Client, Vec<String>)> {
    let v = need(gate, ERPNEXT_VARS)?;
    let c = erpnext::Client::new(outbound(), &v[0], &v[1], &v[3], Some(&v[2]));
    Some((c, vec![v[2].clone(), format!("{}:{}", v[1], v[2])]))
}

/// Raw call (status, chosen headers, body text) so error and limit shapes are seen as sent.
async fn erpnext_raw(
    method: reqwest::Method,
    path: &str,
    secret: &str,
    form: Option<&str>,
) -> (u16, String, String) {
    erpnext_send(
        method,
        path,
        secret,
        form.map(|f| ("application/x-www-form-urlencoded", f.to_owned())),
    )
    .await
}

/// `erpnext_raw` with any body type.
async fn erpnext_send(
    method: reqwest::Method,
    path: &str,
    secret: &str,
    body: Option<(&str, String)>,
) -> (u16, String, String) {
    let v = need("E-raw", ERPNEXT_VARS).expect("checked by caller");
    let out = outbound();
    let mut req = out
        .request(method, &format!("{}{path}", v[0].trim_end_matches('/')))
        .timeout(Duration::from_secs(60))
        .header("Authorization", format!("token {}:{secret}", v[1]))
        .header("Accept", "application/json");
    if let Some((ctype, b)) = body {
        req = req.header("Content-Type", ctype).body(b);
    }
    match out.execute(req).await {
        Ok(r) => {
            let status = r.status().as_u16();
            let heads: Vec<String> = r
                .headers()
                .iter()
                .filter(|(k, _)| {
                    let k = k.as_str();
                    k.starts_with("x-ratelimit") || k == "retry-after" || k == "content-type"
                })
                .map(|(k, v)| format!("{k}: {}", v.to_str().unwrap_or("?")))
                .collect();
            let body = r.text().await.unwrap_or_default();
            (
                status,
                heads.join("; "),
                body.chars().take(40_000).collect(),
            )
        }
        Err(e) => (0, String::new(), format!("{e:?}")),
    }
}

fn erpnext_result(r: &Result<Value, ProviderError>) -> String {
    match r {
        Ok(v) => v.to_string().chars().take(3000).collect(),
        Err(e) => err_json(e).to_string(),
    }
}

/// E-L1: token auth, probe, and which DocTypes the API user's roles can list or read.
#[tokio::test]
#[ignore = "LIVE E-L1: needs the ERPNext sandbox (PLAN-ERPNEXT §12)"]
async fn live_el1_erpnext_token_and_roles() {
    let Some((c, secrets)) = erpnext_client("E-L1") else {
        return;
    };
    let checks = c.test().await;
    observe("E-L1", "probe checks", &checks_json(&checks), &secrets);
    let mut seen = serde_json::Map::new();
    for dt in [
        "Material Request",
        "Purchase Order",
        "Purchase Receipt",
        "Purchase Invoice",
        "Sales Order",
        "Delivery Note",
        "Sales Invoice",
        "Bin",
        "Stock Ledger Entry",
        "Warehouse",
        "Item",
        "Currency",
        "Workflow",
        "Custom Field",
    ] {
        let r = c
            .list(dt, &json!(["name"]), &json!([]), "modified desc", 0, 1)
            .await;
        seen.insert(
            dt.into(),
            json!(
                r.map(|_| "ok".to_owned())
                    .unwrap_or_else(|e| format!("{:?}: {}", e.class, e.detail))
            ),
        );
    }
    for (dt, name) in [
        ("Stock Settings", "Stock Settings"),
        ("System Settings", "System Settings"),
        ("Currency", "EUR"),
    ] {
        let r = c.get_doc(dt, name).await;
        seen.insert(
            format!("GET {dt}"),
            json!(
                r.map(|_| "ok".to_owned())
                    .unwrap_or_else(|e| format!("{:?}: {}", e.class, e.detail))
            ),
        );
    }
    observe(
        "E-L1",
        "list/read per DocType",
        &Value::Object(seen).to_string(),
        &secrets,
    );
    assert!(checks.iter().all(|x| x.ok), "{}", checks_json(&checks));
}

/// E-L2: number and datetime text exactly as sent (raw body, no parse).
#[tokio::test]
#[ignore = "LIVE E-L2: needs the ERPNext sandbox with one submitted PO"]
async fn live_el2_erpnext_number_encoding() {
    let Some((c, secrets)) = erpnext_client("E-L2") else {
        return;
    };
    let rows = c
        .list(
            "Purchase Order",
            &json!(["name"]),
            &json!([["docstatus", "=", 1], ["company", "=", c.company()]]),
            "modified desc",
            0,
            1,
        )
        .await;
    observe(
        "E-L2",
        "submitted PO list",
        &erpnext_result(&rows.clone().map(Value::from)),
        &secrets,
    );
    let Some(name) = rows.ok().and_then(|r| {
        r.first()
            .and_then(|x| x["name"].as_str().map(str::to_owned))
    }) else {
        return;
    };
    let path = erpnext::resource_path("Purchase Order", Some(&name));
    let (status, _, body) = erpnext_raw(reqwest::Method::GET, &path, &secrets[0], None).await;
    observe(
        "E-L2",
        &format!("GET {path} raw ({status})"),
        &body,
        &secrets,
    );
}

/// E-L3: error status and body for bad secret, unknown doc, restricted DocType, mandatory field.
/// The insert fails validation, so nothing is created.
#[tokio::test]
#[ignore = "LIVE E-L3: needs the ERPNext sandbox"]
async fn live_el3_erpnext_error_shapes() {
    let Some((_c, secrets)) = erpnext_client("E-L3") else {
        return;
    };
    let po = erpnext::resource_path("Purchase Order", None);
    for (what, method, path, secret, form) in [
        (
            "bad secret",
            reqwest::Method::GET,
            "/api/method/frappe.auth.get_logged_user".to_owned(),
            "wrong-secret",
            None,
        ),
        (
            "unknown doc",
            reqwest::Method::GET,
            erpnext::resource_path("Purchase Order", Some("NOPE-1")),
            secrets[0].as_str(),
            None,
        ),
        (
            "restricted DocType",
            reqwest::Method::GET,
            erpnext::resource_path("Error Log", None),
            secrets[0].as_str(),
            None,
        ),
        (
            "insert without supplier",
            reqwest::Method::POST,
            po.clone(),
            secrets[0].as_str(),
            Some(format!(
                "data={}",
                crate::integrations::fetch::encode(&json!({"company": "x"}).to_string())
            )),
        ),
    ] {
        let (status, heads, body) = erpnext_raw(method, &path, secret, form.as_deref()).await;
        observe(
            "E-L3",
            &format!("{what}: {status} [{heads}]"),
            &body,
            &secrets,
        );
    }
}

/// E-L9: up to 300 small calls; first 429 with headers (needs site `rate_limit`, runbook §12).
#[tokio::test]
#[ignore = "LIVE E-L9: needs the ERPNext sandbox with rate_limit set"]
async fn live_el9_erpnext_rate_limit() {
    let Some((_c, secrets)) = erpnext_client("E-L9") else {
        return;
    };
    let path = "/api/method/frappe.auth.get_logged_user";
    let (s0, h0, _) = erpnext_raw(reqwest::Method::GET, path, &secrets[0], None).await;
    observe("E-L9", &format!("first call {s0}"), &h0, &secrets);
    for i in 1..=300 {
        let (s, h, b) = erpnext_raw(reqwest::Method::GET, path, &secrets[0], None).await;
        if s == 429 {
            observe("E-L9", &format!("call {i}: 429 [{h}]"), &b, &secrets);
            return;
        }
    }
    observe("E-L9", "300 calls", "no 429 seen", &secrets);
}

/// E-L15: time of one list page at several sizes, and `limit_page_length=0` for the API user.
#[tokio::test]
#[ignore = "LIVE E-L15: needs the ERPNext sandbox with many Items"]
async fn live_el15_erpnext_page_size() {
    let Some((_c, secrets)) = erpnext_client("E-L15") else {
        return;
    };
    let base = erpnext::resource_path("Item", None);
    for len in ["100", "500", "2000", "0"] {
        let started = std::time::Instant::now();
        let (s, _, b) = erpnext_raw(
            reqwest::Method::GET,
            &format!("{base}?fields=%5B%22name%22%5D&limit_page_length={len}"),
            &secrets[0],
            None,
        )
        .await;
        let rows = serde_json::from_str::<Value>(&b)
            .ok()
            .and_then(|v| v["data"].as_array().map(Vec::len));
        observe(
            "E-L15",
            &format!("limit_page_length={len}"),
            &format!(
                "status {s}, rows {rows:?}, {} ms",
                started.elapsed().as_millis()
            ),
            &secrets,
        );
    }
}

/// Writes to ERPNext need a trusted sandbox host and `LIVE_ERPNEXT_CONFIRM_SANDBOX=yes`.
fn erpnext_writes_ok(gate: &str) -> bool {
    let host = var("LIVE_ERPNEXT_URL").and_then(|u| crate::outbound::host_of(&u));
    let trusted = trusted_hosts(var("LIVE_OUTBOUND_TRUSTED").as_deref());
    let ok = host.is_some_and(|h| trusted.contains(&h))
        && var("LIVE_ERPNEXT_CONFIRM_SANDBOX").as_deref() == Some("yes");
    if !ok {
        println!(
            "SKIP {gate}: writes need a host in LIVE_OUTBOUND_TRUSTED and LIVE_ERPNEXT_CONFIRM_SANDBOX=yes"
        );
    }
    ok
}

/// Draft PO body from `LIVE_ERPNEXT_SUPPLIER` / `LIVE_ERPNEXT_ITEM`, optional correlation id.
fn erpnext_po_body(eid: Option<&str>) -> Option<String> {
    let v = need(
        "E-PO",
        &[
            "LIVE_ERPNEXT_SUPPLIER",
            "LIVE_ERPNEXT_ITEM",
            "LIVE_ERPNEXT_COMPANY",
        ],
    )?;
    let mut b = json!({"supplier": v[0], "company": v[2], "transaction_date": "2026-11-30",
        "schedule_date": "2026-12-15",
        "items": [{"item_code": v[1], "qty": 3, "rate": 12.34, "schedule_date": "2026-12-15"}]});
    if let Some(e) = eid {
        b["verzo_correlation_id"] = json!(e);
    }
    Some(b.to_string())
}

fn name_of(body: &str) -> Option<String> {
    serde_json::from_str::<Value>(body).ok()?["data"]["name"]
        .as_str()
        .map(str::to_owned)
}

/// E-L6: correlation Custom Field: insert with it, find by it, duplicate value refused (class,
/// status, body). Drafts made here are deleted at the end.
#[tokio::test]
#[ignore = "LIVE E-L6: writes drafts to the ERPNext sandbox; needs the custom field (runbook §12)"]
async fn live_el6_erpnext_correlation_field() {
    let Some((c, secrets)) = erpnext_client("E-L6") else {
        return;
    };
    if !erpnext_writes_ok("E-L6") {
        return;
    }
    let eid = format!("vz-{}", Uuid::now_v7().simple());
    let po = erpnext::resource_path("Purchase Order", None);
    let json_t = "application/json";
    let (s1, _, b1) = erpnext_send(
        reqwest::Method::POST,
        &po,
        &secrets[0],
        Some((json_t, erpnext_po_body(Some(&eid)).expect("vars"))),
    )
    .await;
    observe("E-L6", &format!("insert with field: {s1}"), &b1, &secrets);
    let found = c
        .list(
            "Purchase Order",
            &json!(["name", "verzo_correlation_id", "docstatus"]),
            &json!([["verzo_correlation_id", "=", eid]]),
            "modified desc",
            0,
            5,
        )
        .await;
    observe(
        "E-L6",
        "list by field",
        &erpnext_result(&found.map(Value::from)),
        &secrets,
    );
    let (s2, _, b2) = erpnext_send(
        reqwest::Method::POST,
        &po,
        &secrets[0],
        Some((json_t, erpnext_po_body(Some(&eid)).expect("vars"))),
    )
    .await;
    observe(
        "E-L6",
        &format!("insert duplicate value: {s2}"),
        &b2,
        &secrets,
    );
    for b in [&b1, &b2] {
        if let Some(n) = name_of(b) {
            let (s, _, _) = erpnext_raw(
                reqwest::Method::DELETE,
                &erpnext::resource_path("Purchase Order", Some(&n)),
                &secrets[0],
                None,
            )
            .await;
            println!("E-L6 cleanup {n}: {s}");
        }
    }
    assert_eq!(s1, 200, "{b1}");
}

/// E-L7: submit via `run_method=submit`, stale `modified` on update, cancel. With
/// `LIVE_ERPNEXT_WORKFLOW=1` (a PO Workflow active, runbook §12): direct submit and
/// `apply_workflow` by the API user instead.
#[tokio::test]
#[ignore = "LIVE E-L7: writes and submits POs in the ERPNext sandbox"]
async fn live_el7_erpnext_submit_and_workflow() {
    let Some((_c, secrets)) = erpnext_client("E-L7") else {
        return;
    };
    if !erpnext_writes_ok("E-L7") {
        return;
    }
    let po = erpnext::resource_path("Purchase Order", None);
    let json_t = "application/json";
    let form_t = "application/x-www-form-urlencoded";
    let workflow = var("LIVE_ERPNEXT_WORKFLOW").as_deref() == Some("1");
    let tag = if workflow { "E-L7 workflow" } else { "E-L7" };
    let (s, _, b) = erpnext_send(
        reqwest::Method::POST,
        &po,
        &secrets[0],
        Some((json_t, erpnext_po_body(None).expect("vars"))),
    )
    .await;
    observe(tag, &format!("insert draft: {s}"), &b, &secrets);
    let Some(name) = name_of(&b) else { return };
    let one = erpnext::resource_path("Purchase Order", Some(&name));
    let (s, _, b) = erpnext_send(
        reqwest::Method::POST,
        &one,
        &secrets[0],
        Some((form_t, "run_method=submit".to_owned())),
    )
    .await;
    observe(tag, &format!("POST run_method=submit: {s}"), &b, &secrets);
    let (s, _, b) = erpnext_raw(reqwest::Method::GET, &one, &secrets[0], None).await;
    let doc: Value = serde_json::from_str(&b).unwrap_or_default();
    observe(tag, &format!("after submit: {s}"), &json!({"docstatus": doc["data"]["docstatus"], "status": doc["data"]["status"], "workflow_state": doc["data"]["workflow_state"], "modified": doc["data"]["modified"]}).to_string(), &secrets);
    if workflow {
        let args = format!(
            "doc={}&action={}",
            crate::integrations::fetch::encode(
                &json!({"doctype": "Purchase Order", "name": name}).to_string()
            ),
            crate::integrations::fetch::encode(
                &var("LIVE_ERPNEXT_WORKFLOW_ACTION").unwrap_or_else(|| "Approve".into())
            )
        );
        let (s, _, b) = erpnext_send(
            reqwest::Method::POST,
            "/api/method/frappe.model.workflow.apply_workflow",
            &secrets[0],
            Some((form_t, args)),
        )
        .await;
        observe(
            tag,
            &format!("apply_workflow by API user (owner): {s}"),
            &b,
            &secrets,
        );
        return;
    }
    // Stale `modified`: second draft, update once, then update with the first `modified`.
    let (_, _, b) = erpnext_send(
        reqwest::Method::POST,
        &po,
        &secrets[0],
        Some((json_t, erpnext_po_body(None).expect("vars"))),
    )
    .await;
    let Some(n2) = name_of(&b) else { return };
    let old: Value = serde_json::from_str(&b).unwrap_or_default();
    let two = erpnext::resource_path("Purchase Order", Some(&n2));
    let (s, _, _) = erpnext_send(
        reqwest::Method::PUT,
        &two,
        &secrets[0],
        Some((json_t, json!({"schedule_date": "2026-12-16"}).to_string())),
    )
    .await;
    println!("E-L7 first update: {s}");
    let (s, _, b) = erpnext_send(
        reqwest::Method::PUT,
        &two,
        &secrets[0],
        Some((
            json_t,
            json!({"schedule_date": "2026-12-17", "modified": old["data"]["modified"]}).to_string(),
        )),
    )
    .await;
    observe(tag, &format!("PUT with stale modified: {s}"), &b, &secrets);
    let (s, _, _) = erpnext_raw(reqwest::Method::DELETE, &two, &secrets[0], None).await;
    println!("E-L7 cleanup {n2}: {s}");
    let (s, _, b) = erpnext_send(
        reqwest::Method::POST,
        &one,
        &secrets[0],
        Some((form_t, "run_method=cancel".to_owned())),
    )
    .await;
    observe(
        tag,
        &format!("POST run_method=cancel: {s}"),
        &b.chars().take(300).collect::<String>(),
        &secrets,
    );
}

/// EW6 sink on the sandbox: create (insert + submit) through `PurchaseOrderSink`, find it by the
/// correlation field, a second create is a conflict; the PO is cancelled at the end.
#[tokio::test]
#[ignore = "LIVE EW6: writes and submits a PO in the ERPNext sandbox"]
async fn live_el6b_erpnext_sink_create() {
    let Some((c, secrets)) = erpnext_client("E-L6b") else {
        return;
    };
    if !erpnext_writes_ok("E-L6b") {
        return;
    }
    let Some(v) = need("E-L6b", &["LIVE_ERPNEXT_SUPPLIER", "LIVE_ERPNEXT_ITEM"]) else {
        return;
    };
    let eid = format!("vz-{}", Uuid::now_v7().simple());
    let po = NewPo {
        external_id: eid.clone(),
        vendor_id: v[0].clone(),
        subsidiary_id: c.company().to_owned(),
        currency_id: "EUR".into(),
        location_id: None,
        lines: vec![NewPoLine {
            item_id: v[1].clone(),
            unit_id: None,
            quantity: Decimal::from_str("2").expect("decimal"),
            rate: Decimal::from_str("7.25").expect("decimal"),
            date: Some("2026-12-31".into()),
        }],
    };
    let made = c.create(&po).await;
    observe(
        "E-L6b",
        "create",
        &outcome_json(&made).to_string(),
        &secrets,
    );
    let found = c.find_by_external_id(&eid).await;
    observe(
        "E-L6b",
        "find by correlation field",
        &format!("{:?}", found.as_ref().map(|o| o.as_ref().map(target_json))),
        &secrets,
    );
    let again = c.create(&po).await;
    observe(
        "E-L6b",
        "second create",
        &outcome_json(&again).to_string(),
        &secrets,
    );
    if let CreateOutcome::Created { id, .. } = &made {
        let (s, _, _) = erpnext_send(
            reqwest::Method::POST,
            &erpnext::resource_path("Purchase Order", Some(id)),
            &secrets[0],
            Some((
                "application/x-www-form-urlencoded",
                "run_method=cancel".to_owned(),
            )),
        )
        .await;
        println!("E-L6b cleanup cancel {id}: {s}");
    }
    assert!(matches!(made, CreateOutcome::Created { .. }));
    assert!(matches!(again, CreateOutcome::Conflict(_)));
    assert!(found.is_ok_and(|f| f.is_some_and(|t| t.external_id.as_deref() == Some(eid.as_str()))));
}

#[test]
fn printed_output_never_holds_secrets() {
    let token = "eyJhbGciOiJFUzI1NiJ9.secret-token-value";
    let sample = json!({
        "access_token": token,
        "client_assertion": "aaa.bbb.ccc",
        "nested": {"Authorization": "Bearer xyz-123456789"},
        "detail": format!("echo {token}"),
        "approvalStatus": {"id": "1"},
        "zoho": {"refresh_token": "1000.zoho-refresh-value", "client_secret": "zoho-secret-value"},
        "erpnext": {"api_secret": "erpnext-secret-value"},
    })
    .to_string();
    let out = redact(&sample, &[token.to_owned()]);
    assert!(!out.contains(token) && !out.contains("secret-token-value"));
    assert!(!out.contains("zoho-refresh-value") && !out.contains("zoho-secret-value"));
    assert!(!out.contains("erpnext-secret-value"), "{out}");
    assert!(!out.contains("aaa.bbb.ccc") && !out.contains("xyz-123456789"));
    assert!(out.contains("approvalStatus"), "{out}");
    // Plain text: only the known value goes.
    let line = redact(&format!("key={token} ok"), &[token.to_owned()]);
    assert_eq!(line, "key=[REDACTED] ok");
}

#[test]
fn trusted_hosts_are_exact_and_unset_means_none() {
    assert!(trusted_hosts(None).is_empty());
    assert!(trusted_hosts(Some(" , ")).is_empty());
    assert_eq!(
        trusted_hosts(Some(" 127.0.0.1, localhost ,*,*.local")),
        vec!["127.0.0.1".to_owned(), "localhost".to_owned()]
    );
}

#[tokio::test]
async fn unset_trusted_still_refuses_loopback() {
    let refused = |out: Outbound| async move {
        let req = out.request(reqwest::Method::GET, "http://127.0.0.1:9/");
        matches!(
            out.execute(req).await,
            Err(crate::outbound::Failure::Refused(_))
        )
    };
    assert!(refused(Outbound::new(&trusted_hosts(None)).unwrap()).await);
    assert!(!refused(Outbound::new(&trusted_hosts(Some("127.0.0.1"))).unwrap()).await);
}
