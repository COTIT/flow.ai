//! WF-12 Office entity (WAVE2-PLAN §4.4 Reads, "Office-native"): the pack reads this workspace's
//! own book through the accounting trial-balance port, closing balances as of the period end.

use axum::http::{Method, StatusCode};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;
use verzo_360_api::jobs::{self, kinds::Ctx, runner::Step};

use super::accounting_reports::{book, post};
use crate::{accounting::world, common};

/// Run the queued `wf12_run` jobs (an Office entity reads this database, whatever the mode).
async fn run_jobs(pool: &PgPool) {
    let state = common::state(pool.clone(), verzo_360_api::mail::Mailer::capture().0);
    let ctx = Ctx {
        shipping: None,
        invoice_state: Some(state.clone()),
        assistant_api_key: None,
        db: state.db.clone(),
        files: state.files.clone(),
        http: verzo_360_api::outbound::Outbound::new(&[]).unwrap(),
        credentials: state.credentials.clone(),
        payments: state.payments.clone(),
    };
    while let Some(job) = jobs::repo::claim(&state.db, &[jobs::kinds::WF12_RUN], 2, jobs::LEASE)
        .await
        .unwrap()
    {
        assert!(matches!(
            jobs::kinds::dispatch(&ctx, job.clone()).await.unwrap(),
            Step::Done
        ));
        jobs::repo::finish(&state.db, job.id, job.token)
            .await
            .unwrap();
    }
}

#[sqlx::test]
async fn wf12_office_tb_from_trial_balance_port(pool: PgPool) {
    let mut w = world(pool).await;
    let a = book(&mut w).await;
    post(
        &w,
        "2027-01-05",
        &[(&a.cash, "1000", "0"), (&a.capital, "0", "1000")],
    )
    .await;
    post(
        &w,
        "2027-01-15",
        &[(&a.cash, "250.50", "0"), (&w.income, "0", "250.50")],
    )
    .await;
    // after the period end: never in the pack
    post(
        &w,
        "2027-02-01",
        &[(&a.cash, "10", "0"), (&w.income, "0", "10")],
    )
    .await;
    let ws = Uuid::parse_str(&w.ws).unwrap();
    sqlx::query(
        "WITH c AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by, status)
                    SELECT id, 'office', 'Sayla', '{}', created_by_user_id, 'active' FROM workspaces
                    WHERE id = $1 RETURNING id, workspace_id, created_by)
         INSERT INTO group_entities (workspace_id, connection_id, scope_ref, legal_name,
             functional_currency_ref, created_by)
         SELECT c.workspace_id, c.id, 'office', 'Own book', 'EUR', c.created_by FROM c",
    )
    .bind(ws)
    .execute(&w.pool)
    .await
    .unwrap();
    let packs = format!("/v1/workspace/{}/workflows/close-packs", w.ws);
    let (s, r) = common::send(
        &w.app,
        Method::POST,
        &packs,
        Some(json!({"period_end": "2027-01-31"})),
        Some(&w.owner),
    )
    .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{r}");
    let id = r["data"]["close_pack_id"].as_str().unwrap().to_owned();
    run_jobs(&w.pool).await;
    let (s, p) = common::send(
        &w.app,
        Method::GET,
        &format!("{packs}/{id}"),
        None,
        Some(&w.owner),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(p["data"]["status"], "collecting", "nothing is mapped yet");
    let e = &p["data"]["entities"][0];
    assert_eq!(e["status"], "unmapped", "balanced, accounts listed");
    assert_eq!(e["unmapped_accounts"].as_array().unwrap().len(), 3);
    let income: String = sqlx::query_scalar("SELECT code FROM accounts WHERE id = $1::uuid")
        .bind(&w.income)
        .fetch_one(&w.pool)
        .await
        .unwrap();
    let mut lines: Vec<(String, String, String, String)> = sqlx::query_as(
        "SELECT account_ext_id, currency_ref, debit::text, credit::text FROM close_pack_lines
         WHERE workspace_id = $1 AND pack_id = $2",
    )
    .bind(ws)
    .bind(Uuid::parse_str(&id).unwrap())
    .fetch_all(&w.pool)
    .await
    .unwrap();
    lines.sort();
    let mut want = vec![
        (
            "1000".to_string(),
            "EUR".to_string(),
            "1250.50".to_string(),
            "0".to_string(),
        ),
        ("3000".into(), "EUR".into(), "0".into(), "1000.00".into()),
        (income, "EUR".into(), "0".into(), "250.50".into()),
    ];
    want.sort();
    assert_eq!(lines, want);
}
