//! Product price maths in Postgres (`product_price_normalise`, `product_prices`,
//! `price_special`, `product_purchase_price`, `price_incl`, `money_minor`): every case the
//! former Rust `products::pricing` unit tests held, plus the Laravel price-correction oracle.

use serde_json::Value;
use sqlx::{PgPool, Row};

const MAX: &str = "9999999999999999.99999999";

/// `product_price_normalise` → (price, impact, bad) as trimmed text.
async fn norm(
    pool: &PgPool,
    gross: Option<&str>,
    price: Option<&str>,
    impact: Option<&str>,
    impact_first: bool,
) -> (Option<String>, Option<String>, Option<String>) {
    let r = sqlx::query(
        "SELECT trim_scale(price)::text AS p, trim_scale(impact)::text AS i, bad
         FROM product_price_normalise($1::numeric, $2::numeric, $3::numeric, $4)",
    )
    .bind(gross)
    .bind(price)
    .bind(impact)
    .bind(impact_first)
    .fetch_one(pool)
    .await
    .unwrap();
    (r.get("p"), r.get("i"), r.get("bad"))
}

fn s(v: &str) -> Option<String> {
    Some(v.to_owned())
}

#[sqlx::test]
async fn normalise_matches_laravel_saving_hook(pool: PgPool) {
    // Impact drives price; price drives impact.
    assert_eq!(
        norm(&pool, Some("200"), Some("100"), Some("10"), true).await,
        (s("220"), s("10"), None)
    );
    assert_eq!(
        norm(&pool, Some("250"), Some("275"), Some("3"), false).await,
        (s("275"), s("10"), None)
    );
    // Price rounds to cents, impact to four places.
    assert_eq!(
        norm(&pool, Some("3"), Some("1.005"), None, false).await,
        (s("1.01"), s("-66.3333"), None)
    );
    // Negative markup is a discount; price absent → impact drives, rounded to 4.
    assert_eq!(
        norm(&pool, Some("100"), None, Some("-12.5"), true).await,
        (s("87.5"), s("-12.5"), None)
    );
    assert_eq!(
        norm(&pool, Some("100"), None, Some("1.23456"), false).await,
        (s("101.23"), s("1.2346"), None)
    );
    // No gross (or 0): untouched, unrounded.
    for g in [None, Some("0")] {
        assert_eq!(
            norm(&pool, g, Some("743.057847"), Some("5"), false).await,
            (s("743.057847"), s("5"), None)
        );
    }
    assert_eq!(
        norm(&pool, Some("10"), None, None, true).await,
        (None, None, None)
    );
}

#[sqlx::test]
async fn normalise_names_the_driver_out_of_range(pool: PgPool) {
    let max = "9999999999999999";
    let bad = |r: (Option<String>, Option<String>, Option<String>)| r.2;
    assert_eq!(
        bad(norm(&pool, Some(max), None, Some(max), true).await),
        s("impact_on_price")
    );
    assert_eq!(
        bad(norm(&pool, Some("100"), None, Some("-200"), true).await),
        s("impact_on_price")
    );
    assert_eq!(
        bad(norm(&pool, Some("0.00000001"), Some(max), None, false).await),
        s("price")
    );
    assert_eq!(
        bad(norm(&pool, Some("1"), Some("9999999999999999.999"), None, false).await),
        s("price")
    );
    assert_eq!(
        norm(&pool, Some("100"), None, Some("-100"), true).await,
        (s("0"), s("-100"), None)
    );
}

/// One product's prices; bands as (from, to, step, remove), offer as
/// (kind, value, base_price, rule, discount_value, discount_type, condition_quantity).
struct In<'a> {
    net: &'a str,
    gross: &'a str,
    impact: Option<&'a str>,
    excluded: bool,
    from_gross: bool,
    vat: &'a str,
    bands: &'a [Band<'a>],
    offer: Option<Offer<'a>>,
}

#[derive(Clone, Copy)]
struct Offer<'a> {
    kind: &'a str,
    value: &'a str,
    base_price: Option<&'a str>,
    rule: Option<&'a str>,
    dv: Option<&'a str>,
    dt: Option<&'a str>,
    cq: Option<i32>,
}

const PRICES: &str = r#"SELECT trim_scale(consumer)::text AS consumer,
       trim_scale(consumer_incl)::text AS consumer_incl, trim_scale(original)::text AS original,
       trim_scale(original_incl)::text AS original_incl, trim_scale(business)::text AS business,
       trim_scale(business_incl)::text AS business_incl,
       trim_scale(uncorrected)::text AS uncorrected,
       trim_scale(uncorrected_incl)::text AS uncorrected_incl
FROM product_prices($1::numeric, $2::numeric, $3::numeric, $4, $5, $6::numeric,
                    $7::text[]::numeric[], $8::text[]::numeric[], $9::text[]::numeric[],
                    $10::text[]::numeric[], $11, $12::numeric, $13::numeric, $14,
                    $15::numeric, $16, $17)"#;

/// One price-correction band: (from, to, round_on step, remove_amount).
type Band<'a> = (&'a str, &'a str, Option<&'a str>, Option<&'a str>);

/// [consumer, consumer_incl, original, original_incl, business, business_incl, uncorrected,
/// uncorrected_incl].
async fn prices(pool: &PgPool, i: &In<'_>) -> [Option<String>; 8] {
    let col = |f: fn(&Band) -> Option<String>| i.bands.iter().map(f).collect::<Vec<_>>();
    let o = i.offer;
    let r = sqlx::query(PRICES)
        .bind(i.net)
        .bind(i.gross)
        .bind(i.impact)
        .bind(i.excluded)
        .bind(i.from_gross)
        .bind(i.vat)
        .bind(col(|b| Some(b.0.to_owned())))
        .bind(col(|b| Some(b.1.to_owned())))
        .bind(col(|b| b.2.map(str::to_owned)))
        .bind(col(|b| b.3.map(str::to_owned)))
        .bind(o.map(|o| o.kind))
        .bind(o.map(|o| o.value))
        .bind(o.and_then(|o| o.base_price))
        .bind(o.and_then(|o| o.rule))
        .bind(o.and_then(|o| o.dv))
        .bind(o.and_then(|o| o.dt))
        .bind(o.and_then(|o| o.cq))
        .fetch_one(pool)
        .await
        .unwrap();
    [
        "consumer",
        "consumer_incl",
        "original",
        "original_incl",
        "business",
        "business_incl",
        "uncorrected",
        "uncorrected_incl",
    ]
    .map(|c| r.get::<Option<String>, _>(c))
}

fn plain<'a>(net: &'a str, vat: &'a str) -> In<'a> {
    In {
        net,
        gross: net,
        impact: None,
        excluded: false,
        from_gross: false,
        vat,
        bands: &[],
        offer: None,
    }
}

/// Every case in `price_correction_parity.json` (PHP 8.4 running vimdesk-api's real
/// GetRoundedPrice + MoneyHelper).
#[sqlx::test]
async fn corrections_match_laravel(pool: PgPool) {
    let cases: Vec<Value> =
        serde_json::from_str(include_str!("../fixtures/price_correction_parity.json")).unwrap();
    assert_eq!(cases.len(), 14);
    for c in cases {
        let band = [(
            "0",
            MAX,
            c["round_on"].as_str(),
            c["remove_amount"].as_str(),
        )];
        let i = In {
            bands: &band,
            ..plain(c["amount"].as_str().unwrap(), c["vat"].as_str().unwrap())
        };
        let p = prices(&pool, &i).await;
        assert_eq!(p[0].as_deref(), c["price"].as_str(), "{}", c["name"]);
        assert_eq!(p[1].as_deref(), c["price_incl"].as_str(), "{}", c["name"]);
    }
}

#[sqlx::test]
async fn band_pick_opt_out_and_business_from_gross(pool: PgPool) {
    let bands = [
        ("0", "10", Some("1"), None),
        ("5", "20", Some("0.5"), None),
        ("30", "40", Some("1"), None),
    ];
    // 10.3 is in the second band only: 0.5 steps, 10.5 is nearer than 10.
    let p = prices(
        &pool,
        &In {
            bands: &bands,
            ..plain("10.3", "0")
        },
    )
    .await;
    assert_eq!(
        [&p[0], &p[4], &p[6]].map(|v| v.as_deref()),
        [Some("10.5"), Some("10.5"), Some("10.3")]
    );
    // Both ends included, lowest value_from first: 10 picks the whole-unit band.
    let p = prices(
        &pool,
        &In {
            bands: &[("0", "10", Some("3"), None), ("5", "20", Some("1"), None)],
            ..plain("10", "0")
        },
    )
    .await;
    assert_eq!(p[0].as_deref(), Some("9"));
    let p = prices(
        &pool,
        &In {
            bands: &bands,
            excluded: true,
            ..plain("10.3", "0")
        },
    )
    .await;
    assert_eq!(p[0].as_deref(), Some("10.3"), "excluded");
    // Below gross with the setting: business from gross, consumer from net.
    let p = prices(
        &pool,
        &In {
            gross: "12.2",
            impact: Some("-23"),
            from_gross: true,
            bands: &bands,
            ..plain("9.4", "0")
        },
    )
    .await;
    assert_eq!(
        [&p[0], &p[4], &p[6]].map(|v| v.as_deref()),
        [Some("9"), Some("12"), Some("12.2")]
    );
}

#[sqlx::test]
async fn offer_feeds_consumer_business_and_uncorrected(pool: PgPool) {
    let o = Offer {
        kind: "percentage",
        value: "10",
        base_price: None,
        rule: Some("brand_discount"),
        dv: Some("10"),
        dt: Some("percentage"),
        cq: None,
    };
    let i = |from_gross| In {
        gross: "100",
        impact: Some("-10"),
        from_gross,
        offer: Some(o),
        ..plain("90", "0")
    };
    let p = prices(&pool, &i(false)).await;
    assert_eq!(
        [&p[0], &p[2], &p[4], &p[6]].map(|v| v.as_deref()),
        [Some("81"), Some("90"), Some("81"), Some("81")]
    );
    let p = prices(&pool, &i(true)).await;
    assert_eq!(
        [&p[0], &p[2], &p[4], &p[6]].map(|v| v.as_deref()),
        [Some("90"), Some("90"), Some("90"), Some("90")]
    );
}

#[sqlx::test]
async fn vat_oracle_from_laravel_consistency_test(pool: PgPool) {
    let p = prices(&pool, &plain("743.057847", "21")).await;
    assert_eq!(p[0].as_deref(), Some("743.0578"));
    assert_eq!(p[1].as_deref(), Some("899.1"));
    let incl: String = sqlx::query_scalar("SELECT trim_scale(price_incl(743.057847, 21))::text")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(incl, "899.09999487");
}

/// Stored values are capped at MAX: no output leaves the range Rust decodes into.
#[sqlx::test]
async fn stored_max_cannot_overflow_the_output(pool: PgPool) {
    let o = Offer {
        kind: "percentage",
        value: MAX,
        base_price: Some(MAX),
        rule: Some("global_discount"),
        dv: Some(MAX),
        dt: Some("percentage"),
        cq: Some(1),
    };
    let i = In {
        gross: MAX,
        impact: Some("-1"),
        from_gross: true,
        bands: &[("0", MAX, Some("0.00000001"), Some(MAX))],
        offer: Some(o),
        ..plain(MAX, "100")
    };
    for p in [
        prices(&pool, &i).await,
        prices(&pool, &plain(MAX, "100")).await,
    ] {
        assert!(p.iter().all(Option::is_some), "{p:?}");
    }
}

/// `price_special(base 100, raw 100, …)`.
async fn special(pool: &PgPool, o: Offer<'_>) -> Option<String> {
    sqlx::query_scalar(
        "SELECT trim_scale(price_special(100, 100, $1, $2::numeric, $3::numeric, $4,
                                         $5::numeric, $6, $7))::text",
    )
    .bind(o.kind)
    .bind(o.value)
    .bind(o.base_price)
    .bind(o.rule)
    .bind(o.dv)
    .bind(o.dt)
    .bind(o.cq)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// Laravel calculateSpecialPrice branches (ProductPriceTrait) for an offer on the product.
#[sqlx::test]
async fn special_price_branches(pool: PgPool) {
    let o = |kind, value, rule, dv, dt| Offer {
        kind,
        value,
        base_price: None,
        rule,
        dv,
        dt,
        cq: Some(3),
    };
    let cases = [
        // Legacy.
        (o("percentage", "10", None, None, None), "90"),
        (o("fixed", "10", None, None, None), "90"),
        (o("exact", "70", None, None, None), "70"),
        (
            Offer {
                base_price: Some("50"),
                ..o("percentage", "10", None, None, None)
            },
            "45",
        ),
        // Rules without a cart: type first, then discount_value / discount_type.
        (
            o("percentage", "25", Some("brand_discount"), None, None),
            "75",
        ),
        (
            o(
                "fixed",
                "15",
                Some("brand_discount"),
                Some("15"),
                Some("fixed"),
            ),
            "85",
        ),
        (
            o(
                "fixed",
                "500",
                Some("brand_discount"),
                Some("500"),
                Some("fixed"),
            ),
            "0",
        ),
        (
            o("free", "5", Some("brand_discount"), Some("5"), Some("free")),
            "95",
        ),
        // Cart rules: the offer's own amount from the stored price.
        (
            o(
                "percentage",
                "20",
                Some("global_discount"),
                Some("20"),
                None,
            ),
            "80",
        ),
        (o("free", "1", Some("bogo"), Some("1"), Some("free")), "0"),
        (
            o(
                "bundle_price",
                "150",
                Some("bogo"),
                Some("150"),
                Some("bundle_price"),
            ),
            "50",
        ),
        (
            o("fixed", "250", Some("global_discount"), Some("250"), None),
            "0",
        ),
        // Amount 0 falls back to type/value.
        (
            o(
                "exact",
                "60",
                Some("global_discount"),
                Some("0"),
                Some("fixed"),
            ),
            "60",
        ),
    ];
    for (n, (offer, want)) in cases.into_iter().enumerate() {
        assert_eq!(
            special(&pool, offer).await.as_deref(),
            Some(want),
            "case {n}"
        );
    }
}

#[sqlx::test]
async fn purchase_price_rules(pool: PgPool) {
    let pp = |iw: Option<&'static str>,
              w: Option<&'static str>,
              sw: Option<&'static str>,
              d: Option<&'static str>,
              g: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, Option<String>>(
                "SELECT trim_scale(product_purchase_price($1::numeric, $2::numeric, $3::numeric,
                                                          $4::numeric, $5::numeric))::text",
            )
            .bind(iw)
            .bind(w)
            .bind(sw)
            .bind(d)
            .bind(g)
            .fetch_one(&pool)
            .await
            .unwrap()
        }
    };
    assert_eq!(
        pp(Some("5"), Some("10"), Some("8"), None, "0").await,
        s("10")
    );
    assert_eq!(pp(None, Some("10"), Some("8"), None, "0").await, s("10"));
    assert_eq!(pp(None, Some("0"), Some("8"), None, "0").await, s("8"));
    assert_eq!(pp(None, None, None, None, "0").await, None);
    // With a supplier discount: gross minus it, unless a bigger wholesale markup wins.
    assert_eq!(
        pp(None, Some("70"), Some("95"), Some("10"), "100").await,
        s("90")
    );
    assert_eq!(
        pp(Some("20"), Some("70"), Some("95"), Some("10"), "100").await,
        s("70")
    );
    assert_eq!(
        pp(Some("5"), Some("70"), Some("95"), Some("10"), "100").await,
        s("90")
    );
    assert_eq!(
        pp(None, None, Some("95"), Some("100"), "100").await,
        s("95"),
        "0 falls back"
    );
}

#[sqlx::test]
async fn money_minor_scales_exactly(pool: PgPool) {
    let m = |v: &'static str, dp: i32| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, Option<i64>>("SELECT money_minor($1::numeric, $2)")
                .bind(v)
                .bind(dp)
                .fetch_one(&pool)
                .await
                .unwrap()
        }
    };
    assert_eq!(m("12.34", 2).await, Some(1234));
    assert_eq!(m("5", 3).await, Some(5000));
    assert_eq!(m("-0.5", 1).await, Some(-5));
    assert_eq!(m("92233720368547758.08", 2).await, None, "past bigint");
}
