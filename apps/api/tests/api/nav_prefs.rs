//! /v1/workspace/{workspace}/me/nav: the caller's sidebar pins and recent pages.

use crate::common;

use axum::{
    Router,
    http::{Method, StatusCode},
};
use common::{app, join_workspace, send, signup};
use serde_json::{Value, json};
use sqlx::PgPool;

async fn get(app: &Router, ws: &str, token: &str) -> (StatusCode, Value) {
    let uri = format!("/v1/workspace/{ws}/me/nav");
    send(app, Method::GET, &uri, None, Some(token)).await
}

async fn pin(app: &Router, ws: &str, token: &str, pins: Value) -> (StatusCode, Value) {
    let uri = format!("/v1/workspace/{ws}/me/nav/pins");
    send(
        app,
        Method::PUT,
        &uri,
        Some(json!({ "pins": pins })),
        Some(token),
    )
    .await
}

async fn visit(app: &Router, ws: &str, token: &str, href: &str) -> (StatusCode, Value) {
    let uri = format!("/v1/workspace/{ws}/me/nav/visits");
    send(
        app,
        Method::POST,
        &uri,
        Some(json!({ "href": href })),
        Some(token),
    )
    .await
}

#[sqlx::test]
async fn no_row_reads_as_empty_lists(pool: PgPool) {
    let app = app(pool);
    let (token, ws) = signup(&app, "ada@example.com", "acme").await;

    let (status, res) = get(&app, &ws, &token).await;

    assert_eq!(status, StatusCode::OK, "{res}");
    assert_eq!(res["data"], json!({ "pins": [], "recent": [] }));
}

#[sqlx::test]
async fn pins_are_saved_in_order_and_replaced(pool: PgPool) {
    let app = app(pool);
    let (token, ws) = signup(&app, "ada@example.com", "acme").await;

    let (status, res) = pin(&app, &ws, &token, json!(["/orders", "/stock/levels"])).await;
    assert_eq!(status, StatusCode::OK, "{res}");
    assert_eq!(res["data"]["pins"], json!(["/orders", "/stock/levels"]));

    pin(&app, &ws, &token, json!(["/invoices"])).await;
    let (_, res) = get(&app, &ws, &token).await;
    assert_eq!(res["data"], json!({ "pins": ["/invoices"], "recent": [] }));

    let (status, res) = pin(&app, &ws, &token, json!([])).await;
    assert_eq!(status, StatusCode::OK, "{res}");
    assert_eq!(res["data"]["pins"], json!([]));
}

#[sqlx::test]
async fn four_pins_are_refused(pool: PgPool) {
    let app = app(pool);
    let (token, ws) = signup(&app, "ada@example.com", "acme").await;

    let (status, res) = pin(&app, &ws, &token, json!(["/a", "/b", "/c", "/d"])).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{res}");
    assert!(res["errors"]["pins"].is_array(), "{res}");
}

#[sqlx::test]
async fn duplicate_pins_are_refused(pool: PgPool) {
    let app = app(pool);
    let (token, ws) = signup(&app, "ada@example.com", "acme").await;

    let (status, res) = pin(&app, &ws, &token, json!(["/orders", "/orders"])).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{res}");
    assert!(res["errors"]["pins.1"].is_array(), "{res}");
}

#[sqlx::test]
async fn bad_hrefs_are_refused(pool: PgPool) {
    let app = app(pool);
    let (token, ws) = signup(&app, "ada@example.com", "acme").await;
    let long = format!("/{}", "a".repeat(81));

    for bad in [
        json!("orders"),
        json!("https://evil.example/x"),
        json!("/Orders"),
        json!("/orders?x=1"),
        json!("//evil"),
        json!(long),
        json!(""),
        json!(7),
    ] {
        let (status, res) = pin(&app, &ws, &token, json!([bad.clone()])).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{bad}: {res}");
        let (status, res) = visit(&app, &ws, &token, bad.as_str().unwrap_or("7")).await;
        if bad.is_string() {
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{bad}: {res}");
            assert!(res["errors"]["href"].is_array(), "{res}");
        }
    }
    let (status, res) = pin(&app, &ws, &token, json!("/orders")).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{res}");
    // Longest allowed: slash + 80.
    let max = format!("/{}", "a".repeat(80));
    let (status, res) = visit(&app, &ws, &token, &max).await;
    assert_eq!(status, StatusCode::OK, "{res}");
}

#[sqlx::test]
async fn visits_put_newest_first_dedupe_and_keep_eight(pool: PgPool) {
    let app = app(pool);
    let (token, ws) = signup(&app, "ada@example.com", "acme").await;
    pin(&app, &ws, &token, json!(["/orders"])).await;

    let (status, res) = visit(&app, &ws, &token, "/p/1").await;
    assert_eq!(status, StatusCode::OK, "{res}");
    assert_eq!(
        res["data"],
        json!({ "pins": ["/orders"], "recent": ["/p/1"] })
    );

    for i in 2..=9 {
        visit(&app, &ws, &token, &format!("/p/{i}")).await;
    }
    let (_, res) = visit(&app, &ws, &token, "/p/5").await;

    assert_eq!(
        res["data"]["recent"],
        json!([
            "/p/5", "/p/9", "/p/8", "/p/7", "/p/6", "/p/4", "/p/3", "/p/2"
        ])
    );
    let (_, res) = get(&app, &ws, &token).await;
    assert_eq!(res["data"]["recent"].as_array().unwrap().len(), 8);
    assert_eq!(res["data"]["pins"], json!(["/orders"]));
}

#[sqlx::test]
async fn other_workspace_is_refused(pool: PgPool) {
    let app = app(pool);
    let (ada, _) = signup(&app, "ada@example.com", "acme").await;
    let (_, other) = signup(&app, "bob@example.com", "globex").await;

    assert_eq!(get(&app, &other, &ada).await.0, StatusCode::NOT_FOUND);
    assert_eq!(
        pin(&app, &other, &ada, json!(["/orders"])).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        visit(&app, &other, &ada, "/orders").await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(get(&app, "not-a-uuid", &ada).await.0, StatusCode::NOT_FOUND);
}

#[sqlx::test]
async fn prefs_are_per_user_and_per_workspace(pool: PgPool) {
    let app = app(pool.clone());
    let (ada, ws) = signup(&app, "ada@example.com", "acme").await;
    let (bob, bob_ws) = signup(&app, "bob@example.com", "globex").await;
    join_workspace(&pool, &ws, "bob@example.com").await;

    pin(&app, &ws, &ada, json!(["/orders"])).await;
    visit(&app, &ws, &ada, "/invoices").await;

    // A plain member, no extra rights, sees only their own (empty) prefs.
    let (status, res) = get(&app, &ws, &bob).await;
    assert_eq!(status, StatusCode::OK, "{res}");
    assert_eq!(res["data"], json!({ "pins": [], "recent": [] }));

    pin(&app, &ws, &bob, json!(["/stock"])).await;
    let (_, res) = get(&app, &ws, &ada).await;
    assert_eq!(
        res["data"],
        json!({ "pins": ["/orders"], "recent": ["/invoices"] })
    );

    // Same user, other workspace: separate prefs.
    let (_, res) = get(&app, &bob_ws, &bob).await;
    assert_eq!(res["data"], json!({ "pins": [], "recent": [] }));
}

#[sqlx::test]
async fn token_is_required(pool: PgPool) {
    let app = app(pool);
    let (_, ws) = signup(&app, "ada@example.com", "acme").await;

    let uri = format!("/v1/workspace/{ws}/me/nav");
    let (status, _) = send(&app, Method::GET, &uri, None, None).await;

    assert_eq!(status, StatusCode::UNAUTHORIZED);
}
