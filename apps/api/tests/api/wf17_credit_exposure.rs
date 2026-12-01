//! /v1/workspace/{ws}/group/parties/{party}/credit-limits and /workflows/credit-exposure/runs
//! (contracts §16.11): limits full replace on customers only, 202 + one live run per party,
//! sources per entity (Office `not_supported`), permissions and cross-workspace 404. Sums, stale
//! entities and the WF-08 credit line are covered by the engine tests.

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use sqlx::PgPool;

use super::group_entities::connection;
use crate::common::{Api, member_with};

struct W {
    api: Api,
    customer: String,
    vendor: String,
    odoo: String,
    office: String,
}

async fn party(api: &Api, kind: &str, links: Value) -> String {
    let parties = api.with_base("/group/parties");
    let (s, r) = parties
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
    let api = Api::new(pool, "/workflows/credit-exposure/runs").await;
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

fn limits(api: &Api) -> Api {
    api.with_base("/group/parties")
}

async fn jobs(api: &Api) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM jobs WHERE kind = 'wf17_run'")
        .fetch_one(&api.pool)
        .await
        .unwrap()
}

#[sqlx::test]
async fn wf17_limits_full_replace_on_customers_only(pool: PgPool) {
    let w = w(pool).await;
    let p = limits(&w.api);
    let path = format!("/{}/credit-limits", w.customer);
    assert_eq!(p.list(&path).await["data"], json!([]));
    let kes = json!({"currency_ref": "kes", "limit_minor": 5_000_000, "currency_decimals": 2});
    let usd = json!({"currency_ref": "USD", "limit_minor": 100_000, "currency_decimals": 2});
    let (s, r) = p
        .call(
            Method::POST,
            &path,
            Some(json!({"limits": [kes, usd]})),
            &p.owner,
        )
        .await;
    assert_eq!(
        (s, r["message"].as_str()),
        (StatusCode::OK, Some("ok")),
        "{r}"
    );
    assert_eq!(
        p.list(&path).await["data"],
        json!([{"currency_ref": "KES", "limit_minor": 5_000_000, "currency_decimals": 2},
               {"currency_ref": "USD", "limit_minor": 100_000, "currency_decimals": 2}])
    );
    // full replace: USD removed, KES changed
    let (s, _) = p
        .call(
            Method::POST,
            &path,
            Some(json!({"limits": [{"currency_ref": "KES", "limit_minor": 1, "currency_decimals": 0}]})),
            &p.owner,
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(p.list(&path).await["data"].as_array().unwrap().len(), 1);
    for bad in [
        json!({"limits": [{"currency_ref": "KES", "limit_minor": -1, "currency_decimals": 2}]}),
        json!({"limits": [{"currency_ref": "KES", "limit_minor": 1, "currency_decimals": 7}]}),
        json!({"limits": [{"currency_ref": "KES", "limit_minor": 1.5, "currency_decimals": 2}]}),
        json!({"limits": [{"currency_ref": "KES", "limit_minor": 1, "currency_decimals": 2},
                          {"currency_ref": "kes", "limit_minor": 2, "currency_decimals": 2}]}),
        json!({}),
    ] {
        let (s, r) = p.call(Method::POST, &path, Some(bad), &p.owner).await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{r}");
    }
    let (s, r) = p
        .call(
            Method::POST,
            &format!("/{}/credit-limits", w.vendor),
            Some(json!({"limits": []})),
            &p.owner,
        )
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{r}");
    assert!(r["errors"]["party"].is_array(), "{r}");
    let (s, _) = p
        .call(
            Method::GET,
            "/00000000-0000-0000-0000-000000000000/credit-limits",
            None,
            &p.owner,
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    // view reads, manage writes
    let viewer = member_with(&p.app, &p.pool, &p.ws, "v@x.io", &["integration.view"]).await;
    let (s, _) = p.call(Method::GET, &path, None, &viewer).await;
    assert_eq!(s, StatusCode::OK);
    let (s, _) = p
        .call(Method::POST, &path, Some(json!({"limits": []})), &viewer)
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
}

#[sqlx::test]
async fn wf17_run_created_once_and_readable_while_running(pool: PgPool) {
    let w = w(pool).await;
    let p = limits(&w.api);
    let (s, _) = p
        .call(
            Method::POST,
            &format!("/{}/credit-limits", w.customer),
            Some(json!({"limits": [{"currency_ref": "KES", "limit_minor": 5_000_000, "currency_decimals": 2}]})),
            &p.owner,
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let body = json!({"party_id": w.customer});
    let (s, r) = w
        .api
        .call(Method::POST, "", Some(body.clone()), &w.api.owner)
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{r}");
    let id = r["data"]["group_run_id"].as_str().unwrap().to_owned();
    let (_, again) = w.api.call(Method::POST, "", Some(body), &w.api.owner).await;
    assert_eq!(
        again["data"]["group_run_id"],
        id.as_str(),
        "same running run"
    );
    assert_eq!(jobs(&w.api).await, 1);
    let run = w.api.get(&id).await;
    assert_eq!(run["status"], "running");
    assert_eq!(run["party_id"], w.customer.as_str());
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
    assert_eq!(
        run["per_currency"],
        json!([{"currency_ref": "KES", "limit_minor": 5_000_000, "decimals": 2,
                "exposure": "0.00", "over": null, "entities": []}]),
        "while reading nothing is called within the limit"
    );
    for bad in [
        json!({"party_id": w.vendor}),
        json!({"party_id": "00000000-0000-0000-0000-000000000000"}),
    ] {
        let (s, _) = w.api.call(Method::POST, "", Some(bad), &w.api.owner).await;
        assert_eq!(s, StatusCode::NOT_FOUND);
    }
    let (s, _) = w
        .api
        .call(
            Method::POST,
            "",
            Some(json!({"party_id": "x"})),
            &w.api.owner,
        )
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
}

#[sqlx::test]
async fn wf17_other_workspace_refused(pool: PgPool) {
    let w = w(pool).await;
    let (_, r) = w
        .api
        .call(
            Method::POST,
            "",
            Some(json!({"party_id": w.customer})),
            &w.api.owner,
        )
        .await;
    let id = r["data"]["group_run_id"].as_str().unwrap().to_owned();
    let other = w.api.as_new_owner("eve@example.com", "evil").await;
    let (s, _) = other
        .call(Method::GET, &format!("/{id}"), None, &other.owner)
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, _) = other
        .call(
            Method::POST,
            "",
            Some(json!({"party_id": w.customer})),
            &other.owner,
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let theirs = limits(&other);
    let path = format!("/{}/credit-limits", w.customer);
    let (s, _) = theirs.call(Method::GET, &path, None, &other.owner).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, _) = theirs
        .call(
            Method::POST,
            &path,
            Some(json!({"limits": []})),
            &other.owner,
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    // a member without integration.view is refused
    let nobody = member_with(&w.api.app, &w.api.pool, &w.api.ws, "n@x.io", &[]).await;
    let (s, _) = w
        .api
        .call(Method::GET, &format!("/{id}"), None, &nobody)
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _) = w
        .api
        .call(
            Method::POST,
            "",
            Some(json!({"party_id": w.customer})),
            &nobody,
        )
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
}
