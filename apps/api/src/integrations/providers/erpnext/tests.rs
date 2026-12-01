//! ERPNext client against the doc-copied fake (`fake.rs`): transport, error map, paging, probe.

use std::time::Duration;

use serde_json::{Value, json};

use super::{
    Client,
    fake::{self, API_KEY, API_SECRET, COMPANY},
};
use crate::{
    integrations::{
        capability::{ConnectionProbe, ERPNEXT_CAPABILITIES, ErrorClass},
        fetch::Partial,
    },
    outbound::Outbound,
};

fn po_row(i: usize) -> Value {
    json!({"name": format!("PUR-ORD-2026-{i:05}"), "modified": "2026-11-30 10:00:00"})
}

#[tokio::test]
async fn erpnext_every_request_has_token_header_and_json_accept() {
    let (base, z) = fake::start().await;
    let c = fake::client(&base);
    c.get_doc("Purchase Order", "PUR-ORD-2026-00001")
        .await
        .unwrap();
    c.list(
        "Purchase Order",
        &json!(["name"]),
        &json!([]),
        "modified asc",
        0,
        5,
    )
    .await
    .unwrap();
    let calls = fake::calls(&z);
    assert_eq!(calls.len(), 2);
    for call in &calls {
        assert_eq!(call.method, "GET");
        assert_eq!(
            call.auth.as_deref(),
            Some(format!("token {API_KEY}:{API_SECRET}").as_str())
        );
        assert_eq!(call.accept.as_deref(), Some("application/json"));
    }
    let q = &calls[1].query;
    assert_eq!(q["fields"], r#"["name"]"#);
    assert_eq!(q["order_by"], "modified asc");
    assert_eq!(q["limit_start"], "0");
    assert_eq!(q["limit_page_length"], "5");
}

#[tokio::test]
async fn erpnext_secret_never_in_url_or_error_detail() {
    let (base, z) = fake::start().await;
    let c = fake::client(&base);
    fake::script(
        &z,
        417,
        fake::error_body("MandatoryError", Some("Value missing for: Supplier")),
    );
    let e = c.get_doc("Purchase Order", "X").await.unwrap_err();
    assert!(!e.detail.contains(API_SECRET), "{e:?}");
    for s in fake::calls(&z) {
        assert!(!s.path.contains(API_SECRET), "{s:?}");
        assert!(s.query.values().all(|v| !v.contains(API_SECRET)), "{s:?}");
    }
}

#[tokio::test]
async fn erpnext_names_percent_encoded_once() {
    let (base, z) = fake::start().await;
    let name = "PO/2026 #1 ü%";
    z.lock()
        .unwrap()
        .docs
        .get_mut("Purchase Order")
        .unwrap()
        .push(fake::purchase_order(name));
    let c = fake::client(&base);
    let doc = c.get_doc("Purchase Order", name).await.unwrap();
    assert_eq!(doc["name"], name);
    let path = &fake::calls(&z)[0].path;
    assert_eq!(
        path,
        "/api/resource/Purchase%20Order/PO%2F2026%20%231%20%C3%BC%25"
    );
}

#[tokio::test]
async fn erpnext_decimals_and_names_survive_transport_exactly() {
    let (base, _z) = fake::start().await;
    let c = fake::client(&base);
    let doc = c
        .get_doc("Purchase Order", "PUR-ORD-2026-00001")
        .await
        .unwrap();
    assert_eq!(doc["grand_total"].to_string(), "1234.5");
    assert_eq!(doc["items"][0]["rate"].to_string(), "123.45");
    assert_eq!(doc["items"][0]["name"], "a1b2c3d4e5");
}

#[tokio::test]
async fn erpnext_pages_stop_on_short_page() {
    let (base, z) = fake::start().await;
    z.lock()
        .unwrap()
        .docs
        .insert("Purchase Order".into(), (1..=7).map(po_row).collect());
    let c = fake::client(&base).tuned(Duration::from_secs(2), 3);
    let p = c
        .pages(
            "Purchase Order",
            &json!(["name"]),
            &json!([]),
            "name asc",
            1000,
        )
        .await
        .unwrap();
    assert_eq!(p.rows.len(), 7);
    assert_eq!(p.pages, 3);
    assert_eq!(p.partial, None);
    let starts: Vec<String> = fake::calls(&z)
        .iter()
        .map(|s| s.query["limit_start"].clone())
        .collect();
    assert_eq!(starts, ["0", "3", "6"]);
}

#[tokio::test]
async fn erpnext_pages_exact_multiple_asks_one_empty_page() {
    let (base, z) = fake::start().await;
    z.lock()
        .unwrap()
        .docs
        .insert("Purchase Order".into(), (1..=6).map(po_row).collect());
    let c = fake::client(&base).tuned(Duration::from_secs(2), 3);
    let p = c
        .pages(
            "Purchase Order",
            &json!(["name"]),
            &json!([]),
            "name asc",
            1000,
        )
        .await
        .unwrap();
    assert_eq!((p.rows.len(), p.pages), (6, 3));
}

#[tokio::test]
async fn erpnext_pages_respect_run_row_ceiling() {
    let (base, z) = fake::start().await;
    z.lock()
        .unwrap()
        .docs
        .insert("Purchase Order".into(), (1..=10).map(po_row).collect());
    let c = fake::client(&base).tuned(Duration::from_secs(2), 3);
    let p = c
        .pages(
            "Purchase Order",
            &json!(["name"]),
            &json!([]),
            "name asc",
            5,
        )
        .await
        .unwrap();
    assert_eq!(p.rows.len(), 5);
    assert_eq!(p.partial, Some(Partial::RowCeiling));
}

#[tokio::test]
async fn erpnext_never_sends_page_length_zero() {
    let (base, z) = fake::start().await;
    let c = fake::client(&base).tuned(Duration::from_secs(2), 0);
    c.pages(
        "Purchase Order",
        &json!(["name"]),
        &json!([]),
        "name asc",
        10,
    )
    .await
    .unwrap();
    c.list(
        "Purchase Order",
        &json!(["name"]),
        &json!([]),
        "name asc",
        0,
        0,
    )
    .await
    .unwrap();
    for s in fake::calls(&z) {
        assert_ne!(s.query["limit_page_length"], "0", "{s:?}");
    }
}

async fn class_of(status: u16, body: Value) -> (ErrorClass, String, Option<String>) {
    let (base, z) = fake::start().await;
    fake::script(&z, status, body);
    let e = fake::client(&base)
        .get_doc("Purchase Order", "X")
        .await
        .unwrap_err();
    assert_eq!(e.http_status, Some(status));
    (e.class, e.detail, e.code)
}

#[tokio::test]
async fn erpnext_401_is_auth() {
    let (class, detail, code) = class_of(401, fake::error_body("AuthenticationError", None)).await;
    assert_eq!(class, ErrorClass::Auth);
    assert_eq!(
        detail,
        "ERPNext refused the API key and secret. Generate new keys for the API user."
    );
    assert_eq!(code.as_deref(), Some("AuthenticationError"));
    let (class, ..) = class_of(400, fake::error_body("InvalidAuthorizationToken", None)).await;
    assert_eq!(class, ErrorClass::Auth);
}

#[tokio::test]
async fn erpnext_unscripted_wrong_secret_is_auth() {
    let (base, _z) = fake::start().await;
    let outbound = Outbound::new(&["127.0.0.1".to_owned()]).unwrap();
    let c = Client::new(outbound, &base, API_KEY, COMPANY, Some("wrong"));
    let e = c.get_doc("Company", COMPANY).await.unwrap_err();
    assert_eq!(e.class, ErrorClass::Auth);
}

#[tokio::test]
async fn erpnext_403_is_permission() {
    let (class, ..) = class_of(403, fake::error_body("PermissionError", None)).await;
    assert_eq!(class, ErrorClass::Permission);
}

#[tokio::test]
async fn erpnext_404_is_not_found() {
    let (base, _z) = fake::start().await;
    let e = fake::client(&base)
        .get_doc("Purchase Order", "NOPE")
        .await
        .unwrap_err();
    assert_eq!(e.class, ErrorClass::NotFound);
    assert_eq!(e.code.as_deref(), Some("DoesNotExistError"));
}

#[tokio::test]
async fn erpnext_409_is_conflict_with_message() {
    let (class, detail, _) = class_of(
        409,
        fake::error_body(
            "DuplicateEntryError",
            Some("Purchase Order X already exists"),
        ),
    )
    .await;
    assert_eq!(class, ErrorClass::Conflict);
    assert_eq!(detail, "Purchase Order X already exists");
}

#[tokio::test]
async fn erpnext_417_unique_validation_is_conflict() {
    // Body observed in E-L6: no `_server_messages`, only `exception`.
    let (class, detail, code) = class_of(
        417,
        json!({"exc_type": "UniqueValidationError",
               "exception": "frappe.exceptions.UniqueValidationError: duplicate"}),
    )
    .await;
    assert_eq!(class, ErrorClass::Conflict);
    assert_eq!(detail, "ERPNext refused a duplicate.");
    assert_eq!(code.as_deref(), Some("UniqueValidationError"));
}

#[tokio::test]
async fn erpnext_417_timestamp_mismatch_is_conflict() {
    let (class, detail, _) = class_of(
        417,
        fake::error_body("TimestampMismatchError", Some("has been modified")),
    )
    .await;
    assert_eq!(class, ErrorClass::Conflict);
    assert_eq!(detail, "The ERPNext document changed meanwhile.");
}

#[tokio::test]
async fn erpnext_417_mandatory_is_validation_with_message() {
    let (class, detail, code) = class_of(
        417,
        fake::error_body(
            "MandatoryError",
            Some("Error: Value missing for <strong>Purchase Order</strong>: Supplier"),
        ),
    )
    .await;
    assert_eq!(class, ErrorClass::Validation);
    assert_eq!(detail, "Error: Value missing for Purchase Order: Supplier");
    assert_eq!(code.as_deref(), Some("MandatoryError"));
    let (_, detail, _) = class_of(417, fake::error_body("ValidationError", None)).await;
    assert_eq!(detail, "ERPNext refused the request.");
}

#[tokio::test]
async fn erpnext_server_messages_json_string_decoded() {
    let body = json!({"_server_messages": json!([json!("plain text").to_string()]).to_string()});
    assert_eq!(
        super::errors::server_message(&body).as_deref(),
        Some("plain text")
    );
    let body = json!({"_server_messages": fake::server_messages(&"x".repeat(300))});
    assert_eq!(super::errors::server_message(&body).unwrap().len(), 200);
    assert_eq!(super::errors::server_message(&json!({})), None);
    assert_eq!(
        super::errors::server_message(&json!({"_server_messages": "not json"})),
        None
    );
}

#[tokio::test]
async fn erpnext_429_is_transient() {
    let (base, z) = fake::start().await;
    fake::script_raw(&z, 429, "Too Many Requests", "text/plain");
    let e = fake::client(&base)
        .get_doc("Purchase Order", "X")
        .await
        .unwrap_err();
    assert_eq!(e.class, ErrorClass::Transient);
}

#[tokio::test]
async fn erpnext_5xx_is_transient() {
    for status in [500, 502, 503, 504, 508] {
        let (class, ..) = class_of(status, json!({})).await;
        assert_eq!(class, ErrorClass::Transient, "{status}");
    }
}

#[tokio::test]
async fn erpnext_html_reply_is_unknown() {
    let (base, z) = fake::start().await;
    fake::script_raw(&z, 200, "<!DOCTYPE html><html></html>", "text/html");
    let e = fake::client(&base)
        .get_doc("Purchase Order", "X")
        .await
        .unwrap_err();
    assert_eq!(e.class, ErrorClass::Unknown);
    assert!(e.detail.contains("could not be read"), "{e:?}");
}

#[tokio::test]
async fn erpnext_unreachable_is_transient() {
    let outbound = Outbound::new(&["127.0.0.1".to_owned()]).unwrap();
    let c = Client::new(
        outbound,
        "http://127.0.0.1:9",
        API_KEY,
        COMPANY,
        Some(API_SECRET),
    )
    .tuned(Duration::from_secs(1), 10);
    let e = c.get_doc("Company", COMPANY).await.unwrap_err();
    assert_eq!(e.class, ErrorClass::Transient);
}

#[tokio::test]
async fn erpnext_private_host_refused_by_guard() {
    let c = Client::new(
        Outbound::new(&[]).unwrap(),
        "http://10.0.0.5",
        API_KEY,
        COMPANY,
        Some(API_SECRET),
    );
    let e = c.get_doc("Company", COMPANY).await.unwrap_err();
    assert_eq!(e.class, ErrorClass::Validation);
}

#[tokio::test]
async fn erpnext_probe_reports_each_key() {
    let (base, z) = fake::start().await;
    let checks = fake::client(&base).test().await;
    let keys: Vec<&str> = checks.iter().map(|c| c.key.as_str()).collect();
    assert_eq!(keys, ERPNEXT_CAPABILITIES);
    assert!(checks.iter().all(|c| c.ok), "{checks:?}");
    assert_eq!(
        checks[0].detail.as_deref(),
        Some("ERPNext company currency: EUR")
    );
    let lists: Vec<(String, String)> = fake::calls(&z)
        .iter()
        .filter(|s| s.query.contains_key("filters"))
        .map(|s| (s.path.clone(), s.query["filters"].clone()))
        .collect();
    assert_eq!(lists.len(), 4);
    for (_, f) in &lists[..3] {
        assert_eq!(f, r#"[["company","=","Acme Ltd"]]"#);
    }
    assert_eq!(
        lists[3].1,
        r#"[["company","=","Acme Ltd"],["docstatus","=",0]]"#
    );
    assert_eq!(
        checks[3].detail.as_deref(),
        Some("No draft purchase order to read yet.")
    );
    assert_eq!(
        checks[4].detail.as_deref(),
        Some("No active Purchase Order workflow without conditions.")
    );
    assert!(fake::calls(&z).iter().all(|s| s.method == "GET"));
}

#[tokio::test]
async fn erpnext_probe_permission_marks_degraded() {
    let (base, z) = fake::start().await;
    // logged user ok, Company refused.
    let c = fake::client(&base);
    fake::script(&z, 200, json!({"message": "bot@example.test"}));
    fake::script(&z, 403, fake::error_body("PermissionError", None));
    let checks = c.test().await;
    assert!(!checks[0].ok);
    assert_eq!(checks[0].error_class, Some(ErrorClass::Permission));
    assert!(checks[1].ok, "{checks:?}");
    let (status, _) = crate::integrations::probe::status(&checks, None, chrono::Utc::now());
    assert_eq!(status, "degraded");
}

#[tokio::test]
async fn erpnext_probe_auth_failure_skips_lists() {
    let (base, z) = fake::start().await;
    let outbound = Outbound::new(&["127.0.0.1".to_owned()]).unwrap();
    let c = Client::new(outbound, &base, API_KEY, COMPANY, Some("wrong"));
    let checks = c.test().await;
    assert!(
        checks
            .iter()
            .all(|c| c.error_class == Some(ErrorClass::Auth))
    );
    assert_eq!(fake::calls(&z).len(), 1);
}
