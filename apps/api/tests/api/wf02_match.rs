//! WF-02 routes (contracts §11.6): matches list/get/rerun, review cases list/decide, pair
//! tolerances; permission and cross-workspace refusal per route (K11).

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use crate::common::{Api, member_with, send_raw};

struct Seed {
    pair: String,
    po_ref: String,
    case: String,
    read_run: String,
}

/// A WF-02 pair with one finished run: PO 7 line 70 over-billed (4 received, 6 billed), one open case.
async fn seed(api: &Api) -> Seed {
    let p = &api.pool;
    let (pair, conn): (Uuid, Uuid) = sqlx::query_as(
        "WITH u AS (SELECT created_by_user_id AS id FROM workspaces WHERE id = $1::uuid),
              s AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by)
                    SELECT $1::uuid, 'odoo', 'o', '{}', id FROM u RETURNING id),
              t AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by)
                    SELECT $1::uuid, 'netsuite', 'n', '{}', id FROM u RETURNING id)
         INSERT INTO integration_pairs (workspace_id, workflow_key, source_connection_id,
             target_connection_id, config, created_by, status)
         SELECT $1::uuid, 'wf02_match', s.id, t.id, '{\"triad_owner\":\"odoo\"}', u.id, 'active'
         FROM s, t, u RETURNING id, source_connection_id",
    )
    .bind(&api.ws)
    .fetch_one(p)
    .await
    .unwrap();
    let rr: Uuid = sqlx::query_scalar(
        "INSERT INTO ext_read_runs (workspace_id, connection_id, purpose, status, finished_at)
         VALUES ($1::uuid, $2, 'wf02_match', 'succeeded', now()) RETURNING id",
    )
    .bind(&api.ws)
    .bind(conn)
    .fetch_one(p)
    .await
    .unwrap();
    let recs: Vec<Uuid> = sqlx::query_scalar(
        "INSERT INTO ext_records (workspace_id, connection_id, read_run_id, kind, ext_id, parent_ext_id,
             currency_ref, qty, amount, state, source_modified_at, fetched_at, raw)
         VALUES ($1::uuid, $2, $3, 'purchase_order', '7', NULL, 'EUR', NULL, NULL, 'purchase',
                 '2026-11-20 10:00:00+00', now(), '{\"name\":\"P00007\"}'),
                ($1::uuid, $2, $3, 'purchase_order_line', '70', '7', 'EUR', 10, 100, NULL, NULL, now(),
                 '{\"product_id\":[9,\"Maize\"],\"product_uom_id\":[1,\"Units\"]}'),
                ($1::uuid, $2, $3, 'bill', '80', '7', 'EUR', NULL, NULL, 'posted', NULL, now(),
                 '{\"name\":\"BILL/80\",\"payment_state\":\"not_paid\"}')
         RETURNING id",
    )
    .bind(&api.ws)
    .bind(conn)
    .bind(rr)
    .fetch_all(p)
    .await
    .unwrap();
    let po_ref = format!("odoo:{conn}:purchase.order:7");
    let line_ref = format!("odoo:{conn}:purchase.order.line:70");
    let run: Uuid = sqlx::query_scalar(
        "INSERT INTO match_runs (workspace_id, pair_id, po_ref, read_run_id, inputs_hash, status)
         VALUES ($1::uuid, $2, $3, $4, repeat('a', 64), 'done') RETURNING id",
    )
    .bind(&api.ws)
    .bind(pair)
    .bind(&po_ref)
    .bind(rr)
    .fetch_one(p)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO match_lines (workspace_id, run_id, po_line_ref, ordered_qty, received_qty, billed_qty,
             ordered_amount, currency_ref, control, result, reasons, record_ids)
         VALUES ($1::uuid, $2, $3, 10, 4, 6, 100.00, 'EUR', 'received', 'mismatch', '{over_billed}', $4)",
    )
    .bind(&api.ws)
    .bind(run)
    .bind(&line_ref)
    .bind(&recs)
    .execute(p)
    .await
    .unwrap();
    let case: Uuid = sqlx::query_scalar(
        "INSERT INTO review_cases (workspace_id, workflow_key, pair_id, subject_ref, reason, read_run_id, evidence)
         VALUES ($1::uuid, 'wf02_match', $2, $3, 'over_billed', $4,
                 '{\"record_ids\":[],\"summary\":\"Ordered 10, received 4, billed 6.\"}') RETURNING id",
    )
    .bind(&api.ws)
    .bind(pair)
    .bind(&line_ref)
    .bind(rr)
    .fetch_one(p)
    .await
    .unwrap();
    Seed {
        pair: pair.to_string(),
        po_ref,
        case: case.to_string(),
        read_run: rr.to_string(),
    }
}

fn enc(s: &str) -> String {
    s.replace(':', "%3A")
}

#[sqlx::test]
async fn wf02_list_and_detail_read_the_latest_run(pool: PgPool) {
    let api = Api::new(pool, "").await;
    let s = seed(&api).await;
    let (st, body) = api
        .call(Method::GET, "/workflows/matches", None, &api.owner)
        .await;
    assert_eq!(st, StatusCode::OK, "{body}");
    let row = &body["data"][0];
    assert_eq!(row["po_ref"], s.po_ref.as_str());
    assert_eq!(row["po_name"], "P00007");
    assert_eq!(row["worst_result"], "mismatch");
    assert_eq!(row["open_cases"], 1);
    let (st, body) = api
        .call(
            Method::GET,
            "/workflows/matches?result=matched",
            None,
            &api.owner,
        )
        .await;
    assert_eq!(
        (st, body["data"].as_array().unwrap().len()),
        (StatusCode::OK, 0)
    );
    let (st, body) = api
        .call(
            Method::GET,
            &format!("/workflows/matches/{}", enc(&s.po_ref)),
            None,
            &api.owner,
        )
        .await;
    assert_eq!(st, StatusCode::OK, "{body}");
    let l = &body["data"]["lines"][0];
    assert_eq!(
        (
            l["product_label"].as_str(),
            l["billed_qty"].as_str(),
            l["ordered_amount"].as_str()
        ),
        (Some("Maize"), Some("6"), Some("100.00"))
    );
    assert_eq!(l["reasons"], json!(["over_billed"]));
    assert_eq!(l["sources"].as_array().unwrap().len(), 3);
    assert_eq!(body["data"]["payment_state"], "not_paid");
    let (st, _) = api
        .call(
            Method::GET,
            "/workflows/matches?result=bogus",
            None,
            &api.owner,
        )
        .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
}

#[sqlx::test]
async fn wf02_rerun_queues_one_job(pool: PgPool) {
    let api = Api::new(pool.clone(), "").await;
    let s = seed(&api).await;
    let path = format!("/workflows/matches/{}/rerun", enc(&s.po_ref));
    for _ in 0..2 {
        let (st, body) = api.call(Method::POST, &path, None, &api.owner).await;
        assert_eq!((st, body), (StatusCode::ACCEPTED, json!({"message": "ok"})));
    }
    let jobs: Vec<(Option<String>, Value)> =
        sqlx::query_as("SELECT dedupe_key, payload FROM jobs WHERE kind = 'wf02_match_po'")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(jobs.len(), 1, "deduped");
    assert_eq!(
        jobs[0].0.as_deref(),
        Some(format!("{}:{}", s.pair, s.po_ref).as_str())
    );
    assert_eq!(jobs[0].1["po_id"], 7);
}

#[sqlx::test]
async fn wf02_review_cases_list_and_filters(pool: PgPool) {
    let api = Api::new(pool, "").await;
    let s = seed(&api).await;
    let (st, body) = api
        .call(
            Method::GET,
            "/review-cases?workflow_key=wf02_match&status=open",
            None,
            &api.owner,
        )
        .await;
    assert_eq!(st, StatusCode::OK, "{body}");
    assert_eq!(body["data"][0]["id"], s.case.as_str());
    assert_eq!(
        body["data"][0]["evidence"]["summary"],
        "Ordered 10, received 4, billed 6."
    );
    assert_eq!(body["data"][0]["title"], "P00007 · Maize");
    for q in ["workflow_key=wf09", "status=closed"] {
        let (st, _) = api
            .call(Method::GET, &format!("/review-cases?{q}"), None, &api.owner)
            .await;
        assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY, "{q}");
    }
}

#[sqlx::test]
async fn wf02_review_case_get_one(pool: PgPool) {
    let api = Api::new(pool.clone(), "").await;
    let s = seed(&api).await;
    let (st, body) = api
        .call(
            Method::GET,
            &format!("/review-cases/{}", s.case),
            None,
            &api.owner,
        )
        .await;
    assert_eq!(st, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["id"], s.case.as_str());
    assert_eq!(body["data"]["title"], "P00007 · Maize");
    assert_eq!(body["data"]["read_run_id"], s.read_run.as_str());
    for id in ["00000000-0000-0000-0000-000000000000", "not-a-uuid"] {
        let (st, _) = api
            .call(
                Method::GET,
                &format!("/review-cases/{id}"),
                None,
                &api.owner,
            )
            .await;
        assert_eq!(st, StatusCode::NOT_FOUND, "{id}");
    }
    let none = member_with(&api.app, &pool, &api.ws, "no@example.com", &[]).await;
    let (st, _) = api
        .call(
            Method::GET,
            &format!("/review-cases/{}", s.case),
            None,
            &none,
        )
        .await;
    assert_eq!(st, StatusCode::FORBIDDEN, "needs integration.view");
}

async fn decide(api: &Api, token: &str, case: &str, body: Value, key: &str) -> (StatusCode, Value) {
    let uri = format!("/v1/workspace/{}/review-cases/{case}/decide", api.ws);
    let (st, bytes) = send_raw(
        &api.app,
        Method::POST,
        &uri,
        Some(body),
        Some(token),
        &[("Idempotency-Key", key)],
    )
    .await;
    (st, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

#[sqlx::test]
async fn wf02_decide_rules(pool: PgPool) {
    let api = Api::new(pool.clone(), "").await;
    let s = seed(&api).await;
    // newer snapshot than the one seen
    let (st, body) = decide(
        &api,
        &api.owner,
        &s.case,
        json!({"decision": "accept", "reason": "agreed", "snapshot_seen": Uuid::now_v7()}),
        "k1",
    )
    .await;
    assert_eq!(
        (st, body["code"].as_str()),
        (StatusCode::CONFLICT, Some("snapshot_stale"))
    );
    // Odoo cannot be read (no address on the connection): Q7 refuses as stale
    let (st, body) = decide(
        &api,
        &api.owner,
        &s.case,
        json!({"decision": "accept", "reason": "agreed", "snapshot_seen": s.read_run}),
        "k2",
    )
    .await;
    assert_eq!(
        (st, body["code"].as_str()),
        (StatusCode::CONFLICT, Some("snapshot_stale"))
    );
    // already decided
    sqlx::query("UPDATE review_cases SET status = 'accepted' WHERE id = $1::uuid")
        .bind(&s.case)
        .execute(&pool)
        .await
        .unwrap();
    let (st, body) = decide(
        &api,
        &api.owner,
        &s.case,
        json!({"decision": "accept", "reason": "agreed", "snapshot_seen": s.read_run}),
        "k3",
    )
    .await;
    assert_eq!(
        (st, body["code"].as_str()),
        (StatusCode::CONFLICT, Some("review_case_already_decided"))
    );
    // validation
    let (st, body) = decide(
        &api,
        &api.owner,
        &s.case,
        json!({"decision": "maybe"}),
        "k4",
    )
    .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    for f in ["decision", "reason", "snapshot_seen"] {
        assert!(body["errors"][f].is_array(), "{f}: {body}");
    }
}

#[sqlx::test]
async fn wf02_permission_denied_on_decide(pool: PgPool) {
    let api = Api::new(pool.clone(), "").await;
    let s = seed(&api).await;
    let viewer = member_with(
        &api.app,
        &pool,
        &api.ws,
        "vi@example.com",
        &["integration.view"],
    )
    .await;
    let (st, _) = api.call(Method::GET, "/review-cases", None, &viewer).await;
    assert_eq!(st, StatusCode::OK);
    let (st, _) = decide(
        &api,
        &viewer,
        &s.case,
        json!({"decision": "accept", "reason": "ok", "snapshot_seen": s.read_run}),
        "k1",
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, _) = api
        .call(
            Method::POST,
            &format!("/integrations/pairs/{}/tolerances", s.pair),
            Some(json!({"tolerances": []})),
            &viewer,
        )
        .await;
    assert_eq!(
        st,
        StatusCode::FORBIDDEN,
        "tolerance writes need integration.manage"
    );
}

#[sqlx::test]
async fn wf02_tolerances_replace(pool: PgPool) {
    let api = Api::new(pool, "").await;
    let s = seed(&api).await;
    let path = format!("/integrations/pairs/{}/tolerances", s.pair);
    let body = json!({"tolerances": [{"currency_ref": "EUR", "qty_pct": "2", "qty_abs": "0.5",
        "amount_pct": "0", "amount_abs_minor": 100}]});
    let (st, res) = api.call(Method::POST, &path, Some(body), &api.owner).await;
    assert_eq!((st, res), (StatusCode::OK, json!({"message": "ok"})));
    let (st, res) = api.call(Method::GET, &path, None, &api.owner).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(
        res["data"],
        json!([{"currency_ref": "EUR", "qty_pct": "2", "qty_abs": "0.5", "amount_pct": "0", "amount_abs_minor": 100}])
    );
    let bad =
        json!({"tolerances": [{"currency_ref": "EUR", "qty_pct": "-1"}, {"currency_ref": "EUR"}]});
    let (st, res) = api.call(Method::POST, &path, Some(bad), &api.owner).await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(res["errors"]["tolerances.0.qty_pct"].is_array(), "{res}");
    assert!(
        res["errors"]["tolerances.1.currency_ref"].is_array(),
        "{res}"
    );
    let (st, res) = api
        .call(
            Method::POST,
            &path,
            Some(json!({"tolerances": []})),
            &api.owner,
        )
        .await;
    assert_eq!(st, StatusCode::OK, "{res}");
    let (_, res) = api.call(Method::GET, &path, None, &api.owner).await;
    assert_eq!(res["data"], json!([]));
}

#[sqlx::test]
async fn wf02_pair_create_accepts_triad_owner(pool: PgPool) {
    let api = Api::new(pool.clone(), "").await;
    let ids: Vec<String> = sqlx::query_scalar(
        "WITH u AS (SELECT created_by_user_id AS id FROM workspaces WHERE id = $1::uuid)
         INSERT INTO integration_connections (workspace_id, provider, label, config, created_by)
         SELECT $1::uuid, p, p, '{}', u.id FROM u, unnest(ARRAY['odoo','netsuite']) p RETURNING id::text",
    )
    .bind(&api.ws)
    .fetch_all(&pool)
    .await
    .unwrap();
    let body = |cfg: Value| {
        json!({"workflow_key": "wf02_match", "source_connection_id": ids[0],
               "target_connection_id": ids[1], "config": cfg})
    };
    let (st, res) = api
        .call(
            Method::POST,
            "/integrations/pairs",
            Some(body(json!({"triad_owner": "sap"}))),
            &api.owner,
        )
        .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(res["errors"]["config.triad_owner"].is_array(), "{res}");
    let (st, res) = api
        .call(
            Method::POST,
            "/integrations/pairs",
            Some(body(json!({}))),
            &api.owner,
        )
        .await;
    assert_eq!(st, StatusCode::CREATED, "{res}");
    let cfg: Value = sqlx::query_scalar(
        "SELECT config FROM integration_pairs WHERE workflow_key = 'wf02_match'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(cfg["triad_owner"], "odoo");
}

#[sqlx::test]
async fn wf02_other_workspace_refused(pool: PgPool) {
    let api = Api::new(pool, "").await;
    let s = seed(&api).await;
    let other = api.as_new_owner("eve@example.com", "evil").await;
    let po = enc(&s.po_ref);
    let gets = [
        format!("/workflows/matches/{po}"),
        format!("/review-cases/{}", s.case),
        format!("/integrations/pairs/{}/tolerances", s.pair),
    ];
    for p in &gets {
        let (st, _) = other.call(Method::GET, p, None, &other.owner).await;
        assert_eq!(st, StatusCode::NOT_FOUND, "{p}");
    }
    let (st, _) = other
        .call(
            Method::POST,
            &format!("/workflows/matches/{po}/rerun"),
            None,
            &other.owner,
        )
        .await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    let (st, _) = other
        .call(
            Method::POST,
            &format!("/integrations/pairs/{}/tolerances", s.pair),
            Some(json!({"tolerances": []})),
            &other.owner,
        )
        .await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    let (st, _) = decide(
        &other,
        &other.owner,
        &s.case,
        json!({"decision": "accept", "reason": "x", "snapshot_seen": s.read_run}),
        "k1",
    )
    .await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    // lists only show the caller's own rows
    for p in ["/workflows/matches", "/review-cases"] {
        let (st, body) = other.call(Method::GET, p, None, &other.owner).await;
        assert_eq!(
            (st, body["data"].as_array().unwrap().len()),
            (StatusCode::OK, 0),
            "{p}"
        );
    }
    // and another workspace's id in this workspace's path is refused too
    let (st, _) = api
        .call(
            Method::GET,
            "/workflows/matches/odoo%3Ax%3Apurchase.order%3A1",
            None,
            &api.owner,
        )
        .await;
    assert_eq!(st, StatusCode::NOT_FOUND);
}
