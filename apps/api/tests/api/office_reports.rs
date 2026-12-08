//! WF-05 `shipped_not_invoiced` on Sayla Office (contracts §15.10): posted shipments whose
//! recognition no invoice holds, one row each with the stored net in major units (SQL), the
//! template fits an Office-only pair, and another workspace's shipments are never read.

use axum::http::{Method, StatusCode};
use rust_decimal::Decimal;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;
use verzo_360_api::{
    AppState,
    jobs::{kinds, repo::Claimed},
};

use crate::{
    common::{Api, invoicing::F},
    sales_billing::{active, bill, order, ship},
    shipments::today,
};

/// An active Office-only WF-05 pair of `api`'s workspace (target = source).
async fn office_pair(api: &Api) -> String {
    sqlx::query_scalar(
        "WITH u AS (SELECT created_by_user_id AS id FROM workspaces WHERE id = $1::uuid),
              s AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by)
                    SELECT $1::uuid, 'office', 'Sayla Office', '{}', id FROM u RETURNING id)
         INSERT INTO integration_pairs (workspace_id, workflow_key, source_connection_id,
             target_connection_id, config, created_by, status)
         SELECT $1::uuid, 'wf05_report', s.id, s.id, '{}', u.id, 'active' FROM s, u RETURNING id::text",
    )
    .bind(&api.ws)
    .fetch_one(&api.pool)
    .await
    .unwrap()
}

/// Queue a `template` run of today on `pair` as `api`'s owner, run its job through the real
/// dispatch; the run body.
async fn run(api: &Api, state: &AppState, pair: &str, template: &str) -> (StatusCode, Value) {
    let reports = api.with_base("/reports/cross");
    let body = json!({"template_key": template, "pair_id": pair,
                      "date_from": today(), "date_to": today()});
    let (s, b) = reports
        .call(Method::POST, "/runs", Some(body), &api.owner)
        .await;
    if s != StatusCode::ACCEPTED {
        return (s, b);
    }
    let id = b["data"]["report_run_id"].as_str().unwrap().to_owned();
    let ctx = kinds::Ctx {
        shipping: None,
        invoice_state: Some(state.clone()),
        assistant_api_key: None,
        db: api.pool.clone(),
        files: None,
        http: verzo_360_api::outbound::Outbound::new(&[]).unwrap(),
        credentials: None,
        payments: Default::default(),
    };
    let job = Claimed {
        id: Uuid::now_v7(),
        kind: kinds::WF05_REPORT_RUN.into(),
        workspace_id: Some(Uuid::parse_str(&api.ws).unwrap()),
        payload: json!({ "report_run_id": id }),
        attempts: 1,
        max_attempts: 5,
        created_by: None,
        token: Uuid::now_v7(),
    };
    kinds::dispatch(&ctx, job).await.unwrap();
    reports
        .call(Method::GET, &format!("/runs/{id}"), None, &api.owner)
        .await
}

/// Net of `shipment`'s recognition in major units, from the stored minor units.
async fn net(f: &F, shipment: &Value) -> String {
    let (minor, dp): (i64, i32) = sqlx::query_as(
        "SELECT r.net, c.decimals::int FROM sales_recognitions r
         JOIN currencies c ON c.workspace_id = r.workspace_id AND c.id = r.currency_id
         WHERE r.shipment_id = $1::uuid",
    )
    .bind(shipment["id"].as_str().unwrap())
    .fetch_one(&f.api.pool)
    .await
    .unwrap();
    Decimal::new(minor, u32::try_from(dp).unwrap()).to_string()
}

#[sqlx::test]
async fn wf05_office_lists_posted_unbilled_shipments(pool: PgPool) {
    let f = active(pool).await;
    let (o, line) = order(&f, "5").await;
    let open = ship(&f, &o, &line, "2").await;
    let billed = ship(&f, &o, &line, "1").await;
    let (s, b) = bill(&f, &o, &billed).await;
    assert_eq!(s, StatusCode::CREATED, "{b}");
    let pair = office_pair(&f.api).await;
    let (s, b) = run(&f.api, &f.delivery_state, &pair, "shipped_not_invoiced").await;
    assert_eq!(s, StatusCode::OK, "{b}");
    let d = &b["data"];
    assert_eq!(d["status"], "succeeded", "{d}");
    let rows = d["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "{d}");
    assert_eq!(rows[0]["left"]["kind"], "delivery");
    assert_eq!(rows[0]["left"]["ext_id"], open["id"]);
    assert_eq!(rows[0]["match_state"], "unmatched");
    let want = net(&f, &open).await;
    assert_ne!(want, "0");
    assert_eq!(rows[0]["amount"], want.as_str());
    let cur = rows[0]["currency_ref"].as_str().unwrap();
    assert_eq!(
        d["totals"],
        json!([{"currency_ref": cur, "match_state": "unmatched", "amount": want, "count": 1}])
    );
    let number: String = sqlx::query_scalar("SELECT number FROM orders WHERE id = $1::uuid")
        .bind(&o)
        .fetch_one(&f.api.pool)
        .await
        .unwrap();
    assert_eq!(rows[0]["left"]["label"], number.as_str());
    assert_eq!(rows[0]["left"]["doc_date"], today().as_str());
}

#[sqlx::test]
async fn wf05_office_fits_only_shipped_not_invoiced(pool: PgPool) {
    let f = active(pool).await;
    let pair = office_pair(&f.api).await;
    for tpl in ["fulfilled_without_invoice", "rfq_vs_po"] {
        let (s, b) = run(&f.api, &f.delivery_state, &pair, tpl).await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{tpl}: {b}");
        assert_eq!(
            b["errors"]["template_key"][0],
            "This report does not fit the systems of the selected pair."
        );
    }
}

#[sqlx::test]
async fn wf05_office_never_reads_another_workspace(pool: PgPool) {
    let f = active(pool).await;
    let (o, line) = order(&f, "5").await;
    ship(&f, &o, &line, "2").await;
    let other = f.api.as_new_owner("eve@example.com", "evil").await;
    let mine = office_pair(&f.api).await;
    let (s, _) = run(&other, &f.delivery_state, &mine, "shipped_not_invoiced").await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let theirs = office_pair(&other).await;
    let (s, b) = run(&other, &f.delivery_state, &theirs, "shipped_not_invoiced").await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["data"]["status"], "succeeded");
    assert_eq!(b["data"]["rows"], json!([]));
}
