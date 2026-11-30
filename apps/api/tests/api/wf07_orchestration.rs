//! WF-07 routes (contracts §11.11): definitions validate/create/list/get/test/publish/retire,
//! runs list/get/resume/cancel; four eyes, D-73 gates, cross-workspace refusal per route (K11).

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use crate::common::{Api, member_with, send_raw};

/// A `wf07_custom` pair of the workspace.
async fn pair(api: &Api) -> Uuid {
    sqlx::query_scalar(
        "WITH u AS (SELECT created_by_user_id AS id FROM workspaces WHERE id = $1::uuid),
              s AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by)
                    SELECT $1::uuid, 'odoo', 'o-' || gen_random_uuid(), '{}', id FROM u RETURNING id),
              t AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by)
                    SELECT $1::uuid, 'netsuite', 'n-' || gen_random_uuid(), '{}', id FROM u RETURNING id)
         INSERT INTO integration_pairs (workspace_id, workflow_key, source_connection_id,
             target_connection_id, config, created_by, status)
         SELECT $1::uuid, 'wf07_custom', s.id, t.id, '{}', u.id, 'active' FROM s, t, u RETURNING id",
    )
    .bind(&api.ws)
    .fetch_one(&api.pool)
    .await
    .unwrap()
}

fn wholesale(pair: Uuid) -> Value {
    json!([
        {"key":"so","kind":"trigger","library":"sales_order_created","params":{"pair_id":pair,"system":"odoo"}},
        {"key":"artwork","kind":"approval","library":"approval","instructions":"Check the artwork."},
        {"key":"shipped","kind":"wait_until","library":"wait_fulfillment","params":{"system":"odoo","deadline_hours":72}},
        {"key":"invoice","kind":"manual_handoff","library":"manual_handoff","instructions":"Create the invoice in NetSuite."}
    ])
}

fn invoicing(pair: Uuid) -> Value {
    json!([
        {"key":"so","kind":"trigger","library":"sales_order_created","params":{"pair_id":pair,"system":"netsuite"}},
        {"key":"ok","kind":"approval","library":"approval"},
        {"key":"inv","kind":"action","library":"invoice_after_fulfillment"}
    ])
}

async fn create(api: &Api, token: &str, key: &str, steps: Value) -> (StatusCode, Value) {
    let body = json!({"key": key, "title": "Wholesale order", "steps": steps});
    api.call(Method::POST, "/workflows/definitions", Some(body), token)
        .await
}

async fn post_keyed(
    api: &Api,
    token: &str,
    path: &str,
    body: Option<Value>,
    key: &str,
) -> (StatusCode, Value) {
    let uri = format!("/v1/workspace/{}{path}", api.ws);
    let (st, bytes) = send_raw(
        &api.app,
        Method::POST,
        &uri,
        body,
        Some(token),
        &[("Idempotency-Key", key)],
    )
    .await;
    (st, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

async fn manager(api: &Api) -> String {
    member_with(
        &api.app,
        &api.pool,
        &api.ws,
        "mo@example.com",
        &["integration.manage", "integration.view"],
    )
    .await
}

#[sqlx::test]
async fn wf07_create_versions_list_and_get(pool: PgPool) {
    let api = Api::new(pool, "").await;
    let p = pair(&api).await;
    let (st, body) = create(&api, &api.owner, "wholesale", wholesale(p)).await;
    assert_eq!(st, StatusCode::CREATED, "{body}");
    assert_eq!(body["data"]["version"], 1);
    let def = body["data"]["definition_id"].as_str().unwrap().to_owned();
    let (st, body) = create(&api, &api.owner, "wholesale", wholesale(p)).await;
    assert_eq!(
        (st, body["data"]["version"].clone()),
        (StatusCode::CREATED, json!(2))
    );
    let (st, body) = api
        .call(
            Method::GET,
            &format!("/workflows/definitions/{def}"),
            None,
            &api.owner,
        )
        .await;
    assert_eq!(st, StatusCode::OK, "{body}");
    let d = &body["data"];
    assert_eq!(d["status"], "draft");
    assert_eq!(d["versions"][0]["version"], 2);
    assert_eq!(d["versions"][1]["validation"]["ok"], true);
    assert_eq!(d["versions"][0]["published_by"], Value::Null);
    assert_eq!(
        d["versions"][0]["spec"]["steps"][2]["library"],
        "wait_fulfillment"
    );
    assert_eq!(
        d["versions"][0]["validation"]["steps"][1]["owner_system"],
        "flow"
    );
    assert!(d["versions"][0]["spec_hash"].as_str().unwrap().len() == 64);
    let (st, body) = api
        .call(Method::GET, "/workflows/definitions", None, &api.owner)
        .await;
    assert_eq!(
        (st, body["meta"]["total"].clone()),
        (StatusCode::OK, json!(1))
    );
    // Bad bodies.
    for bad in [
        json!({"key": "Bad Key", "title": "x", "steps": wholesale(p)}),
        json!({"key": "ok", "title": "", "steps": wholesale(p)}),
        json!({"key": "ok", "title": "x", "steps": {}}),
        json!({"key": "ok", "title": "x", "steps": []}),
    ] {
        let (st, _) = api
            .call(
                Method::POST,
                "/workflows/definitions",
                Some(bad.clone()),
                &api.owner,
            )
            .await;
        assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY, "{bad}");
    }
}

#[sqlx::test]
async fn wf07_validate_reports_without_saving(pool: PgPool) {
    let api = Api::new(pool, "").await;
    let p = pair(&api).await;
    let mut steps = wholesale(p);
    steps[1]["library"] = json!("pay_vendor");
    let spec = json!({"v": 1, "title": "x", "steps": steps});
    let (st, body) = api
        .call(
            Method::POST,
            "/workflows/definitions/validate",
            Some(json!({"spec": spec})),
            &api.owner,
        )
        .await;
    assert_eq!(st, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["ok"], false);
    assert_eq!(body["data"]["errors"][0]["code"], "unknown_capability");
    let (st, _) = api
        .call(
            Method::POST,
            "/workflows/definitions/validate",
            Some(json!({"spec": [1]})),
            &api.owner,
        )
        .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM workflow_definitions")
        .fetch_one(&api.pool)
        .await
        .unwrap();
    assert_eq!(n, 0);
}

#[sqlx::test]
async fn wf07_publisher_not_author(pool: PgPool) {
    let api = Api::new(pool, "").await;
    let p = pair(&api).await;
    let (_, body) = create(&api, &api.owner, "wholesale", wholesale(p)).await;
    let def = body["data"]["definition_id"].as_str().unwrap().to_owned();
    let path = format!("/workflows/definitions/{def}/versions/1/publish");
    let (st, body) = post_keyed(&api, &api.owner, &path, None, "p1").await;
    assert_eq!(
        (st, body["code"].clone()),
        (StatusCode::FORBIDDEN, json!("four_eyes_required"))
    );
    let mo = manager(&api).await;
    let (st, body) = post_keyed(&api, &mo, &path, None, "p2").await;
    assert_eq!(st, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["status"], "published");
    assert!(
        body["data"]["versions"][0]["published_by"]["name"]
            .as_str()
            .is_some()
    );
    // Replay answers the same; a new key finds it published.
    let (st2, again) = post_keyed(&api, &mo, &path, None, "p2").await;
    assert_eq!((st2, again), (StatusCode::OK, body));
    let (st, body) = post_keyed(&api, &mo, &path, None, "p3").await;
    assert_eq!(
        (st, body["code"].clone()),
        (StatusCode::CONFLICT, json!("version_already_published"))
    );
    // Unknown version / definition.
    let (st, _) = post_keyed(
        &api,
        &mo,
        &format!("/workflows/definitions/{def}/versions/9/publish"),
        None,
        "p4",
    )
    .await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    // Retire: no new runs, still readable.
    let (st, body) = api
        .call(
            Method::POST,
            &format!("/workflows/definitions/{def}/retire"),
            None,
            &mo,
        )
        .await;
    assert_eq!(
        (st, body["data"]["status"].clone()),
        (StatusCode::OK, json!("retired"))
    );
}

#[sqlx::test]
async fn wf07_gate_not_passed_and_definition_invalid(pool: PgPool) {
    let api = Api::new(pool, "").await;
    let p = pair(&api).await;
    let mo = manager(&api).await;
    let (_, body) = create(&api, &api.owner, "invoicing", invoicing(p)).await;
    let def = body["data"]["definition_id"].as_str().unwrap().to_owned();
    let (st, body) = post_keyed(
        &api,
        &mo,
        &format!("/workflows/definitions/{def}/versions/1/publish"),
        None,
        "g1",
    )
    .await;
    assert_eq!(
        (st, body["code"].clone()),
        (StatusCode::UNPROCESSABLE_ENTITY, json!("gate_not_passed")),
        "{body}"
    );
    assert!(
        !body["message"]
            .as_str()
            .unwrap()
            .contains("gate_not_passed")
    );
    let mut steps = invoicing(p);
    steps.as_array_mut().unwrap().remove(1);
    let (_, body) = create(&api, &api.owner, "bad", steps).await;
    let def = body["data"]["definition_id"].as_str().unwrap().to_owned();
    let (st, body) = post_keyed(
        &api,
        &mo,
        &format!("/workflows/definitions/{def}/versions/1/publish"),
        None,
        "g2",
    )
    .await;
    assert_eq!(
        (st, body["code"].clone()),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            json!("definition_invalid")
        )
    );
    let (st, body) = api
        .call(
            Method::POST,
            &format!("/workflows/definitions/{def}/versions/1/test"),
            None,
            &mo,
        )
        .await;
    assert_eq!(
        (st, body["code"].clone()),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            json!("definition_invalid")
        )
    );
}

#[sqlx::test]
async fn wf07_test_route_writes_nothing(pool: PgPool) {
    let api = Api::new(pool, "").await;
    let p = pair(&api).await;
    let (_, body) = create(&api, &api.owner, "wholesale", wholesale(p)).await;
    let def = body["data"]["definition_id"].as_str().unwrap().to_owned();
    let (st, body) = api
        .call(
            Method::POST,
            &format!("/workflows/definitions/{def}/versions/1/test"),
            None,
            &api.owner,
        )
        .await;
    assert_eq!(st, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["writes"], 0);
    assert_eq!(body["data"]["steps"].as_array().unwrap().len(), 4);
    assert_eq!(body["data"]["steps"][1]["owner_system"], "flow");
}

#[sqlx::test]
async fn wf07_view_only_member(pool: PgPool) {
    let api = Api::new(pool.clone(), "").await;
    let p = pair(&api).await;
    let (_, body) = create(&api, &api.owner, "wholesale", wholesale(p)).await;
    let def = body["data"]["definition_id"].as_str().unwrap().to_owned();
    let viewer = member_with(
        &api.app,
        &pool,
        &api.ws,
        "vi@example.com",
        &["integration.view"],
    )
    .await;
    for path in [
        "/workflows/definitions".to_owned(),
        format!("/workflows/definitions/{def}"),
        "/workflows/runs".to_owned(),
    ] {
        let (st, _) = api.call(Method::GET, &path, None, &viewer).await;
        assert_eq!(st, StatusCode::OK, "{path}");
    }
    let (st, _) = create(&api, &viewer, "x", wholesale(p)).await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, _) = post_keyed(
        &api,
        &viewer,
        &format!("/workflows/definitions/{def}/versions/1/publish"),
        None,
        "v1",
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
}

struct RunSeed {
    run: Uuid,
    approval: Uuid,
}

/// A published version and one run waiting for a hand-off at step 2; step 1 approved with an
/// execution in `status`.
async fn run_seed(api: &Api, exec_status: &str) -> RunSeed {
    let p = pair(api).await;
    let mo_id: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE email = 'mo@example.com'")
        .fetch_one(&api.pool)
        .await
        .unwrap();
    let (run, approval): (Uuid, Uuid) = sqlx::query_as(
        "WITH u AS (SELECT created_by_user_id AS id FROM workspaces WHERE id = $1::uuid),
              d AS (INSERT INTO workflow_definitions (workspace_id, key, title, status, created_by)
                    SELECT $1::uuid, 'w', 'Wholesale', 'published', id FROM u RETURNING id),
              v AS (INSERT INTO workflow_definition_versions (workspace_id, definition_id, version, spec,
                        spec_hash, validation, created_by, published_by, published_at)
                    SELECT $1::uuid, d.id, 1, jsonb_build_object('v', 1, 'title', 'Wholesale', 'steps', $3::jsonb),
                           repeat('a', 64), '{}', u.id, $4, now() FROM d, u RETURNING id),
              r AS (INSERT INTO workflow_runs (workspace_id, version_id, trigger_ref, correlation_id, status, current_step)
                    SELECT $1::uuid, v.id, 'odoo:x:sale.order:7', 'vz-' || md5(random()::text), 'waiting_handoff', 3
                    FROM v RETURNING id),
              a AS (INSERT INTO approval_requests (workspace_id, workflow_key, pair_id, subject_ref, revision,
                        fingerprint, snapshot, amount_minor, currency_ref, currency_decimals,
                        required_permission, requester_user_id, status, decided_by, decided_at)
                    SELECT $1::uuid, 'wf07_custom', $2, 'wf07:' || r.id || ':1', 1, repeat('b', 64), '{}', 0, 'XXX', 0,
                           'integration.approve', $4, 'approved', u.id, now() FROM r, u RETURNING id)
         SELECT r.id, a.id FROM r, a",
    )
    .bind(&api.ws)
    .bind(p)
    .bind(wholesale(p))
    .bind(mo_id)
    .fetch_one(&api.pool)
    .await
    .unwrap();
    let exec: Uuid = sqlx::query_scalar(
        "INSERT INTO workflow_executions (workspace_id, approval_request_id, workflow_key, correlation_id,
             status, remote_attempts, phase)
         VALUES ($1::uuid, $2, 'wf07_custom', 'vz-' || md5(random()::text), $3,
                 CASE WHEN $3 = 'queued' THEN 0 ELSE 1 END,
                 CASE WHEN $3 = 'queued' THEN 'prechecking' ELSE 'write_sent' END) RETURNING id",
    )
    .bind(&api.ws)
    .bind(approval)
    .bind(exec_status)
    .fetch_one(&api.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO workflow_run_steps (workspace_id, run_id, step_no, step_key, status, approval_request_id, execution_id, output)
         SELECT $1::uuid, $2, n, k, s, CASE WHEN n = 1 THEN $3::uuid END, CASE WHEN n = 1 THEN $4::uuid END,
                CASE WHEN n = 3 THEN '{\"instructions\":\"Create the invoice in NetSuite.\"}'::jsonb END
         FROM unnest(ARRAY[0, 1, 2, 3], ARRAY['so', 'artwork', 'shipped', 'invoice'],
                     ARRAY['done', 'done', 'done', 'handed_off']) AS x(n, k, s)",
    )
    .bind(&api.ws)
    .bind(run)
    .bind(approval)
    .bind(exec)
    .execute(&api.pool)
    .await
    .unwrap();
    RunSeed { run, approval }
}

#[sqlx::test]
async fn wf07_runs_list_get_resume(pool: PgPool) {
    let api = Api::new(pool, "").await;
    let mo = manager(&api).await;
    let s = run_seed(&api, "queued").await;
    let (st, body) = api
        .call(
            Method::GET,
            "/workflows/runs?status=waiting_handoff,waiting_approval",
            None,
            &mo,
        )
        .await;
    assert_eq!(
        (st, body["meta"]["total"].clone()),
        (StatusCode::OK, json!(1)),
        "{body}"
    );
    assert_eq!(body["data"][0]["steps"], json!([]));
    let (st, body) = api
        .call(Method::GET, "/workflows/runs?status=succeeded", None, &mo)
        .await;
    assert_eq!(
        (st, body["meta"]["total"].clone()),
        (StatusCode::OK, json!(0))
    );
    for q in ["status=paused", "definition=nope"] {
        let (st, _) = api
            .call(Method::GET, &format!("/workflows/runs?{q}"), None, &mo)
            .await;
        assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY, "{q}");
    }
    let (st, body) = api
        .call(
            Method::GET,
            &format!("/workflows/runs/{}", s.run),
            None,
            &mo,
        )
        .await;
    assert_eq!(st, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["steps"].as_array().unwrap().len(), 4);
    assert_eq!(body["data"]["steps"][1]["execution"]["status"], "queued");
    assert_eq!(
        body["data"]["steps"][3]["output"]["instructions"],
        "Create the invoice in NetSuite."
    );
    let path = format!("/workflows/runs/{}/resume", s.run);
    let (st, _) = post_keyed(&api, &mo, &path, Some(json!({})), "r0").await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    let (st, body) = post_keyed(
        &api,
        &mo,
        &path,
        Some(json!({"reason": "Invoiced by hand."})),
        "r1",
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{body}");
    assert_eq!(
        (
            body["data"]["status"].clone(),
            body["data"]["current_step"].clone()
        ),
        (json!("running"), json!(4))
    );
    let (st, again) = post_keyed(
        &api,
        &mo,
        &path,
        Some(json!({"reason": "Invoiced by hand."})),
        "r1",
    )
    .await;
    assert_eq!((st, again), (StatusCode::OK, body));
    let (st, body) = post_keyed(&api, &mo, &path, Some(json!({"reason": "again"})), "r2").await;
    assert_eq!(
        (st, body["code"].clone()),
        (StatusCode::CONFLICT, json!("run_state_changed"))
    );
    let _ = s.approval;
}

#[sqlx::test]
async fn wf07_cancel_does_not_undo_side_effects(pool: PgPool) {
    let api = Api::new(pool, "").await;
    let mo = manager(&api).await;
    // The write was sent (attempt 1) and waits for reconciliation.
    let s = run_seed(&api, "awaiting_reconciliation").await;
    let path = format!("/workflows/runs/{}/cancel", s.run);
    let (st, body) = post_keyed(
        &api,
        &mo,
        &path,
        Some(json!({"reason": "Customer withdrew."})),
        "c1",
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["status"], "cancelled");
    let (e_status, attempts): (String, i16) =
        sqlx::query_as("SELECT status, remote_attempts FROM workflow_executions")
            .fetch_one(&api.pool)
            .await
            .unwrap();
    assert_eq!(
        (e_status.as_str(), attempts),
        ("awaiting_reconciliation", 1),
        "left for its own recovery"
    );
    let payload: Value =
        sqlx::query_scalar("SELECT payload FROM workflow_events WHERE kind = 'run_cancelled'")
            .fetch_one(&api.pool)
            .await
            .unwrap();
    assert_eq!(payload["reason"], "Customer withdrew.");
    assert_eq!(
        payload["executions_left"][0]["status"],
        "awaiting_reconciliation"
    );
    let (st, body) = post_keyed(&api, &mo, &path, Some(json!({"reason": "again"})), "c2").await;
    assert_eq!(
        (st, body["code"].clone()),
        (StatusCode::CONFLICT, json!("run_state_changed"))
    );
}

#[sqlx::test]
async fn wf07_cancel_closes_unused_approval_and_execution(pool: PgPool) {
    let api = Api::new(pool, "").await;
    let mo = manager(&api).await;
    let s = run_seed(&api, "queued").await;
    let path = format!("/workflows/runs/{}/cancel", s.run);
    let (st, _) = post_keyed(&api, &mo, &path, Some(json!({"reason": "Stop."})), "c1").await;
    assert_eq!(st, StatusCode::OK);
    let (e_status, reason): (String, String) =
        sqlx::query_as("SELECT status, reason FROM workflow_executions")
            .fetch_one(&api.pool)
            .await
            .unwrap();
    assert_eq!(
        (e_status.as_str(), reason.as_str()),
        ("cancelled", "run_cancelled")
    );
}

#[sqlx::test]
async fn wf07_other_workspace_refused(pool: PgPool) {
    let api = Api::new(pool, "").await;
    let p = pair(&api).await;
    let _mo = manager(&api).await;
    let (_, body) = create(&api, &api.owner, "wholesale", wholesale(p)).await;
    let def = body["data"]["definition_id"].as_str().unwrap().to_owned();
    let s = run_seed(&api, "queued").await;
    let other = api.as_new_owner("eve@example.com", "evil").await;
    let gets = [
        format!("/workflows/definitions/{def}"),
        format!("/workflows/runs/{}", s.run),
    ];
    for g in &gets {
        let (st, _) = other.call(Method::GET, g, None, &other.owner).await;
        assert_eq!(st, StatusCode::NOT_FOUND, "{g}");
    }
    let posts = [
        (
            format!("/workflows/definitions/{def}/versions/1/test"),
            None,
        ),
        (
            format!("/workflows/definitions/{def}/versions/1/publish"),
            None,
        ),
        (format!("/workflows/definitions/{def}/retire"), None),
        (
            format!("/workflows/runs/{}/resume", s.run),
            Some(json!({"reason": "x"})),
        ),
        (
            format!("/workflows/runs/{}/cancel", s.run),
            Some(json!({"reason": "x"})),
        ),
    ];
    for (path, body) in posts {
        let (st, _) = post_keyed(&other, &other.owner, &path, body, "o1").await;
        assert_eq!(st, StatusCode::NOT_FOUND, "{path}");
    }
    for path in ["/workflows/definitions", "/workflows/runs"] {
        let (st, body) = other.call(Method::GET, path, None, &other.owner).await;
        assert_eq!(
            (st, body["meta"]["total"].clone()),
            (StatusCode::OK, json!(0)),
            "{path}"
        );
    }
    // Another workspace's pair is not a pair here; same key starts its own definition.
    let spec = json!({"v": 1, "title": "x", "steps": wholesale(p)});
    let (st, body) = other
        .call(
            Method::POST,
            "/workflows/definitions/validate",
            Some(json!({"spec": spec})),
            &other.owner,
        )
        .await;
    assert_eq!(
        (st, body["data"]["ok"].clone()),
        (StatusCode::OK, json!(false))
    );
    let (st, body) = create(&other, &other.owner, "wholesale", wholesale(p)).await;
    assert_eq!(
        (st, body["data"]["version"].clone()),
        (StatusCode::CREATED, json!(1))
    );
}
