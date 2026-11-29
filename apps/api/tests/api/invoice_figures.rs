//! Invoice line display figures (detail `items`, public page `items`) and the PDF column
//! values, computed in SQL (`invoice_item_figures`), and the credit refund unit price
//! (`money_refund_unit`). Expected strings were pinned on the former Rust arithmetic.

use crate::common;

use axum::http::{Method, StatusCode};
use common::invoicing::*;
use rust_decimal::Decimal;
use serde_json::{Map, Value, json};
use sqlx::PgPool;

/// Money fields of a line resource.
const FIGURES: &[&str] = &[
    "price_incl",
    "price_incl_vat",
    "total_each_price_incl",
    "marge",
    "marge_percentage",
    "marge_total",
    "subtotal",
    "total",
    "total_incl",
    "vat_amount",
    "discount_amount",
    "discount_amount_incl",
    "purchase_price",
    "purchase_price_total",
    "purchase_price_incl",
];

fn figures(items: &Value) -> Vec<Value> {
    items
        .as_array()
        .unwrap()
        .iter()
        .map(|l| {
            Value::Object(
                FIGURES
                    .iter()
                    .filter_map(|k| l.get(*k).map(|v| ((*k).to_owned(), v.clone())))
                    .collect::<Map<_, _>>(),
            )
        })
        .collect()
}

/// Awkward lines: half-cent ties, an 8-decimal discount, a line purchase price, the product's
/// purchase price as fallback, a negative price and a zero line.
async fn awkward(f: &F) -> String {
    draft(
        f,
        json!([
            { "title": "Honey", "quantity": 3, "price": "30.4733", "vat": "21",
              "productDiscount": "12.5", "purchase_price": "11.115" },
            { "title": "Chair", "product_id": f.product, "quantity": "2.5", "price": "10.005",
              "vat": "9" },
            { "title": "Jar", "quantity": "7.5", "price": "0.3333", "vat": "21",
              "productDiscount": "33.33333333", "purchase_price": "0.1" },
            { "title": "Refund", "quantity": 1, "price": "-4.35", "vat": "21",
              "purchase_price": "-1" },
            { "title": "Free", "quantity": 0, "price": "0", "vat": "0" },
        ]),
        false,
    )
    .await
}

#[sqlx::test]
async fn line_figures_print_as_before(pool: PgPool) {
    let f = setup(pool).await;
    let id = awkward(&f).await;
    let inv = f.api.get(&id).await;
    let got = Value::Array(figures(&inv["items"]));
    assert_eq!(
        got,
        json!([
            {
                "discount_amount": "11.43",
                "discount_amount_incl": "13.83",
                "marge": "15.55",
                "marge_percentage": "58.31",
                "marge_total": "46.65",
                "price_incl": "36.8727",
                "price_incl_vat": "36.87",
                "purchase_price": "11.12",
                "purchase_price_incl": "13.45",
                "purchase_price_total": "33.35",
                "subtotal": "91.42",
                "total": "79.99",
                "total_each_price_incl": "32.2636",
                "total_incl": "96.79",
                "vat_amount": "16.7984"
            },
            {
                "discount_amount": "0.00",
                "discount_amount_incl": "0.00",
                "marge": "6.01",
                "marge_percentage": "60.02",
                "marge_total": "15.01",
                "price_incl": "10.9055",
                "price_incl_vat": "10.91",
                "purchase_price": "4",
                "purchase_price_incl": "4.36",
                "purchase_price_total": "10",
                "subtotal": "25.01",
                "total": "25.01",
                "total_each_price_incl": "10.9055",
                "total_incl": "27.26",
                "vat_amount": "2.2511"
            },
            {
                "discount_amount": "0.83",
                "discount_amount_incl": "1.01",
                "marge": "0.12",
                "marge_percentage": "55",
                "marge_total": "0.92",
                "price_incl": "0.4033",
                "price_incl_vat": "0.4",
                "purchase_price": "0.1",
                "purchase_price_incl": "0.12",
                "purchase_price_total": "0.75",
                "subtotal": "2.5",
                "total": "1.67",
                "total_each_price_incl": "0.2689",
                "total_incl": "2.02",
                "vat_amount": "0.35"
            },
            {
                "discount_amount": "0.00",
                "discount_amount_incl": "0.00",
                "marge": "0.00",
                "marge_percentage": null,
                "marge_total": "0.00",
                "price_incl": "-5.2635",
                "price_incl_vat": "-5.26",
                "purchase_price": "0.00",
                "purchase_price_incl": "0.00",
                "purchase_price_total": "0.00",
                "subtotal": "-4.35",
                "total": "-4.35",
                "total_each_price_incl": "-5.2635",
                "total_incl": "-5.26",
                "vat_amount": "-0.9135"
            },
            {
                "discount_amount": "0.00",
                "discount_amount_incl": "0.00",
                "marge": "0.00",
                "marge_percentage": null,
                "marge_total": "0.00",
                "price_incl": "0.00",
                "price_incl_vat": "0.00",
                "purchase_price": "0.00",
                "purchase_price_incl": "0.00",
                "purchase_price_total": "0.00",
                "subtotal": "0.00",
                "total": "0.00",
                "total_each_price_incl": "0.00",
                "total_incl": "0.00",
                "vat_amount": "0.00"
            }
        ]),
        "{got:#}"
    );

    // The public page shows the same figures, without purchase prices or margins.
    assert_eq!(send(&f, &id, message(&f, "manual")).await, ok());
    let token = f.api.get(&id).await["payment_hash"]
        .as_str()
        .unwrap()
        .to_owned();
    let (status, public) = common::send(
        &f.api.app,
        Method::GET,
        &format!("/v1/invoices/fetch-from-hashed/{token}"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{public}");
    let got = Value::Array(figures(&public["data"]["items"]));
    assert_eq!(
        got,
        json!([
            {
                "discount_amount": "11.43",
                "discount_amount_incl": "13.83",
                "price_incl": "36.8727",
                "price_incl_vat": "36.87",
                "subtotal": "91.42",
                "total": "79.99",
                "total_incl": "96.79"
            },
            {
                "discount_amount": "0.00",
                "discount_amount_incl": "0.00",
                "price_incl": "10.9055",
                "price_incl_vat": "10.91",
                "subtotal": "25.01",
                "total": "25.01",
                "total_incl": "27.26"
            },
            {
                "discount_amount": "0.83",
                "discount_amount_incl": "1.01",
                "price_incl": "0.4033",
                "price_incl_vat": "0.4",
                "subtotal": "2.5",
                "total": "1.67",
                "total_incl": "2.02"
            },
            {
                "discount_amount": "0.00",
                "discount_amount_incl": "0.00",
                "price_incl": "-5.2635",
                "price_incl_vat": "-5.26",
                "subtotal": "-4.35",
                "total": "-4.35",
                "total_incl": "-5.26"
            },
            {
                "discount_amount": "0.00",
                "discount_amount_incl": "0.00",
                "price_incl": "0.00",
                "price_incl_vat": "0.00",
                "subtotal": "0.00",
                "total": "0.00",
                "total_incl": "0.00"
            }
        ]),
        "{got:#}"
    );
}

/// Figures of one line straight from `invoice_item_figures`.
async fn sql_line(
    pool: &PgPool,
    q: &str,
    p: &str,
    v: &str,
    d: &str,
    pp: &str,
    product_pp: Option<&str>,
) -> Vec<Option<String>> {
    let num = |s: &str| s.parse::<Decimal>().unwrap();
    let row: Vec<Option<Decimal>> = sqlx::query_scalar(
        "SELECT ARRAY[sum, total_incl, price_incl, purchase_each, marge_each, marge_percentage]
         FROM invoice_item_figures(ARRAY[$1::numeric], ARRAY[$2::numeric], ARRAY[$3::numeric],
                                   ARRAY[$4::numeric], ARRAY[$5::numeric], ARRAY[$6::numeric],
                                   ARRAY[NULL::numeric])",
    )
    .bind(num(q))
    .bind(num(p))
    .bind(num(v))
    .bind(num(d))
    .bind(num(pp))
    .bind(product_pp.map(num))
    .fetch_one(pool)
    .await
    .unwrap();
    row.iter()
        .map(|d| d.map(|d| d.normalize().to_string()))
        .collect()
}

#[sqlx::test]
async fn sql_figures_are_exact_and_print_zero_past_decimal_range(pool: PgPool) {
    let s = |v: &str| Some(v.to_owned());
    // 3 × 30.4733 = 91.4199; −12.5% incl 21% = 96.790819125; single 26.6641375 − 11.115 = 15.5491375 (58.31…%).
    assert_eq!(
        sql_line(&pool, "3", "30.4733", "21", "12.5", "11.115", None).await,
        [
            s("91.4199"),
            s("96.790819125"),
            s("36.872693"),
            s("11.115"),
            s("15.5491375"),
            s("58.31479641897286195737626991"),
        ]
        .map(|v| v.map(|v| v.parse::<Decimal>().unwrap().normalize().to_string()))
    );
    // No line purchase price: the product's; no purchase at all: no margin %.
    let fallback = sql_line(&pool, "1", "10", "0", "0", "0", Some("4")).await;
    assert_eq!((fallback[3].clone(), fallback[4].clone()), (s("4"), s("6")));
    let none = sql_line(&pool, "1", "10", "0", "0", "0", None).await;
    assert_eq!((none[4].clone(), none[5].clone()), (s("0"), None));
    // 1e14 × 1e16 leaves rust_decimal's range: that figure prints 0, the price stays.
    let big = sql_line(
        &pool,
        "99999999999999",
        "9999999999999999",
        "21",
        "0",
        "0",
        None,
    )
    .await;
    assert_eq!((big[0].clone(), big[1].clone()), (s("0"), s("0")));
    assert_eq!(big[2], s("12099999999999998.79"));
}

#[sqlx::test]
async fn refund_unit_price_is_exact_at_eight_decimals(pool: PgPool) {
    let unit = |ret: &str, vat: &str, q: &str| {
        let pool = pool.clone();
        let (ret, vat, q) = (ret.to_owned(), vat.to_owned(), q.to_owned());
        async move {
            sqlx::query_scalar::<_, Option<Decimal>>(
                "SELECT money_refund_unit($1::numeric, $2::numeric, $3::numeric)",
            )
            .bind(ret.parse::<Decimal>().unwrap())
            .bind(vat.parse::<Decimal>().unwrap())
            .bind(q.parse::<Decimal>().unwrap())
            .fetch_one(&pool)
            .await
            .unwrap()
            .map(|d| d.normalize().to_string())
        }
    };
    assert_eq!(unit("12.10", "21", "2").await.as_deref(), Some("5"));
    // 10.01 / 1.21 / 2 = 4.136363636… → 4.13636364.
    assert_eq!(
        unit("10.01", "21", "2").await.as_deref(),
        Some("4.13636364")
    );
    assert_eq!(unit("10", "21", "3").await.as_deref(), Some("2.75482094"));
    // Tie at the 9th decimal rounds away from zero: 0.000000025 / 1 / 1 → 0.00000003.
    assert_eq!(
        unit("0.000000025", "0", "1").await.as_deref(),
        Some("0.00000003")
    );
    // VAT of −100% divides by zero: no price (the credit answers 422 out of range).
    assert_eq!(unit("1", "-100", "1").await, None);
    assert_eq!(unit("1", "0", "0").await, None);
}
