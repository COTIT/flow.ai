//! /v1/workspace/{ws}/reports/cross (contracts §11.9): templates, runs (202 + job), run read
//! with SQL totals, saved definitions, the `cross_erp_exceptions` email, cross-workspace 404.

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;
use verzo_360_api::{
    AppState,
    jobs::{kinds, repo::Claimed},
    mail::{Mailer, Outbox},
};

use crate::common::{self, Api, member_with, send, send_raw};

/// An active WF-05 pair of `api`'s workspace.
async fn pair(api: &Api, status: &str, key: &str) -> String {
    sqlx::query_scalar(
        "WITH u AS (SELECT created_by_user_id AS id FROM workspaces WHERE id = $1::uuid),
              s AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by)
                    SELECT $1::uuid, 'odoo', 'o' || $3, '{}', id FROM u RETURNING id),
              t AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by)
                    SELECT $1::uuid, 'netsuite', 'n' || $3, '{}', id FROM u RETURNING id)
         INSERT INTO integration_pairs (workspace_id, workflow_key, source_connection_id,
             target_connection_id, config, created_by, status)
         SELECT $1::uuid, $3, s.id, t.id, '{}', u.id, $2 FROM s, t, u RETURNING id::text",
    )
    .bind(&api.ws)
    .bind(status)
    .bind(key)
    .fetch_one(&api.pool)
    .await
    .unwrap()
}

fn run_body(pair: &str) -> Value {
    json!({"template_key": "fulfilled_without_invoice", "pair_id": pair,
           "date_from": "2026-11-16", "date_to": "2026-11-22"})
}

/// A finished run with rows: EUR 10.10 + 0.20 unmatched, EUR 5.00 matched, USD 7.00 unmatched,
/// one ambiguous without amount. Optional definition and status.
async fn seeded(api: &Api, pair: &str, definition: Option<Uuid>, status: &str) -> String {
    let p = &api.pool;
    let ws = Uuid::parse_str(&api.ws).unwrap();
    let pair = Uuid::parse_str(pair).unwrap();
    let conn: Uuid =
        sqlx::query_scalar("SELECT source_connection_id FROM integration_pairs WHERE id = $1")
            .bind(pair)
            .fetch_one(p)
            .await
            .unwrap();
    let rr: Uuid = sqlx::query_scalar(
        "INSERT INTO ext_read_runs (workspace_id, connection_id, purpose, status, finished_at)
         VALUES ($1, $2, 'wf05_report', 'succeeded', now()) RETURNING id",
    )
    .bind(ws)
    .bind(conn)
    .fetch_one(p)
    .await
    .unwrap();
    let run: Uuid = sqlx::query_scalar(
        "INSERT INTO report_runs (workspace_id, definition_id, pair_id, template_key, params, tz,
             date_from, date_to, status, odoo_read_run_id, as_of)
         VALUES ($1, $2, $3, 'fulfilled_without_invoice', '{}', 'Europe/Bucharest', '2026-11-16',
                 '2026-11-22', $4, $5, now()) RETURNING id",
    )
    .bind(ws)
    .bind(definition)
    .bind(pair)
    .bind(status)
    .bind(rr)
    .fetch_one(p)
    .await
    .unwrap();
    let rec = |ext: &str| {
        sqlx::query_scalar::<_, Uuid>(
            "INSERT INTO ext_records (workspace_id, connection_id, read_run_id, kind, ext_id,
                 fetched_at, raw)
             VALUES ($1, $2, $3, 'delivery', $4, now(), jsonb_build_object('name', 'WH/OUT/' || $4))
             RETURNING id",
        )
        .bind(ws)
        .bind(conn)
        .bind(rr)
        .bind(ext.to_owned())
        .fetch_one(p)
    };
    let (a, b) = (rec("90").await.unwrap(), rec("91").await.unwrap());
    for (ext, state, cur, amount, right) in [
        ("1", "unmatched", Some("EUR"), Some("10.10"), vec![]),
        ("2", "unmatched", Some("EUR"), Some("0.20"), vec![]),
        ("3", "matched", Some("EUR"), Some("5.00"), vec![a]),
        ("4", "unmatched", Some("USD"), Some("7.00"), vec![]),
        ("5", "ambiguous", None, None, vec![a, b]),
    ] {
        let left = rec(ext).await.unwrap();
        sqlx::query(
            "INSERT INTO report_rows (workspace_id, run_id, left_record_id, right_record_ids,
                 match_state, currency_ref, amount)
             VALUES ($1, $2, $3, $4, $5, $6, $7::numeric)",
        )
        .bind(ws)
        .bind(run)
        .bind(left)
        .bind(right)
        .bind(state)
        .bind(cur)
        .bind(amount)
        .execute(p)
        .await
        .unwrap();
    }
    run.to_string()
}

#[sqlx::test]
async fn templates_list_all(pool: PgPool) {
    let api = Api::new(pool, "/reports/cross").await;
    let (s, body) = api.call(Method::GET, "/templates", None, &api.owner).await;
    assert_eq!(s, StatusCode::OK, "{body}");
    let keys: Vec<&str> = body["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["key"].as_str().unwrap())
        .collect();
    assert_eq!(
        keys,
        [
            "fulfilled_without_invoice",
            "rfq_vs_po",
            "shipped_not_invoiced"
        ]
    );
    assert_eq!(body["data"][0]["params"], json!(["date_from", "date_to"]));
}

#[sqlx::test]
async fn create_run_queues_job_once_per_key(pool: PgPool) {
    let api = Api::new(pool.clone(), "/reports/cross").await;
    let pair = pair(&api, "active", "wf05_report").await;
    sqlx::query(
        "INSERT INTO settings (workspace_id, data) VALUES ($1::uuid, '{\"general\":{\"timezone\":\"Europe/Bucharest\"}}')
         ON CONFLICT (workspace_id) DO UPDATE SET data = EXCLUDED.data",
    )
    .bind(&api.ws)
    .execute(&pool)
    .await
    .unwrap();
    let uri = format!("/v1/workspace/{}/reports/cross/runs", api.ws);
    let post = || {
        send_raw(
            &api.app,
            Method::POST,
            &uri,
            Some(run_body(&pair)),
            Some(&api.owner),
            &[("Idempotency-Key", "k-1")],
        )
    };
    let (s1, b1) = post().await;
    let (s2, b2) = post().await;
    assert_eq!(s1, StatusCode::ACCEPTED);
    assert_eq!((s2, &b2), (StatusCode::ACCEPTED, &b1));
    let body: Value = serde_json::from_slice(&b1).unwrap();
    let id = body["data"]["report_run_id"].as_str().unwrap().to_owned();
    let (tz, status, params): (String, String, Value) =
        sqlx::query_as("SELECT tz, status, params FROM report_runs WHERE id = $1::uuid")
            .bind(&id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        (tz.as_str(), status.as_str()),
        ("Europe/Bucharest", "queued")
    );
    assert_eq!(
        params,
        json!({"date_from": "2026-11-16", "date_to": "2026-11-22"})
    );
    let jobs: Vec<(String, Option<String>)> =
        sqlx::query_as("SELECT kind, dedupe_key FROM jobs WHERE kind = 'wf05_report_run'")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(jobs, [("wf05_report_run".to_owned(), Some(id.clone()))]);
    let (s, run) = api
        .call(Method::GET, &format!("/runs/{id}"), None, &api.owner)
        .await;
    assert_eq!(s, StatusCode::OK, "{run}");
    assert_eq!(run["data"]["status"], "queued");
    assert_eq!(run["data"]["rows"], json!([]));
}

#[sqlx::test]
async fn wf05_verzo_cannot_pass_raw_filter(pool: PgPool) {
    let api = Api::new(pool, "/reports/cross").await;
    let pair = pair(&api, "active", "wf05_report").await;
    let mut body = run_body(&pair);
    body["domain"] = json!([["state", "=", "draft"]]);
    let (s, res) = api
        .call(Method::POST, "/runs", Some(body), &api.owner)
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(res["errors"]["params"].is_array(), "{res}");
    let def = json!({"template_key": "rfq_vs_po", "pair_id": pair,
                     "params": {"date_from": "2026-11-01", "date_to": "2026-11-07", "q": "x"}});
    let (s, res) = api
        .call(Method::POST, "/definitions", Some(def), &api.owner)
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(res["errors"]["params"].is_array(), "{res}");
    let mut bad = run_body(&pair);
    bad["date_to"] = json!("2026-11-01");
    bad["template_key"] = json!("everything");
    let (s, res) = api.call(Method::POST, "/runs", Some(bad), &api.owner).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        res["errors"]["date_to"].is_array() && res["errors"]["template_key"].is_array(),
        "{res}"
    );
}

#[sqlx::test]
async fn pair_must_be_an_active_report_pair(pool: PgPool) {
    let api = Api::new(pool, "/reports/cross").await;
    let wf01 = pair(&api, "active", "wf01_purchase").await;
    let draft = pair(&api, "draft", "wf05_report").await;
    for p in [wf01, draft, Uuid::now_v7().to_string()] {
        let (s, _) = api
            .call(Method::POST, "/runs", Some(run_body(&p)), &api.owner)
            .await;
        assert_eq!(s, StatusCode::NOT_FOUND);
    }
    let (s, _) = api
        .call(
            Method::GET,
            &format!("/runs/{}", Uuid::now_v7()),
            None,
            &api.owner,
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

#[sqlx::test]
async fn wf05_totals_per_currency_in_sql(pool: PgPool) {
    let api = Api::new(pool, "/reports/cross").await;
    let pair = pair(&api, "active", "wf05_report").await;
    let run = seeded(&api, &pair, None, "succeeded").await;
    let (s, body) = api
        .call(
            Method::GET,
            &format!("/runs/{run}?page_size=2"),
            None,
            &api.owner,
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{body}");
    let d = &body["data"];
    assert_eq!(
        d["totals"],
        json!([
            {"currency_ref": "EUR", "match_state": "matched", "amount": "5.00", "count": 1},
            {"currency_ref": "EUR", "match_state": "unmatched", "amount": "10.30", "count": 2},
            {"currency_ref": "USD", "match_state": "unmatched", "amount": "7.00", "count": 1},
            {"currency_ref": null, "match_state": "ambiguous", "amount": null, "count": 1},
        ])
    );
    assert_eq!(
        d["counts"],
        json!({"matched": 1, "unmatched": 3, "ambiguous": 1})
    );
    assert_eq!(d["tz"], "Europe/Bucharest");
    assert_eq!(d["rows"].as_array().unwrap().len(), 2);
    let (_, amb) = api
        .call(
            Method::GET,
            &format!("/runs/{run}?match_state=ambiguous"),
            None,
            &api.owner,
        )
        .await;
    let rows = amb["data"]["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["left"]["label"], "WH/OUT/5");
    assert_eq!(rows[0]["right"].as_array().unwrap().len(), 2);
    let (s, _) = api
        .call(
            Method::GET,
            &format!("/runs/{run}?match_state=all"),
            None,
            &api.owner,
        )
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
}

#[sqlx::test]
async fn failed_run_shows_category_not_code(pool: PgPool) {
    let api = Api::new(pool.clone(), "/reports/cross").await;
    let pair = pair(&api, "active", "wf05_report").await;
    let run = seeded(&api, &pair, None, "failed").await;
    sqlx::query(
        "UPDATE ext_read_runs SET status = 'failed', error_class = 'permission'
         WHERE id = (SELECT odoo_read_run_id FROM report_runs WHERE id = $1::uuid)",
    )
    .bind(&run)
    .execute(&pool)
    .await
    .unwrap();
    let (_, body) = api
        .call(Method::GET, &format!("/runs/{run}"), None, &api.owner)
        .await;
    assert_eq!(body["data"]["status"], "failed");
    assert_eq!(body["data"]["error_category"], "authorization");
    assert_eq!(body["data"]["partial_reason"], Value::Null);
}

#[sqlx::test]
async fn definitions_create_and_list(pool: PgPool) {
    let api = Api::new(pool, "/reports/cross").await;
    let pair = pair(&api, "active", "wf05_report").await;
    let def = json!({"template_key": "rfq_vs_po", "pair_id": pair, "saved": true,
                     "params": {"date_from": "2026-11-01", "date_to": "2026-11-07"}});
    let (s, res) = api
        .call(Method::POST, "/definitions", Some(def), &api.owner)
        .await;
    assert_eq!(s, StatusCode::CREATED, "{res}");
    let id = res["data"]["report_definition_id"].as_str().unwrap();
    let (s, list) = api
        .call(Method::GET, "/definitions", None, &api.owner)
        .await;
    assert_eq!(s, StatusCode::OK);
    let d = &list["data"][0];
    assert_eq!(d["id"], id);
    assert_eq!(d["saved"], true);
    assert_eq!(
        d["params"],
        json!({"date_from": "2026-11-01", "date_to": "2026-11-07"})
    );
    assert!(d["created_by"]["user_id"].is_string());
}

#[sqlx::test]
async fn wf05_other_workspace_refused(pool: PgPool) {
    let api = Api::new(pool.clone(), "/reports/cross").await;
    let pair = pair(&api, "active", "wf05_report").await;
    let run = seeded(&api, &pair, None, "succeeded").await;
    let other = api.as_new_owner("eve@example.com", "evil").await;
    // their own workspace, our ids
    let (s, _) = other
        .call(Method::GET, &format!("/runs/{run}"), None, &other.owner)
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, _) = other
        .call(Method::POST, "/runs", Some(run_body(&pair)), &other.owner)
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let def = json!({"template_key": "rfq_vs_po", "pair_id": pair,
                     "params": {"date_from": "2026-11-01", "date_to": "2026-11-07"}});
    let (s, _) = other
        .call(Method::POST, "/definitions", Some(def), &other.owner)
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (_, list) = other
        .call(Method::GET, "/definitions", None, &other.owner)
        .await;
    assert_eq!(list["data"], json!([]));
    // our workspace path, their token: not a member
    for (m, path) in [
        (Method::GET, "/templates".to_owned()),
        (Method::POST, "/runs".to_owned()),
        (Method::GET, format!("/runs/{run}")),
        (Method::POST, "/definitions".to_owned()),
        (Method::GET, "/definitions".to_owned()),
    ] {
        let body = (m == Method::POST).then(|| run_body(&pair));
        let (s, _) = api.call(m, &path, body, &other.owner).await;
        assert_eq!(s, StatusCode::NOT_FOUND, "{path}");
    }
    // a member without integration.view
    let bob = member_with(&api.app, &pool, &api.ws, "bob@example.com", &[]).await;
    let (s, _) = api.call(Method::GET, "/templates", None, &bob).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
}

pub(crate) fn job_state(pool: &PgPool) -> (AppState, Outbox) {
    let (mailer, outbox) = Mailer::capture();
    (common::state(pool.clone(), mailer), outbox)
}

pub(crate) async fn run_reports(state: &AppState) {
    let ctx = kinds::Ctx {
        invoice_state: Some(state.clone()),
        assistant_api_key: None,
        db: state.db.clone(),
        files: None,
        http: verzo_360_api::outbound::Outbound::new(&[]).unwrap(),
        credentials: None,
        shipping: None,
        payments: Default::default(),
    };
    let job = Claimed {
        id: Uuid::now_v7(),
        kind: kinds::SCHEDULED_REPORTS.into(),
        workspace_id: None,
        payload: json!({}),
        attempts: 1,
        max_attempts: 5,
        created_by: None,
        token: Uuid::now_v7(),
    };
    kinds::dispatch(&ctx, job).await.unwrap();
}

pub(crate) async fn outcomes(pool: &PgPool) -> Vec<String> {
    sqlx::query_scalar("SELECT outcome FROM scheduled_report_runs ORDER BY ran_at, id")
        .fetch_all(pool)
        .await
        .unwrap()
}

pub(crate) async fn make_due(pool: &PgPool) {
    sqlx::query("UPDATE scheduled_reports SET next_run_at = now() - interval '1 minute'")
        .execute(pool)
        .await
        .unwrap();
}

#[sqlx::test]
async fn wf05_saved_alert_scheduled_reports(pool: PgPool) {
    let api = Api::new(pool.clone(), "/reports/cross").await;
    let pair = pair(&api, "active", "wf05_report").await;
    let vi = member_with(
        &api.app,
        &pool,
        &api.ws,
        "vi@example.com",
        &["integration.view"],
    )
    .await;
    let def = json!({"template_key": "fulfilled_without_invoice", "pair_id": pair, "saved": true,
                     "params": {"date_from": "2026-11-16", "date_to": "2026-11-22"}});
    let (_, res) = api.call(Method::POST, "/definitions", Some(def), &vi).await;
    let def_id = Uuid::parse_str(res["data"]["report_definition_id"].as_str().unwrap()).unwrap();
    let sched = |token: String| {
        let api = &api;
        async move {
            let uri = format!("/v1/workspace/{}/scheduled-reports", api.ws);
            let body = json!({"report": "cross_erp_exceptions", "frequency": "daily", "hour": 7});
            send(&api.app, Method::POST, &uri, Some(body), Some(&token)).await
        }
    };
    let (s, res) = sched(vi.clone()).await;
    assert_eq!(s, StatusCode::CREATED, "{res}");
    let (state, outbox) = job_state(&pool);
    let mails = || {
        outbox
            .lock()
            .unwrap()
            .iter()
            .filter(|m| m.subject.starts_with("Sayla report"))
            .cloned()
            .collect::<Vec<_>>()
    };

    // no finished run yet: nothing to say; the slot queues a fresh run
    make_due(&pool).await;
    run_reports(&state).await;
    assert_eq!(outcomes(&pool).await, ["skipped_empty"]);
    let queued: i64 =
        sqlx::query_scalar("SELECT count(*) FROM report_runs WHERE definition_id = $1")
            .bind(def_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(queued, 1);

    // a finished run with exceptions: mailed to the member's own login only
    seeded(&api, &pair, Some(def_id), "succeeded").await;
    make_due(&pool).await;
    run_reports(&state).await;
    let m = mails();
    assert_eq!(m.len(), 1);
    assert_eq!(m[0].to, "vi@example.com");
    assert!(
        m[0].body
            .contains("3 without a match, 1 with more than one candidate"),
        "{}",
        m[0].body
    );
    assert!(
        m[0].body
            .contains("unmatched 10.30 EUR (Odoo amounts, operational)"),
        "{}",
        m[0].body
    );
    assert!(m[0].body.contains("Europe/Bucharest"), "{}", m[0].body);

    // view taken away: paused, nothing sent
    sqlx::query(
        "DELETE FROM team_permissions WHERE team_id IN (SELECT team_id FROM team_members
             WHERE user_id = (SELECT id FROM users WHERE email = 'vi@example.com'))",
    )
    .execute(&pool)
    .await
    .unwrap();
    make_due(&pool).await;
    run_reports(&state).await;
    assert_eq!(outcomes(&pool).await.last().unwrap(), "paused_access");
    assert_eq!(mails().len(), 1);
}

/// Two active connections (Odoo, NetSuite) of `api`'s workspace, for pair creation by route.
async fn connections(api: &Api) -> (String, String) {
    sqlx::query_as(
        "WITH u AS (SELECT created_by_user_id AS id FROM workspaces WHERE id = $1::uuid),
              s AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by, status)
                    SELECT $1::uuid, 'odoo', 'o-route', '{}', id, 'active' FROM u RETURNING id),
              t AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by, status)
                    SELECT $1::uuid, 'netsuite', 'n-route', '{}', id, 'active' FROM u RETURNING id)
         SELECT s.id::text, t.id::text FROM s, t",
    )
    .bind(&api.ws)
    .fetch_one(&api.pool)
    .await
    .unwrap()
}

#[sqlx::test]
async fn report_pair_created_and_activated_by_route(pool: PgPool) {
    let api = Api::new(pool, "/integrations/pairs").await;
    let (odoo, ns) = connections(&api).await;
    let body = json!({"workflow_key": "wf05_report", "source_connection_id": odoo,
                      "target_connection_id": ns});
    let (s, res) = api.call(Method::POST, "", Some(body), &api.owner).await;
    assert_eq!(s, StatusCode::CREATED, "{res}");
    let id = res["data"]["pair_id"].as_str().unwrap().to_owned();
    // no WF-01 company mappings or Odoo controls: a report pair activates on its connections
    let (s, res) = api
        .call(Method::POST, &format!("/{id}/activate"), None, &api.owner)
        .await;
    assert_eq!(s, StatusCode::OK, "{res}");
    assert_eq!(res["data"]["workflow_key"], "wf05_report");
    assert_eq!(res["data"]["status"], "active");
    // sides still checked: NetSuite as source is refused
    let swapped = json!({"workflow_key": "wf05_report", "source_connection_id": ns,
                         "target_connection_id": odoo});
    let (s, _) = api.call(Method::POST, "", Some(swapped), &api.owner).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    let bad =
        json!({"workflow_key": "wf09", "source_connection_id": odoo, "target_connection_id": ns});
    let (s, _) = api.call(Method::POST, "", Some(bad), &api.owner).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
}

#[sqlx::test]
async fn join_rule_upserts_and_reads(pool: PgPool) {
    let api = Api::new(pool.clone(), "/integrations/pairs").await;
    let p = pair(&api, "active", "wf05_report").await;
    let path = format!("/{p}/join-rules/so_external_id_template");
    let (s, res) = api.call(Method::GET, &path, None, &api.owner).await;
    assert_eq!(
        (s, res["data"].clone()),
        (StatusCode::OK, json!({"template": null}))
    );
    for t in ["odoo-so-{source_id}", "SO{source_id}"] {
        let (s, res) = api
            .call(
                Method::POST,
                &path,
                Some(json!({"template": t})),
                &api.owner,
            )
            .await;
        assert_eq!(s, StatusCode::OK, "{res}");
        assert_eq!(res["data"]["template"], t);
    }
    let (_, res) = api.call(Method::GET, &path, None, &api.owner).await;
    assert_eq!(res["data"]["template"], "SO{source_id}");
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM report_join_rules")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(rows, 1);
    for bad in [
        json!({"template": "odoo-so"}),
        json!({"template": format!("{}{{source_id}}", "x".repeat(190))}),
        json!({}),
    ] {
        let (s, res) = api.call(Method::POST, &path, Some(bad), &api.owner).await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
        assert!(res["errors"]["template"].is_array(), "{res}");
    }
    // only report pairs carry join rules
    let wf01 = pair(&api, "active", "wf01_purchase").await;
    let (s, _) = api
        .call(
            Method::GET,
            &format!("/{wf01}/join-rules/so_external_id_template"),
            None,
            &api.owner,
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, _) = api
        .call(
            Method::GET,
            &format!("/{p}/join-rules/other_rule"),
            None,
            &api.owner,
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

#[sqlx::test]
async fn join_rule_other_workspace_refused(pool: PgPool) {
    let api = Api::new(pool.clone(), "/integrations/pairs").await;
    let p = pair(&api, "active", "wf05_report").await;
    let path = format!("/{p}/join-rules/so_external_id_template");
    let other = api.as_new_owner("eve@example.com", "evil").await;
    let body = json!({"template": "x-{source_id}"});
    for (m, b) in [(Method::GET, None), (Method::POST, Some(body.clone()))] {
        let (s, _) = other.call(m.clone(), &path, b.clone(), &other.owner).await;
        assert_eq!(s, StatusCode::NOT_FOUND);
        let (s, _) = api.call(m, &path, b, &other.owner).await;
        assert_eq!(s, StatusCode::NOT_FOUND);
    }
    // view may read, only manage may write
    let vi = member_with(
        &api.app,
        &pool,
        &api.ws,
        "vi@example.com",
        &["integration.view"],
    )
    .await;
    let (s, _) = api.call(Method::GET, &path, None, &vi).await;
    assert_eq!(s, StatusCode::OK);
    let (s, _) = api.call(Method::POST, &path, Some(body), &vi).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
}

#[sqlx::test]
async fn runs_are_bounded_and_deduped(pool: PgPool) {
    let api = Api::new(pool.clone(), "/reports/cross").await;
    let pair = pair(&api, "active", "wf05_report").await;
    let mut long = run_body(&pair);
    long["date_from"] = json!("2025-01-01");
    let (s, res) = api
        .call(Method::POST, "/runs", Some(long), &api.owner)
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(res["errors"]["date_to"].is_array(), "{res}");
    let mut ancient = run_body(&pair);
    ancient["date_from"] = json!("0001-01-01");
    ancient["date_to"] = json!("0001-01-02");
    let (s, _) = api
        .call(Method::POST, "/runs", Some(ancient), &api.owner)
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    // the same report while one is open answers with that run, no second job
    let (_, a) = api
        .call(Method::POST, "/runs", Some(run_body(&pair)), &api.owner)
        .await;
    let (_, b) = api
        .call(Method::POST, "/runs", Some(run_body(&pair)), &api.owner)
        .await;
    assert_eq!(a["data"]["report_run_id"], b["data"]["report_run_id"]);
    let jobs: i64 = sqlx::query_scalar("SELECT count(*) FROM jobs WHERE kind = 'wf05_report_run'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(jobs, 1);
}

#[sqlx::test]
async fn saved_definitions_are_capped(pool: PgPool) {
    let api = Api::new(pool, "/reports/cross").await;
    let pair = pair(&api, "active", "wf05_report").await;
    let def = json!({"template_key": "rfq_vs_po", "pair_id": pair, "saved": true,
                     "params": {"date_from": "2026-11-01", "date_to": "2026-11-07"}});
    for _ in 0..10 {
        let (s, _) = api
            .call(Method::POST, "/definitions", Some(def.clone()), &api.owner)
            .await;
        assert_eq!(s, StatusCode::CREATED);
    }
    let (s, res) = api
        .call(Method::POST, "/definitions", Some(def), &api.owner)
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(res["errors"]["saved"].is_array(), "{res}");
}

// ---------- Zoho Inventory `shipped_not_invoiced` (contracts §12.9) ----------

/// An active single-system WF-05 pair on one Zoho Inventory connection (target = source).
async fn zoho_pair(api: &Api) -> String {
    sqlx::query_scalar(
        "WITH u AS (SELECT created_by_user_id AS id FROM workspaces WHERE id = $1::uuid),
              s AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by)
                    SELECT $1::uuid, 'zoho_inventory', 'z', '{}', id FROM u RETURNING id)
         INSERT INTO integration_pairs (workspace_id, workflow_key, source_connection_id,
             target_connection_id, config, created_by, status)
         SELECT $1::uuid, 'wf05_report', s.id, s.id, '{}', u.id, 'active' FROM s, u RETURNING id::text",
    )
    .bind(&api.ws)
    .fetch_one(&api.pool)
    .await
    .unwrap()
}

fn zoho_body(pair: &str, template: &str) -> Value {
    json!({"template_key": template, "pair_id": pair,
           "date_from": "2026-11-01", "date_to": "2026-11-30"})
}

#[sqlx::test]
async fn wf05_zoho_template_fits_only_zoho_pairs(pool: PgPool) {
    let api = Api::new(pool, "/reports/cross").await;
    let z = zoho_pair(&api).await;
    let o = pair(&api, "active", "wf05_report").await;
    let (s, b) = api
        .call(
            Method::POST,
            "/runs",
            Some(zoho_body(&z, "shipped_not_invoiced")),
            &api.owner,
        )
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{b}");
    for (p, tpl) in [
        (&o, "shipped_not_invoiced"),
        (&z, "fulfilled_without_invoice"),
        (&z, "rfq_vs_po"),
    ] {
        let (s, b) = api
            .call(Method::POST, "/runs", Some(zoho_body(p, tpl)), &api.owner)
            .await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{tpl}: {b}");
        assert_eq!(
            b["errors"]["template_key"][0],
            "This report does not fit the systems of the selected pair."
        );
        let def = json!({"template_key": tpl, "pair_id": p,
                         "params": {"date_from": "2026-11-01", "date_to": "2026-11-07"}});
        let (s, _) = api
            .call(Method::POST, "/definitions", Some(def), &api.owner)
            .await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{tpl}");
    }
}

#[sqlx::test]
async fn wf05_zoho_other_workspace_refused(pool: PgPool) {
    let api = Api::new(pool, "/reports/cross").await;
    let z = zoho_pair(&api).await;
    let other = api.as_new_owner("eve@example.com", "evil").await;
    let (s, _) = other
        .call(
            Method::POST,
            "/runs",
            Some(zoho_body(&z, "shipped_not_invoiced")),
            &other.owner,
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, _) = api
        .call(
            Method::POST,
            "/runs",
            Some(zoho_body(&z, "shipped_not_invoiced")),
            &other.owner,
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}
