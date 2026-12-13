use crate::common::{invoicing, member_with, send};
use axum::http::{Method, StatusCode};
use serde_json::json;
use sqlx::PgPool;

#[sqlx::test]
async fn financial_advisor_isolates_data_and_rechecks_assignment(pool: PgPool) {
    let f = invoicing::setup(pool).await;
    let api = &f.api;
    let url = format!("/v1/workspace/{}/attention/advisor", api.ws);
    let read = |token: &str| {
        let token = token.to_owned();
        let url = url.clone();
        async move { send(&api.app, Method::GET, &url, None, Some(&token)).await }
    };
    let (status, disabled) = read(&api.owner).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(disabled, json!({"data": null}));
    sqlx::query("INSERT INTO advisor_workspaces(workspace_id,actions) VALUES ($1::uuid,true)")
        .bind(&api.ws)
        .execute(&api.pool)
        .await
        .unwrap();
    let id = invoicing::draft(&f, invoicing::chairs(&f, 1, None), false).await;
    sqlx::query(
        "UPDATE invoices SET status='pending',due_date=now()-interval '3 days' WHERE id=$1::uuid",
    )
    .bind(&id)
    .execute(&api.pool)
    .await
    .unwrap();
    let worker = member_with(&api.app, &api.pool, &api.ws, "worker@x.io", &["stock.list"]).await;
    let denied = member_with(&api.app, &api.pool, &api.ws, "field@x.io", &[]).await;
    assert_eq!(read(&denied).await.0, StatusCode::FORBIDDEN);
    let (status, stock) = read(&worker).await;
    assert_eq!(status, StatusCode::OK, "{stock}");
    assert!(!stock.to_string().contains(&id));
    let (status, owner) = read(&api.owner).await;
    assert_eq!(status, StatusCode::OK, "{owner}");
    let item = &owner["data"]["items"][0];
    assert_eq!(item["reference"], id, "{owner}");
    assert_eq!(item["kind"], "overdue");
    let user: String = sqlx::query_scalar("SELECT id::text FROM users WHERE email='worker@x.io'")
        .fetch_one(&api.pool)
        .await
        .unwrap();
    let assign = json!({"key":item["key"],"version":0,"status":"assigned","assignee":user});
    assert_eq!(
        send(&api.app, Method::PUT, &url, Some(assign), Some(&api.owner))
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    let update = json!({"key":item["key"],"version":0,"status":"resolved"});
    for expected in [StatusCode::OK, StatusCode::CONFLICT] {
        let (status, reply) = send(
            &api.app,
            Method::PUT,
            &url,
            Some(update.clone()),
            Some(&api.owner),
        )
        .await;
        assert_eq!(status, expected, "{reply}");
    }
    assert_eq!(
        read(&api.owner).await.1["data"]["items"][0]["status"],
        "resolved"
    );
}

#[sqlx::test]
async fn stock_check_has_no_financial_context_or_implicit_grants(pool: PgPool) {
    let f = invoicing::setup(pool.clone()).await;
    let api = &f.api;
    let url = format!("/v1/workspace/{}/attention/advisor", api.ws);
    sqlx::query("INSERT INTO advisor_workspaces(workspace_id,actions) VALUES ($1::uuid,true)")
        .bind(&api.ws)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE stocks SET stock_lvl=-1 WHERE workspace_id=$1::uuid AND product_id=$2::uuid",
    )
    .bind(&api.ws)
    .bind(&f.product)
    .execute(&pool)
    .await
    .unwrap();
    let worker = member_with(&api.app, &pool, &api.ws, "counter@x.io", &["stock.list"]).await;
    let other = member_with(&api.app, &pool, &api.ws, "second@x.io", &["stock.list"]).await;
    let id: String = sqlx::query_scalar("SELECT id::text FROM users WHERE email='counter@x.io'")
        .fetch_one(&pool)
        .await
        .unwrap();
    let input = json!({"key":"stock:","stock_check":f.product,"status":"assigned","assignee":id,"version":0});
    let (status, reply) = send(
        &api.app,
        Method::PUT,
        &url,
        Some(input.clone()),
        Some(&api.owner),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{reply}");
    assert_eq!(
        send(&api.app, Method::PUT, &url, Some(input), Some(&api.owner))
            .await
            .0,
        StatusCode::CONFLICT
    );
    let (status, body) = send(&api.app, Method::GET, &url, None, Some(&worker)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["outlook"], json!([]));
    let check = body["data"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["kind"] == "count")
        .unwrap();
    assert_eq!(check["reference"], f.product);
    assert!(
        check["amount"].is_null() && check["currency"].is_null() && check["baseline"].is_null()
    );
    let update = json!({"key":check["key"],"version":check["version"],"status":"resolved"});
    assert_eq!(
        send(
            &api.app,
            Method::PUT,
            &url,
            Some(update.clone()),
            Some(&other)
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        send(&api.app, Method::PUT, &url, Some(update), Some(&worker))
            .await
            .0,
        StatusCode::OK
    );
}
