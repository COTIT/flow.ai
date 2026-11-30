//! ERPNext WF-01 source (EW5) against the doc-copied fake: poll, full scan, read, controls.

use chrono::{NaiveDateTime, TimeZone, Utc};
use rust_decimal::Decimal;
use serde_json::{Value, json};

use crate::integrations::capability::{Cursor, PurchaseRequestSource, SourceState};
use crate::integrations::providers::erpnext::fake::{self, COMPANY};

fn draft(name: &str, modified: &str) -> Value {
    let mut po = fake::purchase_order(name);
    po["docstatus"] = json!(0);
    po["status"] = json!("Draft");
    po["modified"] = json!(modified);
    po["net_total"] = json!(1234.5);
    po["total_taxes_and_charges"] = json!(234.56);
    po["grand_total"] = json!(1469.06);
    po
}

fn at(s: &str) -> Cursor {
    Cursor {
        ts: Utc.from_utc_datetime(&NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S").unwrap()),
        id: String::new(),
    }
}

async fn with_drafts(docs: Vec<Value>) -> (String, fake::Shared) {
    let (base, z) = fake::start().await;
    z.lock().unwrap().docs.insert("Purchase Order".into(), docs);
    (base, z)
}

#[tokio::test]
async fn wf01_erpnext_source_lists_draft_pos_since_cursor() {
    let (base, z) = with_drafts(vec![
        draft("PO-1", "2026-11-30 09:00:00"),
        draft("PO-2", "2026-11-30 10:00:00.5"),
        draft("PO-3", "2026-11-30 11:00:00"),
    ])
    .await;
    let c = fake::client(&base);
    let page = c
        .list_changed(&[COMPANY.to_owned()], &at("2026-11-30 10:00:00"), 2)
        .await
        .unwrap();
    let ids: Vec<&str> = page.items.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(ids, ["PO-2", "PO-3"]);
    let next = page.next.expect("full page has a next cursor");
    assert_eq!(next.id, "");
    let q = &fake::calls(&z)[0].query;
    assert_eq!(q["order_by"], "modified asc, name asc");
    let filters: Value = serde_json::from_str(&q["filters"]).unwrap();
    assert_eq!(
        filters,
        json!([
            ["company", "in", [COMPANY]],
            ["docstatus", "=", 0],
            ["modified", ">=", "2026-11-30 10:00:00.000000"]
        ])
    );
}

#[tokio::test]
async fn wf01_erpnext_source_reprocessing_same_modified_is_idempotent() {
    let (base, _z) = with_drafts(vec![draft("PO-1", "2026-11-30 10:00:00")]).await;
    let c = fake::client(&base);
    let first = c
        .list_changed(&[COMPANY.to_owned()], &at("2026-11-30 10:00:00"), 10)
        .await
        .unwrap();
    let again = c
        .list_changed(&[COMPANY.to_owned()], &at("2026-11-30 10:00:00"), 10)
        .await
        .unwrap();
    assert_eq!(first.items.len(), 1);
    assert_eq!(again.items[0].id, first.items[0].id);
    assert!(first.next.is_none(), "short page ends the poll");
}

#[tokio::test]
async fn wf01_erpnext_source_full_scan_pages_by_name() {
    let docs = (1..=5)
        .map(|i| draft(&format!("PO-{i}"), "2026-11-30 10:00:00"))
        .collect();
    let (base, z) = with_drafts(docs).await;
    let c = fake::client(&base);
    let first = c.list_eligible_ids(COMPANY, "", 3).await.unwrap();
    let second = c.list_eligible_ids(COMPANY, "PO-3", 3).await.unwrap();
    assert_eq!(first, ["PO-1", "PO-2", "PO-3"]);
    assert_eq!(second, ["PO-4", "PO-5"]);
    let filters: Vec<String> = fake::calls(&z)
        .iter()
        .map(|s| s.query["filters"].clone())
        .collect();
    assert_eq!(
        filters[0],
        r#"[["company","=","Acme Ltd"],["docstatus","=",0]]"#
    );
    assert_eq!(
        filters[1],
        r#"[["company","=","Acme Ltd"],["docstatus","=",0],["name",">","PO-3"]]"#
    );
}

#[tokio::test]
async fn wf01_erpnext_source_reads_exact_amounts_and_reports_gone() {
    let (base, _z) = with_drafts(vec![draft("PO-1", "2026-11-30 10:00:00")]).await;
    let c = fake::client(&base);
    let (found, gone) = c
        .read(&["PO-1".to_owned(), "PO-GONE".to_owned()])
        .await
        .unwrap();
    assert_eq!(gone, ["PO-GONE"]);
    let r = &found[0];
    assert!(matches!(r.state, SourceState::Draft));
    assert_eq!(
        (
            r.company_id.as_str(),
            r.vendor_id.as_str(),
            r.currency_ref.as_str()
        ),
        (COMPANY, "Molly Supplies", "EUR")
    );
    assert_eq!(r.currency_decimals, 2);
    assert_eq!(r.amount_tax, "234.56".parse::<Decimal>().unwrap());
    assert_eq!(r.amount_total, "1469.06".parse::<Decimal>().unwrap());
    let l = &r.lines[0];
    assert_eq!(
        (l.id.as_str(), l.product_id.as_str(), l.uom_id.as_str()),
        ("a1b2c3d4e5", "ITEM-1", "Box")
    );
    assert_eq!(l.price_unit, "123.45".parse::<Decimal>().unwrap());
    assert_eq!(l.subtotal, "1234.5".parse::<Decimal>().unwrap());
}

fn meta(workflows: Value) -> Value {
    json!({"docs": [{"name": "Purchase Order", "doctype": "DocType", "__workflow_docs": workflows}]})
}

#[tokio::test]
async fn wf01_erpnext_source_controls_need_an_unconditional_po_workflow() {
    let (base, z) = with_drafts(vec![]).await;
    let c = fake::client(&base);
    fake::script(&z, 200, meta(json!([])));
    let none = c.read_controls(&[COMPANY.to_owned()]).await.unwrap();
    assert!(!none[0].two_step && !none[0].threshold_zero);
    let flow = |cond: Value| {
        json!([{"doctype": "Workflow", "name": "PO Approval", "document_type": "Purchase Order",
            "is_active": 1, "transitions": [{"state": "Draft", "action": "Approve",
            "next_state": "Approved", "allowed": "Purchase Manager", "condition": cond}]},
            {"doctype": "Workflow State", "name": "Draft"}])
    };
    fake::script(&z, 200, meta(flow(Value::Null)));
    let on = c.read_controls(&[COMPANY.to_owned()]).await.unwrap();
    assert!(on[0].two_step && on[0].threshold_zero);
    fake::script(&z, 200, meta(flow(json!("doc.grand_total > 1000"))));
    let cond = c.read_controls(&[COMPANY.to_owned()]).await.unwrap();
    assert!(cond[0].two_step && !cond[0].threshold_zero);
    let calls = fake::calls(&z);
    assert_eq!(
        calls[0].path,
        "/api/method/frappe.desk.form.load.getdoctype"
    );
    assert_eq!(calls[0].query["doctype"], "Purchase Order");
}

#[tokio::test]
async fn wf01_erpnext_source_other_company_ignored() {
    let mut other = draft("PO-X", "2026-11-30 10:00:00");
    other["company"] = json!("Other Co");
    let (base, _z) = with_drafts(vec![other, draft("PO-1", "2026-11-30 10:00:00")]).await;
    let c = fake::client(&base);
    let page = c
        .list_changed(&[COMPANY.to_owned()], &at("2026-11-30 00:00:00"), 10)
        .await
        .unwrap();
    let ids: Vec<&str> = page.items.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(ids, ["PO-1"]);
}
