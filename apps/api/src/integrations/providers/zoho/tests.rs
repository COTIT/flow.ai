//! Zoho client against the doc-copied fake (`fake.rs`): auth, transport, paging, probe.

use std::time::Duration;

use serde_json::{Value, json};

use super::fake::{self, CLIENT_SECRET, ORG, REFRESH};
use crate::integrations::{
    capability::{ConnectionProbe, ErrorClass, ZOHO_CAPABILITIES},
    probe,
};

#[tokio::test]
async fn zoho_every_request_has_org_id_query_and_oauth_header() {
    let (base, z) = fake::start().await;
    let c = fake::client(&base);
    c.get_json("/purchaseorders", &[("per_page", "1")])
        .await
        .unwrap();
    let calls = fake::api_calls(&z);
    assert_eq!(calls.len(), 1);
    let call = &calls[0];
    assert_eq!(call.method, "GET");
    assert_eq!(call.path, "/inventory/v1/purchaseorders");
    assert!(
        call.query.contains(&format!("organization_id={ORG}")),
        "{}",
        call.query
    );
    assert!(call.query.contains("per_page=1"), "{}", call.query);
    assert_eq!(call.auth.as_deref(), Some("Zoho-oauthtoken 1000.access-1"));
    let token = &z.lock().unwrap().seen[0];
    assert_eq!(
        (token.method.as_str(), token.path.as_str()),
        ("POST", "/oauth/v2/token")
    );
}

#[tokio::test]
async fn zoho_token_never_in_url_or_error_detail() {
    let (base, z) = fake::start().await;
    let c = fake::client(&base);
    c.get_json("/bills", &[]).await.unwrap();
    z.lock()
        .unwrap()
        .api_replies
        .push_back((400, json!({"code": 4, "message": "Invalid value passed"})));
    let e = c.get_json("/bills", &[]).await.unwrap_err();
    for s in fake::api_calls(&z) {
        for secret in ["1000.access", CLIENT_SECRET, REFRESH] {
            assert!(
                !s.query.contains(secret) && !s.path.contains(secret),
                "{s:?}"
            );
        }
    }
    for secret in ["1000.access", CLIENT_SECRET, REFRESH] {
        assert!(!e.detail.contains(secret), "{e:?}");
    }
}

#[tokio::test]
async fn zoho_refresh_caches_token_until_60s_before_expiry() {
    let (base, z) = fake::start().await;
    let c = fake::client(&base);
    c.get_json("/bills", &[]).await.unwrap();
    c.get_json("/bills", &[]).await.unwrap();
    assert_eq!(z.lock().unwrap().tokens_issued, 1);

    // A token with under 60 s left is never cached.
    let (base, z) = fake::start().await;
    z.lock().unwrap().expires_in = Some(30);
    let c = fake::client(&base);
    c.get_json("/bills", &[]).await.unwrap();
    c.get_json("/bills", &[]).await.unwrap();
    assert_eq!(z.lock().unwrap().tokens_issued, 2);
}

#[tokio::test]
async fn zoho_refresh_is_single_flight_per_connection() {
    let (base, z) = fake::start().await;
    z.lock().unwrap().token_delay = Some(Duration::from_millis(200));
    let c = fake::client(&base);
    let (a, b, d) = tokio::join!(
        c.get_json("/bills", &[]),
        c.get_json("/purchaseorders", &[]),
        c.get_json("/purchasereceives", &[]),
    );
    assert!(a.is_ok() && b.is_ok() && d.is_ok());
    assert_eq!(z.lock().unwrap().tokens_issued, 1);
}

#[tokio::test]
async fn zoho_401_refreshes_once_then_retries_once() {
    let (base, z) = fake::start().await;
    let c = fake::client(&base);
    c.get_json("/bills", &[]).await.unwrap();
    z.lock()
        .unwrap()
        .api_replies
        .push_back((401, json!({"message": "Unauthorized (Invalid AuthToken)"})));
    let v = c.get_json("/bills", &[]).await.unwrap();
    assert_eq!(v["code"], 0);
    assert_eq!(z.lock().unwrap().tokens_issued, 2);
    assert_eq!(fake::api_calls(&z).len(), 3);
}

#[tokio::test]
async fn zoho_second_401_is_auth() {
    let (base, z) = fake::start().await;
    let c = fake::client(&base);
    {
        let mut s = z.lock().unwrap();
        for _ in 0..2 {
            s.api_replies
                .push_back((401, json!({"message": "Unauthorized (Invalid AuthToken)"})));
        }
    }
    let e = c.get_json("/bills", &[]).await.unwrap_err();
    assert_eq!(e.class, ErrorClass::Auth);
    assert_eq!(e.http_status, Some(401));
    assert_eq!(fake::api_calls(&z).len(), 2, "one retry only");
}

#[tokio::test]
async fn zoho_api_domain_mismatch_is_auth() {
    let (base, z) = fake::start().await;
    z.lock().unwrap().api_domain = Some("https://www.zohoapis.eu".into());
    let e = fake::client(&base)
        .get_json("/bills", &[])
        .await
        .unwrap_err();
    assert_eq!(e.class, ErrorClass::Auth);
    assert_eq!(e.detail, "This Zoho account is in a different data centre.");
    assert!(
        fake::api_calls(&z).is_empty(),
        "no API call with a foreign token"
    );
}

#[tokio::test]
async fn zoho_token_refusal_is_auth_and_server_error_transient() {
    let (base, z) = fake::start().await;
    z.lock()
        .unwrap()
        .token_replies
        .push_back((400, json!({"error": "invalid_code"})));
    let e = fake::client(&base)
        .get_json("/bills", &[])
        .await
        .unwrap_err();
    assert_eq!(e.class, ErrorClass::Auth);
    assert_eq!(e.detail, "Zoho refused the refresh token (invalid_code).");

    // 200 without an access token (an error field instead) is refused too.
    let (base, z) = fake::start().await;
    z.lock()
        .unwrap()
        .token_replies
        .push_back((200, json!({"error": "invalid_client"})));
    let e = fake::client(&base)
        .get_json("/bills", &[])
        .await
        .unwrap_err();
    assert_eq!(e.class, ErrorClass::Auth);

    let (base, z) = fake::start().await;
    z.lock().unwrap().token_replies.push_back((503, json!({})));
    let e = fake::client(&base)
        .get_json("/bills", &[])
        .await
        .unwrap_err();
    assert_eq!(e.class, ErrorClass::Transient);
}

#[tokio::test]
async fn zoho_429_codes_44_45_1070_are_transient() {
    let (base, z) = fake::start().await;
    let c = fake::client(&base);
    for (code, detail) in [
        (
            Some(44),
            "Zoho's per-minute limit was reached. It will be tried again.",
        ),
        (
            Some(45),
            "Zoho's daily API limit for this organization is used up. Sayla tries again tomorrow.",
        ),
        (Some(1070), "Zoho is busy. It will be tried again."),
        (None, "Zoho is busy. It will be tried again."),
    ] {
        let body = match code {
            Some(c) => json!({"code": c, "message": "limit"}),
            None => json!({}),
        };
        z.lock().unwrap().api_replies.push_back((429, body));
        let e = c.get_json("/bills", &[]).await.unwrap_err();
        assert_eq!(e.class, ErrorClass::Transient, "{code:?}");
        assert_eq!(e.detail, detail);
        assert_eq!(e.code, code.map(|c| c.to_string()));
        assert_eq!(e.http_status, Some(429));
    }
}

#[tokio::test]
async fn zoho_status_and_code_map() {
    let (base, z) = fake::start().await;
    let c = fake::client(&base);
    let cases: [(u16, Value, ErrorClass, &str); 6] = [
        (
            400,
            json!({"code": 4, "message": "Invalid value passed for organization_id"}),
            ErrorClass::Validation,
            "Invalid value passed for organization_id",
        ),
        (
            403,
            json!({}),
            ErrorClass::Permission,
            "The Zoho token lacks a scope for this read.",
        ),
        (
            404,
            json!({"code": 1002, "message": "Invoice does not exist."}),
            ErrorClass::NotFound,
            "Zoho has no such record.",
        ),
        (
            405,
            json!({}),
            ErrorClass::Unknown,
            "Zoho refused the request method.",
        ),
        (
            500,
            json!({}),
            ErrorClass::Transient,
            "Zoho had a server error. It will be tried again.",
        ),
        (
            200,
            json!({"code": 1002, "message": "Invoice does not exist."}),
            ErrorClass::Unknown,
            "Invoice does not exist.",
        ),
    ];
    for (status, body, class, detail) in cases {
        z.lock().unwrap().api_replies.push_back((status, body));
        let e = c.get_json("/bills", &[]).await.unwrap_err();
        assert_eq!((e.class, e.detail.as_str()), (class, detail), "{status}");
        assert_eq!(e.http_status, Some(status));
    }
}

#[tokio::test]
async fn zoho_non_json_reply_is_unknown() {
    let (base, z) = fake::start().await;
    let c = fake::client(&base);
    z.lock()
        .unwrap()
        .api_replies
        .push_back((200, json!("not an object")));
    let e = c.get_json("/bills", &[]).await.unwrap_err();
    assert_eq!(e.class, ErrorClass::Unknown);
    assert!(
        e.detail
            .starts_with("Zoho sent a reply that could not be read"),
        "{e:?}"
    );
}

#[tokio::test]
async fn zoho_unreachable_is_transient() {
    let c = fake::client("http://127.0.0.1:9");
    let e = c.get_json("/bills", &[]).await.unwrap_err();
    assert_eq!(e.class, ErrorClass::Transient);
    assert_eq!(
        e.detail,
        "Zoho could not be reached. It will be tried again."
    );
}

fn rows(n: usize) -> Vec<Value> {
    (0..n)
        .map(|i| json!({"bill_id": 4815000000045000u64 + i as u64}))
        .collect()
}

#[tokio::test]
async fn zoho_pages_follow_has_more_page() {
    let (base, z) = fake::start().await;
    z.lock().unwrap().lists.insert("bills".into(), rows(250));
    let p = fake::client(&base)
        .pages("/bills", "bills", &[], 200, 100)
        .await
        .unwrap();
    assert_eq!((p.rows.len(), p.pages, p.partial), (250, 2, None));
    let pages: Vec<String> = fake::api_calls(&z)
        .iter()
        .map(|s| s.query.clone())
        .collect();
    assert!(
        pages[0].contains("page=1") && pages[1].contains("page=2"),
        "{pages:?}"
    );
    assert!(pages.iter().all(|q| q.contains("per_page=200")));
}

#[tokio::test]
async fn zoho_pages_stop_on_empty_page_with_more_flag() {
    let (base, z) = fake::start().await;
    z.lock().unwrap().hollow.push("bills".into());
    let e = fake::client(&base)
        .pages("/bills", "bills", &[], 200, 100)
        .await
        .unwrap_err();
    assert_eq!(e.class, ErrorClass::Unknown);
    assert_eq!(fake::api_calls(&z).len(), 1, "no endless loop");
}

#[tokio::test]
async fn zoho_pages_respect_run_call_cap() {
    let (base, z) = fake::start().await;
    z.lock().unwrap().lists.insert("bills".into(), rows(10));
    let p = fake::client(&base)
        .pages("/bills", "bills", &[], 2, 3)
        .await
        .unwrap();
    assert_eq!(p.rows.len(), 6);
    assert_eq!(p.pages, 3);
    assert_eq!(
        p.partial,
        Some(crate::integrations::fetch::Partial::PageLimit)
    );
    assert_eq!(fake::api_calls(&z).len(), 3);
}

#[tokio::test]
async fn zoho_pages_without_page_context_is_one_page() {
    let (base, z) = fake::start().await;
    z.lock().unwrap().api_replies.push_back((
        200,
        json!({"code": 0, "message": "success", "bills": rows(3)}),
    ));
    let p = fake::client(&base)
        .pages("/bills", "bills", &[], 200, 100)
        .await
        .unwrap();
    assert_eq!((p.rows.len(), p.pages, p.partial), (3, 1, None));
}

#[tokio::test]
async fn zoho_probe_reports_each_key() {
    let (base, z) = fake::start().await;
    let checks = fake::client(&base).test().await;
    let keys: Vec<&str> = checks.iter().map(|c| c.key.as_str()).collect();
    assert_eq!(keys, ZOHO_CAPABILITIES);
    assert!(checks.iter().all(|c| c.ok), "{checks:?}");
    let org = checks
        .iter()
        .find(|c| c.key == "organization.read")
        .unwrap();
    assert_eq!(org.detail.as_deref(), Some("Zoho plan: PROFESSIONAL"));
    // A probe reads only: token POST, then GETs with per_page=1 on the lists.
    let calls = fake::api_calls(&z);
    assert!(calls.iter().all(|s| s.method == "GET"));
    let paths: Vec<&str> = calls.iter().map(|s| s.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "/inventory/v1/organizations",
            "/inventory/v1/purchaseorders",
            "/inventory/v1/bills",
            "/inventory/v1/purchasereceives",
            "/inventory/v1/items"
        ]
    );
}

#[tokio::test]
async fn zoho_probe_permission_marks_degraded() {
    let (base, z) = fake::start().await;
    {
        let mut s = z.lock().unwrap();
        s.api_replies.push_back((
            200,
            json!({"code": 0, "message": "success", "organizations": [fake::org_row()]}),
        ));
        s.api_replies.push_back((403, json!({})));
    }
    let checks = fake::client(&base).test().await;
    let by = |k: &str| checks.iter().find(|c| c.key == k).unwrap().clone();
    assert!(by("auth.token").ok && by("organization.read").ok);
    let pm = by("purchase_match.read");
    assert_eq!(pm.error_class, Some(ErrorClass::Permission));
    let (status, reason) = probe::status(&checks, None, chrono::Utc::now());
    assert_eq!(
        (status, reason.as_deref()),
        ("degraded", Some("permission_denied"))
    );
}

#[tokio::test]
async fn zoho_probe_org_not_listed_fails_org_key() {
    let (base, z) = fake::start().await;
    let mut other = fake::org_row();
    other["organization_id"] = json!("999");
    z.lock().unwrap().api_replies.push_back((
        200,
        json!({"code": 0, "message": "success", "organizations": [other]}),
    ));
    let checks = fake::client(&base).test().await;
    let org = checks
        .iter()
        .find(|c| c.key == "organization.read")
        .unwrap();
    assert_eq!(org.error_class, Some(ErrorClass::NotFound));
    assert!(
        checks
            .iter()
            .find(|c| c.key == "purchase_match.read")
            .unwrap()
            .ok
    );
}

#[tokio::test]
async fn zoho_probe_bad_token_fails_every_key_as_auth() {
    let (base, z) = fake::start().await;
    z.lock()
        .unwrap()
        .token_replies
        .push_back((400, json!({"error": "invalid_code"})));
    let checks = fake::client(&base).test().await;
    assert_eq!(checks.len(), ZOHO_CAPABILITIES.len());
    assert!(
        checks
            .iter()
            .all(|c| !c.ok && c.error_class == Some(ErrorClass::Auth))
    );
    assert!(fake::api_calls(&z).is_empty());
}
