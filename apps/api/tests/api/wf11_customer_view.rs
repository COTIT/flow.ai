//! WF-11 customer view runs over HTTP (contracts §16.4, §16.11): one run per question, each
//! entity cites its data age, totals per currency in SQL, only confirmed links count.

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use uuid::Uuid;
use verzo_360_api::integrations::group_runs;

use super::wf11_parties::{W, customers, suggest, world};
use crate::common::{send, send_raw, signup};

fn runs(w: &W, p: &str) -> String {
    format!("/v1/workspace/{}/workflows/customer-view/runs{p}", w.ws)
}

/// Confirm every suggested Duka Bora link; returns the party id.
async fn confirmed_duka(w: &W) -> String {
    suggest(w).await;
    let list = customers(w, &w.viewer).await;
    let p = list
        .iter()
        .find(|p| p["label"] == "Duka Bora")
        .unwrap()
        .clone();
    for l in p["links"].as_array().unwrap() {
        let uri = format!(
            "/v1/workspace/{}/group/parties/{}/links/{}/decide",
            w.ws,
            p["id"].as_str().unwrap(),
            l["id"].as_str().unwrap()
        );
        let (s, b) = send(
            &w.app,
            Method::POST,
            &uri,
            Some(json!({"decision": "confirm", "ext_id": l["ext_id"]})),
            Some(&w.rita),
        )
        .await;
        assert_eq!(s, StatusCode::OK, "{b}");
    }
    p["id"].as_str().unwrap().to_owned()
}

async fn create(w: &W, party: &str, key: &str) -> (StatusCode, Value) {
    let body = json!({"party_id": party, "date_from": "2026-11-01", "date_to": "2026-11-30"});
    let (s, raw) = send_raw(
        &w.app,
        Method::POST,
        &runs(w, ""),
        Some(body),
        Some(&w.viewer),
        &[("Idempotency-Key", key)],
    )
    .await;
    (s, serde_json::from_slice(&raw).unwrap_or(Value::Null))
}

/// Finish entity `e`'s source with a read run holding `docs` (kind, ext id, customer, currency, amount, date).
/// kind, ext id, customer, currency, amount, date.
type Doc<'a> = (
    &'a str,
    &'a str,
    &'a str,
    Option<&'a str>,
    Option<&'a str>,
    &'a str,
);

async fn read(w: &W, run: Uuid, e: Uuid, docs: &[Doc<'_>]) {
    let ws = Uuid::parse_str(&w.ws).unwrap();
    let conn: Uuid = sqlx::query_scalar("SELECT connection_id FROM group_entities WHERE id = $1")
        .bind(e)
        .fetch_one(&w.pool)
        .await
        .unwrap();
    let rr: Uuid = sqlx::query_scalar(
        "INSERT INTO ext_read_runs (workspace_id, connection_id, purpose, status, finished_at)
         VALUES ($1, $2, 'wf11_customer_view', 'succeeded', '2026-12-01T06:00:00Z') RETURNING id",
    )
    .bind(ws)
    .bind(conn)
    .fetch_one(&w.pool)
    .await
    .unwrap();
    for (kind, id, cust, cur, amt, date) in docs {
        sqlx::query(
            "INSERT INTO ext_records (workspace_id, connection_id, read_run_id, kind, ext_id, parent_ext_id,
                 currency_ref, amount, doc_date, fetched_at, raw)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8::numeric, $9::date, now(), $10)",
        )
        .bind(ws)
        .bind(conn)
        .bind(rr)
        .bind(kind)
        .bind(id)
        .bind(cust)
        .bind(cur)
        .bind(amt)
        .bind(date)
        .bind(json!({"name": format!("DOC-{id}")}))
        .execute(&w.pool)
        .await
        .unwrap();
    }
    group_runs::finish_source(&w.pool, ws, run, e, Some(rr), "succeeded", None)
        .await
        .unwrap();
}

#[sqlx::test]
async fn wf11_timeline_cites_entity_and_as_of(pool: sqlx::PgPool) {
    let w = world(pool).await;
    let party = confirmed_duka(&w).await;
    let (s, b) = create(&w, &party, "r1").await;
    assert_eq!(s, StatusCode::ACCEPTED, "{b}");
    let run = b["data"]["group_run_id"].as_str().unwrap().to_owned();
    // same question while running → same run; the job is queued once
    let (_, again) = create(&w, &party, "r2").await;
    assert_eq!(again["data"]["group_run_id"], run.as_str());
    let jobs: i64 = sqlx::query_scalar("SELECT count(*) FROM jobs WHERE kind = 'wf11_run'")
        .fetch_one(&w.pool)
        .await
        .unwrap();
    assert_eq!(jobs, 1);
    // while running: both entities listed, no data age yet
    let (s, v) = send(
        &w.app,
        Method::GET,
        &runs(&w, &format!("/{run}")),
        None,
        Some(&w.viewer),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["data"]["status"], "running");
    assert_eq!(v["data"]["sources"].as_array().unwrap().len(), 2);
    let rid = Uuid::parse_str(&run).unwrap();
    read(
        &w,
        rid,
        w.a,
        &[(
            "invoice",
            "5",
            "7",
            Some("KES"),
            Some("1160.50"),
            "2026-11-03",
        )],
    )
    .await;
    read(
        &w,
        rid,
        w.b,
        &[(
            "sales_order",
            "88",
            "1042",
            Some("KES"),
            Some("99.95"),
            "2026-11-04",
        )],
    )
    .await;
    let ws = Uuid::parse_str(&w.ws).unwrap();
    assert_eq!(
        group_runs::finish(&w.pool, ws, rid).await.unwrap(),
        "succeeded"
    );
    let (_, v) = send(
        &w.app,
        Method::GET,
        &runs(&w, &format!("/{run}")),
        None,
        Some(&w.viewer),
    )
    .await;
    let d = &v["data"];
    assert_eq!(d["status"], "succeeded");
    assert!(d["sources"].as_array().unwrap().iter().all(|s| {
        s["as_of"]
            .as_str()
            .is_some_and(|t| t.starts_with("2026-12-01"))
    }));
    let tl = d["timeline"].as_array().unwrap();
    assert_eq!(tl.len(), 2);
    assert_eq!(
        (tl[0]["ext_id"].as_str(), tl[0]["entity_id"].as_str()),
        (Some("88"), Some(w.b.to_string().as_str()))
    );
    assert_eq!(tl[1]["label"], "DOC-5");
    // history lists it
    let (_, h) = send(&w.app, Method::GET, &runs(&w, ""), None, Some(&w.viewer)).await;
    assert_eq!(h["data"][0]["party_label"], "Duka Bora");
}

#[sqlx::test]
async fn wf11_totals_per_currency_sql(pool: sqlx::PgPool) {
    let w = world(pool).await;
    let party = confirmed_duka(&w).await;
    let (_, b) = create(&w, &party, "t1").await;
    let rid = Uuid::parse_str(b["data"]["group_run_id"].as_str().unwrap()).unwrap();
    read(
        &w,
        rid,
        w.a,
        &[
            ("invoice", "5", "7", Some("KES"), Some("0.10"), "2026-11-03"),
            ("invoice", "6", "7", Some("KES"), Some("0.20"), "2026-11-05"),
            (
                "invoice",
                "9",
                "7",
                Some("USD"),
                Some("12.345"),
                "2026-11-05",
            ),
            ("delivery", "3", "7", None, None, "2026-11-04"),
            // outside the window: not counted
            ("invoice", "10", "7", Some("KES"), Some("100"), "2026-10-31"),
        ],
    )
    .await;
    read(&w, rid, w.b, &[]).await;
    let (_, v) = send(
        &w.app,
        Method::GET,
        &runs(&w, &format!("/{rid}")),
        None,
        Some(&w.viewer),
    )
    .await;
    let totals = v["data"]["totals"].as_array().unwrap();
    let kes = totals
        .iter()
        .find(|t| t["currency_ref"] == "KES" && t["kind"] == "invoice")
        .unwrap();
    assert_eq!(
        (kes["amount"].as_str(), kes["count"].as_i64()),
        (Some("0.30"), Some(2)),
        "exact decimal sum, no float"
    );
    let usd = totals.iter().find(|t| t["currency_ref"] == "USD").unwrap();
    assert_eq!(usd["amount"], "12.345", "no FX, no rounding");
    let del = totals.iter().find(|t| t["kind"] == "delivery").unwrap();
    assert!(del["amount"].is_null() && del["count"] == 1);
}

#[sqlx::test]
async fn wf11_unconfirmed_link_not_in_view(pool: sqlx::PgPool) {
    let w = world(pool).await;
    suggest(&w).await;
    let list = customers(&w, &w.viewer).await;
    let p = list.iter().find(|p| p["label"] == "Duka Bora").unwrap();
    let party = p["id"].as_str().unwrap();
    // confirm only the Odoo record; the NetSuite one stays suggested
    let l = p["links"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["ext_id"] == "7")
        .unwrap();
    let uri = format!(
        "/v1/workspace/{}/group/parties/{party}/links/{}/decide",
        w.ws,
        l["id"].as_str().unwrap()
    );
    send(
        &w.app,
        Method::POST,
        &uri,
        Some(json!({"decision": "confirm", "ext_id": "7"})),
        Some(&w.rita),
    )
    .await;
    let (_, b) = create(&w, party, "u1").await;
    let rid = Uuid::parse_str(b["data"]["group_run_id"].as_str().unwrap()).unwrap();
    let (_, v) = send(
        &w.app,
        Method::GET,
        &runs(&w, &format!("/{rid}")),
        None,
        Some(&w.viewer),
    )
    .await;
    let src = v["data"]["sources"].as_array().unwrap();
    assert_eq!(
        src.len(),
        1,
        "only the entity with a confirmed record is read"
    );
    read(
        &w,
        rid,
        w.a,
        &[
            ("invoice", "5", "7", Some("KES"), Some("10"), "2026-11-03"),
            // another customer's document in the same read is never shown
            ("invoice", "6", "8", Some("KES"), Some("10"), "2026-11-03"),
        ],
    )
    .await;
    let (_, v) = send(
        &w.app,
        Method::GET,
        &runs(&w, &format!("/{rid}")),
        None,
        Some(&w.viewer),
    )
    .await;
    let ids: Vec<_> = v["data"]["timeline"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["ext_id"].clone())
        .collect();
    assert_eq!(ids, [json!("5")]);
    // unlinking afterwards removes it from the same run's answer
    send(
        &w.app,
        Method::POST,
        &uri,
        Some(json!({"decision": "reject", "ext_id": "7", "reason": "wrong"})),
        Some(&w.rita),
    )
    .await;
    let (_, v) = send(
        &w.app,
        Method::GET,
        &runs(&w, &format!("/{rid}")),
        None,
        Some(&w.viewer),
    )
    .await;
    assert!(v["data"]["timeline"].as_array().unwrap().is_empty());
}

#[sqlx::test]
async fn wf11_run_input_and_other_workspace_refused(pool: sqlx::PgPool) {
    let w = world(pool).await;
    let party = confirmed_duka(&w).await;
    for body in [
        json!({"party_id": party, "date_from": "2026-01-01", "date_to": "2027-01-02"}),
        json!({"party_id": party, "date_from": "2026-11-30", "date_to": "2026-11-01"}),
        json!({"party_id": party, "date_from": "30/11/2026", "date_to": "2026-11-01"}),
    ] {
        let (s, _) = send(
            &w.app,
            Method::POST,
            &runs(&w, ""),
            Some(body),
            Some(&w.viewer),
        )
        .await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    }
    let body = json!({"party_id": Uuid::nil(), "date_from": "2026-11-01", "date_to": "2026-11-30"});
    let (s, _) = send(
        &w.app,
        Method::POST,
        &runs(&w, ""),
        Some(body),
        Some(&w.viewer),
    )
    .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (_, b) = create(&w, &party, "x1").await;
    let run = b["data"]["group_run_id"].as_str().unwrap().to_owned();
    let (eve, eve_ws) = signup(&w.app, "eve@example.com", "evil").await;
    let mine = format!("/v1/workspace/{eve_ws}/workflows/customer-view/runs");
    let (s, _) = send(
        &w.app,
        Method::GET,
        &format!("{mine}/{run}"),
        None,
        Some(&eve),
    )
    .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let body = json!({"party_id": party, "date_from": "2026-11-01", "date_to": "2026-11-30"});
    let (s, _) = send(&w.app, Method::POST, &mine, Some(body), Some(&eve)).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, h) = send(&w.app, Method::GET, &mine, None, Some(&eve)).await;
    assert_eq!(s, StatusCode::OK);
    assert!(h["data"].as_array().unwrap().is_empty());
    let (s, _) = send(
        &w.app,
        Method::GET,
        &runs(&w, &format!("/{run}")),
        None,
        Some(&eve),
    )
    .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}
