//! /v1/workspace/{ws}/workflows/group-ar/runs and /statements/{party} (contracts §16.11): 202 + one
//! live run per question, sources per entity (Office `not_supported`), empty statement before the
//! first finished run, the `group_customer_statement` schedule, review case filter, permissions
//! and cross-workspace 404. Matching, ageing and cases are covered by the engine tests.

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use sqlx::PgPool;

use super::{
    cross_reports::{job_state, make_due, outcomes, run_reports},
    group_entities::connection,
};
use crate::common::{Api, member_with};

struct W {
    api: Api,
    customer: String,
    vendor: String,
    odoo: String,
    office: String,
}

async fn party(api: &Api, kind: &str, links: Value) -> String {
    let (s, r) = api
        .with_base("/group/parties")
        .call(
            Method::POST,
            "",
            Some(json!({"kind": kind, "label": "Duka Bora", "links": links})),
            &api.owner,
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{r}");
    r["data"]["party_id"].as_str().unwrap().to_owned()
}

/// An Odoo company and an Office entity; Duka Bora confirmed in both, plus a vendor party.
async fn w(pool: PgPool) -> W {
    let api = Api::new(pool, "/workflows/group-ar").await;
    let reg = api.with_base("/group/entities");
    let odoo = connection(&api, "odoo", json!({})).await;
    let office = connection(&api, "office", json!({})).await;
    let ent = |c: &str, s: &str, n: &str| json!({"connection_id": c, "scope_ref": s, "legal_name": n, "functional_currency_ref": "KES"});
    let (s, r) = reg
        .call(
            Method::POST,
            "",
            Some(json!({"entities": [ent(&odoo, "1", "Retail"), ent(&office, "office", "Shops")]})),
            &api.owner,
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{r}");
    let list = reg.list("").await;
    let id = |name: &str| {
        list["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["legal_name"] == name)
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let (odoo, office) = (id("Retail"), id("Shops"));
    let customer = party(
        &api,
        "customer",
        json!([{"entity_id": odoo, "ext_id": "7"},
               {"entity_id": office, "ext_id": "00000000-0000-0000-0000-000000000007"}]),
    )
    .await;
    let vendor = party(&api, "vendor", json!([{"entity_id": odoo, "ext_id": "70"}])).await;
    W {
        api,
        customer,
        vendor,
        odoo,
        office,
    }
}

async fn jobs(api: &Api) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM jobs WHERE kind = 'wf20_run'")
        .fetch_one(&api.pool)
        .await
        .unwrap()
}

#[sqlx::test]
async fn wf20_run_created_once_and_readable_while_running(pool: PgPool) {
    let w = w(pool).await;
    let body = json!({"party_id": w.customer, "as_of": "2026-12-01"});
    let (s, r) = w
        .api
        .call(Method::POST, "/runs", Some(body.clone()), &w.api.owner)
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{r}");
    let id = r["data"]["group_run_id"].as_str().unwrap().to_owned();
    let (_, again) = w
        .api
        .call(Method::POST, "/runs", Some(body), &w.api.owner)
        .await;
    assert_eq!(
        again["data"]["group_run_id"],
        id.as_str(),
        "same running run"
    );
    assert_eq!(jobs(&w.api).await, 1);
    let run = w.api.get(&format!("runs/{id}")).await;
    assert_eq!(
        (
            run["status"].as_str(),
            run["party_id"].as_str(),
            run["as_of"].as_str()
        ),
        (
            Some("running"),
            Some(w.customer.as_str()),
            Some("2026-12-01")
        )
    );
    assert_eq!(
        run["unapplied_label"], "documented contract only",
        "Odoo's derived read (G9)"
    );
    assert_eq!(run["matches"], json!([]));
    let src = |e: &str| {
        run["sources"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["entity_id"] == e)
            .unwrap()
            .clone()
    };
    assert_eq!(src(&w.odoo)["status"], "running");
    assert_eq!(src(&w.office)["reason"], "not_supported");
    // every group customer is a different question: a second run
    let (s, r) = w
        .api
        .call(Method::POST, "/runs", Some(json!({})), &w.api.owner)
        .await;
    assert_eq!(s, StatusCode::ACCEPTED);
    assert_ne!(r["data"]["group_run_id"], id.as_str());
    for bad in [
        json!({"party_id": w.vendor}),
        json!({"party_id": "00000000-0000-0000-0000-000000000000"}),
    ] {
        let (s, _) = w
            .api
            .call(Method::POST, "/runs", Some(bad), &w.api.owner)
            .await;
        assert_eq!(s, StatusCode::NOT_FOUND);
    }
    for bad in [json!({"party_id": "x"}), json!({"as_of": "1 December"})] {
        let (s, r) = w
            .api
            .call(Method::POST, "/runs", Some(bad), &w.api.owner)
            .await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{r}");
    }
}

#[sqlx::test]
async fn wf20_statement_empty_before_first_run(pool: PgPool) {
    let w = w(pool).await;
    let st = w
        .api
        .get(&format!("statements/{}?as_of=2026-12-01", w.customer))
        .await;
    assert_eq!(
        (
            st["party"]["label"].as_str(),
            st["as_of"].as_str(),
            st["group_run_id"].clone()
        ),
        (Some("Duka Bora"), Some("2026-12-01"), Value::Null)
    );
    assert_eq!(st["per_currency"], json!([]));
    for (path, code) in [
        (format!("/statements/{}", w.vendor), StatusCode::NOT_FOUND),
        (
            "/statements/00000000-0000-0000-0000-000000000000".to_owned(),
            StatusCode::NOT_FOUND,
        ),
        ("/statements/x".to_owned(), StatusCode::NOT_FOUND),
        (
            format!("/statements/{}?as_of=soon", w.customer),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            "/runs/00000000-0000-0000-0000-000000000000".to_owned(),
            StatusCode::NOT_FOUND,
        ),
    ] {
        let (s, _) = w.api.call(Method::GET, &path, None, &w.api.owner).await;
        assert_eq!(s, code, "{path}");
    }
}

#[sqlx::test]
async fn wf20_cases_and_schedule_keys_accepted(pool: PgPool) {
    let w = w(pool).await;
    let cases = w.api.with_base("/review-cases");
    let (s, r) = cases
        .call(
            Method::GET,
            "?workflow_key=wf20_group_ar",
            None,
            &cases.owner,
        )
        .await;
    assert_eq!((s, r["data"].clone()), (StatusCode::OK, json!([])), "{r}");
    let sched = w.api.with_base("/scheduled-reports");
    let (s, r) = sched
        .call(
            Method::POST,
            "",
            Some(json!({"report": "group_customer_statement", "frequency": "daily", "hour": 7})),
            &sched.owner,
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{r}");
    // no finished run yet: nothing to mail; the slot queues a fresh every-customer run
    let (state, _) = job_state(&w.api.pool);
    make_due(&w.api.pool).await;
    run_reports(&state).await;
    assert_eq!(outcomes(&w.api.pool).await, ["skipped_empty"]);
    assert_eq!(jobs(&w.api).await, 1);
    // the schedule needs integration.view
    let seller = member_with(
        &w.api.app,
        &w.api.pool,
        &w.api.ws,
        "s@x.io",
        &["order.list"],
    )
    .await;
    let (s, _) = sched
        .call(
            Method::POST,
            "",
            Some(json!({"report": "group_customer_statement", "frequency": "daily", "hour": 7})),
            &seller,
        )
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
}

#[sqlx::test]
async fn wf20_other_workspace_refused(pool: PgPool) {
    let w = w(pool).await;
    let (_, r) = w
        .api
        .call(
            Method::POST,
            "/runs",
            Some(json!({"party_id": w.customer})),
            &w.api.owner,
        )
        .await;
    let id = r["data"]["group_run_id"].as_str().unwrap().to_owned();
    let other = w.api.as_new_owner("eve@example.com", "evil").await;
    for path in [format!("/runs/{id}"), format!("/statements/{}", w.customer)] {
        let (s, _) = other.call(Method::GET, &path, None, &other.owner).await;
        assert_eq!(s, StatusCode::NOT_FOUND, "{path}");
    }
    let (s, _) = other
        .call(
            Method::POST,
            "/runs",
            Some(json!({"party_id": w.customer})),
            &other.owner,
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    // a member without integration.view is refused
    let nobody = member_with(&w.api.app, &w.api.pool, &w.api.ws, "n@x.io", &[]).await;
    for path in [format!("/runs/{id}"), format!("/statements/{}", w.customer)] {
        let (s, _) = w.api.call(Method::GET, &path, None, &nobody).await;
        assert_eq!(s, StatusCode::FORBIDDEN, "{path}");
    }
    let (s, _) = w
        .api
        .call(Method::POST, "/runs", Some(json!({})), &nobody)
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
}
