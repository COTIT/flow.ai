//! /v1/workspace/{ws}/group/in-transit-rules and /workflows/in-transit/runs (contracts §16.11):
//! rules full replace and its checks, 202 + one live run per question, sources per entity, state
//! filter, permissions and cross-workspace refusal. Links, quantities and cases are covered by the
//! engine tests.

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use sqlx::PgPool;

use super::group_entities::connection;
use crate::common::{Api, member_with};

/// Odoo "Retail" ships to ERPNext "Distribution"; a Zoho "Shops" entity too. Returns the runs
/// API, the rules API and entity ids by name.
async fn w(pool: PgPool) -> (Api, Api, Vec<(String, String)>) {
    let api = Api::new(pool, "/workflows/in-transit/runs").await;
    let rules = api.with_base("/group/in-transit-rules");
    let reg = api.with_base("/group/entities");
    let odoo = connection(&api, "odoo", json!({})).await;
    let erp = connection(&api, "erpnext", json!({"company": "Dist"})).await;
    let zoho = connection(&api, "zoho_inventory", json!({"organization_id": "60001"})).await;
    let ent = |c: &str, s: &str, n: &str| json!({"connection_id": c, "scope_ref": s, "legal_name": n, "functional_currency_ref": "KES"});
    let (s, r) = reg
        .call(
            Method::POST,
            "",
            Some(json!({"entities": [ent(&odoo, "1", "Retail"), ent(&erp, "Dist", "Distribution"), ent(&zoho, "60001", "Shops")]})),
            &api.owner,
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{r}");
    let list = reg.list("").await;
    let ids: Vec<(String, String)> = list["data"]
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
    (api, rules, ids)
}

fn id(ids: &[(String, String)], name: &str) -> String {
    ids.iter().find(|(n, _)| n == name).unwrap().1.clone()
}

/// `a` and `b` name each other as counterparties.
async fn declare(api: &Api, a: &str, b: &str, partner_in_a: &str, partner_in_b: &str) {
    let reg = api.with_base("/group/entities");
    for (x, y, p) in [(a, b, partner_in_a), (b, a, partner_in_b)] {
        let (s, r) = reg
            .call(
                Method::POST,
                &format!("/{x}/counterparties"),
                Some(
                    json!({"counterparties": [{"counterparty_entity_id": y, "partner_ext_id": p}]}),
                ),
                &api.owner,
            )
            .await;
        assert_eq!(s, StatusCode::OK, "{r}");
    }
}

fn rule(a: &str, b: &str) -> Value {
    json!({"entity_id": a, "counterparty_entity_id": b, "link_rule": "ref_template", "template": "{shipment}"})
}

async fn jobs(api: &Api) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM jobs WHERE kind = 'wf10_run'")
        .fetch_one(&api.pool)
        .await
        .unwrap()
}

#[sqlx::test]
async fn wf10_rules_replace_and_checks(pool: PgPool) {
    let (api, rules, ids) = w(pool).await;
    let (a, b, z) = (
        id(&ids, "Retail"),
        id(&ids, "Distribution"),
        id(&ids, "Shops"),
    );
    assert_eq!(rules.list("").await["data"], json!([]));
    // counterparties first
    let (s, r) = rules
        .call(
            Method::POST,
            "",
            Some(json!({"rules": [rule(&a, &b)]})),
            &api.owner,
        )
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        r["errors"]["rules.0.counterparty_entity_id"].is_array(),
        "{r}"
    );
    declare(&api, &a, &b, "9", "SUP-RETAIL").await;
    let (s, r) = rules
        .call(
            Method::POST,
            "",
            Some(
                json!({"rules": [rule(&a, &b), {"entity_id": b, "counterparty_entity_id": a,
                "link_rule": "sayla_link", "window_days": 14}]}),
            ),
            &api.owner,
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{r}");
    let got = rules.list("").await["data"].clone();
    assert_eq!(got.as_array().unwrap().len(), 2);
    let first = got
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["entity_id"] == a.as_str())
        .unwrap();
    assert_eq!(
        (
            first["link_rule"].as_str(),
            first["template"].as_str(),
            first["window_days"].as_i64()
        ),
        (Some("ref_template"), Some("{shipment}"), Some(7))
    );
    // full replace: the second direction is gone
    let (s, _) = rules
        .call(
            Method::POST,
            "",
            Some(json!({"rules": [rule(&a, &b)]})),
            &api.owner,
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(rules.list("").await["data"].as_array().unwrap().len(), 1);
    // field rules
    for bad in [
        json!({"rules": [{"entity_id": a, "counterparty_entity_id": b, "link_rule": "ref_template"}]}),
        json!({"rules": [{"entity_id": a, "counterparty_entity_id": z, "link_rule": "guess"}]}),
        json!({"rules": [rule(&a, &a)]}),
        json!({"rules": [rule(&a, &b), rule(&a, &b)]}),
        json!({}),
    ] {
        let (s, _) = rules
            .call(Method::POST, "", Some(bad.clone()), &api.owner)
            .await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{bad}");
    }
    // managing rules needs integration.manage; reading them integration.view
    let viewer = member_with(
        &api.app,
        &api.pool,
        &api.ws,
        "v@x.io",
        &["integration.view"],
    )
    .await;
    let (s, _) = rules.call(Method::GET, "", None, &viewer).await;
    assert_eq!(s, StatusCode::OK);
    let (s, _) = rules
        .call(Method::POST, "", Some(json!({"rules": []})), &viewer)
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
}

#[sqlx::test]
async fn wf10_run_created_once_and_readable_while_running(pool: PgPool) {
    let (api, rules, ids) = w(pool).await;
    let (a, b, z) = (
        id(&ids, "Retail"),
        id(&ids, "Distribution"),
        id(&ids, "Shops"),
    );
    // no rule yet: nothing to check
    let (s, r) = api
        .call(Method::POST, "", Some(json!({})), &api.owner)
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{r}");
    declare(&api, &a, &z, "12", "460000000026049").await;
    declare(&api, &a, &b, "9", "SUP-RETAIL").await;
    // counterparties are a full replace per entity: Retail names both
    let (s, r) = api
        .with_base("/group/entities")
        .call(
            Method::POST,
            &format!("/{a}/counterparties"),
            Some(json!({"counterparties": [
                {"counterparty_entity_id": b, "partner_ext_id": "9"},
                {"counterparty_entity_id": z, "partner_ext_id": "12"}]})),
            &api.owner,
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{r}");
    let (s, r) = rules
        .call(
            Method::POST,
            "",
            Some(json!({"rules": [rule(&a, &b), rule(&a, &z)]})),
            &api.owner,
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{r}");
    let body = json!({"as_of": "2026-11-30"});
    let (s, r) = api
        .call(Method::POST, "", Some(body.clone()), &api.owner)
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{r}");
    let gr = r["data"]["group_run_id"].as_str().unwrap().to_owned();
    let (s, again) = api.call(Method::POST, "", Some(body), &api.owner).await;
    assert_eq!(s, StatusCode::ACCEPTED);
    assert_eq!(
        again["data"]["group_run_id"],
        gr.as_str(),
        "same running run"
    );
    assert_eq!(jobs(&api).await, 1);
    let run = api.get(&gr).await;
    assert_eq!(
        (run["status"].as_str(), run["as_of"].as_str()),
        (Some("running"), Some("2026-11-30"))
    );
    assert_eq!(run["lines"], json!([]));
    assert_eq!(run["counts"]["open"], 0);
    let src = |e: &str| {
        run["sources"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["entity_id"] == e)
            .unwrap()
            .clone()
    };
    assert_eq!(src(&a)["status"], "running");
    assert_eq!(src(&b)["status"], "running");
    assert_eq!(src(&z)["reason"], "not_supported");
    // another cut-off is another question
    let (_, other) = api
        .call(
            Method::POST,
            "",
            Some(json!({"as_of": "2026-10-31"})),
            &api.owner,
        )
        .await;
    assert_ne!(other["data"]["group_run_id"], gr.as_str());
    let list = api.list("").await;
    assert_eq!(list["data"].as_array().unwrap().len(), 2);
    assert_eq!(list["data"][1]["group_run_id"], gr.as_str());
    // state filter, body checks
    let (s, _) = api
        .call(Method::GET, &format!("/{gr}?state=late"), None, &api.owner)
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    let (s, _) = api
        .call(Method::GET, &format!("/{gr}?state=open"), None, &api.owner)
        .await;
    assert_eq!(s, StatusCode::OK);
    for bad in [
        json!({"as_of": "30/11/2026"}),
        json!({"entity_id": "x"}),
        json!([1]),
    ] {
        let (s, _) = api
            .call(Method::POST, "", Some(bad.clone()), &api.owner)
            .await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{bad}");
    }
    // a paused entity cannot be asked about
    sqlx::query("UPDATE group_entities SET status = 'paused' WHERE id = $1::uuid")
        .bind(&b)
        .execute(&api.pool)
        .await
        .unwrap();
    let (s, r) = api
        .call(Method::POST, "", Some(json!({"entity_id": b})), &api.owner)
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(r["code"], "entity_not_active", "{r}");
}

#[sqlx::test]
async fn wf10_other_workspace_refused(pool: PgPool) {
    let (api, rules, ids) = w(pool).await;
    let (a, b) = (id(&ids, "Retail"), id(&ids, "Distribution"));
    declare(&api, &a, &b, "9", "SUP-RETAIL").await;
    let (s, _) = rules
        .call(
            Method::POST,
            "",
            Some(json!({"rules": [rule(&a, &b)]})),
            &api.owner,
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let (_, r) = api
        .call(Method::POST, "", Some(json!({})), &api.owner)
        .await;
    let gr = r["data"]["group_run_id"].as_str().unwrap().to_owned();
    let other = api.as_new_owner("eve@example.com", "evil").await;
    let other_rules = other.with_base("/group/in-transit-rules");
    // eve sees no run, no rules, cannot ask about or set rules on this workspace's entities
    let (s, _) = other
        .call(Method::GET, &format!("/{gr}"), None, &other.owner)
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    assert_eq!(other.list("").await["data"], json!([]));
    assert_eq!(other_rules.list("").await["data"], json!([]));
    let (s, _) = other
        .call(
            Method::POST,
            "",
            Some(json!({"entity_id": a})),
            &other.owner,
        )
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    let (s, r) = other_rules
        .call(
            Method::POST,
            "",
            Some(json!({"rules": [rule(&a, &b)]})),
            &other.owner,
        )
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(r["errors"]["rules.0.entity_id"].is_array(), "{r}");
    assert_eq!(rules.list("").await["data"].as_array().unwrap().len(), 1);
    // a member without integration.view is refused
    let nobody = member_with(&api.app, &api.pool, &api.ws, "n@x.io", &[]).await;
    let (s, _) = api
        .call(Method::GET, &format!("/{gr}"), None, &nobody)
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _) = api.call(Method::POST, "", Some(json!({})), &nobody).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _) = rules.call(Method::GET, "", None, &nobody).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
}

#[sqlx::test]
async fn wf10_case_listed_with_shipping_entity_and_shipment(pool: PgPool) {
    let (api, _, ids) = w(pool).await;
    let (a, b) = (id(&ids, "Retail"), id(&ids, "Distribution"));
    let case: String = sqlx::query_scalar(
        "WITH g AS (INSERT INTO group_runs (workspace_id, workflow_key, params, params_hash, status,
                        finished_at)
                    VALUES ($1::uuid, 'wf10_in_transit', '{}', repeat('b', 64), 'succeeded', now())
                    RETURNING id),
              r AS (INSERT INTO ext_read_runs (workspace_id, connection_id, purpose)
                    SELECT $1::uuid, connection_id, 'wf10_in_transit' FROM group_entities
                    WHERE id = $3::uuid RETURNING id)
         INSERT INTO review_cases (workspace_id, workflow_key, group_run_id, entity_id, subject_ref,
             reason, read_run_id, evidence)
         SELECT $1::uuid, 'wf10_in_transit', g.id, $3::uuid, 'transit:' || $2 || ':21',
                'in_transit_late', r.id, jsonb_build_object('shipment', 'WH/OUT/00021')
         FROM g, r RETURNING id::text",
    )
    .bind(&api.ws)
    .bind(&a)
    .bind(&b)
    .fetch_one(&api.pool)
    .await
    .unwrap();
    let (s, body) = api
        .with_base("")
        .call(
            Method::GET,
            "/review-cases?workflow_key=wf10_in_transit",
            None,
            &api.owner,
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{body}");
    assert_eq!(body["data"][0]["id"], case.as_str());
    assert_eq!(body["data"][0]["title"], "Retail · WH/OUT/00021");
    assert_eq!(body["data"][0]["entity_id"], b.as_str());
}
