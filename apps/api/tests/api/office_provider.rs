//! Sayla Office native provider, N1 (contracts §15.1-§15.4): the `office` connection, its probe,
//! and the permission port checked inside the caller's transaction.

use crate::common;

use axum::http::{Method, StatusCode};
use common::{app, member_with, send, signup};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;
use verzo_360_api::{
    integrations::capability::{OFFICE_CAPABILITIES, keys_of},
    permission_port::{Actor, PortError, require},
};

fn office(label: &str) -> Value {
    json!({"provider": "office", "label": label, "config": {}})
}

async fn user(pool: &PgPool, email: &str) -> Uuid {
    sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(email)
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test]
async fn office_connection_has_no_config_or_secret_and_is_one_per_workspace(pool: PgPool) {
    let app = app(pool.clone());
    let (ada, ws) = signup(&app, "ada@example.com", "acme").await;
    let base = format!("/v1/workspace/{ws}/integrations/connections");
    let (s, b) = send(
        &app,
        Method::POST,
        &base,
        Some(office("Sayla Office")),
        Some(&ada),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED, "{b}");
    let id = b["data"]["connection_id"].as_str().unwrap().to_owned();
    let (_, b) = send(&app, Method::GET, &format!("{base}/{id}"), None, Some(&ada)).await;
    assert_eq!(b["data"]["provider"], "office");
    assert_eq!(b["data"]["config"], json!({}));
    assert_eq!(b["data"]["secrets"], json!({}));

    let (s, b) = send(
        &app,
        Method::POST,
        &base,
        Some(office("Second")),
        Some(&ada),
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        b["errors"]["provider"][0],
        "This workspace already has its Sayla Office connection."
    );

    let mut body = office("X");
    body["secrets"] = json!({"api_key": "k"});
    body["config"] = json!({"base_url": "https://x.example.com"});
    let (s, b) = send(&app, Method::POST, &base, Some(body), Some(&ada)).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(b["errors"]["secrets.api_key"].is_array(), "{b}");
    assert!(b["errors"]["config.base_url"].is_array(), "{b}");

    // Another workspace gets its own, and can't see Ada's.
    let (bob, bob_ws) = signup(&app, "bob@example.com", "bobco").await;
    let other = format!("/v1/workspace/{bob_ws}/integrations/connections");
    let (s, _) = send(
        &app,
        Method::GET,
        &format!("{other}/{id}"),
        None,
        Some(&bob),
    )
    .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, b) = send(
        &app,
        Method::POST,
        &other,
        Some(office("Sayla Office")),
        Some(&bob),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED, "{b}");
}

#[sqlx::test]
async fn office_probe_passes_with_office_keys(pool: PgPool) {
    let app = app(pool.clone());
    let (ada, ws) = signup(&app, "ada@example.com", "acme").await;
    let base = format!("/v1/workspace/{ws}/integrations/connections");
    let (_, b) = send(
        &app,
        Method::POST,
        &base,
        Some(office("Sayla Office")),
        Some(&ada),
    )
    .await;
    let id = b["data"]["connection_id"].as_str().unwrap().to_owned();
    let (s, b) = send(
        &app,
        Method::POST,
        &format!("{base}/{id}/test"),
        Some(json!({})),
        Some(&ada),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["data"]["status"], "active", "{b}");
    let keys: Vec<&str> = b["data"]["last_probe"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["key"].as_str().unwrap())
        .collect();
    assert_eq!(keys, OFFICE_CAPABILITIES);
    assert_eq!(keys_of("office"), OFFICE_CAPABILITIES);
    assert_eq!(
        keys,
        [
            "purchase_request.list",
            "purchase_order.find_by_external_id",
            "purchase_order.create"
        ]
    );
}

#[sqlx::test]
async fn permission_port_checks_member_and_grant_inside_the_transaction(pool: PgPool) {
    let app = app(pool.clone());
    let (_, ws) = signup(&app, "ada@example.com", "acme").await;
    member_with(
        &app,
        &pool,
        &ws,
        "bob@example.com",
        &["purchaseorder.create"],
    )
    .await;
    member_with(&app, &pool, &ws, "carl@example.com", &["purchaseorder.get"]).await;
    let (_, other_ws) = signup(&app, "dora@example.com", "dorco").await;
    let ws: Uuid = ws.parse().unwrap();
    let other_ws: Uuid = other_ws.parse().unwrap();
    let act = |user_id| Actor {
        user_id,
        execution_id: None,
    };
    let (ada, bob, carl, dora) = (
        user(&pool, "ada@example.com").await,
        user(&pool, "bob@example.com").await,
        user(&pool, "carl@example.com").await,
        user(&pool, "dora@example.com").await,
    );
    let mut tx = pool.begin().await.unwrap();
    let p = "purchaseorder.create";
    assert_eq!(require(&mut tx, ws, &act(ada), p).await, Ok(()), "owner");
    assert_eq!(require(&mut tx, ws, &act(bob), p).await, Ok(()), "granted");
    assert_eq!(
        require(&mut tx, ws, &act(carl), p).await,
        Err(PortError::Forbidden),
        "other grant"
    );
    assert_eq!(
        require(&mut tx, ws, &act(dora), p).await,
        Err(PortError::Forbidden),
        "not a member"
    );
    assert_eq!(
        require(&mut tx, other_ws, &act(bob), p).await,
        Err(PortError::Forbidden),
        "other workspace"
    );
    // A revoke inside the same transaction is seen at once.
    sqlx::query(
        "UPDATE workspace_members SET active = false WHERE workspace_id = $1 AND user_id = $2",
    )
    .bind(ws)
    .bind(bob)
    .execute(&mut *tx)
    .await
    .unwrap();
    assert_eq!(
        require(&mut tx, ws, &act(bob), p).await,
        Err(PortError::Forbidden),
        "deactivated in this transaction"
    );
}
