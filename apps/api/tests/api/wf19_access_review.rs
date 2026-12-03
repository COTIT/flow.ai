//! /v1/workspace/{ws}/group/access-rights and /workflows/access-review/runs (contracts §16.11):
//! rights full replace, 202 + one live run per workspace, NetSuite roles label, `integration.manage`
//! only (D-W17), WF-19 case visibility (§16.6) and cross-workspace 404. Reads, person links,
//! conflicts and cases are covered by the engine tests against fake ERPs.

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use sqlx::PgPool;

use super::group_entities::connection;
use crate::common::{Api, member_with};

/// An Odoo company and an ERPNext company (plus a NetSuite subsidiary when `ns`); entity ids by name.
async fn w(pool: PgPool, ns: bool) -> (Api, Vec<(String, String)>) {
    let api = Api::new(pool, "/workflows/access-review/runs").await;
    let reg = api.with_base("/group/entities");
    let odoo = connection(&api, "odoo", json!({})).await;
    let erp = connection(&api, "erpnext", json!({"company": "Dist"})).await;
    let ent = |c: &str, s: &str, n: &str| json!({"connection_id": c, "scope_ref": s, "legal_name": n, "functional_currency_ref": "KES"});
    let mut list = vec![ent(&odoo, "1", "Retail"), ent(&erp, "Dist", "Distribution")];
    if ns {
        let n = connection(&api, "netsuite", json!({})).await;
        list.push(ent(&n, "3", "Exports"));
    }
    let (s, r) = reg
        .call(
            Method::POST,
            "",
            Some(json!({ "entities": list })),
            &api.owner,
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{r}");
    let ids = reg.list("").await["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            (
                e["legal_name"].as_str().unwrap().to_owned(),
                e["id"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    (api, ids)
}

fn id<'a>(ids: &'a [(String, String)], name: &str) -> &'a str {
    &ids.iter().find(|(n, _)| n == name).unwrap().1
}

fn body(ids: &[(String, String)]) -> Value {
    json!({
        "rights": [
            {"label": "Creates vendor", "grants": [{"entity_id": id(ids, "Retail"), "grant_ext_id": "12"}]},
            {"label": "Approves payment", "grants": [{"entity_id": id(ids, "Distribution"), "grant_ext_id": "Accounts Manager"}]}
        ],
        "rules": [{"right_a": "creates vendor", "right_b": "Approves payment", "label": "Vendor and payment"}]
    })
}

async fn jobs(api: &Api) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM jobs WHERE kind = 'wf19_run'")
        .fetch_one(&api.pool)
        .await
        .unwrap()
}

#[sqlx::test]
async fn wf19_access_rights_full_replace(pool: PgPool) {
    let (api, ids) = w(pool, false).await;
    let rights = api.with_base("/group/access-rights");
    let (s, r) = rights
        .call(Method::POST, "", Some(body(&ids)), &api.owner)
        .await;
    assert_eq!(s, StatusCode::OK, "{r}");
    let got = rights.list("").await["data"].clone();
    assert_eq!(got["rights"].as_array().unwrap().len(), 2);
    let creates = got["rights"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["label"] == "Creates vendor")
        .unwrap()
        .clone();
    assert_eq!(
        creates["grants"],
        json!([{"entity_id": id(&ids, "Retail"), "grant_ext_id": "12"}])
    );
    let rule = &got["rules"][0];
    assert_eq!(rule["label"], "Vendor and payment");
    let (a, b) = (
        rule["right_a_id"].as_str().unwrap(),
        rule["right_b_id"].as_str().unwrap(),
    );
    assert!(a < b, "rights of a rule are stored ordered");
    // saved again: a kept label keeps its id and the rule keeps its id
    rights
        .call(Method::POST, "", Some(body(&ids)), &api.owner)
        .await;
    let again = rights.list("").await["data"].clone();
    assert_eq!(again["rules"][0]["id"], rule["id"]);
    assert!(
        again["rights"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["id"] == creates["id"])
    );
    // a removed entity with grants is history: 409
    let reg = api.with_base("/group/entities");
    let odoo: String = sqlx::query_scalar(
        "SELECT connection_id::text FROM group_entities WHERE legal_name = 'Retail'",
    )
    .fetch_one(&api.pool)
    .await
    .unwrap();
    let (s, r) = reg
        .call(
            Method::POST,
            "",
            Some(json!({"entities": [{"connection_id": odoo, "scope_ref": "1", "legal_name": "Retail", "functional_currency_ref": "KES"}]})),
            &api.owner,
        )
        .await;
    assert_eq!(s, StatusCode::CONFLICT, "{r}");
    assert_eq!(r["code"], "entity_in_use");
    // invalid bodies
    for (bad, field) in [
        (
            json!({"rights": [{"label": "A", "grants": []}, {"label": "a", "grants": []}], "rules": []}),
            "rights.1.label",
        ),
        (
            json!({"rights": [{"label": "A", "grants": []}], "rules": [{"right_a": "A", "right_b": "B", "label": "x"}]}),
            "rules.0.right_b",
        ),
        (
            json!({"rights": [{"label": "A", "grants": []}], "rules": [{"right_a": "A", "right_b": "a", "label": "x"}]}),
            "rules.0.right_b",
        ),
        (
            json!({"rights": [{"label": "A", "grants": [{"entity_id": "00000000-0000-0000-0000-000000000001", "grant_ext_id": "1"}]}], "rules": []}),
            "rights.0.grants.0.entity_id",
        ),
        (json!({"rights": []}), "rules"),
    ] {
        let (s, r) = rights.call(Method::POST, "", Some(bad), &api.owner).await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{r}");
        assert!(r["errors"][field].is_array(), "{field}: {r}");
    }
    // empty replace removes everything
    let (s, _) = rights
        .call(
            Method::POST,
            "",
            Some(json!({"rights": [], "rules": []})),
            &api.owner,
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(
        rights.list("").await["data"],
        json!({"rights": [], "rules": []})
    );
}

#[sqlx::test]
async fn wf19_run_created_once_and_readable_while_running(pool: PgPool) {
    let (api, _) = w(pool, false).await;
    let (s, r) = api
        .call(Method::POST, "", Some(json!({})), &api.owner)
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{r}");
    let gr = r["data"]["group_run_id"].as_str().unwrap().to_owned();
    let (_, again) = api
        .call(Method::POST, "", Some(json!({})), &api.owner)
        .await;
    assert_eq!(
        again["data"]["group_run_id"],
        gr.as_str(),
        "same running run"
    );
    assert_eq!(jobs(&api).await, 1);
    let run = api.get(&gr).await;
    assert_eq!(run["status"], "running");
    assert_eq!(run["lines"], json!([]));
    assert_eq!(run["suggested_links"], 0);
    assert_eq!(run["sources"].as_array().unwrap().len(), 2);
    assert_eq!(run["ns_roles_label"], Value::Null);
    assert_eq!(api.list("").await["data"][0]["group_run_id"], gr.as_str());
    let (s, _) = api
        .call(Method::POST, "", Some(json!([1])), &api.owner)
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
}

#[sqlx::test]
async fn wf19_ns_roles_unverified_labelled(pool: PgPool) {
    let (api, _) = w(pool, true).await;
    let (_, r) = api
        .call(Method::POST, "", Some(json!({})), &api.owner)
        .await;
    let run = api.get(r["data"]["group_run_id"].as_str().unwrap()).await;
    // W2-L12 not passed: NetSuite employee roles are read against the documented contract only
    assert_eq!(run["ns_roles_label"], "documented contract only");
    assert_eq!(run["sources"].as_array().unwrap().len(), 3);
}

/// A WF-19 case straight in the table (engine tests open real ones).
async fn case(api: &Api, entity: &str) -> String {
    sqlx::query_scalar(
        "WITH gr AS (INSERT INTO group_runs (workspace_id, workflow_key, params, params_hash, status, finished_at)
                     VALUES ($1::uuid, 'wf19_access_review', '{}', repeat('b', 64), 'succeeded', now()) RETURNING id),
              rr AS (INSERT INTO ext_read_runs (workspace_id, connection_id, purpose)
                     SELECT $1::uuid, connection_id, 'wf19_access_review' FROM group_entities WHERE id = $2::uuid
                     RETURNING id)
         INSERT INTO review_cases (workspace_id, workflow_key, group_run_id, entity_id, subject_ref, reason,
             read_run_id, evidence)
         SELECT $1::uuid, 'wf19_access_review', gr.id, $2::uuid, 'access:p:r', 'access_conflict', rr.id,
                '{\"summary\": \"Jane Achieng · Vendor and payment\"}'
         FROM gr, rr RETURNING id::text",
    )
    .bind(&api.ws)
    .bind(entity)
    .fetch_one(&api.pool)
    .await
    .unwrap()
}

#[sqlx::test]
async fn wf19_other_workspace_refused(pool: PgPool) {
    let (api, ids) = w(pool, false).await;
    let (_, r) = api
        .call(Method::POST, "", Some(json!({})), &api.owner)
        .await;
    let gr = r["data"]["group_run_id"].as_str().unwrap().to_owned();
    let rights = api.with_base("/group/access-rights");
    rights
        .call(Method::POST, "", Some(body(&ids)), &api.owner)
        .await;
    let other = api.as_new_owner("eve@example.com", "evil").await;
    let (s, _) = other
        .call(Method::GET, &format!("/{gr}"), None, &other.owner)
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    assert_eq!(other.list("").await["data"], json!([]));
    let theirs = other.with_base("/group/access-rights");
    assert_eq!(
        theirs.list("").await["data"],
        json!({"rights": [], "rules": []})
    );
    // eve cannot point her rights at our entities
    let (s, r) = theirs
        .call(Method::POST, "", Some(body(&ids)), &other.owner)
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{r}");
    // integration.view + reconcile is not enough (D-W17)
    let clerk = member_with(
        &api.app,
        &api.pool,
        &api.ws,
        "c@x.io",
        &["integration.view", "integration.reconcile"],
    )
    .await;
    for (m, path, base) in [
        (Method::GET, format!("/{gr}"), &api),
        (Method::POST, String::new(), &api),
        (Method::GET, String::new(), &rights),
    ] {
        let b = (m == Method::POST).then(|| json!({}));
        let (s, _) = base.call(m, &path, b, &clerk).await;
        assert_eq!(s, StatusCode::FORBIDDEN, "{path}");
    }
    // §16.6: WF-19 cases show only to integration.manage
    let cid = case(&api, id(&ids, "Retail")).await;
    let cases = api.with_base("");
    let list = cases.list("/review-cases").await;
    assert!(
        list["data"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["id"] == cid.as_str())
    );
    assert_eq!(
        cases.get(&format!("review-cases/{cid}")).await["title"],
        "Jane Achieng · Vendor and payment"
    );
    let (s, r) = cases.call(Method::GET, "/review-cases", None, &clerk).await;
    assert_eq!(s, StatusCode::OK);
    assert!(
        r["data"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c["id"] != cid.as_str())
    );
    let (s, _) = cases
        .call(
            Method::GET,
            "/review-cases?workflow_key=wf19_access_review",
            None,
            &clerk,
        )
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _) = cases
        .call(Method::GET, &format!("/review-cases/{cid}"), None, &clerk)
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    // and never to another workspace
    let (s, _) = other
        .with_base("")
        .call(
            Method::GET,
            &format!("/review-cases/{cid}"),
            None,
            &other.owner,
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}
