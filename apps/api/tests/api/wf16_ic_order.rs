//! /v1/workspace/{ws}/workflows/ic-orders (contracts §16.11): list / get / scan / submit, the
//! submit checks (confirmation, live gate W2-L11), four eyes on the approval, pairs on one
//! connection, permissions and cross-workspace 404. Reads, proposals and the write are engine tests.

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use sqlx::PgPool;

use super::group_entities::connection;
use crate::common::{Api, member_with};

struct W {
    api: Api,
    pair: String,
    proposal: String,
    target: String,
    odoo: String,
}

/// Odoo HQ (company 1) orders from ERPNext Mfg; a WF-16 pair Odoo → ERPNext; one draft proposal.
async fn w(pool: PgPool, counterparties: bool) -> W {
    let api = Api::new(pool, "/workflows/ic-orders").await;
    let odoo = connection(&api, "odoo", json!({})).await;
    let erp = connection(&api, "erpnext", json!({"company": "Mfg Ltd"})).await;
    let reg = api.with_base("/group/entities");
    let ent = |c: &str, s: &str, n: &str| json!({"connection_id": c, "scope_ref": s, "legal_name": n, "functional_currency_ref": "KES"});
    let body = json!({"entities": [ent(&odoo, "1", "HQ Ltd"), ent(&erp, "Mfg Ltd", "Mfg Ltd")]});
    let (s, r) = reg.call(Method::POST, "", Some(body), &api.owner).await;
    assert_eq!(s, StatusCode::OK, "{r}");
    let list = reg.list("").await;
    let id = |n: &str| {
        list["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["legal_name"] == n)
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let (hq, mfg) = (id("HQ Ltd"), id("Mfg Ltd"));
    if counterparties {
        for (a, b, p) in [(&hq, &mfg, "MFG-SUPP"), (&mfg, &hq, "HQ-CUST")] {
            let body =
                json!({"counterparties": [{"counterparty_entity_id": b, "partner_ext_id": p}]});
            let (s, r) = reg
                .call(
                    Method::POST,
                    &format!("/{a}/counterparties"),
                    Some(body),
                    &api.owner,
                )
                .await;
            assert_eq!(s, StatusCode::OK, "{r}");
        }
    }
    let pairs = api.with_base("/integrations/pairs");
    let (s, r) = pairs
        .call(
            Method::POST,
            "",
            Some(
                json!({"workflow_key": "wf16_ic_order", "source_connection_id": odoo,
                        "target_connection_id": erp}),
            ),
            &api.owner,
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{r}");
    let pair = r["data"]["id"]
        .as_str()
        .or(r["data"]["pair_id"].as_str())
        .unwrap()
        .to_owned();
    let proposal: String = sqlx::query_scalar(
        "WITH rr AS (INSERT INTO ext_read_runs (workspace_id, connection_id, purpose)
                     VALUES ($1::uuid, $2::uuid, 'wf16_ic_order') RETURNING id)
         INSERT INTO ic_order_proposals (workspace_id, pair_id, source_entity_id, target_entity_id,
             source_record_ext_id, source_read_run_id, lines, currency_ref, currency_decimals,
             amount, status)
         SELECT $1::uuid, $3::uuid, $4::uuid, $5::uuid, 'P00041', rr.id, '[]', 'KES', 2,
                1160.50, 'draft' FROM rr RETURNING id::text",
    )
    .bind(&api.ws)
    .bind(&odoo)
    .bind(&pair)
    .bind(&hq)
    .bind(&mfg)
    .fetch_one(&api.pool)
    .await
    .unwrap();
    W {
        api,
        pair,
        proposal,
        target: mfg,
        odoo,
    }
}

impl W {
    async fn submit(&self, body: Value, token: &str) -> (StatusCode, Value) {
        self.api
            .call(
                Method::POST,
                &format!("/{}/submit", self.proposal),
                Some(body),
                token,
            )
            .await
    }
}

#[sqlx::test]
async fn wf16_list_get_and_submit_checks(pool: PgPool) {
    let w = w(pool, true).await;
    let list = w.api.list("").await;
    assert_eq!(list["data"][0]["amount"], "1160.50");
    assert_eq!(list["data"][0]["target_provider"], "erpnext");
    assert_eq!(
        list["data"][0]["gate"],
        json!({"id": "W2-L11", "passed": false})
    );
    let one = w.api.get(&w.proposal).await;
    assert_eq!(one["status"], "draft");
    let (s, _) = w
        .api
        .call(Method::GET, "?status=nope", None, &w.api.owner)
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);

    // The confirmation must repeat what was shown (SQL equality on 1160.5 = 1160.50).
    let (s, r) = w
        .submit(
            json!({"target_entity_id": w.target, "amount": "1160.49"}),
            &w.api.owner,
        )
        .await;
    assert_eq!(
        (s, r["code"].as_str()),
        (StatusCode::CONFLICT, Some("proposal_state_changed"))
    );
    // ERPNext sales order writes wait for W2-L11.
    let (s, r) = w
        .submit(
            json!({"target_entity_id": w.target, "amount": "1160.5"}),
            &w.api.owner,
        )
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{r}");
    assert_eq!(r["code"], "gate_not_passed");
    assert_eq!(
        r["message"],
        "Writing to ERPNext for this workflow is not verified yet."
    );
    let (s, _) = w.submit(json!({}), &w.api.owner).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);

    let scans = w.api.with_base("/workflows/ic-orders/scan");
    let (s, r) = scans
        .call(
            Method::POST,
            "",
            Some(json!({"pair_id": w.pair})),
            &w.api.owner,
        )
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{r}");

    // Two Odoo companies may sit in one database: one connection on both sides is a valid pair.
    let pairs = w.api.with_base("/integrations/pairs");
    let body = json!({"workflow_key": "wf16_ic_order", "source_connection_id": w.odoo,
                      "target_connection_id": w.odoo});
    let (s, r) = pairs.call(Method::POST, "", Some(body), &w.api.owner).await;
    assert_eq!(s, StatusCode::CREATED, "{r}");
}

#[sqlx::test]
async fn wf16_scan_needs_counterparties_both_ways(pool: PgPool) {
    let w = w(pool, false).await;
    let scans = w.api.with_base("/workflows/ic-orders/scan");
    let (s, r) = scans
        .call(
            Method::POST,
            "",
            Some(json!({"pair_id": w.pair})),
            &w.api.owner,
        )
        .await;
    assert_eq!(
        (s, r["code"].as_str()),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Some("counterparty_not_set")
        )
    );
}

#[sqlx::test]
async fn wf16_requester_cannot_approve(pool: PgPool) {
    let w = w(pool, true).await;
    let owner_id: String =
        sqlx::query_scalar("SELECT created_by_user_id::text FROM workspaces WHERE id = $1::uuid")
            .bind(&w.api.ws)
            .fetch_one(&w.api.pool)
            .await
            .unwrap();
    let fp = "b".repeat(64);
    let req: String = sqlx::query_scalar(
        "INSERT INTO approval_requests (workspace_id, workflow_key, pair_id, subject_ref, revision,
             fingerprint, snapshot, amount_minor, currency_ref, currency_decimals,
             required_permission, requester_user_id, status)
         VALUES ($1::uuid, 'wf16_ic_order', $2::uuid, 'wf16:' || $3, 1, $4, '{}', 116050, 'KES', 2,
                 'integration.approve', $5::uuid, 'pending') RETURNING id::text",
    )
    .bind(&w.api.ws)
    .bind(&w.pair)
    .bind(&w.proposal)
    .bind(&fp)
    .bind(&owner_id)
    .fetch_one(&w.api.pool)
    .await
    .unwrap();
    let approvals = w.api.with_base("/approvals/requests");
    let (s, r) = approvals
        .call(
            Method::POST,
            &format!("/{req}/approve"),
            Some(json!({"fingerprint": fp})),
            &w.api.owner,
        )
        .await;
    assert_eq!(
        (s, r["code"].as_str()),
        (StatusCode::FORBIDDEN, Some("four_eyes_required"))
    );
}

#[sqlx::test]
async fn wf16_other_workspace_refused(pool: PgPool) {
    let w = w(pool, true).await;
    let other = w.api.as_new_owner("eve@example.com", "evil").await;
    let (s, r) = other.call(Method::GET, "", None, &other.owner).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(r["data"], json!([]));
    let (s, _) = other
        .call(Method::GET, &format!("/{}", w.proposal), None, &other.owner)
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let body = json!({"target_entity_id": w.target, "amount": "1160.50"});
    let (s, _) = other
        .call(
            Method::POST,
            &format!("/{}/submit", w.proposal),
            Some(body),
            &other.owner,
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let scans = other.with_base("/workflows/ic-orders/scan");
    let (s, _) = scans
        .call(
            Method::POST,
            "",
            Some(json!({"pair_id": w.pair})),
            &other.owner,
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    // A member without integration rights is refused before anything else.
    let bob = member_with(&w.api.app, &w.api.pool, &w.api.ws, "bob@example.com", &[]).await;
    let (s, _) = w.api.call(Method::GET, "", None, &bob).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _) = w
        .submit(
            json!({"target_entity_id": w.target, "amount": "1160.50"}),
            &bob,
        )
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
}
