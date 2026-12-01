//! /v1/workspace/{ws}/integrations: connections (secrets write-only, probe, expiry status,
//! address guard), pairs and mappings (contracts §5.2).

use crate::common;

use axum::{
    Router,
    http::{HeaderMap, Method, StatusCode},
    routing::post,
};
use common::{app_with_mail, member_with, send, signup, state};
use serde_json::{Value, json};
use sqlx::PgPool;
use verzo_360_api::{
    build_app,
    integrations::{
        Runtime,
        capability::{CapabilityCheck, ErrorClass},
        connections::service as connections,
        probe,
        providers::{Mode, fake::Fake},
    },
    mail::Mailer,
    outbound::Outbound,
};

const NOT_FOUND: &str = "The requested resource could not be found.";
const UNAUTHORIZED: &str = "This action is unauthorized.";
const SECRET: &str = "odoo-key-PLAIN-1234567890";
const PEM: &str = "-----BEGIN PRIVATE KEY-----\nMIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQg\n-----END PRIVATE KEY-----";

struct World {
    app: Router,
    pool: PgPool,
    owner: String,
    ws: String,
    fake: Fake,
}

/// Ada owns `acme`; providers answer from the in-process fake.
async fn world(pool: PgPool) -> World {
    let fake = Fake::default();
    let mut st = state(pool.clone(), Mailer::capture().0);
    st.integrations = Runtime::fake(fake.clone()).unwrap();
    let app = build_app(st);
    let (owner, ws) = signup(&app, "ada@example.com", "acme").await;
    World {
        app,
        pool,
        owner,
        ws,
        fake,
    }
}

impl World {
    fn uri(&self, path: &str) -> String {
        format!("/v1/workspace/{}/integrations{path}", self.ws)
    }
    async fn call(&self, method: Method, path: &str, body: Option<Value>) -> (StatusCode, Value) {
        send(&self.app, method, &self.uri(path), body, Some(&self.owner)).await
    }
    async fn post(&self, path: &str, body: Value) -> (StatusCode, Value) {
        self.call(Method::POST, path, Some(body)).await
    }
    async fn get(&self, path: &str) -> (StatusCode, Value) {
        self.call(Method::GET, path, None).await
    }
    async fn odoo(&self, label: &str) -> String {
        let (s, b) = self.post("/connections", odoo(label)).await;
        assert_eq!(s, StatusCode::CREATED, "{b}");
        b["data"]["connection_id"].as_str().unwrap().to_owned()
    }
    async fn netsuite(&self, label: &str) -> String {
        let (s, b) = self.post("/connections", netsuite(label)).await;
        assert_eq!(s, StatusCode::CREATED, "{b}");
        b["data"]["connection_id"].as_str().unwrap().to_owned()
    }
    async fn activate_conn(&self, id: &str) {
        let (s, b) = self
            .post(&format!("/connections/{id}/test"), json!({}))
            .await;
        assert_eq!(s, StatusCode::OK, "{b}");
        assert_eq!(b["data"]["status"], "active", "{b}");
    }
    async fn pair(&self) -> (String, String, String) {
        let o = self.odoo("O").await;
        let n = self.netsuite("N").await;
        let (s, b) = self
            .post(
                "/pairs",
                json!({"source_connection_id": o, "target_connection_id": n}),
            )
            .await;
        assert_eq!(s, StatusCode::CREATED, "{b}");
        (b["data"]["pair_id"].as_str().unwrap().to_owned(), o, n)
    }
}

fn odoo(label: &str) -> Value {
    json!({
        "provider": "odoo", "label": label,
        "config": {"base_url": "https://acme.odoo.com", "database": null},
        "secrets": {"api_key": SECRET},
        "credential_expires_at": "2099-01-01T00:00:00Z",
    })
}

fn netsuite(label: &str) -> Value {
    json!({
        "provider": "netsuite", "label": label,
        "config": {"rest_domain": "1234567.suitetalk.api.netsuite.com", "environment": "production",
                   "client_id": "abc", "certificate_id": "kid1", "alg": "ES256"},
        "secrets": {"private_key": PEM},
    })
}

// ---------- connections ----------

#[sqlx::test]
async fn create_get_list_mask_the_secret(pool: PgPool) {
    let w = world(pool).await;
    let id = w.odoo("Odoo main").await;

    let (s, b) = w.get(&format!("/connections/{id}")).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    let c = &b["data"];
    assert_eq!(c["provider"], "odoo");
    assert_eq!(c["status"], "draft");
    assert_eq!(c["status_reason"], Value::Null);
    assert_eq!(c["secrets"], json!({"api_key": "********"}));
    assert_eq!(c["config"]["base_url"], "https://acme.odoo.com");
    assert_eq!(c["last_probe"], Value::Null);
    assert_eq!(c["credential_expires_at"], "2099-01-01T00:00:00Z");

    let ns = w.netsuite("NS").await;
    let (s, b) = w.get("/connections").await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(b["meta"]["total"], 2);
    let listed = b["data"].as_array().unwrap();
    assert!(
        listed
            .iter()
            .any(|c| c["id"] == ns.as_str() && c["secrets"] == json!({"private_key": "********"}))
    );
    for body in [
        b.to_string(),
        w.get(&format!("/connections/{ns}")).await.1.to_string(),
    ] {
        assert!(
            !body.contains(SECRET) && !body.contains("BEGIN PRIVATE"),
            "{body}"
        );
    }
}

#[sqlx::test]
async fn secret_is_sealed_never_plain_in_the_database(pool: PgPool) {
    let w = world(pool).await;
    let id = w.odoo("O").await;
    let sealed: Vec<u8> = sqlx::query_scalar("SELECT sealed FROM integration_secrets")
        .fetch_one(&w.pool)
        .await
        .unwrap();
    assert!(!sealed.windows(SECRET.len()).any(|x| x == SECRET.as_bytes()));
    // No other column of any integration table holds it.
    let dump: String = sqlx::query_scalar(
        "SELECT concat_ws('|', (SELECT string_agg(c::text, '|') FROM integration_connections c),
                              (SELECT string_agg(s.name || s.key_id, '|') FROM integration_secrets s))",
    )
    .fetch_one(&w.pool)
    .await
    .unwrap();
    assert!(!dump.contains(SECRET), "{dump}");
    assert!(dump.contains(&id));
}

#[sqlx::test]
async fn create_validates_fields(pool: PgPool) {
    let w = world(pool).await;
    let (s, b) = w
        .post(
            "/connections",
            json!({"provider": "odoo", "config": {"base_url": "ftp://x", "extra": 1}}),
        )
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    let e = &b["errors"];
    assert!(e["label"].is_array(), "{b}");
    assert!(e["config.base_url"].is_array(), "{b}");
    assert!(e["config.extra"].is_array(), "{b}");

    let (s, b) = w
        .post(
            "/connections",
            json!({"provider": "sap", "label": "x", "config": {}}),
        )
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(b["errors"]["provider"].is_array(), "{b}");

    // Secret name of the other provider.
    let mut body = odoo("x");
    body["secrets"] = json!({"private_key": PEM});
    let (s, b) = w.post("/connections", body).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(b["errors"]["secrets.private_key"].is_array(), "{b}");

    // The mask on create: nothing is stored to keep.
    let mut body = odoo("x");
    body["secrets"] = json!({"api_key": "********"});
    let (s, b) = w.post("/connections", body).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        b["errors"]["secrets.api_key"][0],
        "Enter this credential again."
    );

    let mut body = netsuite("x");
    body["config"]["alg"] = json!("RS256");
    body["config"]["environment"] = json!("dev");
    let (s, b) = w.post("/connections", body).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        b["errors"]["config.alg"].is_array() && b["errors"]["config.environment"].is_array(),
        "{b}"
    );
}

#[sqlx::test]
async fn label_unique_per_provider_any_case(pool: PgPool) {
    let w = world(pool).await;
    w.odoo("Main").await;
    let (s, b) = w.post("/connections", odoo("MAIN")).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert!(b["errors"]["label"].is_array(), "{b}");
    w.netsuite("Main").await;
}

#[sqlx::test]
async fn outbound_guard_refuses_inward_hosts(pool: PgPool) {
    let w = world(pool).await;
    for url in [
        "https://127.0.0.1",
        "https://10.0.0.5",
        "https://192.168.1.1",
        "https://169.254.169.254",
        "https://[::1]",
        "https://localhost",
        "https://odoo.localhost",
        "https://intranet",
        "http://acme.odoo.com",
        "https://acme.odoo.com/odoo",
        "https://user:pw@acme.odoo.com",
        "https://acme.odoo.com?x=1",
    ] {
        let mut body = odoo("x");
        body["config"]["base_url"] = json!(url);
        let (s, b) = w.post("/connections", body).await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{url}: {b}");
        assert!(b["errors"]["config.base_url"].is_array(), "{url}: {b}");
    }
    for host in ["10.1.2.3", "localhost", "a.b/c", "x.com:8443", "metadata"] {
        let mut body = netsuite("x");
        body["config"]["rest_domain"] = json!(host);
        let (s, b) = w.post("/connections", body).await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{host}: {b}");
        assert!(b["errors"]["config.rest_domain"].is_array(), "{host}: {b}");
    }
    // A trailing slash is the same origin.
    let mut body = odoo("ok");
    body["config"]["base_url"] = json!("https://acme.odoo.com/");
    assert_eq!(w.post("/connections", body).await.0, StatusCode::CREATED);
}

#[sqlx::test]
async fn update_keeps_masked_secret_unless_host_moves(pool: PgPool) {
    let w = world(pool).await;
    let id = w.odoo("O").await;
    let path = format!("/connections/{id}");

    let (s, b) = w
        .post(
            &path,
            json!({"label": "Renamed", "secrets": {"api_key": "********"}}),
        )
        .await;
    assert_eq!((s, &b), (StatusCode::OK, &json!({"message": "ok"})));
    let (_, b) = w.get(&path).await;
    assert_eq!(b["data"]["label"], "Renamed");
    assert_eq!(b["data"]["secrets"]["api_key"], "********");

    // Mask + moved base_url: the kept key would go to the new host.
    let (s, b) = w
        .post(
            &path,
            json!({"config": {"base_url": "https://evil.example.com"}, "secrets": {"api_key": "********"}}),
        )
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        b,
        json!({"message": "Enter this credential again.",
               "errors": {"secrets.api_key": ["Enter this credential again."]}})
    );
    // Moved without sending the secret at all: same refusal.
    let (s, _) = w
        .post(
            &path,
            json!({"config": {"base_url": "https://evil.example.com"}}),
        )
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    // Moved with a new secret: fine.
    let (s, b) = w
        .post(
            &path,
            json!({"config": {"base_url": "https://new.odoo.com"}, "secrets": {"api_key": "new-key-123"}}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    let (_, b) = w.get(&path).await;
    assert_eq!(b["data"]["config"]["base_url"], "https://new.odoo.com");

    // Provider is create-only.
    let (s, b) = w.post(&path, json!({"provider": "netsuite"})).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(b["errors"]["provider"].is_array(), "{b}");
}

#[sqlx::test]
async fn no_credentials_key_refuses_a_secret(pool: PgPool) {
    let mut st = state(pool, Mailer::capture().0);
    st.credentials = None;
    let app = build_app(st);
    let (owner, ws) = signup(&app, "ada@example.com", "acme").await;
    let (s, b) = send(
        &app,
        Method::POST,
        &format!("/v1/workspace/{ws}/integrations/connections"),
        Some(odoo("O")),
        Some(&owner),
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        b["errors"]["secrets.api_key"][0],
        "Credential storage isn't configured."
    );
}

#[sqlx::test]
async fn test_probe_sets_status(pool: PgPool) {
    let w = world(pool).await;
    let id = w.odoo("O").await;
    let test = format!("/connections/{id}/test");

    let (s, b) = w.post(&test, json!({})).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["data"]["status"], "active");
    assert_eq!(b["data"]["last_probe"].as_array().unwrap().len(), 3);
    assert!(b["data"]["last_probe_at"].is_string());

    let fail = |key: &str, class| CapabilityCheck {
        key: key.into(),
        ok: false,
        error_class: Some(class),
        detail: Some("refused".into()),
    };
    use verzo_360_api::integrations::capability::ErrorClass;
    w.fake
        .script(&id, vec![fail("purchase_request.read", ErrorClass::Auth)]);
    let (_, b) = w.post(&test, json!({})).await;
    assert_eq!(
        (
            b["data"]["status"].as_str(),
            b["data"]["status_reason"].as_str()
        ),
        (Some("unauthorized"), Some("auth_failed"))
    );

    w.fake.script(
        &id,
        vec![fail("purchase_request.read", ErrorClass::Permission)],
    );
    let (_, b) = w.post(&test, json!({})).await;
    assert_eq!(
        (
            b["data"]["status"].as_str(),
            b["data"]["status_reason"].as_str()
        ),
        (Some("degraded"), Some("permission_denied"))
    );

    w.fake.script(
        &id,
        vec![fail("source_controls.read", ErrorClass::NotFound)],
    );
    let (_, b) = w.post(&test, json!({})).await;
    assert_eq!(
        b["data"]["status_reason"],
        "probe_failed:source_controls.read"
    );

    // Within 14 days of expiry: degraded even when every check passes.
    w.fake.clear(&id);
    let soon = (chrono::Utc::now() + chrono::Duration::days(10)).to_rfc3339();
    w.post(
        &format!("/connections/{id}"),
        json!({"credential_expires_at": soon}),
    )
    .await;
    let (_, b) = w.post(&test, json!({})).await;
    assert_eq!(
        (
            b["data"]["status"].as_str(),
            b["data"]["status_reason"].as_str()
        ),
        (Some("degraded"), Some("credential_expiring"))
    );

    // Past expiry: expired, whatever the probe says.
    let past = (chrono::Utc::now() - chrono::Duration::days(1)).to_rfc3339();
    w.post(
        &format!("/connections/{id}"),
        json!({"credential_expires_at": past}),
    )
    .await;
    let (_, b) = w.post(&test, json!({})).await;
    assert_eq!(
        (
            b["data"]["status"].as_str(),
            b["data"]["status_reason"].as_str()
        ),
        (Some("expired"), Some("credential_expired"))
    );

    // No expiry date: active again.
    w.post(
        &format!("/connections/{id}"),
        json!({"credential_expires_at": null}),
    )
    .await;
    w.activate_conn(&id).await;
}

#[sqlx::test]
async fn live_netsuite_probe_with_unusable_key_is_unauthorized(pool: PgPool) {
    let (app, _) = app_with_mail(pool);
    let (owner, ws) = signup(&app, "ada@example.com", "acme").await;
    let base = format!("/v1/workspace/{ws}/integrations/connections");
    let (_, b) = send(&app, Method::POST, &base, Some(netsuite("N")), Some(&owner)).await;
    let id = b["data"]["connection_id"].as_str().unwrap().to_owned();
    let (s, b) = send(
        &app,
        Method::POST,
        &format!("{base}/{id}/test"),
        None,
        Some(&owner),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    let checks = b["data"]["last_probe"].as_array().unwrap();
    assert_eq!(checks.len(), 4);
    // The C3b adapter refuses the truncated test PEM before any request leaves.
    assert!(
        checks
            .iter()
            .all(|c| c["ok"] == false && c["error_class"] == "auth")
    );
    assert_eq!(b["data"]["status"], "unauthorized");
    assert_eq!(b["data"]["status_reason"], "auth_failed");
}

/// Fake Odoo 19: every JSON-2 call answers `[]` for the stored key, else the documented 401
/// (facts odoo-19.md L27-28, L37).
async fn fake_odoo() -> String {
    let app = Router::new().route(
        "/json/2/{model}/{method}",
        post(|headers: HeaderMap| async move {
            let auth = headers.get("authorization").and_then(|v| v.to_str().ok());
            if auth == Some(format!("bearer {SECRET}").as_str()) {
                (StatusCode::OK, "[]".to_owned())
            } else {
                let body = json!({"name": "werkzeug.exceptions.Unauthorized",
                    "message": "Invalid apikey", "arguments": [], "context": {}, "debug": ""});
                (StatusCode::UNAUTHORIZED, body.to_string())
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    format!("http://{addr}")
}

#[sqlx::test]
async fn live_odoo_connection_probes_with_its_stored_key(pool: PgPool) {
    let st = state(pool.clone(), Mailer::capture().0);
    let app = build_app(st.clone());
    let (owner, ws) = signup(&app, "ada@example.com", "acme").await;
    let base = format!("/v1/workspace/{ws}/integrations/connections");
    let (_, b) = send(&app, Method::POST, &base, Some(odoo("O")), Some(&owner)).await;
    let id: uuid::Uuid = b["data"]["connection_id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    // The route only takes public https hosts; point the row at the loopback fake directly.
    let url = fake_odoo().await;
    sqlx::query("UPDATE integration_connections SET config = $2 WHERE id = $1")
        .bind(id)
        .bind(json!({"base_url": url, "database": "acme"}))
        .execute(&pool)
        .await
        .unwrap();
    let ws_id: uuid::Uuid =
        sqlx::query_scalar("SELECT workspace_id FROM integration_connections WHERE id = $1")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
    let mut ctx = connections::ctx(&st);
    ctx.outbound = Outbound::new(&["127.0.0.1".to_owned()]).unwrap();
    ctx.mode = Mode::Live;

    let row = connections::load(&pool, ws_id, id).await.unwrap();
    let checks = probe::run(&ctx, &row).await;
    let keys: Vec<_> = checks.iter().map(|c| c.key.as_str()).collect();
    assert_eq!(
        keys,
        [
            "purchase_request.list",
            "purchase_request.read",
            "source_controls.read"
        ]
    );
    assert!(checks.iter().all(|c| c.ok), "{checks:?}");

    // No stored key: every check fails as auth, without calling Odoo.
    sqlx::query("DELETE FROM integration_secrets WHERE connection_id = $1")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    let checks = probe::run(&ctx, &row).await;
    assert!(
        checks
            .iter()
            .all(|c| !c.ok && c.error_class == Some(ErrorClass::Auth)),
        "{checks:?}"
    );
}

#[sqlx::test]
async fn disconnect_drops_secret_and_new_secret_returns_to_draft(pool: PgPool) {
    let w = world(pool).await;
    let id = w.odoo("O").await;
    w.activate_conn(&id).await;
    let (s, b) = w
        .post(&format!("/connections/{id}/disconnect"), json!({}))
        .await;
    assert_eq!((s, b), (StatusCode::OK, json!({"message": "ok"})));
    let (_, b) = w.get(&format!("/connections/{id}")).await;
    assert_eq!(b["data"]["status"], "disconnected");
    assert_eq!(b["data"]["secrets"]["api_key"], Value::Null);
    // A probe never revives a disconnected connection.
    let (_, b) = w.post(&format!("/connections/{id}/test"), json!({})).await;
    assert_eq!(b["data"]["status"], "disconnected");

    w.post(
        &format!("/connections/{id}"),
        json!({"secrets": {"api_key": "fresh-key"}}),
    )
    .await;
    let (_, b) = w.get(&format!("/connections/{id}")).await;
    assert_eq!(b["data"]["status"], "draft");
    assert_eq!(b["data"]["secrets"]["api_key"], "********");
}

#[sqlx::test]
async fn other_workspace_and_bad_ids_are_404(pool: PgPool) {
    let w = world(pool).await;
    let id = w.odoo("Lone").await;
    let (pair, _, _) = w.pair().await;
    let (bob, bob_ws) = signup(&w.app, "bob@example.com", "bobco").await;
    let foreign = |p: String| format!("/v1/workspace/{bob_ws}/integrations{p}");
    for (method, path) in [
        (Method::GET, format!("/connections/{id}")),
        (Method::POST, format!("/connections/{id}")),
        (Method::POST, format!("/connections/{id}/test")),
        (Method::POST, format!("/connections/{id}/disconnect")),
        (Method::GET, format!("/pairs/{pair}")),
        (Method::POST, format!("/pairs/{pair}/activate")),
        (Method::POST, format!("/pairs/{pair}/pause")),
        (Method::GET, format!("/pairs/{pair}/mappings")),
        (Method::GET, "/connections/not-a-uuid".to_owned()),
        (Method::GET, "/pairs/not-a-uuid".to_owned()),
    ] {
        let (s, b) = send(
            &w.app,
            method.clone(),
            &foreign(path.clone()),
            Some(json!({})),
            Some(&bob),
        )
        .await;
        assert_eq!(
            (s, b["message"].as_str()),
            (StatusCode::NOT_FOUND, Some(NOT_FOUND)),
            "{method} {path}"
        );
    }
    // Bob's own lists don't show Ada's rows.
    let (_, b) = send(
        &w.app,
        Method::GET,
        &foreign("/connections".into()),
        None,
        Some(&bob),
    )
    .await;
    assert_eq!(b["meta"]["total"], 0);
    // Bob can't pair Ada's connections.
    let o = w.odoo("O2").await;
    let n = w.netsuite("N2").await;
    let (s, b) = send(
        &w.app,
        Method::POST,
        &foreign("/pairs".into()),
        Some(json!({"source_connection_id": o, "target_connection_id": n})),
        Some(&bob),
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
}

#[sqlx::test]
async fn permissions_view_and_manage(pool: PgPool) {
    let w = world(pool).await;
    let id = w.odoo("O").await;
    let viewer = member_with(
        &w.app,
        &w.pool,
        &w.ws,
        "v@example.com",
        &["integration.view"],
    )
    .await;
    let nobody = member_with(&w.app, &w.pool, &w.ws, "n@example.com", &[]).await;
    let manager = member_with(
        &w.app,
        &w.pool,
        &w.ws,
        "m@example.com",
        &["integration.manage"],
    )
    .await;

    let get = w.uri(&format!("/connections/{id}"));
    assert_eq!(
        send(&w.app, Method::GET, &get, None, Some(&viewer)).await.0,
        StatusCode::OK
    );
    let (s, b) = send(&w.app, Method::GET, &get, None, Some(&nobody)).await;
    assert_eq!(
        (s, b["message"].as_str()),
        (StatusCode::FORBIDDEN, Some(UNAUTHORIZED))
    );
    for (path, body) in [
        ("/connections".to_owned(), odoo("V")),
        (format!("/connections/{id}"), json!({"label": "x"})),
        (format!("/connections/{id}/test"), json!({})),
        (format!("/connections/{id}/disconnect"), json!({})),
        ("/pairs".to_owned(), json!({})),
    ] {
        let (s, _) = send(
            &w.app,
            Method::POST,
            &w.uri(&path),
            Some(body),
            Some(&viewer),
        )
        .await;
        assert_eq!(s, StatusCode::FORBIDDEN, "{path}");
    }
    let (s, _) = send(
        &w.app,
        Method::POST,
        &w.uri("/connections"),
        Some(odoo("M")),
        Some(&manager),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);
    assert_eq!(
        send(&w.app, Method::GET, &w.uri("/connections"), None, None)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
}

// ---------- pairs ----------

#[sqlx::test]
async fn pair_create_defaults_patch_activate_pause(pool: PgPool) {
    let w = world(pool).await;
    let (pair, o, n) = w.pair().await;
    let path = format!("/pairs/{pair}");
    let (s, b) = w.get(&path).await;
    assert_eq!(s, StatusCode::OK);
    let p = &b["data"];
    assert_eq!(p["workflow_key"], "wf01_purchase");
    assert_eq!(p["status"], "draft");
    assert_eq!(
        p["config"],
        json!({"poll_minutes": 5, "backfill_days": 0, "full_scan_minutes": 60, "succeeded_watch_days": 30,
               "tax_tolerance_minor": 0, "default_locations": {}})
    );

    let (s, b) = w
        .post(&path, json!({"config": {"poll_minutes": 1441}}))
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(b["errors"]["config.poll_minutes"].is_array(), "{b}");
    let (s, b) = w.post(&path, json!({"config": {"nope": 1}})).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    let (s, _) = w
        .post(
            &path,
            json!({"config": {"poll_minutes": 10, "default_locations": {"1": "7"}}}),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let (_, b) = w.get(&path).await;
    assert_eq!(b["data"]["config"]["poll_minutes"], 10);
    assert_eq!(b["data"]["config"]["full_scan_minutes"], 60);
    assert_eq!(b["data"]["config"]["default_locations"], json!({"1": "7"}));

    // Connections still draft.
    let (s, b) = w.post(&format!("{path}/activate"), json!({})).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(b["code"], "connection_not_active");

    w.activate_conn(&o).await;
    w.activate_conn(&n).await;
    // WF-01 governs mapped companies only: none mapped → refused (R3-§2).
    let (s, b) = w.post(&format!("{path}/activate"), json!({})).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert_eq!(b["code"], "source_controls_unmet");
    let (s, b) = w
        .post(
            &format!("{path}/mappings"),
            json!({"entity": "company", "source_id": "1", "target_id": "3"}),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{b}");
    let (s, b) = w.post(&format!("{path}/activate"), json!({})).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["data"]["status"], "active");
    assert!(b["data"]["activated_at"].is_string());

    let (s, b) = w.post(&format!("{path}/pause"), json!({})).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(
        (
            b["data"]["status"].as_str(),
            b["data"]["paused_reason"].as_str()
        ),
        (Some("paused"), Some("manual"))
    );

    let (_, b) = w.get("/pairs").await;
    assert_eq!(b["meta"]["total"], 1);
}

#[sqlx::test]
async fn pair_refuses_wrong_providers_and_duplicates(pool: PgPool) {
    let w = world(pool).await;
    let o = w.odoo("O").await;
    let n = w.netsuite("N").await;
    let (s, b) = w
        .post(
            "/pairs",
            json!({"source_connection_id": n, "target_connection_id": o}),
        )
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        b["errors"]["source_connection_id"].is_array()
            && b["errors"]["target_connection_id"].is_array(),
        "{b}"
    );
    let (s, b) = w.post("/pairs", json!({})).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(b["errors"]["source_connection_id"].is_array(), "{b}");
    let ok = json!({"source_connection_id": o, "target_connection_id": n});
    assert_eq!(w.post("/pairs", ok.clone()).await.0, StatusCode::CREATED);
    let (s, b) = w.post("/pairs", ok).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
}

// ---------- mappings ----------

#[sqlx::test]
async fn mappings_upsert_list_delete(pool: PgPool) {
    let w = world(pool).await;
    let (pair, _, _) = w.pair().await;
    let base = format!("/pairs/{pair}/mappings");
    let vendor = json!({"entity": "vendor", "source_id": "42", "target_id": "1187",
                        "source_label": "Azure Interior", "target_label": "Azure Ltd"});
    let (s, b) = w.post(&base, vendor.clone()).await;
    assert_eq!(s, StatusCode::CREATED, "{b}");
    let id = b["data"]["mapping_id"].as_str().unwrap().to_owned();

    // Same (entity, source_id): one row, target replaced, same id.
    let mut again = vendor.clone();
    again["target_id"] = json!("1188");
    let (s, b) = w.post(&base, again).await;
    assert_eq!(s, StatusCode::CREATED);
    assert_eq!(b["data"]["mapping_id"], id.as_str());
    w.post(
        &base,
        json!({"entity": "product", "source_id": "42", "target_id": "9"}),
    )
    .await;

    let (_, b) = w.get(&format!("{base}?entity=vendor")).await;
    assert_eq!(b["meta"]["total"], 1);
    assert_eq!(b["data"][0]["target_id"], "1188");
    assert_eq!(b["data"][0]["pair_id"], pair.as_str());
    let (_, b) = w.get(&base).await;
    assert_eq!(b["meta"]["total"], 2);
    let (s, b) = w.get(&format!("{base}?entity=tax")).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(b["errors"]["entity"].is_array());

    let (s, b) = w
        .post(
            &base,
            json!({"entity": "tax", "source_id": "", "target_id": "x".repeat(101)}),
        )
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    for f in ["entity", "source_id", "target_id"] {
        assert!(b["errors"][f].is_array(), "{f}: {b}");
    }

    let (s, b) = w.call(Method::DELETE, &format!("{base}/{id}"), None).await;
    assert_eq!((s, b), (StatusCode::OK, json!({"message": "ok"})));
    let (s, _) = w.call(Method::DELETE, &format!("{base}/{id}"), None).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

#[sqlx::test]
async fn user_mapping_needs_an_active_member(pool: PgPool) {
    let w = world(pool).await;
    let (pair, _, _) = w.pair().await;
    let base = format!("/pairs/{pair}/mappings");
    let ada: String =
        sqlx::query_scalar("SELECT id::text FROM users WHERE email = 'ada@example.com'")
            .fetch_one(&w.pool)
            .await
            .unwrap();
    let (s, b) = w
        .post(
            &base,
            json!({"entity": "user", "source_id": "2", "target_id": ada}),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{b}");

    signup(&w.app, "out@example.com", "elsewhere").await;
    let outsider: String =
        sqlx::query_scalar("SELECT id::text FROM users WHERE email = 'out@example.com'")
            .fetch_one(&w.pool)
            .await
            .unwrap();
    for target in [outsider.as_str(), "not-a-uuid"] {
        let (s, b) = w
            .post(
                &base,
                json!({"entity": "user", "source_id": "3", "target_id": target}),
            )
            .await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            b["errors"]["target_id"][0],
            "The selected target id is invalid."
        );
    }
}

#[sqlx::test]
async fn mapping_routes_refuse_other_workspace_pair(pool: PgPool) {
    let w = world(pool).await;
    let (pair, _, _) = w.pair().await;
    let (s, b) = w
        .post(
            &format!("/pairs/{pair}/mappings"),
            json!({"entity": "vendor", "source_id": "1", "target_id": "2"}),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED);
    let mapping = b["data"]["mapping_id"].as_str().unwrap().to_owned();
    let (bob, bob_ws) = signup(&w.app, "bob@example.com", "bobco").await;
    let uri = format!("/v1/workspace/{bob_ws}/integrations/pairs/{pair}/mappings");
    let (s, _) = send(
        &w.app,
        Method::POST,
        &uri,
        Some(json!({"entity": "vendor", "source_id": "1", "target_id": "3"})),
        Some(&bob),
    )
    .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, _) = send(
        &w.app,
        Method::DELETE,
        &format!("{uri}/{mapping}"),
        None,
        Some(&bob),
    )
    .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

// ---------- Zoho Inventory (contracts §12) ----------

const ZOHO_SECRET: &str = "zoho-client-SECRET-123";
const ZOHO_REFRESH: &str = "1000.refresh-TOKEN-456";

fn zoho_blob() -> String {
    json!({"client_secret": ZOHO_SECRET, "refresh_token": ZOHO_REFRESH}).to_string()
}

fn zoho(label: &str) -> Value {
    json!({
        "provider": "zoho_inventory", "label": label,
        "config": {"data_centre": "eu", "organization_id": "10229182", "client_id": "1000.SELF"},
        "secrets": {"oauth_refresh": zoho_blob()},
    })
}

impl World {
    async fn zoho(&self, label: &str) -> String {
        let (s, b) = self.post("/connections", zoho(label)).await;
        assert_eq!(s, StatusCode::CREATED, "{b}");
        b["data"]["connection_id"].as_str().unwrap().to_owned()
    }
}

#[sqlx::test]
async fn zoho_connection_create_masks_secret_and_normalizes_config(pool: PgPool) {
    let w = world(pool).await;
    let id = w.zoho("Zoho").await;
    let (s, b) = w.get(&format!("/connections/{id}")).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    let c = &b["data"];
    assert_eq!(c["provider"], "zoho_inventory");
    assert_eq!(c["secrets"], json!({"oauth_refresh": "********"}));
    assert_eq!(
        c["config"],
        json!({"data_centre": "eu", "organization_id": "10229182", "client_id": "1000.SELF",
               "daily_call_budget": 500})
    );
    let body = b.to_string();
    assert!(
        !body.contains(ZOHO_SECRET) && !body.contains(ZOHO_REFRESH),
        "{body}"
    );
    let sealed: Vec<u8> =
        sqlx::query_scalar("SELECT sealed FROM integration_secrets WHERE name = 'oauth_refresh'")
            .fetch_one(&w.pool)
            .await
            .unwrap();
    assert!(
        !sealed
            .windows(ZOHO_REFRESH.len())
            .any(|x| x == ZOHO_REFRESH.as_bytes())
    );
}

#[sqlx::test]
async fn zoho_config_accepts_supported_dc_and_digit_org_id(pool: PgPool) {
    let w = world(pool).await;
    for (i, dc) in ["com", "eu", "in", "com.au", "ca"].iter().enumerate() {
        let mut body = zoho(&format!("Z{i}"));
        body["config"]["data_centre"] = json!(dc);
        body["config"]["daily_call_budget"] = json!(1000);
        let (s, b) = w.post("/connections", body).await;
        assert_eq!(s, StatusCode::CREATED, "{dc}: {b}");
    }
}

#[sqlx::test]
async fn zoho_config_refuses_jp_cn_sa_and_unknown_keys(pool: PgPool) {
    let w = world(pool).await;
    for dc in ["jp", "com.cn", "sa", "zoho.com", ""] {
        let mut body = zoho("Z");
        body["config"]["data_centre"] = json!(dc);
        let (s, b) = w.post("/connections", body).await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{dc}");
        assert!(b["errors"]["config.data_centre"].is_array(), "{dc}: {b}");
    }
    let mut body = zoho("Z");
    body["config"]["organization_id"] = json!("10229182x");
    body["config"]["client_id"] = json!(42);
    body["config"]["daily_call_budget"] = json!(0);
    body["config"]["base_url"] = json!("https://www.zohoapis.com");
    let (s, b) = w.post("/connections", body).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    let e = &b["errors"];
    for key in [
        "config.organization_id",
        "config.client_id",
        "config.daily_call_budget",
        "config.base_url",
    ] {
        assert!(e[key].is_array(), "{key}: {b}");
    }
    let mut body = zoho("Z");
    body["config"]["organization_id"] = json!("1".repeat(31));
    body["config"]["daily_call_budget"] = json!(100_001);
    let (_, b) = w.post("/connections", body).await;
    assert!(b["errors"]["config.organization_id"].is_array(), "{b}");
    assert!(b["errors"]["config.daily_call_budget"].is_array(), "{b}");
}

#[sqlx::test]
async fn zoho_secret_must_be_json_with_both_fields(pool: PgPool) {
    let w = world(pool).await;
    for bad in [
        json!("just-a-token"),
        json!(json!({"client_secret": ZOHO_SECRET}).to_string()),
        json!(json!({"client_secret": "", "refresh_token": ZOHO_REFRESH}).to_string()),
        json!(json!({"client_secret": 1, "refresh_token": ZOHO_REFRESH}).to_string()),
    ] {
        let mut body = zoho("Z");
        body["secrets"] = json!({"oauth_refresh": bad});
        let (s, b) = w.post("/connections", body).await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{bad}");
        assert_eq!(
            b["errors"]["secrets.oauth_refresh"][0],
            "The secret must be JSON with client_secret and refresh_token.",
            "{bad}"
        );
    }
    // Another provider's secret name is refused.
    let mut body = zoho("Z");
    body["secrets"] = json!({"api_key": SECRET});
    let (s, b) = w.post("/connections", body).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(b["errors"]["secrets.api_key"].is_array(), "{b}");
}

#[sqlx::test]
async fn zoho_data_centre_change_needs_the_secret_again(pool: PgPool) {
    let w = world(pool).await;
    let id = w.zoho("Z").await;
    let path = format!("/connections/{id}");
    let (s, _) = w
        .post(&path, json!({"config": {"daily_call_budget": 800}}))
        .await;
    assert_eq!(s, StatusCode::OK);
    let (s, b) = w
        .post(&path, json!({"config": {"data_centre": "com"}}))
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(b["errors"]["secrets.oauth_refresh"].is_array(), "{b}");
    let (s, b) = w
        .post(
            &path,
            json!({"config": {"data_centre": "com"}, "secrets": {"oauth_refresh": zoho_blob()}}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{b}");
}

#[sqlx::test]
async fn zoho_probe_in_fake_mode_lists_zoho_keys(pool: PgPool) {
    let w = world(pool).await;
    let id = w.zoho("Z").await;
    let (s, b) = w.post(&format!("/connections/{id}/test"), json!({})).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    let keys: Vec<&str> = b["data"]["last_probe"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["key"].as_str().unwrap())
        .collect();
    assert_eq!(
        keys,
        [
            "auth.token",
            "organization.read",
            "purchase_match.read",
            "stock_on_hand.read"
        ]
    );
    assert_eq!(b["data"]["status"], "active");
}

#[sqlx::test]
async fn zoho_live_probe_without_secret_is_auth_without_network(pool: PgPool) {
    let st = state(pool.clone(), Mailer::capture().0);
    let app = build_app(st.clone());
    let (owner, ws) = signup(&app, "ada@example.com", "acme").await;
    let base = format!("/v1/workspace/{ws}/integrations/connections");
    let mut body = zoho("Z");
    body["secrets"] = json!({});
    let (s, b) = send(&app, Method::POST, &base, Some(body), Some(&owner)).await;
    assert_eq!(s, StatusCode::CREATED, "{b}");
    let id = b["data"]["connection_id"].as_str().unwrap().to_owned();
    let (s, b) = send(
        &app,
        Method::POST,
        &format!("{base}/{id}/test"),
        None,
        Some(&owner),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    let checks = b["data"]["last_probe"].as_array().unwrap();
    assert_eq!(checks.len(), 4, "{b}");
    assert!(
        checks
            .iter()
            .all(|c| c["ok"] == false && c["error_class"] == "auth"),
        "{b}"
    );
    assert_eq!(b["data"]["status"], "unauthorized");
}

#[sqlx::test]
async fn zoho_connection_routes_refuse_other_workspace(pool: PgPool) {
    let w = world(pool).await;
    let id = w.zoho("Z").await;
    let (bob, bob_ws) = signup(&w.app, "bob@example.com", "bobco").await;
    for (method, path) in [
        (Method::GET, format!("/connections/{id}")),
        (Method::POST, format!("/connections/{id}")),
        (Method::POST, format!("/connections/{id}/test")),
        (Method::POST, format!("/connections/{id}/disconnect")),
    ] {
        let (s, _) = send(
            &w.app,
            method.clone(),
            &format!("/v1/workspace/{bob_ws}/integrations{path}"),
            Some(json!({})),
            Some(&bob),
        )
        .await;
        assert_eq!(s, StatusCode::NOT_FOUND, "{method} {path}");
    }
}

// ---------- ERPNext (contracts §13) ----------

const ERP_SECRET: &str = "erpnext-api-SECRET-789";

fn erpnext(label: &str) -> Value {
    json!({
        "provider": "erpnext", "label": label,
        "config": {"base_url": "https://erp.example.com/", "api_key": "1a2b3c4d5e6f7a8",
                   "company": "Acme Ltd"},
        "secrets": {"api_secret": ERP_SECRET},
    })
}

impl World {
    async fn erpnext(&self, label: &str) -> String {
        let (s, b) = self.post("/connections", erpnext(label)).await;
        assert_eq!(s, StatusCode::CREATED, "{b}");
        b["data"]["connection_id"].as_str().unwrap().to_owned()
    }
}

#[sqlx::test]
async fn erpnext_secret_sealed_as_api_secret_and_masked(pool: PgPool) {
    let w = world(pool).await;
    let id = w.erpnext("ERP").await;
    let (s, b) = w.get(&format!("/connections/{id}")).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    let c = &b["data"];
    assert_eq!(c["provider"], "erpnext");
    assert_eq!(c["secrets"], json!({"api_secret": "********"}));
    assert_eq!(
        c["config"],
        json!({"base_url": "https://erp.example.com", "api_key": "1a2b3c4d5e6f7a8",
               "company": "Acme Ltd", "page_size": 100})
    );
    assert!(!b.to_string().contains(ERP_SECRET), "{b}");
    let sealed: Vec<u8> =
        sqlx::query_scalar("SELECT sealed FROM integration_secrets WHERE name = 'api_secret'")
            .fetch_one(&w.pool)
            .await
            .unwrap();
    assert!(
        !sealed
            .windows(ERP_SECRET.len())
            .any(|x| x == ERP_SECRET.as_bytes())
    );
}

#[sqlx::test]
async fn erpnext_config_accepts_https_site_and_company(pool: PgPool) {
    let w = world(pool).await;
    for (i, (url, size)) in [
        ("https://erp.example.com", json!(1)),
        ("https://acme.frappe.cloud:8443", json!(500)),
        ("https://8.8.8.8", Value::Null),
    ]
    .into_iter()
    .enumerate()
    {
        let mut body = erpnext(&format!("E{i}"));
        body["config"]["base_url"] = json!(url);
        body["config"]["page_size"] = size;
        let (s, b) = w.post("/connections", body).await;
        assert_eq!(s, StatusCode::CREATED, "{url}: {b}");
    }
}

#[sqlx::test]
async fn erpnext_config_refuses_http_path_userinfo_and_unknown_keys(pool: PgPool) {
    let w = world(pool).await;
    for url in [
        "http://erp.example.com",
        "https://erp.example.com/app",
        "https://u:p@erp.example.com",
        "https://erp.example.com/?x=1",
        "https://localhost:8080",
        "https://10.0.0.5",
    ] {
        let mut body = erpnext("E");
        body["config"]["base_url"] = json!(url);
        let (s, b) = w.post("/connections", body).await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{url}");
        assert!(b["errors"]["config.base_url"].is_array(), "{url}: {b}");
    }
    let mut body = erpnext("E");
    body["config"]["api_key"] = json!("k".repeat(65));
    body["config"]["company"] = json!(7);
    body["config"]["page_size"] = json!(501);
    body["config"]["data_centre"] = json!("eu");
    let (s, b) = w.post("/connections", body).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    for key in [
        "config.api_key",
        "config.company",
        "config.page_size",
        "config.data_centre",
    ] {
        assert!(b["errors"][key].is_array(), "{key}: {b}");
    }
    let mut body = erpnext("E");
    body["config"]["company"] = json!("c".repeat(141));
    body["config"]["page_size"] = json!(0);
    let (_, b) = w.post("/connections", body).await;
    assert!(b["errors"]["config.company"].is_array(), "{b}");
    assert!(b["errors"]["config.page_size"].is_array(), "{b}");
    let mut body = erpnext("E");
    body["secrets"] = json!({"api_key": SECRET});
    let (s, b) = w.post("/connections", body).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(b["errors"]["secrets.api_key"].is_array(), "{b}");
}

#[sqlx::test]
async fn erpnext_base_url_change_needs_the_secret_again(pool: PgPool) {
    let w = world(pool).await;
    let id = w.erpnext("E").await;
    let path = format!("/connections/{id}");
    let (s, _) = w.post(&path, json!({"config": {"page_size": 50}})).await;
    assert_eq!(s, StatusCode::OK);
    let (s, b) = w
        .post(
            &path,
            json!({"config": {"base_url": "https://other.example.com"}}),
        )
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(b["errors"]["secrets.api_secret"].is_array(), "{b}");
}

#[sqlx::test]
async fn erpnext_probe_in_fake_mode_lists_erpnext_keys(pool: PgPool) {
    let w = world(pool).await;
    let id = w.erpnext("E").await;
    let (s, b) = w.post(&format!("/connections/{id}/test"), json!({})).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    let keys: Vec<&str> = b["data"]["last_probe"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["key"].as_str().unwrap())
        .collect();
    assert_eq!(
        keys,
        [
            "site.read",
            "purchase_match.read",
            "purchase_request.list",
            "purchase_request.read",
            "source_controls.read"
        ]
    );
    assert_eq!(b["data"]["status"], "active");
}

#[sqlx::test]
async fn erpnext_live_probe_without_secret_is_auth_without_network(pool: PgPool) {
    let st = state(pool.clone(), Mailer::capture().0);
    let app = build_app(st.clone());
    let (owner, ws) = signup(&app, "ada@example.com", "acme").await;
    let base = format!("/v1/workspace/{ws}/integrations/connections");
    let mut body = erpnext("E");
    body["secrets"] = json!({});
    let (s, b) = send(&app, Method::POST, &base, Some(body), Some(&owner)).await;
    assert_eq!(s, StatusCode::CREATED, "{b}");
    let id = b["data"]["connection_id"].as_str().unwrap().to_owned();
    let (s, b) = send(
        &app,
        Method::POST,
        &format!("{base}/{id}/test"),
        None,
        Some(&owner),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    let checks = b["data"]["last_probe"].as_array().unwrap();
    assert_eq!(checks.len(), 5, "{b}");
    assert!(
        checks
            .iter()
            .all(|c| c["ok"] == false && c["error_class"] == "auth"),
        "{b}"
    );
    assert_eq!(b["data"]["status"], "unauthorized");
}

#[sqlx::test]
async fn erpnext_connection_routes_refuse_other_workspace(pool: PgPool) {
    let w = world(pool).await;
    let id = w.erpnext("E").await;
    let (bob, bob_ws) = signup(&w.app, "bob@example.com", "bobco").await;
    for (method, path) in [
        (Method::GET, format!("/connections/{id}")),
        (Method::POST, format!("/connections/{id}")),
        (Method::POST, format!("/connections/{id}/test")),
        (Method::POST, format!("/connections/{id}/disconnect")),
    ] {
        let (s, _) = send(
            &w.app,
            method.clone(),
            &format!("/v1/workspace/{bob_ws}/integrations{path}"),
            Some(json!({})),
            Some(&bob),
        )
        .await;
        assert_eq!(s, StatusCode::NOT_FOUND, "{method} {path}");
    }
}

#[sqlx::test]
async fn wf01_pair_accepts_erpnext_source_only_for_wf01(pool: PgPool) {
    let w = world(pool).await;
    let e = w.erpnext("E").await;
    let n = w.netsuite("N").await;
    let (s, b) = w
        .post(
            "/pairs",
            json!({"workflow_key": "wf01_purchase",
                   "source_connection_id": e, "target_connection_id": n}),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{b}");
    let (s, b) = w
        .post(
            "/pairs",
            json!({"workflow_key": "wf05_report",
                   "source_connection_id": e, "target_connection_id": n}),
        )
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert!(b["errors"]["source_connection_id"].is_array(), "{b}");
    // ERPNext is a WF-01 target too (EW6), not a WF-05 one.
    let o = w.odoo("O").await;
    let (s, b) = w
        .post(
            "/pairs",
            json!({"source_connection_id": o, "target_connection_id": e}),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{b}");
    let (s, b) = w
        .post(
            "/pairs",
            json!({"workflow_key": "wf05_report",
                   "source_connection_id": o, "target_connection_id": e}),
        )
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
}

// N2 (contracts §15.5): Sayla Office takes either WF-01 side; never both, never other workflows.
// ---------- Zoho single-system pairs (contracts §12.8) ----------

#[sqlx::test]
async fn zoho_pair_has_its_source_as_target_and_activates(pool: PgPool) {
    let w = world(pool).await;
    let z = w.zoho("Z").await;
    let (s, b) = w
        .post(
            "/pairs",
            json!({"workflow_key": "wf02_match", "source_connection_id": z}),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{b}");
    let pair = b["data"]["pair_id"].as_str().unwrap().to_owned();
    let (_, b) = w.get(&format!("/pairs/{pair}")).await;
    assert_eq!(b["data"]["source_connection_id"], z.as_str());
    assert_eq!(b["data"]["target_connection_id"], z.as_str());
    assert_eq!(b["data"]["config"]["triad_owner"], "zoho_inventory");
    w.activate_conn(&z).await;
    let (s, b) = w.post(&format!("/pairs/{pair}/activate"), json!({})).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["data"]["status"], "active");
    // the same id as target is fine; a second pair for it is a duplicate
    let (s, b) = w
        .post(
            "/pairs",
            json!({"workflow_key": "wf02_match", "source_connection_id": z, "target_connection_id": z}),
        )
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert!(b["errors"]["source_connection_id"].is_array(), "{b}");
    // ZW4: the same connection also runs the shipped-not-invoiced report.
    let (s, b) = w
        .post(
            "/pairs",
            json!({"workflow_key": "wf05_report", "source_connection_id": z}),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{b}");
    // ZW6 replenishment, ZW8 order workflows, ZW9 dispatch.
    for key in ["wf06_replenish", "wf07_custom", "wf08_dispatch"] {
        let (s, b) = w
            .post(
                "/pairs",
                json!({"workflow_key": key, "source_connection_id": z}),
            )
            .await;
        assert_eq!(s, StatusCode::CREATED, "{key}: {b}");
    }
}

#[sqlx::test]
async fn zoho_pair_refuses_other_target_workflow_and_owner(pool: PgPool) {
    let w = world(pool).await;
    let z = w.zoho("Z").await;
    let n = w.netsuite("N").await;
    let o = w.odoo("O").await;
    let cases = [
        (
            json!({"workflow_key": "wf02_match", "source_connection_id": z, "target_connection_id": n}),
            "target_connection_id",
            "A Zoho Inventory workflow has no target connection.",
        ),
        (
            json!({"workflow_key": "wf01_purchase", "source_connection_id": z}),
            "workflow_key",
            "Zoho Inventory supports PO matching, reports, replenishment, order workflows and dispatch only.",
        ),
        (
            json!({"workflow_key": "wf02_match", "source_connection_id": z,
                   "config": {"triad_owner": "odoo"}}),
            "config.triad_owner",
            "The triad owner must match the source connection's system.",
        ),
        (
            json!({"workflow_key": "wf02_match", "source_connection_id": o, "target_connection_id": n,
                   "config": {"triad_owner": "zoho_inventory"}}),
            "config.triad_owner",
            "The triad owner must match the source connection's system.",
        ),
    ];
    for (body, field, message) in cases {
        let (s, b) = w.post("/pairs", body.clone()).await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{body}: {b}");
        assert_eq!(b["errors"][field][0], message, "{body}: {b}");
    }
    // An Odoo pair still needs its NetSuite target.
    let (s, b) = w
        .post(
            "/pairs",
            json!({"workflow_key": "wf02_match", "source_connection_id": o}),
        )
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(b["errors"]["target_connection_id"].is_array(), "{b}");
}

#[sqlx::test]
async fn zoho_pair_of_other_workspace_is_refused(pool: PgPool) {
    let w = world(pool).await;
    let z = w.zoho("Z").await;
    let (bob, bob_ws) = signup(&w.app, "bob@example.com", "bobco").await;
    let (s, b) = send(
        &w.app,
        Method::POST,
        &format!("/v1/workspace/{bob_ws}/integrations/pairs"),
        Some(json!({"workflow_key": "wf02_match", "source_connection_id": z})),
        Some(&bob),
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert!(b["errors"]["source_connection_id"].is_array(), "{b}");
}

// ZW5 (contracts §12.10) / ZW7 (§12.11): WF-04 and WF-01 take a Zoho Inventory target; other
// two-system workflows keep NetSuite; another workspace's Zoho connection is refused.
#[sqlx::test]
async fn wf04_pair_takes_zoho_target_only_for_stock(pool: PgPool) {
    let w = world(pool).await;
    let o = w.odoo("O").await;
    let z = w.zoho("Z").await;
    let (s, b) = w
        .post(
            "/pairs",
            json!({"workflow_key": "wf01_purchase", "source_connection_id": o, "target_connection_id": z}),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{b}");
    let (s, b) = w
        .post(
            "/pairs",
            json!({"workflow_key": "wf04_stock", "source_connection_id": o, "target_connection_id": z}),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{b}");
    let pair = b["data"]["pair_id"].as_str().unwrap().to_owned();
    let (_, b) = w.get(&format!("/pairs/{pair}")).await;
    assert_eq!(b["data"]["target_connection_id"], z.as_str());
    let (s, b) = w
        .post(
            "/pairs",
            json!({"workflow_key": "wf05_report", "source_connection_id": o, "target_connection_id": z}),
        )
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert_eq!(
        b["errors"]["target_connection_id"][0],
        "The selected target connection id is invalid."
    );
    let (bob, bob_ws) = signup(&w.app, "bob@example.com", "bobco").await;
    let bob_odoo = send(
        &w.app,
        Method::POST,
        &format!("/v1/workspace/{bob_ws}/integrations/connections"),
        Some(odoo("BO")),
        Some(&bob),
    )
    .await
    .1["data"]["connection_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let (s, b) = send(
        &w.app,
        Method::POST,
        &format!("/v1/workspace/{bob_ws}/integrations/pairs"),
        Some(
            json!({"workflow_key": "wf04_stock", "source_connection_id": bob_odoo,
                    "target_connection_id": z}),
        ),
        Some(&bob),
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert!(b["errors"]["target_connection_id"].is_array(), "{b}");
}

// N2/N3 (contracts §15.5, §15.8): Sayla Office takes either WF-01 or WF-04 side; never both,
// never other workflows.
#[sqlx::test]
async fn wf01_and_wf04_pairs_take_sayla_office_on_either_side(pool: PgPool) {
    let w = world(pool).await;
    let o = w.odoo("O").await;
    let n = w.netsuite("N").await;
    let (s, b) = w
        .post(
            "/connections",
            json!({"provider": "office", "label": "Office", "config": {}}),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{b}");
    let office = b["data"]["connection_id"].as_str().unwrap().to_owned();
    for (src, tgt) in [(&o, &office), (&office, &n)] {
        let (s, b) = w
            .post(
                "/pairs",
                json!({"source_connection_id": src, "target_connection_id": tgt}),
            )
            .await;
        assert_eq!(s, StatusCode::CREATED, "{src} → {tgt}: {b}");
    }
    let (s, b) = w
        .post(
            "/pairs",
            json!({"source_connection_id": office, "target_connection_id": n,
                   "workflow_key": "wf04_stock"}),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "wf04 Office → NetSuite: {b}");
    let (s, b) = w
        .post(
            "/pairs",
            json!({"source_connection_id": office, "target_connection_id": office}),
        )
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert_eq!(
        b["errors"]["target_connection_id"][0],
        "The target connection must differ from the source."
    );
    let (s, b) = w
        .post(
            "/pairs",
            json!({"source_connection_id": office, "target_connection_id": n,
                   "workflow_key": "wf02_match"}),
        )
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert_eq!(
        b["errors"]["source_connection_id"][0],
        "The selected source connection id is invalid."
    );
}

// N5 (contracts §15.9): an Office-only WF-06 pair has its source as target; never another one.
#[sqlx::test]
async fn wf06_pair_with_sayla_office_alone(pool: PgPool) {
    let w = world(pool).await;
    let n = w.netsuite("N").await;
    let (s, b) = w
        .post(
            "/connections",
            json!({"provider": "office", "label": "Office", "config": {}}),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{b}");
    let office = b["data"]["connection_id"].as_str().unwrap().to_owned();
    let (s, b) = w
        .post(
            "/pairs",
            json!({"source_connection_id": office, "target_connection_id": n,
                   "workflow_key": "wf06_replenish"}),
        )
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert_eq!(
        b["errors"]["target_connection_id"][0],
        "A Sayla Office-only pair has no other target connection."
    );
    let (s, b) = w
        .post(
            "/pairs",
            json!({"source_connection_id": office, "workflow_key": "wf06_replenish"}),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{b}");
    let pair = b["data"]["pair_id"].as_str().unwrap().to_owned();
    let (_, b) = w.get(&format!("/pairs/{pair}")).await;
    assert_eq!(b["data"]["target_connection_id"], office.as_str());
    // §15.10: an Office-only report pair too.
    let (s, b) = w
        .post(
            "/pairs",
            json!({"source_connection_id": office, "workflow_key": "wf05_report"}),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{b}");
    let pair = b["data"]["pair_id"].as_str().unwrap().to_owned();
    let (_, b) = w.get(&format!("/pairs/{pair}")).await;
    assert_eq!(b["data"]["target_connection_id"], office.as_str());
}
