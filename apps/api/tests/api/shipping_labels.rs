//! Carrier labels (docs/api/shipping.md, A2): quote rates for an order's draft shipment, buy
//! the cheapest label that keeps the promise (posting the shipment), never pay postage twice,
//! void, the EasyPost settings, and workspace isolation. Provider: the in-process fake.

use crate::{
    common,
    shipments::{S, today, world},
};

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;
use verzo_360_api::{
    build_app,
    mail::Mailer,
    shipping::{Error, Provider, fake::Fake},
};

const MOVES: &str = "SELECT count(*) FROM stock_movements WHERE workspace_id = $1::uuid AND movement_type = 'decrease'";

/// A shipping-ready workspace: the shipments world on a fake provider we can script.
struct W {
    s: S,
    fake: Fake,
}

/// Honey 0.25 kg; Main in Denver; EasyPost key saved; empty box 0.1 kg; Standard promises 4
/// days in the US and 10 days to Germany.
async fn ready(pool: PgPool) -> W {
    let mut s = world(pool).await;
    let fake = Fake::default();
    let mut state = common::state(s.pool().clone(), Mailer::capture().0);
    state.shipping = Some(Provider::Fake(fake.clone()));
    s.api.app = build_app(state);
    sql(
        &s,
        "UPDATE products SET weight = 0.25 WHERE workspace_id = $1::uuid",
    )
    .await;
    sql(
        &s,
        r#"UPDATE warehouses SET location = '{"address":"1 Main St","zipcode":"80202","city":"Denver","state":"CO","country":"US"}'
           WHERE workspace_id = $1::uuid"#,
    )
    .await;
    let (st, b) = s
        .req(
            Method::POST,
            "/settings",
            Some(json!({ "integrations": { "shipping": {
                "easypost": { "api_key": "EZTK_test" },
                "default_parcel": { "weight": "0.1" } } } })),
            None,
        )
        .await;
    assert_eq!(st, StatusCode::OK, "{b}");
    W { s, fake }
}

async fn sql(s: &S, q: &str) {
    sqlx::query(sqlx::AssertSqlSafe(q.to_owned()))
        .bind(s.ws())
        .execute(s.pool())
        .await
        .unwrap();
}

impl W {
    /// An open order of `q` Honey to `country`, Standard method, 9.00 shipping paid, in USD.
    async fn order(&self, q: &str, country: &str) -> (String, String) {
        let (o, line) = self.s.open_order(q).await;
        sqlx::query(
            r#"WITH m AS (
                 INSERT INTO shipment_methods (workspace_id, name, carrier, max_weight, countries)
                 VALUES ($1::uuid, 'Standard', 'any', 1000,
                         '[{"name":"Standard","country":"US","price":"9.00","lead_time_hours":96},
                           {"name":"Standard","country":"DE","price":"9.00","lead_time_hours":240}]')
                 RETURNING id)
               UPDATE orders SET shipment_method_id = (SELECT id FROM m), shipping_net = 900,
                      customer = jsonb_build_object('name', 'Ann Lee', 'email', 'ann@example.com',
                        'shipping_address', jsonb_build_object('line1', '5 Oak Ave',
                          'postal_code', '10115', 'city', 'Springfield', 'country', $3::text))
               WHERE workspace_id = $1::uuid AND id = $2::uuid"#,
        )
        .bind(self.s.ws())
        .bind(&o)
        .bind(country)
        .execute(self.s.pool())
        .await
        .unwrap();
        sqlx::query(
            "UPDATE currencies SET asset_type = 'USD' WHERE workspace_id = $1::uuid
               AND id = (SELECT currency_id FROM orders WHERE id = $2::uuid)",
        )
        .bind(self.s.ws())
        .bind(&o)
        .execute(self.s.pool())
        .await
        .unwrap();
        (o, line)
    }

    async fn quote(&self, order: &str, body: Value) -> (StatusCode, Value) {
        self.s
            .post(&format!("/orders/{order}/shipping/quote"), body)
            .await
    }

    async fn quoted(&self, order: &str) -> Value {
        let (st, q) = self.quote(order, json!({})).await;
        assert_eq!(st, StatusCode::OK, "{q}");
        q["data"].clone()
    }

    fn buy_body(q: &Value, rate: Option<&Value>) -> Value {
        json!({ "client_ref": Uuid::now_v7(), "expected_version": q["shipment_version"],
                "payload": { "quote_rate_id": rate, "accounting_date": today(),
                             "review_fingerprint": q["post_review"]["review_fingerprint"] } })
    }

    async fn buy(&self, order: &str, q: &Value, body: &Value, key: &str) -> (StatusCode, Value) {
        let id = q["shipment_id"].as_str().unwrap();
        self.s
            .req(
                Method::POST,
                &format!("/orders/{order}/shipments/{id}/label"),
                Some(body.clone()),
                Some(key),
            )
            .await
    }

    async fn void(&self, order: &str, sh: &Value) -> (StatusCode, Value) {
        let id = sh["id"].as_str().unwrap();
        self.s
            .post(
                &format!("/orders/{order}/shipments/{id}/label/void"),
                json!({ "client_ref": Uuid::now_v7(), "expected_version": sh["version"],
                        "payload": { "reason": "wrong box" } }),
            )
            .await
    }

    async fn labels(&self) -> i64 {
        self.s
            .count("SELECT count(*) FROM shipment_labels WHERE workspace_id = $1::uuid")
            .await
    }
}

fn message(b: &Value) -> String {
    b.to_string()
}

// --- quote ---------------------------------------------------------------------------------

#[sqlx::test]
async fn quote_recommends_the_cheapest_rate_that_keeps_the_promise(pool: PgPool) {
    let w = ready(pool).await;
    let (o, _) = w.order("2", "US").await;

    let q = w.quoted(&o).await;

    let rates = q["rates"].as_array().unwrap();
    let minor: Vec<i64> = rates
        .iter()
        .map(|r| r["rate_minor"].as_i64().unwrap())
        .collect();
    assert_eq!(minor, [520, 780, 940, 1410], "cheapest first, cents in SQL");
    // USPS Ground (5 d) misses the 4-day promise: UPS Ground (4 d) is the pick.
    assert_eq!(rates[0]["eligible"], false);
    assert_eq!(rates[1]["eligible"], true);
    assert_eq!(q["recommended_rate_id"], rates[1]["id"]);
    assert_eq!(q["charged_net"], 900);
    assert_eq!(q["margin_minor"], 120);
    assert_eq!(q["address"]["ok"], true);
    assert_eq!(q["post_review"]["lines"][0]["quantity"], "2");
    // 2 × 0.25 kg + 0.1 kg box = 0.6 kg = 21.16 oz.
    let (parcel, customs) = w.fake.last_rated().unwrap();
    assert_eq!(parcel.weight_oz, "21.2");
    assert!(customs.is_none(), "no customs inside the US");
}

#[sqlx::test]
async fn a_second_quote_reuses_the_draft_and_replaces_its_rates(pool: PgPool) {
    let w = ready(pool).await;
    let (o, _) = w.order("2", "US").await;

    let a = w.quoted(&o).await;
    let b = w.quoted(&o).await;

    assert_eq!(a["shipment_id"], b["shipment_id"]);
    let n =
        w.s.count("SELECT count(*) FROM shipment_quotes WHERE workspace_id = $1::uuid")
            .await;
    assert_eq!(n, 4);
    assert_eq!(
        w.s.count("SELECT count(*) FROM shipments WHERE workspace_id = $1::uuid")
            .await,
        1
    );
}

#[sqlx::test]
async fn quote_names_what_is_missing(pool: PgPool) {
    let w = ready(pool).await;
    let (o, _) = w.order("2", "US").await;

    sql(
        &w.s,
        "UPDATE products SET weight = NULL WHERE workspace_id = $1::uuid",
    )
    .await;
    let (st, b) = w.quote(&o, json!({})).await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert!(message(&b).contains("Add a weight to Honey"), "{b}");

    sql(
        &w.s,
        "UPDATE products SET weight = 0.25 WHERE workspace_id = $1::uuid",
    )
    .await;
    sql(
        &w.s,
        "UPDATE orders SET customer = customer - 'shipping_address' WHERE workspace_id = $1::uuid",
    )
    .await;
    let (st, b) = w.quote(&o, json!({})).await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert!(message(&b).contains("shipping address"), "{b}");

    let (o2, _) = w.order("1", "US").await;
    sql(
        &w.s,
        "UPDATE warehouses SET location = NULL WHERE workspace_id = $1::uuid",
    )
    .await;
    let (st, b) = w.quote(&o2, json!({})).await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert!(message(&b).contains("ship-from"), "{b}");
}

/// Office order: no web snapshot, customer is relation `addresses` (same world as [`W::order`]).
async fn office(w: &W, addresses: Value) -> String {
    let (o, _) = w.order("1", "US").await;
    let rel = w
        .s
        .api
        .with_base("/relations")
        .create(
            json!({ "type": "business", "company_name": "Lodge Co", "email": "desk@lodge.example",
                    "addresses": addresses,
                    "contact": { "first_name": "Bo", "last_name": "Kim" } }),
            "relation_id",
        )
        .await;
    sqlx::query(
        "UPDATE orders SET customer = NULL, relation_id = $3::uuid
         WHERE workspace_id = $1::uuid AND id = $2::uuid",
    )
    .bind(w.s.ws())
    .bind(&o)
    .bind(&rel)
    .execute(w.s.pool())
    .await
    .unwrap();
    o
}

#[sqlx::test]
async fn an_office_order_ships_to_its_relations_shipping_address(pool: PgPool) {
    let w = ready(pool).await;
    // First address abroad (would need customs facts); the shipping one is in the US.
    let o = office(
        &w,
        json!([
            { "address": "Hauptstr", "house_number": "1", "zipcode": "10115", "city": "Berlin",
              "country": "DE", "type": "billing" },
            { "address": "Pine Rd", "house_number": "7", "zipcode": "80301", "city": "Boulder",
              "state": "CO", "country": "US", "type": "shipping" }
        ]),
    )
    .await;

    let q = w.quoted(&o).await;

    assert_eq!(q["address"]["ok"], true);
    let (_, customs) = w.fake.last_rated().unwrap();
    assert!(
        customs.is_none(),
        "shipped inside the US: the shipping address won"
    );
}

#[sqlx::test]
async fn a_relation_without_an_address_keeps_the_readable_422(pool: PgPool) {
    let w = ready(pool).await;
    let o = office(&w, json!([])).await;

    let (st, b) = w.quote(&o, json!({})).await;

    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert!(message(&b).contains("no complete shipping address"), "{b}");
}

#[sqlx::test]
async fn another_workspaces_relation_is_never_the_ship_to(pool: PgPool) {
    let w = ready(pool).await;
    let o = office(&w, json!([])).await;
    let eve = w.s.api.as_new_owner("eve@example.com", "evil").await;
    let theirs: String = sqlx::query_scalar(
        r#"INSERT INTO relations (workspace_id, relation_type_id, company_name, addresses)
           SELECT $1::uuid, id, 'Eve Co', '[{"address":"Elm","house_number":"2","zipcode":"80202",
                  "city":"Denver","country":"US","main_address":true}]'
           FROM custom_types WHERE workspace_id = $1::uuid AND domain = 'relation' LIMIT 1
           RETURNING id::text"#,
    )
    .bind(&eve.ws)
    .fetch_one(w.s.pool())
    .await
    .unwrap();

    // The tenant FK refuses the link, and the quote never borrows eve's address.
    let link = sqlx::query("UPDATE orders SET relation_id = $2::uuid WHERE id = $1::uuid")
        .bind(&o)
        .bind(&theirs)
        .execute(w.s.pool())
        .await;
    assert!(link.is_err(), "cross-workspace relation link refused");
    let (st, b) = w.quote(&o, json!({})).await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
}

#[sqlx::test]
async fn abroad_needs_customs_facts_and_sends_them(pool: PgPool) {
    let w = ready(pool).await;
    let (o, _) = w.order("2", "DE").await;

    let (st, b) = w.quote(&o, json!({})).await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert!(message(&b).contains("HS code"), "{b}");

    sql(
        &w.s,
        "UPDATE products SET hs_code = '0409.00', country_of_origin = 'Tanzania'
         WHERE workspace_id = $1::uuid",
    )
    .await;
    let q = w.quoted(&o).await;

    let (_, customs) = w.fake.last_rated().unwrap();
    let items = customs.expect("customs abroad").items;
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].description, "Honey");
    assert_eq!(items[0].quantity, 2);
    assert_eq!(items[0].value, "25.00", "2 × 12.50 net, in SQL");
    assert_eq!(items[0].currency, "USD");
    assert_eq!(items[0].weight_oz, "17.6");
    assert_eq!(items[0].hs_tariff_number, "0409.00");
    assert_eq!(items[0].origin_country, "TZ");
    // 10-day promise to Germany: USPS First Class Intl (10 d, 18.50) is the pick.
    let pick = q["rates"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == q["recommended_rate_id"])
        .unwrap();
    assert_eq!(pick["rate_minor"], 1850);
}

#[sqlx::test]
async fn no_key_and_a_refused_key_are_readable_422s(pool: PgPool) {
    let w = ready(pool).await;
    let (o, _) = w.order("1", "US").await;
    sql(
        &w.s,
        "DELETE FROM workspace_credentials WHERE workspace_id = $1::uuid",
    )
    .await;
    let (st, b) = w.quote(&o, json!({})).await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert!(message(&b).contains("Connect EasyPost"), "{b}");

    let (st, b) =
        w.s.req(
            Method::POST,
            "/settings",
            Some(json!({ "integrations": { "shipping": { "easypost": {
                "api_key": verzo_360_api::shipping::fake::BAD_KEY } } } })),
            None,
        )
        .await;
    assert_eq!(st, StatusCode::OK, "{b}");
    let (st, b) = w.quote(&o, json!({})).await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert!(message(&b).contains("Invalid API key."), "{b}");
}

// --- buy -----------------------------------------------------------------------------------

#[sqlx::test]
async fn buy_stores_the_label_and_posts_the_shipment(pool: PgPool) {
    let w = ready(pool).await;
    let (o, _) = w.order("2", "US").await;
    sql(
        &w.s,
        "INSERT INTO webhook_endpoints (workspace_id, url, events, secret_sealed, secret_key_id)
         VALUES ($1::uuid, 'https://a.io/h', '{shipment.label_purchased}', '\\x00', 'k')",
    )
    .await;
    let q = w.quoted(&o).await;

    let (st, b) = w.buy(&o, &q, &W::buy_body(&q, None), "k1").await;

    assert_eq!(st, StatusCode::OK, "{b}");
    let sh = &b["data"];
    assert_eq!(sh["state"], "posted");
    assert_eq!(sh["label"]["status"], "purchased");
    assert_eq!(sh["label"]["carrier"], "UPS");
    assert_eq!(sh["label"]["rate_minor"], 780);
    assert!(
        sh["label"]["tracking_code"]
            .as_str()
            .unwrap()
            .starts_with("FAKE")
    );
    assert!(sh["label"]["label_pdf_file_id"].is_string());
    assert!(sh["label"]["label_zpl_file_id"].is_string());
    assert_eq!(sh["tracking"]["status"], "unknown");
    assert!(
        !sh["allowed_actions"]
            .as_array()
            .unwrap()
            .contains(&json!("buy_label"))
    );
    assert!(
        sh["allowed_actions"]
            .as_array()
            .unwrap()
            .contains(&json!("void_label"))
    );
    assert_eq!(w.fake.charged(), 1);
    assert_eq!(w.s.count(MOVES).await, 1, "stock out once");
    let events =
        w.s.count(
            "SELECT count(*) FROM webhook_events WHERE workspace_id = $1::uuid
               AND type = 'shipment.label_purchased'",
        )
        .await;
    assert_eq!(events, 1);
    // The order's shipments list carries the label too.
    let (_, got) =
        w.s.req(
            Method::GET,
            &format!("/orders/{o}/shipments/{}", sh["id"].as_str().unwrap()),
            None,
            None,
        )
        .await;
    assert_eq!(got["data"]["label"]["id"], sh["label"]["id"]);
}

#[sqlx::test]
async fn a_lost_buy_reply_is_read_back_never_bought_twice(pool: PgPool) {
    let w = ready(pool).await;
    let (o, _) = w.order("1", "US").await;
    let q = w.quoted(&o).await;
    w.fake.lose_next_buy_reply();

    let (st, b) = w.buy(&o, &q, &W::buy_body(&q, None), "k1").await;

    assert_eq!(st, StatusCode::OK, "{b}");
    assert_eq!(b["data"]["label"]["status"], "purchased");
    assert_eq!(w.fake.charged(), 1);
}

#[sqlx::test]
async fn no_postage_after_a_failed_buy_is_409_then_buy_again_buys_once(pool: PgPool) {
    let w = ready(pool).await;
    let (o, _) = w.order("1", "US").await;
    let q = w.quoted(&o).await;
    w.fake.fail_next(Error::Unavailable {
        message: "timeout".into(),
        retry_after: None,
    });

    let (st, b) = w.buy(&o, &q, &W::buy_body(&q, None), "k1").await;
    assert_eq!(st, StatusCode::CONFLICT, "{b}");
    assert_eq!(b["code"], "check_done_no_postage");
    assert_eq!(w.fake.charged(), 0);
    assert_eq!(w.labels().await, 0);
    assert_eq!(w.s.count(MOVES).await, 0);

    let (st, b) = w.buy(&o, &q, &W::buy_body(&q, None), "k2").await;
    assert_eq!(st, StatusCode::OK, "{b}");
    assert_eq!(w.fake.charged(), 1);
    assert_eq!(w.labels().await, 1);
}

#[sqlx::test]
async fn a_replay_or_a_second_buy_never_pays_twice(pool: PgPool) {
    let w = ready(pool).await;
    let (o, _) = w.order("1", "US").await;
    let q = w.quoted(&o).await;
    let body = W::buy_body(&q, None);

    let (a, first) = w.buy(&o, &q, &body, "k1").await;
    let (b, again) = w.buy(&o, &q, &body, "k1").await;
    assert_eq!((a, b), (StatusCode::OK, StatusCode::OK));
    assert_eq!(first, again);

    // The quote's version is gone: a fresh buy is stale, never a second label.
    let (st, res) = w.buy(&o, &q, &W::buy_body(&q, None), "k2").await;
    assert_eq!(st, StatusCode::CONFLICT, "{res}");
    assert_eq!(w.fake.charged(), 1);
    assert_eq!(w.labels().await, 1);
}

#[sqlx::test]
async fn buy_takes_the_chosen_rate_and_refuses_an_expired_quote(pool: PgPool) {
    let w = ready(pool).await;
    let (o, _) = w.order("1", "US").await;
    let q = w.quoted(&o).await;
    let express = &q["rates"][3];

    sql(
        &w.s,
        "UPDATE shipment_quotes SET expires_at = now() - interval '1 minute'
         WHERE workspace_id = $1::uuid",
    )
    .await;
    let (st, b) = w
        .buy(&o, &q, &W::buy_body(&q, Some(&express["id"])), "k1")
        .await;
    assert_eq!(st, StatusCode::CONFLICT, "{b}");
    assert_eq!(w.fake.charged(), 0);

    let q = w.quoted(&o).await;
    let express = &q["rates"][3];
    let (st, b) = w
        .buy(&o, &q, &W::buy_body(&q, Some(&express["id"])), "k2")
        .await;
    assert_eq!(st, StatusCode::OK, "{b}");
    assert_eq!(b["data"]["label"]["carrier"], "FedEx");
}

// --- void ----------------------------------------------------------------------------------

#[sqlx::test]
async fn void_refunds_the_postage_once(pool: PgPool) {
    let w = ready(pool).await;
    let (o, _) = w.order("1", "US").await;
    let q = w.quoted(&o).await;
    let (_, b) = w.buy(&o, &q, &W::buy_body(&q, None), "k1").await;
    let sh = b["data"].clone();

    let (st, v) = w.void(&o, &sh).await;
    assert_eq!(st, StatusCode::OK, "{v}");
    assert_eq!(v["data"]["label"]["status"], "voided");
    assert_eq!(w.fake.voided().len(), 1);

    let (st, again) = w.void(&o, &v["data"]).await;
    assert_eq!(st, StatusCode::NOT_FOUND, "{again}");
    assert_eq!(w.fake.voided().len(), 1);
}

#[sqlx::test]
async fn a_draft_with_a_live_label_cancels_only_after_the_void(pool: PgPool) {
    let w = ready(pool).await;
    let (o, _) = w.order("1", "US").await;
    let q = w.quoted(&o).await;
    let id = q["shipment_id"].as_str().unwrap();
    // A label recorded before its post failed (stale order): the draft keeps it.
    sql(
        &w.s,
        "INSERT INTO shipment_labels (workspace_id, shipment_id, provider, provider_shipment_id,
                                      carrier, service, rate_minor, currency)
         SELECT workspace_id, shipment_id, 'fake', provider_shipment_id, 'UPS', 'Ground', 780, 'USD'
         FROM shipment_quotes WHERE workspace_id = $1::uuid LIMIT 1",
    )
    .await;
    let cancel = json!({ "client_ref": Uuid::now_v7(), "expected_version": q["shipment_version"],
                         "payload": { "reason": "x" } });
    let (st, b) =
        w.s.post(&format!("/orders/{o}/shipments/{id}/cancel"), cancel)
            .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert!(message(&b).contains("Void the label first."), "{b}");
}

// --- settings ------------------------------------------------------------------------------

#[sqlx::test]
async fn the_easypost_key_is_sealed_masked_and_queues_the_webhook_check(pool: PgPool) {
    let w = ready(pool).await;

    let (_, got) = w.s.req(Method::GET, "/settings", None, None).await;
    let shipping = &got["data"]["integrations"]["shipping"];
    assert_eq!(shipping["easypost"]["api_key"], "********");
    assert_eq!(shipping["easypost"]["webhook_secret"], Value::Null);
    assert_eq!(shipping["rule"], "cheapest");
    let jobs = "SELECT count(*) FROM jobs WHERE workspace_id = $1::uuid AND kind = 'shipping_webhook_health'";
    assert_eq!(w.s.count(jobs).await, 1);
    let stored =
        w.s.count(
            "SELECT count(*) FROM settings WHERE workspace_id = $1::uuid
               AND data::text LIKE '%EZTK_test%'",
        )
        .await;
    assert_eq!(stored, 0, "the row never holds the key");

    // Saving other fields with the mask keeps the key and queues nothing more.
    let (st, b) =
        w.s.req(
            Method::POST,
            "/settings",
            Some(json!({ "integrations": { "shipping": { "rule": "fastest",
                "easypost": { "api_key": "********" } } } })),
            None,
        )
        .await;
    assert_eq!(st, StatusCode::OK, "{b}");
    assert_eq!(w.s.count(jobs).await, 1);

    let (st, b) =
        w.s.req(
            Method::POST,
            "/settings",
            Some(json!({ "integrations": { "shipping": { "rule": "slowest",
                "ship_from_warehouse_id": Uuid::now_v7() } } })),
            None,
        )
        .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
    assert!(b["errors"]["integrations.shipping.rule"].is_array(), "{b}");
}

// --- isolation -----------------------------------------------------------------------------

#[sqlx::test]
async fn another_workspace_cannot_quote_buy_or_void(pool: PgPool) {
    let w = ready(pool).await;
    let (o, _) = w.order("1", "US").await;
    let q = w.quoted(&o).await;
    let id = q["shipment_id"].as_str().unwrap();
    let eve = w.s.api.as_new_owner("eve@example.com", "evil").await;
    let action = json!({ "client_ref": Uuid::now_v7(), "expected_version": 1,
                         "payload": { "reason": "x" } });
    for (p, body) in [
        (format!("/orders/{o}/shipping/quote"), json!({})),
        (
            format!("/orders/{o}/shipments/{id}/label"),
            W::buy_body(&q, None),
        ),
        (format!("/orders/{o}/shipments/{id}/label/void"), action),
    ] {
        let key = Uuid::now_v7().to_string();
        let (st, _) =
            w.s.req_as(
                Method::POST,
                &p,
                Some(body),
                Some(&key),
                &eve.owner,
                &eve.ws,
            )
            .await;
        assert_eq!(st, StatusCode::NOT_FOUND, "{p}");
    }
    assert_eq!(w.fake.charged(), 0);
}
