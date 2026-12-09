//! Voice review of a label buy (docs/api/shipping.md): the card's carrier, service, delivery
//! days, label cost and margin come from this workspace's stored quote, margin computed in SQL.

use crate::assistant_preconditions::world;
use crate::common::{self, Api, send, send_raw};
use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

/// An open order of 2 with a draft shipment, shipping charged 9.95 net; (order, shipment, currency).
async fn draft(api: &Api, warehouse: &str, product: &str) -> (String, String, String) {
    let post = |path: String, body: Value| async move {
        let key = Uuid::now_v7().to_string();
        let uri = format!("/v1/workspace/{}{path}", api.ws);
        let (s, b) = send_raw(
            &api.app,
            Method::POST,
            &uri,
            Some(body),
            Some(&api.owner),
            &[("idempotency-key", &key)],
        )
        .await;
        let b: Value = serde_json::from_slice(&b).unwrap_or(Value::Null);
        assert!(s.is_success(), "{path} {b}");
        b
    };
    post(
        format!("/products/{product}/stocks"),
        json!({"warehouse_id":warehouse,"mutation_value":"10","reason":"count"}),
    )
    .await;
    let order = post(
        "/orders".into(),
        json!({"lines":[{"product_id":product,"quantity":"2"}]}),
    )
    .await;
    let order = order["data"]["order_id"].as_str().unwrap().to_owned();
    let confirmed = post(format!("/orders/{order}/confirm"), json!({})).await;
    let line = confirmed["data"]["lines"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let shipment = post(
        format!("/orders/{order}/shipments"),
        json!({"client_ref":Uuid::now_v7(),"payload":{"lines":[{"order_line_id":line,"quantity":"2"}]}}),
    )
    .await;
    let shipment = shipment["data"]["id"].as_str().unwrap().to_owned();
    let currency: String = sqlx::query_scalar(
        "UPDATE orders o SET shipping_net = 995 FROM currencies c
         WHERE o.id = $1::uuid AND c.workspace_id = o.workspace_id AND c.id = o.currency_id
         RETURNING upper(c.asset_type)",
    )
    .bind(&order)
    .fetch_one(&api.pool)
    .await
    .unwrap();
    (order, shipment, currency)
}

/// One stored rate; returns its id.
async fn rate(
    api: &Api,
    shipment: &str,
    carrier: &str,
    service: &str,
    minor: i64,
    currency: &str,
    eligible: bool,
) -> String {
    sqlx::query_scalar::<_, Uuid>(
        "INSERT INTO shipment_quotes (workspace_id, shipment_id, provider, provider_shipment_id, provider_rate_id,
           carrier, service, rate_minor, currency, delivery_days, eligible, expires_at)
         VALUES ($1::uuid, $2::uuid, 'fake', 'shp_1', $3, $4, $5, $6, $7, 5, $8, now() + interval '1 hour')
         RETURNING id",
    )
    .bind(&api.ws)
    .bind(shipment)
    .bind(format!("rate_{}", Uuid::now_v7()))
    .bind(carrier)
    .bind(service)
    .bind(minor)
    .bind(currency)
    .bind(eligible)
    .fetch_one(&api.pool)
    .await
    .unwrap()
    .to_string()
}

/// Proposes the buy as Verzo would; (status, body).
async fn propose(
    api: &Api,
    token: &str,
    order: &str,
    shipment: &str,
    rate: Option<&str>,
) -> (StatusCode, Value) {
    let base = format!("/v1/workspace/{}/assistant", api.ws);
    let (_, session) = send(
        &api.app,
        Method::POST,
        &format!("{base}/sessions"),
        Some(json!({"language":"en"})),
        Some(token),
    )
    .await;
    let path = format!(
        "/v1/workspace/{}/orders/{order}/shipments/{shipment}/label",
        api.ws
    );
    let body = json!({"expected_version":1,"payload":{"quote_rate_id":rate,"accounting_date":"2026-12-09","review_fingerprint":"f"}});
    send(
        &api.app,
        Method::POST,
        &format!("{base}/actions"),
        Some(json!({"session_id":session["data"]["id"],"operation_id":"shipments_buy_label","method":"POST","path":path,"body":body})),
        Some(token),
    )
    .await
}

fn money(field: &str, currency: &str, minor: i64) -> Value {
    json!({"field":field,"currency":{"code":currency,"decimals":2},"after_minor":minor})
}

#[sqlx::test]
async fn buy_review_names_the_picked_rate_and_its_margin(pool: PgPool) {
    let (api, warehouse, product) = world(pool).await;
    let (order, shipment, cur) = draft(&api, &warehouse, &product).await;
    rate(&api, &shipment, "Slow", "Never", 300, &cur, false).await;
    rate(&api, &shipment, "USPS", "GroundAdvantage", 520, &cur, true).await;
    let ups = rate(&api, &shipment, "UPS", "Ground", 780, &cur, true).await;

    // Omitted rate: the cheapest eligible one, the one the buy takes.
    let (status, body) = propose(&api, &api.owner, &order, &shipment, None).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let facts = &body["data"]["review_facts"]["facts"];
    assert_eq!(facts["kind"], "shipping_label");
    assert_eq!(facts["locked"]["label"], "USPS GroundAdvantage");
    assert_eq!(
        facts["changes"],
        json!([
            {"field":"carrier","before":null,"after":"USPS"},
            {"field":"service","before":null,"after":"GroundAdvantage"},
            {"field":"delivery_days","before":null,"after":"5"},
            money("postage", &cur, 520),
            money("margin", &cur, 475),
        ])
    );

    // A named rate: that one.
    let (status, body) = propose(&api, &api.owner, &order, &shipment, Some(&ups)).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let changes = &body["data"]["review_facts"]["facts"]["changes"];
    assert_eq!(changes[0]["after"], "UPS");
    assert_eq!(changes[4], money("margin", &cur, 215));
}

#[sqlx::test]
async fn buy_review_margin_is_left_out_when_the_rate_is_in_another_currency(pool: PgPool) {
    let (api, warehouse, product) = world(pool).await;
    let (order, shipment, cur) = draft(&api, &warehouse, &product).await;
    let other = if cur == "USD" { "EUR" } else { "USD" };
    rate(&api, &shipment, "DHL", "Express", 4200, other, true).await;
    let (status, body) = propose(&api, &api.owner, &order, &shipment, None).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let changes = body["data"]["review_facts"]["facts"]["changes"]
        .as_array()
        .unwrap()
        .clone();
    assert!(
        changes.iter().all(|c| c["field"] != "margin"),
        "{changes:?}"
    );
    assert_eq!(changes.last().unwrap()["after_minor"], 4200);
}

#[sqlx::test]
async fn buy_review_refuses_another_workspace_quote_and_a_member_without_post(pool: PgPool) {
    let (api, warehouse, product) = world(pool.clone()).await;
    let (order, shipment, cur) = draft(&api, &warehouse, &product).await;
    rate(&api, &shipment, "USPS", "GroundAdvantage", 520, &cur, true).await;

    // Another workspace's draft and rate: never found, never named.
    let foreign = api.as_new_owner("eve@example.com", "foreign").await;
    let foreign_product = foreign
        .with_base("/products")
        .create(json!({"name":"Foreign jar","price":"3"}), "product_id")
        .await;
    let foreign_warehouse = foreign
        .with_base("/warehouses")
        .create(
            json!({"name":"Away","default_warehouse":true}),
            "warehouse_id",
        )
        .await;
    let (_, their_shipment, their_cur) =
        draft(&foreign, &foreign_warehouse, &foreign_product).await;
    let theirs = rate(
        &foreign,
        &their_shipment,
        "SecretCarrier",
        "Hidden",
        999,
        &their_cur,
        true,
    )
    .await;
    let (status, body) = propose(&api, &api.owner, &order, &shipment, Some(&theirs)).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert!(!body.to_string().contains("SecretCarrier"));
    let (status, body) = propose(&api, &api.owner, &order, &their_shipment, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert!(!body.to_string().contains("SecretCarrier"));

    // Without shipment.post the card is never prepared.
    let member = common::member_with(
        &api.app,
        &pool,
        &api.ws,
        "packer@example.com",
        &["shipment.get"],
    )
    .await;
    let (status, body) = propose(&api, &member, &order, &shipment, None).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert!(!body.to_string().contains("GroundAdvantage"));
}
