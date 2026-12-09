//! /v1/storefront orders: a web checkout holds stock until paid or expired, a payment intent
//! goes through the configured provider (the in-process fake here), and a shop key only ever
//! sees its own workspace's minimal order view.

use crate::common;

use std::time::Duration;

use axum::http::{Method, StatusCode};
use common::{Api, invoicing::stock, send, send_raw};
use serde_json::{Value, json};
use sqlx::PgPool;
use verzo_360_api::{
    build_app,
    jobs::{
        kinds::{self, Ctx},
        repo,
        runner::Step,
    },
    mail::Mailer,
    payments::{Error, Provider, fake::Fake},
};

struct W {
    api: Api,
    key: String,
    honey: String,
    main: String,
    fake: Fake,
}

/// Acme with a main warehouse, honey (€12.50 excl, 9 %, 5 in stock), a shop key and the fake
/// provider; `tune` adjusts the state before the app is built.
async fn world_with(pool: PgPool, tune: impl FnOnce(&mut verzo_360_api::AppState)) -> W {
    let mut api = Api::new(pool.clone(), "/orders").await;
    let fake = Fake::default();
    let mut state = common::state(pool.clone(), Mailer::capture().0);
    state.payments = Provider::Fake(fake.clone()).into();
    api.app = build_app(state);
    let vat = api
        .with_base("/settings/vat-groups")
        .create(
            json!({ "name": "Low", "vat_amount": "9", "country": "NL" }),
            "vat_group_id",
        )
        .await;
    let main = api
        .with_base("/warehouses")
        .create(
            json!({ "name": "Main", "default_warehouse": true }),
            "warehouse_id",
        )
        .await;
    let honey = api
        .with_base("/products")
        .create(
            json!({ "name": "Honey", "price": "12.50", "vat_group_id": vat }),
            "product_id",
        )
        .await;
    stock(&api, &honey, &main, 5).await;
    let key = key_for(&api, &["catalog:read", "checkout:write"]).await;
    // Tuned limits apply from here on, on a fresh app.
    let mut state = common::state(pool, Mailer::capture().0);
    state.payments = Provider::Fake(fake.clone()).into();
    tune(&mut state);
    api.app = build_app(state);
    W {
        api,
        key,
        honey,
        main,
        fake,
    }
}

async fn world(pool: PgPool) -> W {
    world_with(pool, |_| {}).await
}

async fn key_for(api: &Api, scopes: &[&str]) -> String {
    let body = json!({ "name": "Web shop", "kind": "shop", "scopes": scopes });
    let (s, res) = api
        .with_base("/app-keys")
        .call(Method::POST, "", Some(body), &api.owner)
        .await;
    assert_eq!(s, StatusCode::CREATED, "{res}");
    res["data"]["key"].as_str().unwrap().to_owned()
}

fn customer() -> Value {
    json!({ "email": "kim@example.com", "name": "Kim Buyer", "phone": "+31612345678",
            "shipping_address": { "line1": "Dorpsstraat 1", "city": "Ilundo", "country": "NL" } })
}

fn order_body(product: &str, q: &str) -> Value {
    json!({ "lines": [{ "product_id": product, "quantity": q }], "customer": customer() })
}

async fn shop(
    w: &W,
    method: Method,
    path: &str,
    body: Option<Value>,
    key: &str,
) -> (StatusCode, Value) {
    send(
        &w.api.app,
        method,
        &format!("/v1/storefront{path}"),
        body,
        Some(key),
    )
    .await
}

async fn checkout(w: &W, q: &str) -> (StatusCode, Value) {
    shop(
        w,
        Method::POST,
        "/orders",
        Some(order_body(&w.honey, q)),
        &w.key,
    )
    .await
}

async fn ordered(w: &W, q: &str) -> String {
    let (s, res) = checkout(w, q).await;
    assert_eq!(s, StatusCode::CREATED, "{res}");
    res["data"]["id"].as_str().unwrap().to_owned()
}

async fn available(w: &W) -> Value {
    let (_, p) = shop(
        w,
        Method::GET,
        &format!("/products/{}", w.honey),
        None,
        &w.key,
    )
    .await;
    p["data"]["available_stock"].clone()
}

fn keys(v: &Value) -> Vec<&str> {
    let mut k: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
    k.sort_unstable();
    k
}

const MINIMAL: [&str; 13] = [
    "currency",
    "decimals",
    "expires_at",
    "id",
    "lines",
    "number",
    "paid_at",
    "shipping",
    "status",
    "subtotal",
    "total",
    "tracking",
    "vat",
];

async fn pay(w: &W, id: &str, redirect: &str) -> (StatusCode, Value) {
    shop(
        w,
        Method::POST,
        &format!("/orders/{id}/payment"),
        Some(json!({ "redirect_url": redirect })),
        &w.key,
    )
    .await
}

/// Claim and run every due job of `kinds_` until none is left.
async fn run_jobs(w: &W, kinds_: &[&str]) {
    let ctx = Ctx {
        shipping: None,
        invoice_state: None,
        assistant_api_key: None,
        db: w.api.pool.clone(),
        files: None,
        http: verzo_360_api::outbound::Outbound::new(&[]).unwrap(),
        credentials: None,
        payments: Provider::Fake(w.fake.clone()).into(),
    };
    while let Some(job) = repo::claim(&w.api.pool, kinds_, 100, Duration::from_secs(60))
        .await
        .unwrap()
    {
        let (id, token) = (job.id, job.token);
        let saved = match kinds::dispatch(&ctx, job).await.unwrap() {
            Step::Done => repo::finish(&w.api.pool, id, token).await,
            Step::More => repo::requeue(&w.api.pool, id, token).await,
        };
        assert!(saved.unwrap());
    }
}

async fn enqueue(w: &W, kind: &str) {
    sqlx::query("INSERT INTO jobs (kind) VALUES ($1)")
        .bind(kind)
        .execute(&w.api.pool)
        .await
        .unwrap();
}

#[sqlx::test]
async fn a_checkout_holds_stock_and_shows_only_minimal_fields(pool: PgPool) {
    let w = world(pool).await;
    let (s, res) = checkout(&w, "2").await;
    assert_eq!(s, StatusCode::CREATED, "{res}");
    let o = &res["data"];
    assert_eq!(keys(o), MINIMAL);
    assert_eq!(
        (&o["status"], &o["number"], &o["currency"]),
        (
            &json!("awaiting_payment"),
            &json!("ORD-0001"),
            &json!("EUR")
        )
    );
    assert_eq!(
        (&o["subtotal"], &o["vat"], &o["total"]),
        (&json!(2500), &json!(225), &json!(2725))
    );
    assert!(o["expires_at"].is_string());
    assert_eq!(
        available(&w).await,
        "3.00",
        "the till and the shop see the hold"
    );
    let id = o["id"].as_str().unwrap();
    let (s, again) = shop(&w, Method::GET, &format!("/orders/{id}"), None, &w.key).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(keys(&again["data"]), MINIMAL);
    // The office sees the customer; the shop never does.
    let (_, office) = w
        .api
        .call(Method::GET, &format!("/{id}"), None, &w.api.owner)
        .await;
    assert_eq!(office["data"]["customer"]["email"], "kim@example.com");
    assert_eq!(office["data"]["source"], "storefront");
}

#[sqlx::test]
async fn bad_checkouts_are_refused(pool: PgPool) {
    let w = world(pool).await;
    let hidden = w
        .api
        .with_base("/products")
        .create(
            json!({ "name": "Hidden", "price": 1, "status": "disabled" }),
            "product_id",
        )
        .await;
    let line = |extra: Value| {
        let mut l = json!({ "product_id": w.honey, "quantity": 1 });
        l.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        l
    };
    for (body, key) in [
        (
            json!({ "lines": [line(json!({ "unit_price": 1 }))], "customer": customer() }),
            "lines.0.unit_price",
        ),
        (
            json!({ "lines": vec![line(json!({})); 51], "customer": customer() }),
            "lines",
        ),
        (
            json!({ "lines": [line(json!({ "quantity": 1001 }))], "customer": customer() }),
            "lines.0.quantity",
        ),
        (
            json!({ "lines": [line(json!({ "product_id": hidden }))], "customer": customer() }),
            "lines.0.product_id",
        ),
        (
            json!({ "lines": [line(json!({ "quantity": 6 }))], "customer": customer() }),
            "lines.0.quantity",
        ),
        (json!({ "lines": [line(json!({}))] }), "customer"),
        (
            json!({ "lines": [line(json!({}))], "customer": { "name": "Kim" } }),
            "customer.email",
        ),
        (
            json!({ "lines": [line(json!({}))], "customer": { "email": "nope", "name": "Kim" } }),
            "customer.email",
        ),
    ] {
        let (s, res) = shop(&w, Method::POST, "/orders", Some(body), &w.key).await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{key}: {res}");
        assert!(res["errors"][key].is_array(), "{key}: {res}");
    }
    assert_eq!(available(&w).await, "5.00");
}

#[sqlx::test]
async fn invalid_customer_data_creates_no_checkout_side_effects(pool: PgPool) {
    async fn counts(w: &W) -> (i64, i64, i64, i64, i64, i64) {
        sqlx::query_as("SELECT (SELECT count(*) FROM orders WHERE workspace_id=$1::uuid), (SELECT count(*) FROM stock_reservations WHERE workspace_id=$1::uuid), (SELECT count(*) FROM order_events WHERE workspace_id=$1::uuid), (SELECT count(*) FROM webhook_events WHERE workspace_id=$1::uuid), (SELECT count(*) FROM order_payments WHERE workspace_id=$1::uuid), (SELECT count(*) FROM jobs WHERE workspace_id=$1::uuid)")
            .bind(&w.api.ws)
            .fetch_one(&w.api.pool)
            .await
            .unwrap()
    }

    let w = world(pool).await;
    let (status, reply) = w.api.with_base("/webhook-endpoints").call(
        Method::POST,
        "",
        Some(json!({"url":"https://shop.example.com/hooks","events":["order.created","stock.changed"]})),
        &w.api.owner,
    ).await;
    assert_eq!(status, StatusCode::CREATED, "{reply}");
    let before = counts(&w).await;
    let country = "customer.shipping_address.country";
    let cases = [
        ("/shipping_address/country", Value::Null, country),
        ("/shipping_address/country", json!(""), country),
        ("/shipping_address/country", json!("test"), country),
        ("/shipping_address/country", json!("ZZ"), country),
        ("/shipping_address/country", json!(123), country),
        ("/shipping_address", Value::Null, country),
        ("/shipping_address", json!({}), country),
        (
            "/shipping_address",
            json!("NL"),
            "customer.shipping_address",
        ),
        (
            "/shipping_address",
            json!({"country":"NL","line1":"x".repeat(4096)}),
            "customer.shipping_address",
        ),
        ("/name", json!("   "), "customer.name"),
        ("/name", json!("x".repeat(256)), "customer.name"),
        ("/email", json!("invalid"), "customer.email"),
        (
            "/billing_address",
            json!({"country":"test"}),
            "customer.billing_address.country",
        ),
        (
            "/billing_address",
            json!({"country":null}),
            "customer.billing_address.country",
        ),
    ];
    for (pointer, value, field) in cases {
        let mut body = order_body(&w.honey, "1");
        let customer = &mut body["customer"];
        if pointer == "/billing_address" {
            customer["billing_address"] = value;
        } else {
            *customer.pointer_mut(pointer).unwrap() = value;
            if pointer == "/shipping_address/country" {
                customer["billing_address"] = json!({"country":"NL"});
            }
        }
        let (status, reply) = shop(&w, Method::POST, "/orders", Some(body), &w.key).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{field}: {reply}");
        assert!(reply["errors"][field].is_array(), "{field}: {reply}");
    }
    let after = counts(&w).await;
    assert_eq!(after, before, "invalid checkout changed persisted state");
    assert_eq!((after.0, after.2, after.4), (0, 0, 0));
    assert!(w.fake.intents().is_empty());
    assert_eq!(available(&w).await, "5.00");
}

#[sqlx::test]
async fn checkout_normalizes_country_and_accepts_billing_only(pool: PgPool) {
    let w = world(pool).await;
    for (shipping, billing, field) in [
        (json!({"country":" nl "}), Value::Null, "shipping_address"),
        (Value::Null, json!({"country":"de"}), "billing_address"),
    ] {
        let mut body = order_body(&w.honey, "1");
        body["customer"]["shipping_address"] = shipping;
        body["customer"]["billing_address"] = billing;
        let (status, reply) = shop(&w, Method::POST, "/orders", Some(body), &w.key).await;
        assert_eq!(status, StatusCode::CREATED, "{reply}");
        let customer: Value = sqlx::query_scalar("SELECT customer FROM orders WHERE id=$1::uuid")
            .bind(reply["data"]["id"].as_str().unwrap())
            .fetch_one(&w.api.pool)
            .await
            .unwrap();
        assert_eq!(
            customer[field]["country"],
            if field == "shipping_address" {
                "NL"
            } else {
                "DE"
            }
        );
    }
    assert_eq!(available(&w).await, "3.00");
}

#[sqlx::test]
async fn keys_need_the_checkout_scope_and_their_own_workspace(pool: PgPool) {
    let w = world(pool).await;
    let reader = key_for(&w.api, &["catalog:read"]).await;
    let (s, _) = shop(
        &w,
        Method::POST,
        "/orders",
        Some(order_body(&w.honey, "1")),
        &reader,
    )
    .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _) = shop(
        &w,
        Method::POST,
        "/orders",
        Some(order_body(&w.honey, "1")),
        &w.api.owner,
    )
    .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED, "a member token is no app key");
    let id = ordered(&w, "1").await;
    let bob = w.api.as_new_owner("bob@example.com", "bobs").await;
    let bobs_key = key_for(&bob, &["checkout:write"]).await;
    let (s, _) = shop(&w, Method::GET, &format!("/orders/{id}"), None, &bobs_key).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, _) = shop(
        &w,
        Method::POST,
        &format!("/orders/{id}/payment"),
        Some(json!({ "redirect_url": "https://x.example.com" })),
        &bobs_key,
    )
    .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    // An office order is no shop order.
    let office = w
        .api
        .create(
            json!({ "lines": [{ "product_id": w.honey, "quantity": 1 }] }),
            "order_id",
        )
        .await;
    let (s, _) = shop(&w, Method::GET, &format!("/orders/{office}"), None, &w.key).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

#[sqlx::test]
async fn one_key_replays_another_key_never_does(pool: PgPool) {
    let w = world(pool).await;
    let other = key_for(&w.api, &["checkout:write"]).await;
    let body = order_body(&w.honey, "1");
    let send_with = |key: String| {
        let (app, body) = (w.api.app.clone(), body.clone());
        async move {
            send_raw(
                &app,
                Method::POST,
                "/v1/storefront/orders",
                Some(body),
                Some(&key),
                &[("idempotency-key", "cart-1")],
            )
            .await
        }
    };
    let first = send_with(w.key.clone()).await;
    let again = send_with(w.key.clone()).await;
    assert_eq!(first.0, StatusCode::CREATED);
    assert_eq!(first, again);
    let (s, _) = send_with(other).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(available(&w).await, "4.00", "one order held");
}

#[sqlx::test]
async fn a_payment_intent_is_made_once_per_order(pool: PgPool) {
    let w = world(pool).await;
    let id = ordered(&w, "1").await;
    let (s, res) = pay(&w, &id, "https://shop.example.com/thanks").await;
    assert_eq!(s, StatusCode::OK, "{res}");
    let p = &res["data"];
    assert_eq!(keys(p), ["checkout_url", "payment_id", "status"]);
    assert_eq!(p["status"], "open");
    let (s, again) = pay(&w, &id, "https://shop.example.com/thanks").await;
    assert_eq!((s, &again["data"]), (StatusCode::OK, p));
    let payment_id = p["payment_id"].as_str().unwrap();
    assert_eq!(w.fake.creates(payment_id), 1);
    let intent = &w.fake.intents()[0];
    assert_eq!((intent.amount, intent.currency.as_str()), (1363, "EUR"));
    assert_eq!(intent.metadata["order_id"], id.as_str());
    let (s, _) = pay(&w, &id, "http://localhost:3000/thanks").await;
    assert_eq!(s, StatusCode::OK, "http on localhost is fine");
    for bad in [
        "http://shop.example.com/thanks",
        "ftp://x",
        "",
        &format!("https://x.example.com/{}", "a".repeat(2048)),
    ] {
        let (s, res) = pay(&w, &id, bad).await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{bad}: {res}");
        assert!(res["errors"]["redirect_url"].is_array());
    }
}

#[sqlx::test]
async fn a_provider_outage_leaves_the_intent_to_retry_with_the_same_key(pool: PgPool) {
    let w = world(pool).await;
    let id = ordered(&w, "1").await;
    w.fake.fail_next(Error::Unavailable("down".into()));
    let (s, _) = pay(&w, &id, "https://shop.example.com/thanks").await;
    assert_eq!(s, StatusCode::SERVICE_UNAVAILABLE);
    let (row, status): (String, String) =
        sqlx::query_as("SELECT id::text, status FROM order_payments")
            .fetch_one(&w.api.pool)
            .await
            .unwrap();
    assert_eq!(status, "creating");
    let (s, res) = pay(&w, &id, "https://shop.example.com/thanks").await;
    assert_eq!(
        (s, &res["data"]["payment_id"]),
        (StatusCode::OK, &json!(row))
    );
    assert_eq!(w.fake.creates(&row), 2);
    assert_eq!(w.fake.intents().len(), 1);
}

#[sqlx::test]
async fn without_a_provider_payment_is_unavailable(pool: PgPool) {
    let w = world_with(pool, |s| s.payments = Default::default()).await;
    let id = ordered(&w, "1").await;
    let (s, res) = pay(&w, &id, "https://shop.example.com/thanks").await;
    assert_eq!(
        (s, &res["message"]),
        (
            StatusCode::SERVICE_UNAVAILABLE,
            &json!("no payment provider configured")
        )
    );
}

#[sqlx::test]
async fn open_web_orders_are_capped_per_workspace(pool: PgPool) {
    let w = world_with(pool, |s| s.checkout_hold_max = 2).await;
    ordered(&w, "1").await;
    ordered(&w, "1").await;
    let (s, _) = checkout(&w, "1").await;
    assert_eq!(s, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(available(&w).await, "3.00");
}

#[sqlx::test]
async fn checkout_falls_under_the_per_key_rate_limit(pool: PgPool) {
    let w = world_with(pool, |s| {
        s.private_rate_limit.burst = 3;
        s.private_rate_limit.replenish = Duration::from_secs(3600);
    })
    .await;
    for _ in 0..3 {
        let (s, res) = checkout(&w, "1").await;
        assert_eq!(s, StatusCode::CREATED, "{res}");
    }
    let (s, _) = checkout(&w, "1").await;
    assert_eq!(s, StatusCode::TOO_MANY_REQUESTS);
}

#[sqlx::test]
async fn an_unpaid_order_expires_and_gives_its_stock_back(pool: PgPool) {
    let w = world(pool).await;
    let id = ordered(&w, "2").await;
    let fresh = ordered(&w, "1").await;
    assert_eq!(available(&w).await, "2.00");
    sqlx::query("UPDATE orders SET expires_at = now() - interval '1 second' WHERE id = $1::uuid")
        .bind(&id)
        .execute(&w.api.pool)
        .await
        .unwrap();
    enqueue(&w, kinds::ORDER_EXPIRE).await;
    run_jobs(&w, &[kinds::ORDER_EXPIRE]).await;
    let (_, o) = shop(&w, Method::GET, &format!("/orders/{id}"), None, &w.key).await;
    assert_eq!(
        (&o["data"]["status"], &o["data"]["expires_at"]),
        (&json!("cancelled"), &Value::Null)
    );
    let (_, f) = shop(&w, Method::GET, &format!("/orders/{fresh}"), None, &w.key).await;
    assert_eq!(f["data"]["status"], "awaiting_payment");
    assert_eq!(available(&w).await, "4.00");
    let held: i64 =
        sqlx::query_scalar("SELECT count(*) FROM stock_reservations WHERE related_id = $1::uuid")
            .bind(&id)
            .fetch_one(&w.api.pool)
            .await
            .unwrap();
    assert_eq!(held, 0);
    let (s, _) = pay(&w, &id, "https://shop.example.com/thanks").await;
    assert_eq!(s, StatusCode::CONFLICT, "an expired order takes no payment");
}

#[sqlx::test]
async fn the_hold_cap_counts_per_workspace(pool: PgPool) {
    let w = world_with(pool, |s| s.checkout_hold_max = 1).await;
    ordered(&w, "1").await;
    let (s, _) = checkout(&w, "1").await;
    assert_eq!(s, StatusCode::TOO_MANY_REQUESTS, "acme is at its cap");
    let bob = w.api.as_new_owner("bob@example.com", "bobs").await;
    let main = bob
        .with_base("/warehouses")
        .create(
            json!({ "name": "Main", "default_warehouse": true }),
            "warehouse_id",
        )
        .await;
    let jam = bob
        .with_base("/products")
        .create(json!({ "name": "Jam", "price": "4" }), "product_id")
        .await;
    stock(&bob, &jam, &main, 3).await;
    let bobs_key = key_for(&bob, &["checkout:write"]).await;
    let (s, res) = shop(
        &w,
        Method::POST,
        "/orders",
        Some(order_body(&jam, "1")),
        &bobs_key,
    )
    .await;
    assert_eq!(
        s,
        StatusCode::CREATED,
        "bobs is not held back by acme's cap: {res}"
    );
}

#[sqlx::test]
async fn the_shop_sees_its_order_lines(pool: PgPool) {
    let w = world(pool).await;
    let (s, res) = checkout(&w, "2").await;
    assert_eq!(s, StatusCode::CREATED, "{res}");
    // 2 × €12.50 excl at 9 %: 2500 + 225; one unit 1362.5 → 1363.
    let want = json!([{
        "title": "Honey", "product_id": w.honey, "product_variant_id": null,
        "quantity": "2.00", "unit_price_gross": 1363, "total_gross": 2725,
    }]);
    assert_eq!(res["data"]["lines"], want);
    let id = res["data"]["id"].as_str().unwrap().to_owned();
    let (s, got) = shop(&w, Method::GET, &format!("/orders/{id}"), None, &w.key).await;
    assert_eq!(s, StatusCode::OK, "{got}");
    assert_eq!(got["data"]["lines"], want, "get = create");
    assert!(
        !got.to_string().contains("kim@example.com"),
        "never the customer"
    );
}

/// Shipment method of `api`'s workspace; its id.
async fn method(api: &Api, name: &str, selectable: bool, countries: Value) -> String {
    api.with_base("/shipment-methods")
        .create(
            json!({ "name": name, "carrier": "EasyPost", "shipping_costs": 0, "min_weight": 0,
                    "max_weight": 1000, "can_be_selected": selectable, "countries": countries }),
            "shipment_method_id",
        )
        .await
}

/// Standard (NL 5.95 / 24 h, US 9.00 / 72 h), Express (NL 12.50 / 12 h), a hidden and a
/// deleted method; (standard, express).
async fn speeds(w: &W) -> (String, String) {
    let standard = method(
        &w.api,
        "Standard",
        true,
        json!([{ "name": "Netherlands", "country": "NL", "price": "5.95", "lead_time_hours": 24 },
               { "name": "United States", "country": "US", "price": 9, "lead_time_hours": 72 }]),
    )
    .await;
    let express = method(
        &w.api,
        "Express",
        true,
        json!([{ "country": "NL", "price": "12.50", "lead_time_hours": 12 }]),
    )
    .await;
    method(
        &w.api,
        "Hidden",
        false,
        json!([{ "country": "NL", "price": 1 }]),
    )
    .await;
    let gone = method(
        &w.api,
        "Gone",
        true,
        json!([{ "country": "NL", "price": 1 }]),
    )
    .await;
    let (s, res) = w
        .api
        .with_base("/shipment-methods")
        .call(Method::DELETE, &format!("/{gone}"), None, &w.api.owner)
        .await;
    assert!(s.is_success(), "{res}");
    (standard, express)
}

async fn options(w: &W, query: &str, key: &str) -> (StatusCode, Value) {
    shop(
        w,
        Method::GET,
        &format!("/shipping-options{query}"),
        None,
        key,
    )
    .await
}

#[sqlx::test]
async fn shipping_options_list_selectable_speeds_per_country(pool: PgPool) {
    let w = world(pool).await;
    let (standard, express) = speeds(&w).await;
    let (s, res) = options(&w, "?country=nl", &w.key).await;
    assert_eq!(s, StatusCode::OK, "{res}");
    assert_eq!(
        res["data"],
        json!([
            { "shipment_method_id": standard, "name": "Standard", "currency": "EUR",
              "decimals": 2, "price_net": 595, "lead_time_hours": 24, "delivery_days": 1 },
            { "shipment_method_id": express, "name": "Express", "currency": "EUR",
              "decimals": 2, "price_net": 1250, "lead_time_hours": 12, "delivery_days": 1 },
        ]),
        "hidden and deleted methods never show; cheapest first"
    );
    let (_, us) = options(&w, "?country=US", &w.key).await;
    assert_eq!(us["data"][0]["price_net"], 900);
    assert_eq!(us["data"][0]["delivery_days"], 3, "72 h = 3 days");
    assert_eq!(us["data"].as_array().unwrap().len(), 1);
    let (_, fr) = options(&w, "?country=FR", &w.key).await;
    assert_eq!(
        fr["data"],
        json!([]),
        "no price for France = no shipping there"
    );
    for q in ["", "?country=", "?country=XX"] {
        let (s, res) = options(&w, q, &w.key).await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{q}: {res}");
        assert!(res["errors"]["country"].is_array(), "{q}: {res}");
    }
    let reader = key_for(&w.api, &["catalog:read"]).await;
    assert_eq!(
        options(&w, "?country=NL", &reader).await.0,
        StatusCode::FORBIDDEN
    );
    let bob = w.api.as_new_owner("bob@example.com", "bobs").await;
    let bobs_key = key_for(&bob, &["checkout:write"]).await;
    let (s, res) = options(&w, "?country=NL", &bobs_key).await;
    assert_eq!(
        (s, &res["data"]),
        (StatusCode::OK, &json!([])),
        "never acme's methods"
    );
}

/// Honey (2 × 12.50 at 9 %) and a jar (1 × 5.00 at 21 %) shipped with `method`.
async fn mixed_order(w: &W, method: &str) -> (StatusCode, Value) {
    let high = w
        .api
        .with_base("/settings/vat-groups")
        .create(
            json!({ "name": "High", "vat_amount": "21", "country": "NL" }),
            "vat_group_id",
        )
        .await;
    let jar = w
        .api
        .with_base("/products")
        .create(
            json!({ "name": "Jar", "price": "5.00", "vat_group_id": high }),
            "product_id",
        )
        .await;
    stock(&w.api, &jar, &w.main, 5).await;
    let body = json!({
        "lines": [{ "product_id": w.honey, "quantity": 2 }, { "product_id": jar, "quantity": 1 }],
        "customer": customer(), "shipment_method_id": method,
    });
    shop(w, Method::POST, "/orders", Some(body), &w.key).await
}

#[sqlx::test]
async fn shipping_follows_the_goods_tax_in_a_legacy_book(pool: PgPool) {
    let w = world(pool).await;
    let (standard, _) = speeds(&w).await;
    let (s, res) = mixed_order(&w, &standard).await;
    assert_eq!(s, StatusCode::CREATED, "{res}");
    let o = &res["data"];
    // Goods 2500 (9 %) + 500 (21 %). Shipping 595 split by net: 496 at 9 %, 99 at 21 %.
    // 9 %: (2500 + 496) × 9 % = 269.64 → 270; 21 %: (500 + 99) × 21 % = 125.79 → 126.
    // Shipping tax per slice: 44.64 → 45, 20.79 → 21.
    assert_eq!(
        o["shipping"],
        json!({ "shipment_method_id": standard, "name": "Standard", "lead_time_hours": 24,
                "net": 595, "vat": 66, "gross": 661 })
    );
    assert_eq!(
        (&o["subtotal"], &o["vat"], &o["total"]),
        (&json!(3595), &json!(396), &json!(3991))
    );
    assert_eq!(o["tracking"], Value::Null, "no label yet");
    let id = o["id"].as_str().unwrap();
    let (s, row): (StatusCode, (Option<uuid::Uuid>, i64, i64, Value)) = (
        StatusCode::OK,
        sqlx::query_as(
            "SELECT shipment_method_id, shipping_net, shipping_vat, summary FROM orders
             WHERE id = $1::uuid",
        )
        .bind(id)
        .fetch_one(&w.api.pool)
        .await
        .unwrap(),
    );
    assert_eq!(s, StatusCode::OK);
    assert_eq!(
        row.0.map(|u| u.to_string()).as_deref(),
        Some(standard.as_str())
    );
    assert_eq!((row.1, row.2), (595, 66));
    assert_eq!(
        row.3["vats"],
        json!([{ "rate": "9", "base": 2996, "vat": 270 }, { "rate": "21", "base": 599, "vat": 126 }]),
        "rate buckets carry the shipping slices"
    );
    let (_, again) = shop(&w, Method::GET, &format!("/orders/{id}"), None, &w.key).await;
    assert_eq!(again["data"]["shipping"], o["shipping"], "get = create");
    let (s, intent) = pay(&w, id, "https://shop.example.com/thanks").await;
    assert_eq!(s, StatusCode::OK, "{intent}");
    let charged: i64 =
        sqlx::query_scalar("SELECT amount FROM order_payments WHERE order_id = $1::uuid")
            .bind(id)
            .fetch_one(&w.api.pool)
            .await
            .unwrap();
    assert_eq!(charged, 3991, "the customer pays the shipping");
}

#[sqlx::test]
async fn an_order_without_a_method_ships_free(pool: PgPool) {
    let w = world(pool).await;
    speeds(&w).await;
    let (s, res) = checkout(&w, "2").await;
    assert_eq!(s, StatusCode::CREATED, "{res}");
    assert_eq!(res["data"]["shipping"], Value::Null);
    assert_eq!(res["data"]["total"], 2725);
}

#[sqlx::test]
async fn a_method_must_be_selectable_for_the_customers_country(pool: PgPool) {
    let w = world(pool).await;
    speeds(&w).await;
    let hidden: String =
        sqlx::query_scalar("SELECT id::text FROM shipment_methods WHERE name = 'Hidden'")
            .fetch_one(&w.api.pool)
            .await
            .unwrap();
    let gone: String =
        sqlx::query_scalar("SELECT id::text FROM shipment_methods WHERE name = 'Gone'")
            .fetch_one(&w.api.pool)
            .await
            .unwrap();
    let us_only = method(
        &w.api,
        "US only",
        true,
        json!([{ "country": "US", "price": 3 }]),
    )
    .await;
    let bob = w.api.as_new_owner("bob@example.com", "bobs").await;
    let bobs = method(
        &bob,
        "Bob's",
        true,
        json!([{ "country": "NL", "price": 1 }]),
    )
    .await;
    let unknown = uuid::Uuid::now_v7().to_string();
    for m in [hidden.as_str(), &gone, &us_only, &bobs, &unknown, "nope"] {
        let mut body = order_body(&w.honey, "1");
        body["shipment_method_id"] = json!(m);
        let (s, res) = shop(&w, Method::POST, "/orders", Some(body), &w.key).await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{m}: {res}");
        assert!(res["errors"]["shipment_method_id"].is_array(), "{m}: {res}");
    }
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM orders")
        .fetch_one(&w.api.pool)
        .await
        .unwrap();
    assert_eq!(n, 0, "nothing written");
    assert_eq!(available(&w).await, "5.00", "nothing held");
}

#[sqlx::test]
async fn the_shop_sees_its_own_parcel_only(pool: PgPool) {
    let w = world(pool).await;
    let (standard, _) = speeds(&w).await;
    let mut body = order_body(&w.honey, "1");
    body["shipment_method_id"] = json!(standard);
    let (s, res) = shop(&w, Method::POST, "/orders", Some(body), &w.key).await;
    assert_eq!(s, StatusCode::CREATED, "{res}");
    let id = res["data"]["id"].as_str().unwrap().to_owned();
    let label: uuid::Uuid = sqlx::query_scalar(
        "WITH s AS (INSERT INTO shipments (workspace_id, order_id, created_by)
                    SELECT workspace_id, id, uuidv7() FROM orders WHERE id = $1::uuid
                    RETURNING workspace_id, id),
              old AS (INSERT INTO shipment_labels (workspace_id, shipment_id, provider,
                          provider_shipment_id, carrier, service, rate_minor, currency,
                          tracking_code, status, voided_at, purchased_at)
                      SELECT workspace_id, id, 'fake', 'shp_old', 'UPS', 'Ground', 780, 'EUR',
                             'OLD1', 'voided', now(), now() - interval '1 day' FROM s)
         INSERT INTO shipment_labels (workspace_id, shipment_id, provider, provider_shipment_id,
                     carrier, service, rate_minor, currency, tracking_code, public_url,
                     tracker_status, provider_updated_at)
         SELECT workspace_id, id, 'fake', 'shp_1', 'USPS', 'Priority', 940, 'EUR', 'TRK1',
                'https://track.example.com/TRK1', 'in_transit', '2026-12-09T10:00:00Z' FROM s
         RETURNING id",
    )
    .bind(&id)
    .fetch_one(&w.api.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO shipment_tracking_events (workspace_id, label_id, occurred_at, status,
                                               message, city, country)
         SELECT workspace_id, id, t, st, m, 'Denver', 'US' FROM shipment_labels,
                (VALUES ('2026-12-08T10:00:00Z'::timestamptz, 'pre_transit', 'Label created'),
                        ('2026-12-09T10:00:00Z'::timestamptz, 'in_transit', 'Departed')) v(t, st, m)
         WHERE id = $1",
    )
    .bind(label)
    .execute(&w.api.pool)
    .await
    .unwrap();
    let (s, got) = shop(&w, Method::GET, &format!("/orders/{id}"), None, &w.key).await;
    assert_eq!(s, StatusCode::OK, "{got}");
    assert_eq!(
        got["data"]["tracking"],
        json!({
            "carrier": "USPS", "service": "Priority", "tracking_code": "TRK1",
            "public_url": "https://track.example.com/TRK1", "status": "in_transit",
            "status_detail": null, "updated_at": "2026-12-09T10:00:00Z",
            "events": [
                { "occurred_at": "2026-12-09T10:00:00Z", "status": "in_transit",
                  "status_detail": null, "message": "Departed", "city": "Denver", "country": "US" },
                { "occurred_at": "2026-12-08T10:00:00Z", "status": "pre_transit",
                  "status_detail": null, "message": "Label created", "city": "Denver", "country": "US" },
            ],
        }),
        "live label only, newest scan first; never the cost or label files"
    );
    let bob = w.api.as_new_owner("bob@example.com", "bobs").await;
    let bobs_key = key_for(&bob, &["checkout:write"]).await;
    let (s, _) = shop(&w, Method::GET, &format!("/orders/{id}"), None, &bobs_key).await;
    assert_eq!(
        s,
        StatusCode::NOT_FOUND,
        "another workspace never sees the parcel"
    );
}

#[sqlx::test]
async fn a_legacy_invoice_bills_the_shipping_per_rate(pool: PgPool) {
    let w = world(pool).await;
    let (standard, _) = speeds(&w).await;
    let (s, res) = mixed_order(&w, &standard).await;
    assert_eq!(s, StatusCode::CREATED, "{res}");
    let id = res["data"]["id"].as_str().unwrap().to_owned();
    let rel = w
        .api
        .with_base("/relations")
        .create(
            json!({ "company_name": "Kim Buyer", "type": "business" }),
            "relation_id",
        )
        .await;
    // Paid and handed to the office, as the payment webhook leaves it.
    sqlx::query(
        "UPDATE orders SET status = 'open', paid_at = now(), expires_at = NULL, relation_id = $2::uuid
         WHERE id = $1::uuid",
    )
    .bind(&id)
    .bind(&rel)
    .execute(&w.api.pool)
    .await
    .unwrap();
    let (s, o) = w
        .api
        .call(Method::POST, &format!("/{id}/invoice"), None, &w.api.owner)
        .await;
    assert_eq!(s, StatusCode::OK, "{o}");
    let invoice = o["data"]["invoice_id"].as_str().unwrap().to_owned();
    let total: i64 = sqlx::query_scalar("SELECT total FROM invoices WHERE id = $1::uuid")
        .bind(&invoice)
        .fetch_one(&w.api.pool)
        .await
        .unwrap();
    assert_eq!(total, 3991, "the invoice bills what the customer paid");
    let shipping: Vec<(String, String)> = sqlx::query_as(
        "SELECT title, trim_scale(vat)::text FROM items
         WHERE invoice_id = $1::uuid AND product_id IS NULL ORDER BY position",
    )
    .bind(&invoice)
    .fetch_all(&w.api.pool)
    .await
    .unwrap();
    assert_eq!(
        shipping
            .iter()
            .map(|(t, v)| (t.as_str(), v.as_str()))
            .collect::<Vec<_>>(),
        [("Shipping: Standard", "9"), ("Shipping: Standard", "21")],
        "one shipping row per rate"
    );
}
