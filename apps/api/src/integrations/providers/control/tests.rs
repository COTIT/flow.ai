//! CONTROL client against the source-copied fake (`fake.rs`): transport, errors, paging,
//! pacing, probe, one-time sign-in exchange.

use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use serde_json::{Value, json};

use super::{
    auth::{self, Exchange, SecretInput},
    fake::{self, EMAIL, PASSWORD, TOKEN, WS},
};
use crate::{
    integrations::{
        capability::{CONTROL_CAPABILITIES, ConnectionProbe, ErrorClass, keys_of},
        fetch::Partial,
    },
    modules::auth::token::PlainSecret,
    outbound::Outbound,
};

fn loopback() -> Outbound {
    Outbound::new(&["127.0.0.1".to_owned()]).unwrap()
}

#[tokio::test]
async fn control_every_request_has_bearer_and_workspace_path() {
    let (base, z) = fake::start().await;
    let c = fake::client(&base);
    c.get_json("warehouses", &[("page_size", "1")])
        .await
        .unwrap();
    let calls = fake::api_calls(&z);
    assert_eq!(calls.len(), 1);
    let call = &calls[0];
    assert_eq!(call.method, "GET");
    assert_eq!(call.path, format!("/v1/workspace/{WS}/warehouses"));
    assert_eq!(call.query, "page_size=1");
    assert_eq!(call.auth.as_deref(), Some(format!("Bearer {TOKEN}").as_str()));
    assert_eq!(call.accept.as_deref(), Some("application/json"));
}

#[tokio::test]
async fn control_token_never_in_url_or_error_detail() {
    let (base, z) = fake::start().await;
    let c = fake::client(&base);
    c.get_json("orders", &[("limit", "1")]).await.unwrap();
    fake::script(&z, 422, json!({"message": "x", "errors": {"limit": ["bad"]}}));
    let e = c.get_json("orders", &[]).await.unwrap_err();
    for s in fake::api_calls(&z) {
        assert!(!s.query.contains(TOKEN) && !s.path.contains(TOKEN), "{s:?}");
    }
    assert!(!e.detail.contains(TOKEN), "{e:?}");
}

#[tokio::test]
async fn control_reads_are_get_only() {
    let (base, z) = fake::start().await;
    let c = fake::client(&base);
    c.test().await;
    c.pages("products/stocks", &[], 5).await.unwrap();
    assert!(fake::api_calls(&z).iter().all(|s| s.method == "GET"));
}

#[tokio::test]
async fn control_error_map_by_status() {
    let (base, z) = fake::start().await;
    let c = fake::client(&base);
    let cases: Vec<(u16, Value, ErrorClass, &str)> = vec![
        (
            401,
            json!({"message": "Niet geautoriseerd"}),
            ErrorClass::Auth,
            "CONTROL refused the access token. Create a new token for the integration user.",
        ),
        (
            400,
            json!({"message": "Invalid workspace id"}),
            ErrorClass::Validation,
            "The CONTROL workspace ID is not valid.",
        ),
        (
            400,
            json!({"error": "Missing Idempotency-Key header"}),
            ErrorClass::Validation,
            "Missing Idempotency-Key header",
        ),
        (
            403,
            json!({"message": "Deze actie is niet toegestaan"}),
            ErrorClass::Permission,
            "The CONTROL integration user lacks a permission for this read.",
        ),
        (
            404,
            json!({"message": "Page Not Found. If error persists, contact us"}),
            ErrorClass::Unknown,
            "CONTROL does not have this API route (version mismatch?).",
        ),
        (
            404,
            json!({"message": "Niet gevonden"}),
            ErrorClass::NotFound,
            "CONTROL has no such record.",
        ),
        (
            422,
            json!({"message": "The given data was invalid.", "errors": {"limit": ["The limit may not be greater than 1000."]}}),
            ErrorClass::Validation,
            "limit: The limit may not be greater than 1000.",
        ),
        (
            429,
            json!({}),
            ErrorClass::Transient,
            "CONTROL is busy. It will be tried again.",
        ),
        (
            503,
            json!({"message": "Server Error"}),
            ErrorClass::Transient,
            "CONTROL had a server error. It will be tried again.",
        ),
        (
            418,
            json!({"message": "teapot"}),
            ErrorClass::Unknown,
            "teapot",
        ),
    ];
    for (status, body, class, detail) in cases {
        fake::script(&z, status, body);
        let e = c.get_json("orders", &[]).await.unwrap_err();
        assert_eq!((e.class, e.detail.as_str()), (class, detail), "{status}");
        assert_eq!(e.code.as_deref(), Some(status.to_string().as_str()));
        assert_eq!(e.http_status, Some(status));
    }
}

#[tokio::test]
async fn control_401_is_auth_without_retry() {
    let (base, z) = fake::start().await;
    let c = fake::client(&base);
    fake::script(&z, 401, json!({"message": "Unauthenticated."}));
    let e = c.get_json("orders", &[]).await.unwrap_err();
    assert_eq!(e.class, ErrorClass::Auth);
    assert_eq!(fake::api_calls(&z).len(), 1);
}

#[tokio::test]
async fn control_2xx_not_an_object_is_unknown() {
    let (base, z) = fake::start().await;
    let c = fake::client(&base);
    fake::script(&z, 200, json!([1, 2]));
    let e = c.get_json("orders", &[]).await.unwrap_err();
    assert_eq!(e.class, ErrorClass::Unknown);
    assert!(e.detail.starts_with("CONTROL sent a reply that could not be read"));
}

#[tokio::test]
async fn control_unreachable_is_transient_and_guard_refusal_is_validation() {
    // Nothing listens on this port.
    let c = fake::client("http://127.0.0.1:9");
    let e = c.get_json("orders", &[]).await.unwrap_err();
    assert_eq!(e.class, ErrorClass::Transient);
    let guarded = super::Client::new(
        Outbound::new(&[]).unwrap(),
        "http://127.0.0.1:9",
        WS,
        super::TokenSource::Plain(PlainSecret::new(TOKEN.to_owned())),
    );
    let e = guarded.get_json("orders", &[]).await.unwrap_err();
    assert_eq!(e.class, ErrorClass::Validation);
    assert!(e.detail.starts_with("CONTROL host refused"), "{e:?}");
}

#[tokio::test]
async fn control_pages_follow_meta_last_page() {
    let (base, z) = fake::start().await;
    fake::rows(&z, "products/stocks", 250);
    let c = fake::client(&base);
    let p = c.pages("products/stocks", &[], 10).await.unwrap();
    assert_eq!((p.rows.len(), p.pages, p.partial), (250, 3, None));
    let calls = fake::api_calls(&z);
    assert!(calls[0].query.contains("page=1") && calls[0].query.contains("page_size=100"));
    assert!(calls[2].query.contains("page=3"));
}

#[tokio::test]
async fn control_pages_stop_on_empty_page_with_more() {
    let (base, z) = fake::start().await;
    z.lock().unwrap().hollow.push("products/stocks".into());
    let c = fake::client(&base);
    let e = c.pages("products/stocks", &[], 10).await.unwrap_err();
    assert_eq!(e.class, ErrorClass::Unknown);
    assert_eq!(fake::api_calls(&z).len(), 1);
}

#[tokio::test]
async fn control_pages_respect_run_call_cap() {
    let (base, z) = fake::start().await;
    fake::rows(&z, "products/stocks", 450);
    let c = fake::client(&base);
    let p = c.pages("products/stocks", &[], 2).await.unwrap();
    assert_eq!((p.rows.len(), p.pages), (200, 2));
    assert_eq!(p.partial, Some(Partial::PageLimit));
    assert_eq!(super::RUN_CALL_CAP, 100);
}

#[tokio::test]
async fn control_limit_list_is_single_page() {
    let (base, z) = fake::start().await;
    fake::rows(&z, "orders", 3);
    let c = fake::client(&base);
    let p = c.pages("orders", &[("limit", "1000")], 10).await.unwrap();
    assert_eq!((p.rows.len(), p.pages, p.partial), (3, 1, None));
}

#[tokio::test]
async fn control_rows_not_an_array_are_unreadable() {
    let (base, z) = fake::start().await;
    fake::script(&z, 200, json!({"data": {"id": WS}}));
    let c = fake::client(&base);
    let e = c.pages("orders", &[], 10).await.unwrap_err();
    assert_eq!(e.class, ErrorClass::Unknown);
}

#[tokio::test]
async fn control_pacing_max_two_per_second() {
    let (base, _z) = fake::start().await;
    let c = fake::client(&base).with_gap(super::MIN_GAP);
    assert_eq!(super::MIN_GAP, Duration::from_millis(500));
    let t = Instant::now();
    for _ in 0..3 {
        c.get_json("warehouses", &[]).await.unwrap();
    }
    assert!(t.elapsed() >= Duration::from_millis(1000), "{:?}", t.elapsed());
}

#[tokio::test]
async fn control_keys_of_returns_control_keys_not_netsuite() {
    assert_eq!(
        keys_of("control_360"),
        ["auth.token", "stock_on_hand.read", "sales_order.list"]
    );
    assert_eq!(keys_of("control_360"), CONTROL_CAPABILITIES);
}

#[tokio::test]
async fn control_probe_reports_each_key() {
    let (base, z) = fake::start().await;
    let checks = fake::client(&base).test().await;
    let keys: Vec<_> = checks.iter().map(|c| c.key.as_str()).collect();
    assert_eq!(keys, CONTROL_CAPABILITIES);
    assert!(checks.iter().all(|c| c.ok), "{checks:?}");
    let paths: Vec<_> = fake::api_calls(&z)
        .iter()
        .map(|s| format!("{}?{}", s.path, s.query))
        .collect();
    assert_eq!(
        paths,
        [
            format!("/v1/workspace/{WS}/warehouses?page_size=1"),
            format!("/v1/workspace/{WS}/products/stocks?page_size=1"),
            format!("/v1/workspace/{WS}/orders?limit=1"),
        ]
    );
}

#[tokio::test]
async fn control_probe_403_marks_only_that_key() {
    let (base, z) = fake::start().await;
    z.lock().unwrap().forbidden.push("orders".into());
    let checks = fake::client(&base).test().await;
    let by = |k: &str| checks.iter().find(|c| c.key == k).unwrap().clone();
    assert!(by("auth.token").ok && by("stock_on_hand.read").ok);
    let o = by("sales_order.list");
    assert!(!o.ok);
    assert_eq!(o.error_class, Some(ErrorClass::Permission));
}

#[tokio::test]
async fn control_probe_auth_failure_fails_every_key_with_one_call() {
    let (base, z) = fake::start().await;
    let c = super::Client::new(
        loopback(),
        &base,
        WS,
        super::TokenSource::Plain(PlainSecret::new("9|revoked".to_owned())),
    )
    .with_gap(Duration::ZERO);
    let checks = c.test().await;
    assert!(
        checks
            .iter()
            .all(|c| !c.ok && c.error_class == Some(ErrorClass::Auth)),
        "{checks:?}"
    );
    assert_eq!(fake::api_calls(&z).len(), 1);
}

#[test]
fn control_secret_forms() {
    assert!(matches!(
        auth::parse_secret("12|abcDEF123"),
        Some(SecretInput::Token(_))
    ));
    let login = json!({"email": EMAIL, "password": PASSWORD}).to_string();
    match auth::parse_secret(&login) {
        Some(SecretInput::Login { email, password }) => {
            assert_eq!(email, EMAIL);
            assert_eq!(password.expose(), PASSWORD);
        }
        _ => panic!("login form not parsed"),
    }
    for bad in [
        "plain-token",
        "|abc",
        "12|",
        "12|has space",
        "ab|cd",
        r#"{"email": "a@b.c"}"#,
        r#"{"email": "", "password": "x"}"#,
        r#"{"email": "a@b.c", "password": 1}"#,
        "",
    ] {
        assert!(auth::parse_secret(bad).is_none(), "{bad}");
    }
}

#[tokio::test]
async fn control_exchange_returns_token_for_member() {
    let (base, z) = fake::start().await;
    let tok = auth::exchange(
        &loopback(),
        &base,
        WS,
        EMAIL,
        &PlainSecret::new(PASSWORD.to_owned()),
    )
    .await
    .unwrap();
    assert_eq!(tok.expose(), TOKEN);
    let seen = z.lock().unwrap().seen.clone();
    assert_eq!(seen.len(), 1);
    assert_eq!((seen[0].method.as_str(), seen[0].path.as_str()), ("POST", "/v1/login"));
    assert!(!seen[0].query.contains(PASSWORD), "password in url");
}

#[tokio::test]
async fn control_exchange_refusals() {
    let (base, z) = fake::start().await;
    let pw = PlainSecret::new(PASSWORD.to_owned());
    let wrong = PlainSecret::new("not-it".to_owned());
    let e = auth::exchange(&loopback(), &base, WS, EMAIL, &wrong)
        .await
        .unwrap_err();
    assert_eq!(e, Exchange::Refused);
    let other = "0b9a4c1e-5f6d-4a2b-9c8d-7e6f5a4b3c2d";
    let e = auth::exchange(&loopback(), &base, other, EMAIL, &pw)
        .await
        .unwrap_err();
    assert_eq!(e, Exchange::NotMember);
    fake::script(&z, 200, json!({"data": {"access_token": TOKEN, "token_type": "Cookie"}}));
    let e = auth::exchange(&loopback(), &base, WS, EMAIL, &pw)
        .await
        .unwrap_err();
    assert_eq!(e, Exchange::Unreachable);
    let e = auth::exchange(&loopback(), "http://127.0.0.1:9", WS, EMAIL, &pw)
        .await
        .unwrap_err();
    assert_eq!(e, Exchange::Unreachable);
    for x in [Exchange::Refused, Exchange::NotMember, Exchange::Unreachable] {
        assert!(!x.message().contains(PASSWORD));
    }
}

#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Captured {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn control_password_never_logged() {
    let logs = Captured::default();
    let writer = logs.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_writer(move || writer.clone())
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);
    tracing::info!("capture-self-check");
    let (base, _z) = fake::start().await;
    let pw = PlainSecret::new(PASSWORD.to_owned());
    auth::exchange(&loopback(), &base, WS, EMAIL, &pw)
        .await
        .unwrap();
    let wrong = PlainSecret::new(format!("{PASSWORD}-wrong"));
    let _ = auth::exchange(&loopback(), &base, WS, EMAIL, &wrong).await;
    let text = String::from_utf8(logs.0.lock().unwrap().clone()).unwrap();
    assert!(text.contains("capture-self-check"));
    assert!(!text.contains(PASSWORD), "password logged:\n{text}");
    assert!(!text.contains(TOKEN), "token logged:\n{text}");
}
