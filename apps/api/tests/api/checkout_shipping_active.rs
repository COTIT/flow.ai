//! Web checkout shipping in an active book: each share of the fee is taxed by the verified
//! profile of the product line it follows (`sale_tax_lines` with that product), never by a
//! product-less lookup.

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    common::{send, tax::profile},
    till_sales::{W, activate_with_stock, world},
};

/// Honey and wax each in a category of its own, each covered by one verified profile (9 % and
/// 21 %), so a product-less line would find no profile at all.
async fn per_category_profiles(w: &W) {
    let pool = &w.api.pool;
    sqlx::query(
        "UPDATE tax_profiles SET superseded_by_id = id
         WHERE workspace_id = $1::uuid AND superseded_by_id IS NULL",
    )
    .bind(&w.api.ws)
    .execute(pool)
    .await
    .unwrap();
    for (product, rate) in [(&w.honey, "9"), (&w.wax, "21")] {
        let cat: Uuid = sqlx::query_scalar(
            "WITH c AS (INSERT INTO product_categories (workspace_id, name)
                        VALUES ($1::uuid, $3) RETURNING id)
             UPDATE products p SET category_id = c.id FROM c
             WHERE p.workspace_id = $1::uuid AND p.id = $2::uuid RETURNING c.id",
        )
        .bind(&w.api.ws)
        .bind(product)
        .bind(format!("Cat {rate}"))
        .fetch_one(pool)
        .await
        .unwrap();
        profile(pool, &w.api.ws, &[cat], &[("VAT", rate)]).await;
    }
}

async fn checkout_key(w: &W) -> String {
    let (s, res) = w
        .api
        .with_base("/app-keys")
        .call(
            Method::POST,
            "",
            Some(json!({ "name": "Web", "kind": "shop", "scopes": ["checkout:write"] })),
            &w.api.owner,
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{res}");
    res["data"]["key"].as_str().unwrap().to_owned()
}

async fn standard(w: &W) -> String {
    w.api
        .with_base("/shipment-methods")
        .create(
            json!({ "name": "Standard", "carrier": "EasyPost", "shipping_costs": 0,
                    "min_weight": 0, "max_weight": 1000, "can_be_selected": true,
                    "countries": [{ "country": "NL", "price": "5.95", "lead_time_hours": 24 }] }),
            "shipment_method_id",
        )
        .await
}

async fn place(w: &W, key: &str, method: &str) -> (StatusCode, Value) {
    let body = json!({
        "lines": [{ "product_id": w.honey, "quantity": 2 }, { "product_id": w.wax, "quantity": 1 }],
        "customer": { "email": "kim@example.com", "name": "Kim",
                      "shipping_address": { "city": "Ilundo", "country": "NL" } },
        "shipment_method_id": method,
    });
    send(
        &w.api.app,
        Method::POST,
        "/v1/storefront/orders",
        Some(body),
        Some(key),
    )
    .await
}

#[sqlx::test]
async fn shipping_shares_take_their_products_profile(pool: PgPool) {
    let w = world(pool).await;
    activate_with_stock(&w).await;
    per_category_profiles(&w).await;
    let key = checkout_key(&w).await;
    let method = standard(&w).await;
    let (s, res) = place(&w, &key, &method).await;
    assert_eq!(s, StatusCode::CREATED, "{res}");
    // Goods 2500 (honey, 9 %) + 300 (wax, 21 %). Shipping 595 split by net: 531 and 64.
    // Tax per line: 225, 63, 531 × 9 % = 47.79 → 48, 64 × 21 % = 13.44 → 13.
    let o = &res["data"];
    assert_eq!(
        (&o["shipping"]["net"], &o["shipping"]["vat"]),
        (&json!(595), &json!(61))
    );
    assert_eq!(
        (&o["subtotal"], &o["vat"], &o["total"]),
        (&json!(3395), &json!(349), &json!(3744))
    );
    let (net, vat, components): (i64, i64, Value) = sqlx::query_as(
        "SELECT shipping_net, shipping_vat, summary->'shipping'->'components' FROM orders
         WHERE id = $1::uuid",
    )
    .bind(o["id"].as_str().unwrap())
    .fetch_one(&w.api.pool)
    .await
    .unwrap();
    assert_eq!((net, vat), (595, 61));
    let taxes: Vec<i64> = components
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|share| {
            share
                .as_array()
                .unwrap()
                .iter()
                .map(|c| c["tax"].as_i64().unwrap())
        })
        .collect();
    assert_eq!(
        taxes,
        [48, 13],
        "one component set per share, kept for the books"
    );
}

#[sqlx::test]
async fn an_uncovered_product_refuses_the_checkout_as_before(pool: PgPool) {
    let w = world(pool).await;
    activate_with_stock(&w).await;
    per_category_profiles(&w).await;
    sqlx::query(
        "UPDATE tax_profiles SET superseded_by_id = id
         WHERE workspace_id = $1::uuid AND superseded_by_id IS NULL AND 'Cat 21' = (SELECT name FROM product_categories
                                                       WHERE id = ANY(product_category_ids))",
    )
    .bind(&w.api.ws)
    .execute(&w.api.pool)
    .await
    .unwrap();
    let key = checkout_key(&w).await;
    let method = standard(&w).await;
    let (s, res) = place(&w, &key, &method).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{res}");
    assert_eq!(res["code"], "unsupported_active_erp_operation", "{res}");
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM orders")
        .fetch_one(&w.api.pool)
        .await
        .unwrap();
    assert_eq!(n, 0);
}
