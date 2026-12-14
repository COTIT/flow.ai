//! Exercise the real router, cookie binding, code exchange and family revocation.
use crate::common;
use axum::{
    Router,
    http::{HeaderMap, Method, StatusCode},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use common::{PASSWORD, send_full, signup, state};
use sayla_360_api::{build_app, mail::Mailer};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::PgPool;

const OFFICE: &str = "https://office.genesy.app";
const FLOW: &str = "https://flow.genesy.app";
const FIELD: &str = "https://app.ruahaenergy.com";
const VERIFIER: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn binding(headers: HeaderMap, bytes: &[u8]) -> (String, String) {
    let cookie = headers["set-cookie"].to_str().unwrap();
    for attr in [
        "__Host-sayla-",
        "Path=/",
        "HttpOnly",
        "Secure",
        "SameSite=Lax",
        "Max-Age=",
    ] {
        assert!(cookie.contains(attr));
    }
    assert!(!cookie.contains("Domain="));
    let pair = cookie.split(';').next().unwrap();
    let body: Value = serde_json::from_slice(bytes).unwrap();
    let handle = body["data"]["access_token"].as_str().unwrap();
    assert!(handle.starts_with("browser."));
    assert!(!body.to_string().contains(pair.split_once('=').unwrap().1));
    (handle.to_owned(), pair.to_owned())
}

async fn code(app: &Router, office: &(String, String), client: &str, workspace: &str) -> Value {
    let body = json!({"client":client,"challenge":URL_SAFE_NO_PAD.encode(Sha256::digest(VERIFIER)),"workspace_id":workspace});
    let (status, _, bytes) = send_full(
        app,
        Method::POST,
        "/v1/browser/authorize",
        Some(body),
        Some(&office.0),
        &[("origin", OFFICE), ("cookie", &office.1)],
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{bytes:?}");
    let data: Value = serde_json::from_slice(&bytes).unwrap();
    json!({"client":client,"code":data["data"]["code"],"verifier":VERIFIER})
}

#[sqlx::test]
async fn staff_sso_rejects_replay_and_revokes_one_family(pool: PgPool) {
    let mut config = state(pool.clone(), Mailer::capture().0);
    config.frontend_url = OFFICE.into();
    let app = build_app(config);
    let email = "sso@example.org";
    let (independent, ws) = signup(&app, email, "login-family").await;
    let body = json!({"email":email,"password":PASSWORD});
    let login = |origin| {
        send_full(
            &app,
            Method::POST,
            "/v1/login",
            Some(body.clone()),
            None,
            origin,
        )
    };
    assert_eq!(
        login(&[("origin", "https://example.org"), ("x-sayla-browser", "1")])
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    let (status, h, b) = login(&[("origin", OFFICE), ("x-sayla-browser", "1")]).await;
    assert_eq!(status, StatusCode::OK);
    let office = binding(h, &b);
    let me = "/v1/me/workspaces";
    for (handle, cookie) in [(None, office.1.as_str()), (Some(office.0.as_str()), "")] {
        assert_eq!(
            send_full(&app, Method::GET, me, None, handle, &[("cookie", cookie)])
                .await
                .0,
            StatusCode::UNAUTHORIZED
        );
    }
    let mut children = vec![];
    let uri = "/v1/browser/exchange";
    for (client, origin) in [("flow", FLOW), ("field", FIELD)] {
        let payload = code(&app, &office, client, &ws).await;
        let mut bad = payload.clone();
        bad["verifier"] = json!("a".repeat(64));
        for (data, site) in [(&bad, origin), (&payload, OFFICE)] {
            assert_eq!(
                send_full(
                    &app,
                    Method::POST,
                    uri,
                    Some(data.clone()),
                    None,
                    &[("origin", site)]
                )
                .await
                .0,
                StatusCode::FORBIDDEN
            );
        }
        let (status, h, b) = send_full(
            &app,
            Method::POST,
            uri,
            Some(payload.clone()),
            None,
            &[("origin", origin)],
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{b:?}");
        let child = binding(h, &b);
        assert_eq!(
            send_full(
                &app,
                Method::GET,
                me,
                None,
                Some(&child.0),
                &[("cookie", &child.1)]
            )
            .await
            .0,
            StatusCode::OK
        );
        children.push(child);
        assert_eq!(
            send_full(
                &app,
                Method::POST,
                uri,
                Some(payload),
                None,
                &[("origin", origin)]
            )
            .await
            .0,
            StatusCode::FORBIDDEN
        );
    }
    let old = code(&app, &office, "flow", &ws).await;
    sqlx::query("UPDATE browser_codes SET expires_at=now()")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        send_full(
            &app,
            Method::POST,
            uri,
            Some(old),
            None,
            &[("origin", FLOW)]
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    let child = &children[0];
    assert_eq!(
        send_full(
            &app,
            Method::POST,
            "/v1/logout",
            None,
            Some(&child.0),
            &[("cookie", &child.1)]
        )
        .await
        .0,
        StatusCode::OK
    );
    children.push(office);
    for (handle, cookie) in children {
        assert_eq!(
            send_full(
                &app,
                Method::GET,
                me,
                None,
                Some(&handle),
                &[("cookie", &cookie)]
            )
            .await
            .0,
            StatusCode::UNAUTHORIZED
        );
    }
    assert_eq!(
        send_full(&app, Method::GET, me, None, Some(&independent), &[])
            .await
            .0,
        StatusCode::OK
    );
}
