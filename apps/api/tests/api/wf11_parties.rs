//! WF-11 Y2 parties over HTTP (contracts §16.5, §16.11, §16.13): SQL-only suggestions, a person
//! confirms, one confirmed party per record, workspace boundary.

use axum::{
    Router,
    http::{Method, StatusCode},
};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;
use verzo_360_api::integrations::parties::scan;

use crate::common::{app, member_with, send, send_raw, signup};

pub struct W {
    pub app: Router,
    pub pool: PgPool,
    pub ws: String,
    pub owner: String,
    pub viewer: String,
    pub rita: String,
    /// Odoo entity, NetSuite entity.
    pub a: Uuid,
    pub b: Uuid,
}

impl W {
    fn uri(&self, p: &str) -> String {
        format!("/v1/workspace/{}/group/parties{p}", self.ws)
    }
}

async fn conn_entity(
    pool: &PgPool,
    ws: Uuid,
    user: Uuid,
    provider: &str,
    scope: &str,
) -> (Uuid, Uuid) {
    let conn: Uuid = sqlx::query_scalar(
        "INSERT INTO integration_connections (workspace_id, provider, label, config, status, created_by)
         VALUES ($1, $2, $2, '{}', 'active', $3) RETURNING id",
    )
    .bind(ws)
    .bind(provider)
    .bind(user)
    .fetch_one(pool)
    .await
    .unwrap();
    let e: Uuid = sqlx::query_scalar(
        "INSERT INTO group_entities (workspace_id, connection_id, scope_ref, legal_name,
             functional_currency_ref, created_by)
         VALUES ($1, $2, $3, $4, 'KES', $5) RETURNING id",
    )
    .bind(ws)
    .bind(conn)
    .bind(scope)
    .bind(format!("{provider} co"))
    .bind(user)
    .fetch_one(pool)
    .await
    .unwrap();
    (conn, e)
}

/// One finished partner read of `conn` holding `rows` (ext id, name, tax id, email).
async fn partners(
    pool: &PgPool,
    ws: Uuid,
    conn: Uuid,
    rows: &[(&str, &str, Option<&str>, Option<&str>)],
) {
    let run: Uuid = sqlx::query_scalar(
        "INSERT INTO ext_read_runs (workspace_id, connection_id, purpose, status, finished_at)
         VALUES ($1, $2, 'wf11_customer_view', 'succeeded', now()) RETURNING id",
    )
    .bind(ws)
    .bind(conn)
    .fetch_one(pool)
    .await
    .unwrap();
    for (id, name, tax, email) in rows {
        sqlx::query(
            "INSERT INTO ext_records (workspace_id, connection_id, read_run_id, kind, ext_id, fetched_at, raw)
             VALUES ($1, $2, $3, 'partner', $4, now(), $5)",
        )
        .bind(ws)
        .bind(conn)
        .bind(run)
        .bind(id)
        .bind(json!({"name": name, "tax_id": tax, "email": email, "roles": ["customer"]}))
        .execute(pool)
        .await
        .unwrap();
    }
}

pub async fn world(pool: PgPool) -> W {
    let app = app(pool.clone());
    let (owner, ws) = signup(&app, "ada@example.com", "acme").await;
    let viewer = member_with(&app, &pool, &ws, "vi@example.com", &["integration.view"]).await;
    let rita = member_with(
        &app,
        &pool,
        &ws,
        "rita@example.com",
        &["integration.reconcile"],
    )
    .await;
    let wsid = Uuid::parse_str(&ws).unwrap();
    let user: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE email = 'ada@example.com'")
        .fetch_one(&pool)
        .await
        .unwrap();
    let (ca, a) = conn_entity(&pool, wsid, user, "odoo", "1").await;
    let (cb, b) = conn_entity(&pool, wsid, user, "netsuite", "1").await;
    partners(
        &pool,
        wsid,
        ca,
        &[
            (
                "7",
                "Duka Bora Ltd",
                Some("p051-234.567 x"),
                Some("ap@dukabora.co.ke"),
            ),
            ("8", "Mama Mboga", None, Some("mama@gmail.com")),
            ("9", "Solo", Some("ONLYHERE"), None),
        ],
    )
    .await;
    partners(
        &pool,
        wsid,
        cb,
        &[
            ("1042", "Duka Bora", Some("P051234567X"), None),
            ("1043", "mama mboga", None, Some("orders@gmail.com")),
        ],
    )
    .await;
    W {
        app,
        pool,
        ws,
        owner,
        viewer,
        rita,
        a,
        b,
    }
}

pub async fn suggest(w: &W) -> u64 {
    let mut c = w.pool.acquire().await.unwrap();
    scan::suggest_customers(&mut c, Uuid::parse_str(&w.ws).unwrap())
        .await
        .unwrap()
}

pub async fn customers(w: &W, who: &str) -> Vec<Value> {
    let (s, body) = send(
        &w.app,
        Method::GET,
        &w.uri("?kind=customer"),
        None,
        Some(who),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{body}");
    body["data"].as_array().unwrap().clone()
}

#[sqlx::test]
async fn wf11_suggest_by_tax_id_only_suggested(pool: PgPool) {
    let w = world(pool).await;
    // tax id P051234567X normalised on both sides; e-mail arm: gmail.com|MAMAMBOGA on both
    assert_eq!(suggest(&w).await, 4);
    let list = customers(&w, &w.viewer).await;
    assert_eq!(list.len(), 2, "{list:?}");
    let duka = list.iter().find(|p| p["label"] == "Duka Bora").unwrap();
    let links = duka["links"].as_array().unwrap();
    assert_eq!(links.len(), 2);
    assert!(
        links
            .iter()
            .all(|l| l["status"] == "suggested" && l["match_basis"] == "tax_id")
    );
    assert!(links.iter().all(|l| l["decided_by"].is_null()));
    let mama = list.iter().find(|p| p["label"] != "Duka Bora").unwrap();
    assert!(
        mama["links"]
            .as_array()
            .unwrap()
            .iter()
            .all(|l| l["match_basis"] == "email")
    );
    // a record only one entity has ("Solo") gets no party; a second scan adds nothing
    assert_eq!(suggest(&w).await, 0);
    assert_eq!(customers(&w, &w.viewer).await.len(), 2);
    // q matches a linked record id
    let (_, by_id) = send(
        &w.app,
        Method::GET,
        &w.uri("?q=1042"),
        None,
        Some(&w.viewer),
    )
    .await;
    assert_eq!(by_id["data"].as_array().unwrap().len(), 1);
    let (s, _) = send(
        &w.app,
        Method::GET,
        &w.uri("?kind=supplier"),
        None,
        Some(&w.viewer),
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
}

fn decide_uri(w: &W, party: &Value, link: &Value) -> String {
    w.uri(&format!(
        "/{}/links/{}/decide",
        party["id"].as_str().unwrap(),
        link["id"].as_str().unwrap()
    ))
}

#[sqlx::test]
async fn wf11_confirm_requires_permission(pool: PgPool) {
    let w = world(pool).await;
    suggest(&w).await;
    let list = customers(&w, &w.viewer).await;
    let p = list.iter().find(|p| p["label"] == "Duka Bora").unwrap();
    let l = &p["links"][0];
    let uri = decide_uri(&w, p, l);
    let body = json!({"decision": "confirm", "ext_id": l["ext_id"]});
    let (s, _) = send(
        &w.app,
        Method::POST,
        &uri,
        Some(body.clone()),
        Some(&w.viewer),
    )
    .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    // ext id must repeat the link's
    let wrong = json!({"decision": "confirm", "ext_id": "nope"});
    let (s, b) = send(&w.app, Method::POST, &uri, Some(wrong), Some(&w.rita)).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    let (s, raw) = send_raw(
        &w.app,
        Method::POST,
        &uri,
        Some(body.clone()),
        Some(&w.rita),
        &[("Idempotency-Key", "k1")],
    )
    .await;
    let b: Value = serde_json::from_slice(&raw).unwrap();
    assert_eq!(s, StatusCode::OK, "{b}");
    let mine = b["data"]["links"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["id"] == l["id"])
        .unwrap()
        .clone();
    assert_eq!(mine["status"], "confirmed");
    assert!(
        mine["decided_by"]["name"]
            .as_str()
            .is_some_and(|n| !n.is_empty())
    );
    // same key replays; a new decision on a decided link is refused
    let (s, _) = send_raw(
        &w.app,
        Method::POST,
        &uri,
        Some(body.clone()),
        Some(&w.rita),
        &[("Idempotency-Key", "k1")],
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let (s, b) = send(&w.app, Method::POST, &uri, Some(body), Some(&w.rita)).await;
    assert_eq!(
        (s, b["code"].as_str()),
        (StatusCode::CONFLICT, Some("party_link_already_decided"))
    );
    // reject needs a reason; rejecting a confirmed link unlinks it
    let rej = json!({"decision": "reject", "ext_id": l["ext_id"]});
    let (s, _) = send(&w.app, Method::POST, &uri, Some(rej), Some(&w.rita)).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    let rej = json!({"decision": "reject", "ext_id": l["ext_id"], "reason": "different shop"});
    let (s, b) = send(&w.app, Method::POST, &uri, Some(rej), Some(&w.rita)).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    let now = b["data"]["links"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["id"] == l["id"])
        .unwrap()
        .clone();
    assert_eq!(now["status"], "rejected");
}

#[sqlx::test]
async fn wf11_one_ext_id_one_confirmed_party(pool: PgPool) {
    let w = world(pool).await;
    let body = json!({"kind": "customer", "label": "Duka Bora",
                      "links": [{"entity_id": w.a, "ext_id": "7"}, {"entity_id": w.b, "ext_id": "1042"}]});
    let (s, b) = send(
        &w.app,
        Method::POST,
        &w.uri(""),
        Some(body.clone()),
        Some(&w.rita),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED, "{b}");
    let party = b["data"]["party_id"].as_str().unwrap().to_owned();
    // the same record cannot join a second party
    let (s, b) = send(&w.app, Method::POST, &w.uri(""), Some(body), Some(&w.rita)).await;
    assert_eq!(
        (s, b["code"].as_str()),
        (StatusCode::CONFLICT, Some("party_link_taken"))
    );
    // suggestions never go to records already confirmed
    suggest(&w).await;
    let list = customers(&w, &w.viewer).await;
    let duka: Vec<_> = list
        .iter()
        .filter(|p| {
            p["links"]
                .as_array()
                .unwrap()
                .iter()
                .any(|l| l["ext_id"] == "7")
        })
        .collect();
    assert_eq!(duka.len(), 1);
    assert_eq!(duka[0]["id"], party.as_str());
    // a manual link to an unknown entity is a 422; a new record is 201
    let link = json!({"entity_id": Uuid::nil(), "ext_id": "9"});
    let (s, _) = send(
        &w.app,
        Method::POST,
        &w.uri(&format!("/{party}/links")),
        Some(link),
        Some(&w.rita),
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    let link = json!({"entity_id": w.a, "ext_id": "9"});
    let (s, _) = send(
        &w.app,
        Method::POST,
        &w.uri(&format!("/{party}/links")),
        Some(link),
        Some(&w.rita),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);
    let (s, _) = send(
        &w.app,
        Method::POST,
        &w.uri("/scan"),
        Some(json!({"kind": "customer"})),
        Some(&w.rita),
    )
    .await;
    assert_eq!(s, StatusCode::ACCEPTED);
    let (s, _) = send(
        &w.app,
        Method::POST,
        &w.uri("/scan"),
        Some(json!({"kind": "customer"})),
        Some(&w.viewer),
    )
    .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
}

#[sqlx::test]
async fn wf11_other_workspace_refused(pool: PgPool) {
    let w = world(pool).await;
    suggest(&w).await;
    let list = customers(&w, &w.owner).await;
    let p = &list[0];
    let l = &p["links"][0];
    let (eve, eve_ws) = signup(&w.app, "eve@example.com", "evil").await;
    let base = format!("/v1/workspace/{eve_ws}/group/parties");
    let pid = p["id"].as_str().unwrap();
    let lid = l["id"].as_str().unwrap();
    let (s, b) = send(
        &w.app,
        Method::GET,
        &format!("{base}?q={}", l["ext_id"].as_str().unwrap()),
        None,
        Some(&eve),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert!(b["data"].as_array().unwrap().is_empty());
    for (uri, body) in [
        (
            format!("{base}/{pid}/links/{lid}/decide"),
            json!({"decision": "confirm", "ext_id": l["ext_id"]}),
        ),
        (
            format!("{base}/{pid}/links"),
            json!({"entity_id": w.a, "ext_id": "x1"}),
        ),
    ] {
        let (s, _) = send(&w.app, Method::POST, &uri, Some(body), Some(&eve)).await;
        assert_eq!(s, StatusCode::NOT_FOUND, "{uri}");
    }
    // another workspace's entity cannot be linked even to an own party
    let own =
        json!({"kind": "customer", "label": "x", "links": [{"entity_id": w.a, "ext_id": "1"}]});
    let (s, _) = send(&w.app, Method::POST, &base, Some(own), Some(&eve)).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    // foreign party via the owner's own workspace path is still 404 for eve
    let (s, _) = send(&w.app, Method::GET, &w.uri(""), None, Some(&eve)).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

#[sqlx::test]
async fn wf11_search_finds_party_by_id(pool: PgPool) {
    let w = world(pool).await;
    suggest(&w).await;
    let list = customers(&w, &w.viewer).await;
    let id = list[0]["id"].as_str().unwrap();
    let (_, b) = send(
        &w.app,
        Method::GET,
        &w.uri(&format!("?q={id}")),
        None,
        Some(&w.viewer),
    )
    .await;
    let found = b["data"].as_array().unwrap();
    assert_eq!((found.len(), found[0]["id"].as_str()), (1, Some(id)));
}
