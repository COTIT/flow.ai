//! WF-05 `shipped_not_invoiced` against the doc-copied fake Zoho (contracts §12.9): list rows and
//! GET-one bodies shaped like the ZI/salesorders examples. Read only; amounts from SQL.

use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use super::{execute_zoho, repo};
use crate::{
    integrations::{
        capability::ProviderError,
        providers::zoho::{self, fake},
        snapshot::{self, End},
    },
    jobs::runner::Step,
};

struct T {
    pool: PgPool,
    ws: Uuid,
    pair: Uuid,
    conn: Uuid,
    z: fake::Shared,
    c: zoho::Client,
}

async fn t(pool: PgPool) -> T {
    let (ws, pair, conn): (Uuid, Uuid, Uuid) = sqlx::query_as(
        "WITH u AS (INSERT INTO users (email, first_name, last_name, password_hash)
                    VALUES ('s@x.io', 'S', 'X', 'h') RETURNING id),
              w AS (INSERT INTO workspaces (name, created_by_user_id) SELECT 'ws5', id FROM u RETURNING id),
              s AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by, status)
                    SELECT w.id, 'zoho_inventory', 'z', '{\"daily_call_budget\": 500}', u.id, 'active'
                    FROM w, u RETURNING id, workspace_id)
         INSERT INTO integration_pairs (workspace_id, workflow_key, source_connection_id,
             target_connection_id, config, created_by, status)
         SELECT s.workspace_id, 'wf05_report', s.id, s.id, '{}', u.id, 'active'
         FROM s, u RETURNING workspace_id, id, source_connection_id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let (base, z) = fake::start().await;
    T {
        pool,
        ws,
        pair,
        conn,
        c: fake::client(&base),
        z,
    }
}

/// ZI/salesorders list example row.
fn row(id: u64, status: &str, date: &str) -> Value {
    json!({"salesorder_id": id, "customer_name": "Molly", "customer_id": 4815000000044080u64,
        "status": status, "salesorder_number": format!("SO-{id}"), "date": date,
        "currency_code": "USD", "total": 350, "last_modified_time": "2015-05-28T00:00:00.000Z"})
}

/// ZI/salesorders "Retrieve" example shape with one line per `(line_id, qty, shipped, invoiced, rate)`.
fn so(
    id: u64,
    currency: &str,
    precision: Option<u8>,
    lines: &[(u64, &str, &str, &str, &str)],
) -> Value {
    let n = |s: &str| -> Value { serde_json::from_str(s).unwrap() };
    let mut v = json!({"salesorder_id": id, "salesorder_number": format!("SO-{id}"),
        "date": "2026-11-10", "status": "partially_shipped", "currency_code": currency,
        "line_items": lines.iter().map(|(l, q, s, i, r)| json!({"line_item_id": l,
            "item_id": 4815000000044100u64, "name": "Laptop-white/15inch/dell", "rate": n(r),
            "quantity": n(q), "quantity_invoiced": n(i), "quantity_packed": n(s),
            "quantity_shipped": n(s), "unit": "qty", "item_total": 244})).collect::<Vec<_>>()});
    if let Some(p) = precision {
        v["price_precision"] = json!(p);
    }
    v
}

impl T {
    fn list(&self, rows: Vec<Value>) {
        self.z
            .lock()
            .unwrap()
            .lists
            .insert("salesorders".into(), rows);
    }

    fn put(&self, body: Value) {
        let id = body["salesorder_id"].to_string();
        self.z
            .lock()
            .unwrap()
            .records
            .insert(format!("salesorders/{id}"), fake::one("salesorder", body));
    }

    async fn run(&self, ws: Uuid) -> Uuid {
        sqlx::query_scalar(
            "INSERT INTO report_runs (workspace_id, pair_id, template_key, params, tz, date_from, date_to)
             VALUES ($1, $2, 'shipped_not_invoiced', '{}', 'UTC', '2026-11-01', '2026-11-30') RETURNING id",
        )
        .bind(ws)
        .bind(self.pair)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn exec(&self, run: Uuid, budget: i64, attempt: i32) -> Result<Step, String> {
        let r = repo::start(&self.pool, self.ws, run)
            .await
            .unwrap()
            .unwrap();
        execute_zoho(
            &self.pool,
            self.ws,
            &r,
            Ok::<_, &ProviderError>((&self.c, budget)),
            (attempt, 5),
        )
        .await
        .map_err(|e| e.to_string())
    }

    /// `(line ext_id, amount, currency)` of the run's rows.
    async fn rows(&self, run: Uuid) -> Vec<(String, Option<String>, Option<String>)> {
        sqlx::query_as(
            "SELECT e.ext_id, r.amount::text, r.currency_ref FROM report_rows r
             JOIN ext_records e ON e.id = r.left_record_id
             WHERE r.workspace_id = $1 AND r.run_id = $2 ORDER BY e.ext_id",
        )
        .bind(self.ws)
        .bind(run)
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    async fn status(&self, run: Uuid) -> String {
        sqlx::query_scalar("SELECT status FROM report_runs WHERE id = $1")
            .bind(run)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }
}

#[sqlx::test]
async fn wf05_zoho_shipped_not_invoiced_rows_and_totals_in_sql(pool: PgPool) {
    let t = t(pool).await;
    t.list(vec![row(1, "partially_shipped", "2026-11-10")]);
    t.put(so(
        1,
        "USD",
        Some(2),
        &[
            (11, "10", "6", "2", "12.5"),     // open 4 × 12.5 = 50.00
            (12, "5", "5", "5", "99"),        // fully invoiced: no row
            (13, "3", "0", "0", "7"),         // nothing shipped: no row
            (14, "2.5", "2.5", "0.5", "0.1"), // open 2 × 0.1 = 0.20
        ],
    ));
    let run = t.run(t.ws).await;
    assert!(matches!(t.exec(run, 500, 1).await, Ok(Step::Done)));
    assert_eq!(t.status(run).await, "succeeded");
    assert_eq!(
        t.rows(run).await,
        [
            ("11".into(), Some("50.00".into()), Some("USD".into())),
            ("14".into(), Some("0.20".into()), Some("USD".into())),
        ]
    );
    let total: String = sqlx::query_scalar(
        "SELECT sum(amount)::text FROM report_rows WHERE workspace_id = $1 AND run_id = $2",
    )
    .bind(t.ws)
    .bind(run)
    .fetch_one(&t.pool)
    .await
    .unwrap();
    assert_eq!(total, "50.20");
}

#[sqlx::test]
async fn wf05_zoho_rounds_to_price_precision_in_sql(pool: PgPool) {
    let t = t(pool).await;
    t.list(vec![
        row(1, "confirmed", "2026-11-10"),
        row(2, "confirmed", "2026-11-11"),
        row(3, "confirmed", "2026-11-12"),
    ]);
    // 3 × 0.125 = 0.375: precision 2 → 0.38 (half away from zero); 0 → 0; none → exact.
    t.put(so(1, "USD", Some(2), &[(11, "3", "3", "0", "0.125")]));
    t.put(so(2, "JPY", Some(0), &[(21, "3", "3", "0", "0.125")]));
    t.put(so(3, "USD", None, &[(31, "3", "3", "0", "0.125")]));
    let run = t.run(t.ws).await;
    t.exec(run, 500, 1).await.unwrap();
    let got: Vec<Option<String>> = t.rows(run).await.into_iter().map(|r| r.1).collect();
    assert_eq!(
        got,
        [Some("0.38".into()), Some("0".into()), Some("0.375".into())]
    );
}

#[sqlx::test]
async fn wf05_zoho_totals_per_currency_no_fx(pool: PgPool) {
    let t = t(pool).await;
    t.list(vec![
        row(1, "confirmed", "2026-11-10"),
        row(2, "confirmed", "2026-11-10"),
    ]);
    t.put(so(1, "USD", Some(2), &[(11, "1", "1", "0", "10")]));
    t.put(so(2, "EUR", Some(2), &[(21, "1", "1", "0", "10")]));
    let run = t.run(t.ws).await;
    t.exec(run, 500, 1).await.unwrap();
    let totals: Vec<(Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT currency_ref, sum(amount)::text FROM report_rows
         WHERE workspace_id = $1 AND run_id = $2 GROUP BY 1 ORDER BY 1",
    )
    .bind(t.ws)
    .bind(run)
    .fetch_all(&t.pool)
    .await
    .unwrap();
    assert_eq!(
        totals,
        [
            (Some("EUR".into()), Some("10.00".into())),
            (Some("USD".into()), Some("10.00".into()))
        ]
    );
}

#[sqlx::test]
async fn wf05_zoho_void_draft_and_out_of_window_orders_skipped(pool: PgPool) {
    let t = t(pool).await;
    t.list(vec![
        row(1, "Void", "2026-11-10"),
        row(2, "draft", "2026-11-10"),
        row(3, "confirmed", "2026-10-31"),
        row(4, "confirmed", "2026-11-30"),
    ]);
    t.put(so(4, "USD", Some(2), &[(41, "1", "1", "0", "10")]));
    let run = t.run(t.ws).await;
    t.exec(run, 500, 1).await.unwrap();
    assert_eq!(t.rows(run).await.len(), 1);
    let reads: Vec<String> = fake::api_calls(&t.z)
        .iter()
        .map(|s| s.path.clone())
        .filter(|p| p.starts_with("/inventory/v1/salesorders/"))
        .collect();
    assert_eq!(
        reads,
        ["/inventory/v1/salesorders/4"],
        "only in-window, live orders read"
    );
    assert!(
        fake::api_calls(&t.z).iter().all(|s| s.method == "GET"),
        "reads only"
    );
}

#[sqlx::test]
async fn wf05_zoho_odd_quantities_left_out(pool: PgPool) {
    let t = t(pool).await;
    t.list(vec![row(1, "confirmed", "2026-11-10")]);
    let mut body = so(
        1,
        "USD",
        Some(2),
        &[(11, "1", "1", "0", "10"), (12, "1", "1", "0", "10")],
    );
    body["line_items"][1]["quantity_shipped"] = json!("");
    t.put(body);
    let run = t.run(t.ws).await;
    t.exec(run, 500, 1).await.unwrap();
    let ids: Vec<String> = t.rows(run).await.into_iter().map(|r| r.0).collect();
    assert_eq!(
        ids,
        ["11"],
        "unknown shipped quantity is never read as 0 or as open"
    );
}

#[sqlx::test]
async fn wf05_zoho_budget_partial_is_labelled(pool: PgPool) {
    let t = t(pool).await;
    t.list((1..=5).map(|i| row(i, "confirmed", "2026-11-10")).collect());
    for i in 1..=5 {
        t.put(so(i, "USD", Some(2), &[(i * 10, "1", "1", "0", "10")]));
    }
    let run = t.run(t.ws).await;
    let r = repo::start(&t.pool, t.ws, run).await.unwrap().unwrap();
    super::execute_zoho_capped(
        &t.pool,
        t.ws,
        &r,
        Ok::<_, &ProviderError>((&t.c, 500)),
        (1, 5),
        3,
    )
    .await
    .unwrap();
    assert_eq!(t.status(run).await, "partial");
    assert_eq!(t.rows(run).await.len(), 2, "1 list call + 2 order reads");
}

#[sqlx::test]
async fn wf05_zoho_budget_used_fails_without_calls(pool: PgPool) {
    let t = t(pool).await;
    t.list(vec![row(1, "confirmed", "2026-11-10")]);
    let used = snapshot::start_run(&t.pool, t.ws, t.conn, "wf02_match")
        .await
        .unwrap();
    snapshot::finish(&t.pool, t.ws, used, 450, 0, End::Succeeded)
        .await
        .unwrap();
    let run = t.run(t.ws).await;
    t.exec(run, 500, 5).await.unwrap();
    assert!(fake::api_calls(&t.z).is_empty(), "no Zoho call over budget");
    assert_eq!(t.status(run).await, "failed");
}

#[sqlx::test]
async fn wf05_zoho_transient_retries_then_succeeds(pool: PgPool) {
    let t = t(pool).await;
    t.list(vec![row(1, "confirmed", "2026-11-10")]);
    t.put(so(1, "USD", Some(2), &[(11, "1", "1", "0", "10")]));
    t.z.lock()
        .unwrap()
        .api_replies
        .push_back((429, json!({"code": 44, "message": "too many requests"})));
    let run = t.run(t.ws).await;
    assert!(
        t.exec(run, 500, 1).await.is_err(),
        "transient: the rail retries"
    );
    assert!(matches!(t.exec(run, 500, 2).await, Ok(Step::Done)));
    assert_eq!(t.status(run).await, "succeeded");
    assert_eq!(t.rows(run).await.len(), 1, "retry never doubles rows");
}
