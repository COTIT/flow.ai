//! ERPNext WF-01 target (EW6) against the doc-copied fake: find, create + submit, the unique
//! correlation field, lost replies, workflow hand-over, read-back.

use std::{str::FromStr, time::Duration};

use rust_decimal::Decimal;
use serde_json::Value;

use super::FIELD;
use crate::integrations::{
    capability::{CreateOutcome, ErrorClass, NewPo, NewPoLine, PurchaseOrderSink},
    providers::erpnext::fake::{self, COMPANY},
};

fn po(eid: &str) -> NewPo {
    NewPo {
        external_id: eid.into(),
        vendor_id: "Molly Supplies".into(),
        subsidiary_id: COMPANY.into(),
        currency_id: "EUR".into(),
        location_id: Some("Stores - AL".into()),
        lines: vec![
            NewPoLine {
                item_id: "ITEM-1".into(),
                unit_id: Some("Box".into()),
                quantity: Decimal::from_str("3").unwrap(),
                rate: Decimal::from_str("12.34").unwrap(),
                date: Some("2026-12-20".into()),
            },
            NewPoLine {
                item_id: "ITEM-2".into(),
                unit_id: None,
                quantity: Decimal::from_str("1.5").unwrap(),
                rate: Decimal::from_str("0.1234567890123456789").unwrap(),
                date: Some("2026-12-15".into()),
            },
        ],
    }
}

fn posts(z: &fake::Shared) -> Vec<fake::Seen> {
    fake::calls(z)
        .into_iter()
        .filter(|s| s.method == "POST")
        .collect()
}

#[tokio::test]
async fn wf01_erpnext_sink_create_inserts_then_submits() {
    let (base, z) = fake::start().await;
    let c = fake::client(&base);
    let CreateOutcome::Created { id, .. } = c.create(&po("vz-0001")).await else {
        panic!("not created")
    };
    let p = posts(&z);
    assert_eq!(p.len(), 2);
    assert_eq!(p[0].path, "/api/resource/Purchase%20Order");
    let body: Value = serde_json::from_str(&p[0].body).unwrap();
    assert_eq!(body[FIELD], "vz-0001");
    assert_eq!(body["company"], COMPANY);
    assert_eq!(body["schedule_date"], "2026-12-15");
    assert_eq!(body["set_warehouse"], "Stores - AL");
    // Exact decimals on the wire.
    assert!(
        p[0].body.contains("\"rate\":0.1234567890123456789"),
        "{}",
        p[0].body
    );
    assert_eq!(body["items"][0]["uom"], "Box");
    assert!(body["items"][1].get("uom").is_none());
    assert_eq!(
        p[1].path,
        format!("/api/resource/Purchase%20Order/{}", id.replace(' ', "%20"))
    );
    assert_eq!(p[1].body, "run_method=submit");
    let found = c.find_by_external_id("vz-0001").await.unwrap().unwrap();
    assert_eq!(found.id, id);
    assert_eq!(found.external_id.as_deref(), Some("vz-0001"));
    assert_eq!(found.lines.len(), 2);
}

#[tokio::test]
async fn wf01_erpnext_sink_finds_by_correlation_field() {
    let (base, z) = fake::start().await;
    let c = fake::client(&base);
    assert!(c.find_by_external_id("vz-none").await.unwrap().is_none());
    let q = &fake::calls(&z)[0].query;
    assert_eq!(q["filters"], r#"[["verzo_correlation_id","=","vz-none"]]"#);
}

#[tokio::test]
async fn wf01_erpnext_sink_duplicate_value_is_conflict() {
    let (base, _z) = fake::start().await;
    let c = fake::client(&base);
    assert!(matches!(
        c.create(&po("vz-dup")).await,
        CreateOutcome::Created { .. }
    ));
    let CreateOutcome::Conflict(e) = c.create(&po("vz-dup")).await else {
        panic!("duplicate not refused")
    };
    assert_eq!(e.code.as_deref(), Some("UniqueValidationError"));
}

#[tokio::test]
async fn wf01_erpnext_sink_timeout_after_insert_reconciles_without_second_post() {
    let (base, z) = fake::start().await;
    z.lock().unwrap().slow_insert = true;
    let c = fake::client(&base);
    assert!(matches!(
        c.create(&po("vz-slow")).await,
        CreateOutcome::Ambiguous(_)
    ));
    // The draft exists but was never submitted: not counted as made.
    let Err(e) = c.find_by_external_id("vz-slow").await else {
        panic!("an unsubmitted draft must not count as made")
    };
    assert_eq!(e.class, ErrorClass::Conflict);
    assert!(e.detail.contains("not submitted"), "{e:?}");
    assert_eq!(
        posts(&z).len(),
        1,
        "one insert, no submit, no second insert"
    );
}

#[tokio::test]
async fn wf01_erpnext_sink_submit_failure_leaves_draft_as_conflict() {
    let (base, z) = fake::start().await;
    z.lock().unwrap().refuse_submit = Some("PermissionError".into());
    let c = fake::client(&base);
    let CreateOutcome::Conflict(e) = c.create(&po("vz-nosubmit")).await else {
        panic!("submit refusal not a conflict")
    };
    assert!(
        e.detail.starts_with("ERPNext created draft PUR-ORD-2026-9"),
        "{e:?}"
    );
}

#[tokio::test]
async fn wf01_erpnext_sink_missing_custom_field_refuses_before_post() {
    let (base, z) = fake::start().await;
    z.lock().unwrap().no_field = true;
    let c = fake::client(&base);
    let CreateOutcome::Rejected(e) = c.create(&po("vz-x")).await else {
        panic!("not refused")
    };
    assert_eq!(e.class, ErrorClass::Validation);
    assert!(e.http_status.is_none(), "never sent");
    assert!(posts(&z).is_empty());
}

#[tokio::test]
async fn wf01_erpnext_sink_line_without_date_refused_before_post() {
    let (base, z) = fake::start().await;
    let c = fake::client(&base);
    let mut p = po("vz-nodate");
    p.lines[1].date = None;
    let CreateOutcome::Rejected(e) = c.create(&p).await else {
        panic!("not refused")
    };
    assert!(e.detail.contains("required-by date"), "{e:?}");
    assert!(posts(&z).is_empty());
}

#[tokio::test]
async fn wf01_erpnext_sink_active_workflow_leaves_draft_for_erpnext() {
    let (base, z) = fake::start().await;
    z.lock().unwrap().workflow = true;
    let c = fake::client(&base);
    assert!(matches!(
        c.create(&po("vz-wf")).await,
        CreateOutcome::Created { .. }
    ));
    assert_eq!(posts(&z).len(), 1, "insert only, no submit");
    assert!(c.find_by_external_id("vz-wf").await.unwrap().is_some());
}

#[tokio::test]
async fn wf01_erpnext_sink_unreachable_is_not_sent() {
    let c = super::Client::new(
        crate::outbound::Outbound::new(&[]).unwrap(),
        "http://10.0.0.5",
        fake::API_KEY,
        COMPANY,
        Some(fake::API_SECRET),
    )
    .tuned(Duration::from_secs(1), 10);
    let CreateOutcome::Rejected(e) = c.create(&po("vz-guard")).await else {
        panic!("guard refusal must not be ambiguous")
    };
    assert!(e.http_status.is_none());
}
