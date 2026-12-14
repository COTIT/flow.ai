//! Stock (batch 6F): one row per product, warehouse and bin; every write locks its row and
//! appends a stock_movements row in the same transaction.

use crate::common;

use axum::http::{Method, StatusCode};
use common::{Api, member_with, send, signup};
use serde_json::{Value, json};
use sqlx::PgPool;

/// Ada's workspace: a non-store warehouse "Main" with a 1×1×2 section (two bins), a store
/// "Shop", and one stock-tracked product "A". Returns the products API and the ids.
struct World {
    api: Api,
    product: String,
    main: String,
    shop: String,
    bins: Vec<(String, String)>,
}

async fn world(pool: PgPool) -> World {
    let api = Api::new(pool, "/products").await;
    // Created before any warehouse, so product create seeds no zero rows here.
    let product = api
        .create(json!({ "name": "A", "price": 1 }), "product_id")
        .await;
    let wh = api.with_base("/warehouses");
    let main = wh.create(json!({ "name": "Main" }), "warehouse_id").await;
    let shop = wh
        .create(
            json!({ "name": "Shop", "is_store": true, "pickup_enabled": true }),
            "warehouse_id",
        )
        .await;
    let section = json!({ "section_name": "Hall", "section_code": "H", "rows": 1,
                          "shelves_per_row": 1, "bins_per_shelf": 2 });
    let (status, res) = wh
        .call(
            Method::POST,
            &format!("/{main}/sections"),
            Some(section),
            &api.owner,
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{res}");
    let bins = wh.get(&format!("{main}/bins")).await;
    let bins = bins
        .as_array()
        .unwrap()
        .iter()
        .map(|b| {
            (
                b["id"].as_str().unwrap().to_owned(),
                b["shelf"]["id"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    World {
        api,
        product,
        main,
        shop,
        bins,
    }
}

impl World {
    async fn mutate(&self, body: Value) -> (StatusCode, Value) {
        let path = format!("/{}/stocks", self.product);
        self.api
            .call(Method::POST, &path, Some(body), &self.api.owner)
            .await
    }

    /// `(warehouse, bin, level)` of every live stock row of the product, as text.
    async fn levels(&self) -> Vec<(String, Option<String>, String)> {
        sqlx::query_as(
            "SELECT warehouse_id::text, bin_id::text, stock_lvl::text FROM stocks
             WHERE product_id = $1::uuid AND deleted_at IS NULL ORDER BY warehouse_id, bin_id",
        )
        .bind(&self.product)
        .fetch_all(&self.api.pool)
        .await
        .unwrap()
    }

    /// `(type, change, before, after, reason)` of every movement, oldest first.
    async fn movements(&self) -> Vec<(String, Option<String>, String, String, Option<String>)> {
        sqlx::query_as(
            "SELECT movement_type, quantity_change::text, quantity_before::text,
                    quantity_after::text, reason
             FROM stock_movements WHERE product_id = $1::uuid ORDER BY created_at, id",
        )
        .bind(&self.product)
        .fetch_all(&self.api.pool)
        .await
        .unwrap()
    }
}

fn s(v: &str) -> String {
    v.to_owned()
}

#[sqlx::test]
async fn schema_keeps_one_live_row_per_slot_inside_one_warehouse(pool: PgPool) {
    let w = world(pool.clone()).await;
    let insert = |wh: &str, shelf: Option<&str>, bin: Option<&str>| {
        let (pool, ws, p) = (pool.clone(), w.api.ws.clone(), w.product.clone());
        let (wh, shelf, bin) = (
            wh.to_owned(),
            shelf.map(str::to_owned),
            bin.map(str::to_owned),
        );
        async move {
            sqlx::query(
                "INSERT INTO stocks (workspace_id, product_id, warehouse_id, shelf_id, bin_id)
                 VALUES ($1::uuid, $2::uuid, $3::uuid, $4::uuid, $5::uuid)",
            )
            .bind(ws)
            .bind(p)
            .bind(wh)
            .bind(shelf)
            .bind(bin)
            .execute(&pool)
            .await
        }
    };
    let violated = |e: sqlx::Error| {
        e.as_database_error()
            .and_then(|d| d.constraint())
            .unwrap_or_default()
            .to_owned()
    };
    let (bin, shelf) = (&w.bins[0].0, &w.bins[0].1);

    assert!(insert(&w.main, None, None).await.is_ok());
    assert_eq!(
        violated(insert(&w.main, None, None).await.unwrap_err()),
        "stocks_slot_unique",
        "warehouse-level row: nulls count as equal"
    );
    assert!(insert(&w.main, Some(shelf), Some(bin)).await.is_ok());
    assert_eq!(
        violated(insert(&w.shop, Some(shelf), Some(bin)).await.unwrap_err()),
        "stocks_bin_fk",
        "bin of another warehouse"
    );
    assert_eq!(
        violated(insert(&w.main, Some(shelf), None).await.unwrap_err()),
        "stocks_bin_pair"
    );
    let (_, other_ws) = signup(&w.api.app, "eve@example.com", "evil").await;
    let res = sqlx::query(
        "INSERT INTO stocks (workspace_id, product_id, warehouse_id)
         VALUES ($1::uuid, $2::uuid, $3::uuid)",
    )
    .bind(other_ws)
    .bind(&w.product)
    .bind(&w.shop)
    .execute(&pool)
    .await;
    let fk = violated(res.unwrap_err());
    assert!(
        ["stocks_product_fk", "stocks_warehouse_fk"].contains(&fk.as_str()),
        "{fk}"
    );
}

#[sqlx::test]
async fn mutate_moves_the_level_and_writes_the_ledger(pool: PgPool) {
    let w = world(pool).await;

    let (status, res) = w
        .mutate(json!({ "warehouse_id": w.main, "mutation_value": 5, "reason": "count" }))
        .await;
    // The answer says where the change went and the row's level before and after it, read in
    // the change's own transaction (a refetch could race a till sale).
    let main = json!({ "id": w.main, "name": "Main" });
    assert_eq!(
        (status, res),
        (
            StatusCode::OK,
            json!({ "message": "ok", "before": "0.00", "after": "5.00", "warehouse": main })
        )
    );
    let (status, res) = w
        .mutate(json!({ "warehouse_id": w.main, "mutation_value": "-2.005", "reason": "sale" }))
        .await;
    assert_eq!(
        (status, res),
        (
            StatusCode::OK,
            json!({ "message": "ok", "before": "5.00", "after": "2.99", "warehouse": main })
        )
    );

    assert_eq!(w.levels().await, [(w.main.clone(), None, s("2.99"))]);
    assert_eq!(
        w.movements().await,
        [
            (
                s("increase"),
                Some(s("5.00")),
                s("0.00"),
                s("5.00"),
                Some(s("count"))
            ),
            (
                s("decrease"),
                Some(s("-2.01")),
                s("5.00"),
                s("2.99"),
                Some(s("sale"))
            ),
        ],
        "decimal(19,2) rounds half away from zero, as MySQL did"
    );

    let (bin, _) = &w.bins[1];
    let (status, _) = w
        .mutate(json!({ "warehouse_id": w.main, "bin_id": bin, "mutation_value": 1 }))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(w.levels().await.len(), 2, "bin row is its own slot");
}

/// The HTTP route keeps Laravel's EnoughStockRule: level − reserved + change ≥ 0 in every
/// warehouse, checked under the row lock.
#[sqlx::test]
async fn http_mutate_never_takes_more_than_is_available(pool: PgPool) {
    let w = world(pool).await;
    let short = json!(["The mutation value is higher then the available stock"]);

    for wh in [&w.main, &w.shop] {
        let (status, res) = w
            .mutate(json!({ "warehouse_id": wh, "mutation_value": -1 }))
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{res}");
        assert_eq!(res["errors"]["mutation_value"], short);
    }
    w.mutate(json!({ "warehouse_id": w.main, "mutation_value": 1 }))
        .await;
    sqlx::query("UPDATE stocks SET reserved = 1")
        .execute(&w.api.pool)
        .await
        .unwrap();
    let (status, res) = w
        .mutate(json!({ "warehouse_id": w.main, "mutation_value": "-0.01" }))
        .await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "reserved counts: {res}"
    );
    assert_eq!(w.levels().await, [(w.main.clone(), None, s("1.00"))]);
    assert_eq!(
        w.movements().await.len(),
        1,
        "failed write leaves no ledger row"
    );
}

#[sqlx::test]
async fn zero_and_untracked_products_are_no_ops(pool: PgPool) {
    let w = world(pool).await;
    // Nothing moves, so the answer carries no before/after: only `ok`.
    for zero in [json!(0), json!("0.004")] {
        let (status, res) = w
            .mutate(json!({ "warehouse_id": w.main, "mutation_value": zero }))
            .await;
        assert_eq!((status, res), (StatusCode::OK, json!({ "message": "ok" })));
    }

    let service = w
        .api
        .create(
            json!({ "name": "Fix", "price": 1, "type": "service" }),
            "product_id",
        )
        .await;
    let (status, res) = w
        .api
        .call(
            Method::POST,
            &format!("/{service}/stocks"),
            Some(json!({ "warehouse_id": w.main, "mutation_value": 4 })),
            &w.api.owner,
        )
        .await;
    assert_eq!((status, res), (StatusCode::OK, json!({ "message": "ok" })));
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM stock_movements")
        .fetch_one(&w.api.pool)
        .await
        .unwrap();
    assert_eq!(rows, 0);
}

#[sqlx::test]
async fn mutate_validation(pool: PgPool) {
    let w = world(pool).await;
    let cases = [
        (
            json!({}),
            "mutation_value",
            "The mutation value field is required.",
        ),
        (
            json!({}),
            "warehouse_id",
            "The warehouse id field is required.",
        ),
        (
            json!({ "warehouse_id": "01900000-0000-7000-8000-000000000001", "mutation_value": 1 }),
            "warehouse_id",
            "This warehouse id does not exist",
        ),
        (
            json!({ "warehouse_id": w.main, "mutation_value": "x" }),
            "mutation_value",
            "The mutation value must be a number.",
        ),
        (
            json!({ "warehouse_id": w.main, "mutation_value": 1, "is_correction": true }),
            "reason",
            "The reason field is required when is correction is true.",
        ),
        (
            json!({ "warehouse_id": w.main, "mutation_value": 1, "reason": "x".repeat(256) }),
            "reason",
            "The reason must not be greater than 255 characters.",
        ),
    ];
    for (body, field, message) in cases {
        let (status, res) = w.mutate(body).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{res}");
        assert_eq!(res["errors"][field], json!([message]), "{res}");
    }
    let (status, _) = w
        .mutate(json!({ "warehouse_id": w.main, "bin_id": w.shop, "mutation_value": 1 }))
        .await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "bin of this warehouse only"
    );
}

/// 20 parallel +1 end at 20 with 20 ledger rows; 15 parallel -1 on 10 leave 0, 10 succeed.
#[sqlx::test]
async fn parallel_mutations_serialise_on_the_row(pool: PgPool) {
    let w = world(pool).await;
    let run = |n: usize, value: i32| {
        let mut set = tokio::task::JoinSet::new();
        for _ in 0..n {
            let (app, token) = (w.api.app.clone(), w.api.owner.clone());
            let uri = format!("/v1/workspace/{}/products/{}/stocks", w.api.ws, w.product);
            let body = json!({ "warehouse_id": w.main, "mutation_value": value });
            set.spawn(
                async move { send(&app, Method::POST, &uri, Some(body), Some(&token)).await },
            );
        }
        set
    };

    let ups = run(20, 1).join_all().await;
    assert!(ups.iter().all(|(s, _)| *s == StatusCode::OK), "{ups:?}");
    assert_eq!(w.levels().await, [(w.main.clone(), None, s("20.00"))]);

    w.mutate(json!({ "warehouse_id": w.main, "mutation_value": -10 }))
        .await;
    let downs = run(15, -1).join_all().await;
    let ok = downs.iter().filter(|(s, _)| *s == StatusCode::OK).count();
    assert_eq!(ok, 10, "{downs:?}");
    assert_eq!(w.levels().await, [(w.main.clone(), None, s("0.00"))]);
    assert_eq!(w.movements().await.len(), 31);
}

#[sqlx::test]
async fn mutate_access(pool: PgPool) {
    let w = world(pool.clone()).await;
    let body = json!({ "warehouse_id": w.main, "mutation_value": 1 });
    let path = format!("/{}/stocks", w.product);

    let viewer = member_with(
        &w.api.app,
        &pool,
        &w.api.ws,
        "bob@example.com",
        &["stock.list"],
    )
    .await;
    let (status, _) = w
        .api
        .call(Method::POST, &path, Some(json!({})), &viewer)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "403 before 422");

    let (eve, _) = signup(&w.api.app, "eve@example.com", "evil").await;
    let (status, _) = w
        .api
        .call(Method::POST, &path, Some(body.clone()), &eve)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, _) = w
        .api
        .call(
            Method::POST,
            "/01900000-0000-7000-8000-000000000001/stocks",
            Some(body),
            &w.api.owner,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

impl World {
    async fn post(&self, action: &str, body: Value) -> (StatusCode, Value) {
        let path = format!("/{}/{action}", self.product);
        self.api
            .call(Method::POST, &path, Some(body), &self.api.owner)
            .await
    }

    async fn delete(&self, query: &str) -> (StatusCode, Value) {
        let path = format!("/{}/stocks?{query}", self.product);
        self.api
            .call(Method::DELETE, &path, None, &self.api.owner)
            .await
    }

    /// `(min, max)` of the warehouse-level row in `wh`.
    async fn requirements(&self, wh: &str) -> (i32, i32) {
        sqlx::query_as(
            "SELECT minimal_stock_level, maximum_stock_level FROM stocks
             WHERE product_id = $1::uuid AND warehouse_id = $2::uuid AND bin_id IS NULL
               AND deleted_at IS NULL",
        )
        .bind(&self.product)
        .bind(wh)
        .fetch_one(&self.api.pool)
        .await
        .unwrap()
    }
}

#[sqlx::test]
async fn set_stock_levels_rejects_stale_review(pool: PgPool) {
    let w = world(pool).await;
    let write = |expected: &str| {
        w.post("set-stock-levels", json!({"warehouses": [{
        "warehouse_id": w.main, "stock_lvl": "12.25", "expected_stock_lvl": expected, "reason": "count"
    }]}))
    };
    let current = w
        .levels()
        .await
        .first()
        .map(|row| row.2.clone())
        .unwrap_or_else(|| s("0"));
    assert_eq!(write(&current).await.0, StatusCode::OK);
    let (status, body) = write("4").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(body["errors"]["warehouses.0.expected_stock_lvl"].is_array());
    assert_eq!(w.movements().await.len(), 1);
}

#[sqlx::test]
async fn set_stock_levels_records_what_changed(pool: PgPool) {
    let w = world(pool).await;
    let set = |entries: Value| w.post("set-stock-levels", json!({ "warehouses": entries }));

    let (status, res) =
        set(json!([{ "warehouse_id": w.main, "stock_lvl": 10, "reason": "count" }])).await;
    assert_eq!((status, res), (StatusCode::OK, json!({ "message": "ok" })));
    set(
        json!([{ "warehouse_id": w.main, "stock_lvl": "10.00", "minimal_stock_level": 2,
                 "maximum_stock_level": "7.5", "reason": "req" }]),
    )
    .await;
    set(
        json!([{ "warehouse_id": w.main, "stock_lvl": 10, "minimal_stock_level": 2,
                 "maximum_stock_level": 8, "reason": "same" }]),
    )
    .await;

    assert_eq!(w.levels().await, [(w.main.clone(), None, s("10.00"))]);
    assert_eq!(
        w.requirements(&w.main).await,
        (2, 8),
        "MySQL int column rounds 7.5 up"
    );
    assert_eq!(
        w.movements().await,
        [
            (
                s("set_level"),
                Some(s("10.00")),
                s("0.00"),
                s("10.00"),
                Some(s("count"))
            ),
            (
                s("set_requirements"),
                None,
                s("10.00"),
                s("10.00"),
                Some(s("Min: 0.00 → 2.00, Max: 0.00 → 8.00. req"))
            ),
        ],
        "an unchanged entry writes no movement"
    );

    // Laravel reused the previous entry's bin for the next one; each entry is its own slot.
    let (bin, _) = &w.bins[0];
    let (status, _) = set(json!([
        { "warehouse_id": w.main, "bin_id": bin, "stock_lvl": 3, "reason": "bin" },
        { "warehouse_id": w.main, "stock_lvl": 4, "reason": "warehouse" },
    ]))
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        w.levels().await,
        [
            (w.main.clone(), Some(bin.clone()), s("3.00")),
            (w.main.clone(), None, s("4.00")),
        ]
    );
}

#[sqlx::test]
async fn set_stock_levels_validation_and_access(pool: PgPool) {
    let w = world(pool.clone()).await;
    let cases = [
        (json!({}), "warehouses", "The warehouses field is required."),
        (
            json!({ "warehouses": [{ "warehouse_id": w.main, "stock_lvl": -1, "reason": "r" }] }),
            "warehouses.0.stock_lvl",
            "The warehouses.0.stock lvl must be at least 0.",
        ),
        (
            json!({ "warehouses": [{ "warehouse_id": w.main, "stock_lvl": 1 }] }),
            "warehouses.0.reason",
            "The warehouses.0.reason field is required.",
        ),
        (
            json!({ "warehouses": [{ "warehouse_id": w.main, "stock_lvl": 1, "reason": "r",
                                     "minimal_stock_level": 5, "maximum_stock_level": 4 }] }),
            "warehouses.0.maximum_stock_level",
            "The warehouses.0.maximum stock level must be greater than or equal 5.",
        ),
        (
            json!({ "warehouses": [{ "warehouse_id": "01900000-0000-7000-8000-000000000001",
                                     "stock_lvl": 1, "reason": "r" }] }),
            "warehouses.0.warehouse_id",
            "This warehouses.0.warehouse id does not exist",
        ),
        (
            json!({ "warehouses": [{ "warehouse_id": w.shop, "bin_id": w.bins[0].0,
                                     "stock_lvl": 1, "reason": "r" }] }),
            "warehouses.0.bin_id",
            "The selected warehouses.0.bin id is invalid.",
        ),
    ];
    for (body, field, message) in cases {
        let (status, res) = w.post("set-stock-levels", body).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{res}");
        assert_eq!(res["errors"][field], json!([message]), "{res}");
    }
    let mutator = member_with(
        &w.api.app,
        &pool,
        &w.api.ws,
        "bob@example.com",
        &["stock.mutate"],
    )
    .await;
    let path = format!("/{}/set-stock-levels", w.product);
    let (status, _) = w
        .api
        .call(Method::POST, &path, Some(json!({})), &mutator)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[sqlx::test]
async fn set_stock_requirements_and_default_warehouse(pool: PgPool) {
    let w = world(pool).await;
    w.mutate(json!({ "warehouse_id": w.main, "mutation_value": 6 }))
        .await;

    let (status, res) = w
        .post(
            "set-stock-requirements",
            json!({ "warehouses": [{ "warehouse_id": w.main, "minimal_stock_level": 1,
                                     "maximum_stock_level": 5 }],
                    "default_warehouse_id": w.shop }),
        )
        .await;
    assert_eq!((status, res), (StatusCode::OK, json!({ "message": "ok" })));
    assert_eq!(w.requirements(&w.main).await, (1, 5));
    assert_eq!(
        w.movements().await.last().unwrap(),
        &(s("set_requirements"), None, s("6.00"), s("6.00"), None)
    );
    let p = w.api.get(&w.product).await;
    assert_eq!(p["default_warehouse"]["id"], w.shop.as_str());

    let (status, res) = w
        .post(
            "set-stock-requirements",
            json!({ "warehouses": [{ "warehouse_id": w.main, "minimal_stock_level": 1 }] }),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{res}");
    assert_eq!(
        res["errors"]["warehouses.0.maximum_stock_level"],
        json!(["The warehouses.0.maximum stock level field is required."])
    );
}

#[sqlx::test]
async fn delete_stock_only_at_zero(pool: PgPool) {
    let w = world(pool).await;

    let (status, res) = w.delete(&format!("warehouse_id={}", w.main)).await;
    assert_eq!(
        (status, res),
        (
            StatusCode::BAD_REQUEST,
            json!({ "message": "Stock not found" })
        )
    );
    w.mutate(json!({ "warehouse_id": w.main, "mutation_value": 2 }))
        .await;
    let (status, res) = w.delete(&format!("warehouse_id={}", w.main)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{res}");
    assert_eq!(res["message"], "Only stock at level 0 can be deleted");
    w.mutate(json!({ "warehouse_id": w.main, "mutation_value": -2 }))
        .await;
    let (status, res) = w.delete(&format!("warehouse_id={}", w.main)).await;
    assert_eq!((status, res), (StatusCode::OK, json!({ "message": "ok" })));
    assert!(w.levels().await.is_empty());
    assert_eq!(w.movements().await.len(), 2, "the ledger stays");

    let (status, res) = w.delete("").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{res}");
    assert_eq!(
        res["errors"]["warehouse_id"],
        json!(["The warehouse id field is required."])
    );
}

#[sqlx::test]
async fn move_between_bins(pool: PgPool) {
    let w = world(pool.clone()).await;
    let (a, b) = (&w.bins[0].0, &w.bins[1].0);
    w.mutate(json!({ "warehouse_id": w.main, "bin_id": a, "mutation_value": 5 }))
        .await;
    let mv = |from: Option<&String>, to: Option<&String>, quantity: Value| {
        w.post(
            "move-stock-between-bins",
            json!({ "warehouse_id": w.main, "bin_id_from": from, "bin_id_to": to,
                    "quantity": quantity, "reason": "move" }),
        )
    };

    let (status, res) = mv(Some(a), Some(b), json!(2)).await;
    assert_eq!((status, res), (StatusCode::OK, json!({ "message": "ok" })));
    let (status, _) = mv(Some(b), None, json!("0.5")).await;
    assert_eq!(status, StatusCode::OK, "to the warehouse-level row");
    assert_eq!(
        w.levels()
            .await
            .iter()
            .map(|r| r.2.as_str())
            .collect::<Vec<_>>()
            .len(),
        3
    );
    // Laravel MoveStockBetweenBinsRequest: request-level 422s (checked under the lock here).
    let (status, res) = mv(Some(a), Some(b), json!(10)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{res}");
    assert_eq!(
        res["errors"]["quantity"],
        json!(["Insufficient stock available. Available: 3, Reserved: 0, Requested: 10"])
    );
    let (status, res) = mv(Some(a), Some(&w.shop), json!(1)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{res}");
    assert_eq!(
        res["errors"]["bin_id_to"],
        json!(["The selected target bin does not exist."])
    );
    let other = sqlx::query_scalar::<_, String>(
        "INSERT INTO warehouses (workspace_id, name, slug) VALUES ($1::uuid, 'Other', 'other')
         RETURNING id::text",
    )
    .bind(&w.api.ws)
    .fetch_one(&pool)
    .await
    .unwrap();
    let (status, res) = w
        .post(
            "move-stock-between-bins",
            json!({ "warehouse_id": other, "bin_id_from": a, "quantity": 1, "reason": "x" }),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{res}");
    assert_eq!(
        res["errors"]["bin_id_from"],
        json!(["The selected source bin does not belong to the selected warehouse."])
    );
    for (from, to) in [(Some(a), Some(a)), (None, None)] {
        let (status, res) = mv(from, to, json!(1)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{res}");
        assert_eq!(
            res["errors"]["bin_id_to"],
            json!(["Source and target bins must be different."])
        );
    }
    let (status, res) = mv(Some(a), Some(b), json!(0)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{res}");
    assert_eq!(
        res["errors"]["quantity"],
        json!(["The quantity must be at least 0.01."])
    );

    // Opposite moves at once lock rows in one order: both finish, totals stay.
    let mut set = tokio::task::JoinSet::new();
    for (from, to) in [(a, b), (b, a), (a, b), (b, a)] {
        let (app, token) = (w.api.app.clone(), w.api.owner.clone());
        let uri = format!(
            "/v1/workspace/{}/products/{}/move-stock-between-bins",
            w.api.ws, w.product
        );
        let body = json!({ "warehouse_id": w.main, "bin_id_from": from, "bin_id_to": to,
                           "quantity": "0.5", "reason": "swap" });
        set.spawn(async move { send(&app, Method::POST, &uri, Some(body), Some(&token)).await });
    }
    let results = set.join_all().await;
    assert!(
        results.iter().all(|(s, _)| *s == StatusCode::OK),
        "{results:?}"
    );
    let total: String =
        sqlx::query_scalar("SELECT sum(stock_lvl)::text FROM stocks WHERE deleted_at IS NULL")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(total, "5.00");

    let mover = member_with(
        &w.api.app,
        &pool,
        &w.api.ws,
        "bob@example.com",
        &["stock.mutate"],
    )
    .await;
    let path = format!("/{}/move-stock-between-bins", w.product);
    let (status, _) = w
        .api
        .call(Method::POST, &path, Some(json!({})), &mover)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

/// Laravel EnsureProductWarehouseStockEntries: a new stock-tracked product gets zero rows in
/// the main warehouse and every store, and the main warehouse as default when it has none.
#[sqlx::test]
async fn product_create_seeds_zero_rows(pool: PgPool) {
    let w = world(pool).await;
    let main_is_default =
        w.api.with_base("/warehouses").get(&w.main).await["default_warehouse"] == json!(true);
    assert!(main_is_default, "first warehouse is the main one");
    let rows = |id: String| {
        let pool = w.api.pool.clone();
        async move {
            let rows: Vec<(String, String)> = sqlx::query_as(
                "SELECT warehouse_id::text, stock_lvl::text FROM stocks
                 WHERE product_id = $1::uuid ORDER BY warehouse_id",
            )
            .bind(id)
            .fetch_all(&pool)
            .await
            .unwrap();
            rows
        }
    };

    let b = w
        .api
        .create(json!({ "name": "B", "price": 1 }), "product_id")
        .await;
    let mut expected = vec![(w.main.clone(), s("0.00")), (w.shop.clone(), s("0.00"))];
    expected.sort();
    assert_eq!(rows(b.clone()).await, expected);
    assert_eq!(
        w.api.get(&b).await["default_warehouse"]["id"],
        w.main.as_str()
    );

    let c = w
        .api
        .create(
            json!({ "name": "C", "price": 1, "default_warehouse_id": w.shop }),
            "product_id",
        )
        .await;
    assert_eq!(
        w.api.get(&c).await["default_warehouse"]["id"],
        w.shop.as_str(),
        "a chosen default stays (Laravel overwrote it with the main one)"
    );
    let d = w
        .api
        .create(
            json!({ "name": "D", "price": 1, "has_stock": false }),
            "product_id",
        )
        .await;
    assert!(rows(d).await.is_empty(), "no stock tracking, no rows");
    let movements: i64 = sqlx::query_scalar("SELECT count(*) FROM stock_movements")
        .fetch_one(&w.api.pool)
        .await
        .unwrap();
    assert_eq!(movements, 0, "seeding writes no ledger rows");
}

/// Laravel ProductResource stock fields: real rows (StockWithoutRelationsResource), the sum,
/// and the POS pick (highest pickup-enabled row: asked warehouse, else default, else any).
#[sqlx::test]
async fn product_resource_shows_real_stock(pool: PgPool) {
    let w = world(pool).await;
    let (bin, shelf) = (&w.bins[0].0, &w.bins[0].1);
    for (wh, bin, value) in [
        (&w.main, None, "5"),
        (&w.shop, None, "2.5"),
        (&w.main, Some(bin), "1"),
    ] {
        let (status, res) = w
            .mutate(json!({ "warehouse_id": wh, "bin_id": bin, "mutation_value": value }))
            .await;
        assert_eq!(status, StatusCode::OK, "{res}");
    }

    let p = w.api.get(&w.product).await;
    let stocks = p["stocks"].as_array().unwrap();
    assert_eq!(stocks.len(), 3, "real rows only: the store has one");
    let main = &stocks[0];
    assert_eq!(main["stock_lvl"], "5.00");
    assert_eq!(main["reserved"], "0.00");
    assert_eq!(main["warehouse"]["name"], "Main");
    assert_eq!(main["warehouse"]["color"], Value::Null);
    assert_eq!(
        (main["shelf"].clone(), main["bin"].clone()),
        (Value::Null, Value::Null)
    );
    assert!(main.get("product").is_none(), "Laravel didn't load it here");
    assert!(main["updated_at"].is_string());
    assert_eq!(stocks[2]["bin"]["id"], bin.as_str());
    assert_eq!(stocks[2]["shelf"]["id"], shelf.as_str());
    assert_eq!(p["total_available_stock"], json!(8.5));
    assert_eq!(p["total_reserved_stock"], json!(0));
    // Only the store is pickup-enabled.
    assert_eq!(p["pos_available_stock"], json!(2.5));
    assert_eq!(p["pos_stock_status"], "available");
    assert_eq!(p["pos_stock_warehouse_id"], w.shop.as_str());
    assert_eq!(p["pos_stock_id"], stocks[1]["id"]);

    let listed = w.api.list(&format!("?warehouse_id={}", w.main)).await;
    let row = &listed["data"][0];
    assert_eq!(row["pos_available_stock"], json!(0), "no pickup row there");
    assert_eq!(row["pos_stock_status"], "unavailable");
    assert_eq!(row["pos_stock_id"], Value::Null);
    assert_eq!(row["stocks"].as_array().unwrap().len(), 3);

    w.mutate(json!({ "warehouse_id": w.shop, "mutation_value": "0.5" }))
        .await;
    let p = w.api.get(&w.product).await;
    assert_eq!(
        p["total_available_stock"],
        json!(9),
        "a whole float prints as PHP did"
    );
    assert_eq!(p["pos_available_stock"], json!(3));

    let service = w
        .api
        .create(
            json!({ "name": "S", "price": 1, "type": "service" }),
            "product_id",
        )
        .await;
    let s = w.api.get(&service).await;
    assert_eq!(s["pos_available_stock"], json!(0));
    assert_eq!(s["pos_stock_status"], "not_applicable");
    assert_eq!(s["total_available_stock"], json!(0));
}

impl World {
    async fn read(&self, path: &str) -> Value {
        let (status, res) = self
            .api
            .call(
                Method::GET,
                &format!("/{}/{path}", self.product),
                None,
                &self.api.owner,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{path}: {res}");
        res
    }
}

#[sqlx::test]
async fn stock_with_bins_and_configured_bins(pool: PgPool) {
    let w = world(pool.clone()).await;
    let (bin, shelf) = (&w.bins[1].0, &w.bins[1].1);
    w.mutate(json!({ "warehouse_id": w.main, "mutation_value": 4 }))
        .await;
    w.mutate(json!({ "warehouse_id": w.main, "bin_id": bin, "mutation_value": "1.5" }))
        .await;

    let rows = w.read("stock-with-bins").await;
    let rows = rows["data"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(
        rows[0],
        json!({ "id": rows[0]["id"], "stock_lvl": "4.00", "reserved": "0.00",
                "minimal_stock_level": 0, "maximum_stock_level": 0,
                "warehouse": { "id": w.main, "name": "Main" }, "shelf": null, "bin": null,
                "lot": null })
    );
    assert_eq!(rows[1]["shelf"]["id"], shelf.as_str());
    assert_eq!(rows[1]["shelf"]["row"]["row_code"], "H-ROW-A");
    assert_eq!(rows[1]["shelf"]["row"]["section"]["section_code"], "H");
    assert_eq!(rows[1]["bin"]["id"], bin.as_str());

    let groups = w.read("configured-bins").await;
    assert_eq!(groups["data"].as_array().unwrap().len(), 1);
    let g = &groups["data"][0];
    assert_eq!(
        (g["warehouse_id"].clone(), g["warehouse_uuid"].clone()),
        (json!(w.main), json!(w.main)),
        "no int ids in genesy: both carry the uuid"
    );
    assert_eq!(g["bins"][0]["id"], bin.as_str());
    assert_eq!(g["bins"][0]["row"]["row_code"], "H-ROW-A");
    assert_eq!(g["bins"][0]["section"]["section_code"], "H");
    assert_eq!(g["bins"][0]["shelf"]["id"], shelf.as_str());

    let viewer = member_with(
        &w.api.app,
        &pool,
        &w.api.ws,
        "bob@example.com",
        &["stock.mutate"],
    )
    .await;
    let path = format!("/{}/stock-with-bins", w.product);
    let (status, _) = w.api.call(Method::GET, &path, None, &viewer).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "needs stock.list");
    let (status, _) = w
        .api
        .call(
            Method::GET,
            "/01900000-0000-7000-8000-000000000001/configured-bins",
            None,
            &w.api.owner,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[sqlx::test]
async fn stock_movements_list(pool: PgPool) {
    let w = world(pool).await;
    let (bin, _) = &w.bins[0];
    w.mutate(
        json!({ "warehouse_id": w.main, "mutation_value": 3, "reason": "in",
                     "meta": { "source": "picqer_sync" } }),
    )
    .await;
    w.mutate(json!({ "warehouse_id": w.main, "bin_id": bin, "mutation_value": 1 }))
        .await;
    w.mutate(json!({ "warehouse_id": w.shop, "mutation_value": 2 }))
        .await;

    let res = w.read("stock-movements").await;
    let rows = res["data"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(
        res["meta"]["total"], 3,
        "Laravel dropped meta; the web client reads it"
    );
    assert_eq!(res["meta"]["per_page"], 15);
    let newest = &rows[0];
    assert_eq!(newest["relationships"]["warehouse"]["name"], "Shop");
    let oldest = &rows[2];
    assert_eq!(oldest["movement_type"], "increase");
    assert_eq!(
        (
            oldest["quantity_change"].clone(),
            oldest["quantity_before"].clone(),
            oldest["quantity_after"].clone()
        ),
        (json!("3.00"), json!("0.00"), json!("3.00"))
    );
    assert_eq!(oldest["reason"], "in");
    assert_eq!(oldest["is_correction"], false);
    assert_eq!(oldest["meta"], json!({ "source": "picqer_sync" }));
    assert_eq!(oldest["location"], Value::Null);
    assert_eq!(oldest["relationships"]["user"]["name"], "Ada Lovelace");
    assert_eq!(oldest["relationships"]["picqer_sync"], Value::Null);
    assert_eq!(oldest["relationships"]["stock"]["stock_lvl"], "3.00");
    assert!(oldest["relationships"].get("product").is_none());
    let binned = &rows[1];
    assert_eq!(
        binned["location"], "Hall.Row A.Shelf 1",
        "names before codes"
    );
    assert_eq!(
        binned["relationships"]["bin"]["code"],
        binned["relationships"]["bin"]["bin_code"]
    );

    let filtered = w
        .read(&format!(
            "stock-movements?warehouse_id={}&per_page=1&page=2",
            w.main
        ))
        .await;
    assert_eq!(filtered["meta"]["total"], 2);
    assert_eq!(filtered["data"][0]["reason"], "in");
    let by_bin = w.read(&format!("stock-movements?bin_id={bin}")).await;
    assert_eq!(
        by_bin["meta"]["total"], 1,
        "bin filter works without shelf_id (Laravel dropped it)"
    );
}

#[sqlx::test]
async fn stock_lists_all_and_negative(pool: PgPool) {
    let w = world(pool.clone()).await;
    w.mutate(json!({ "warehouse_id": w.main, "mutation_value": 2 }))
        .await;
    w.mutate(json!({ "warehouse_id": w.shop, "mutation_value": 1 }))
        .await;
    let list = |path: &'static str| {
        let api = w.api.with_base("/products/stocks");
        async move { api.list(path).await }
    };

    let all = list("").await;
    let rows = all["data"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(all["meta"]["total"], 2);
    let first = &rows[0];
    assert_eq!(first["stock_lvl"], "2.00");
    assert_eq!(first["reserved"], "0.00");
    assert_eq!(first["available"], "2.00");
    assert_eq!(first["relationships"]["product"]["id"], w.product.as_str());
    assert_eq!(first["relationships"]["product"]["name"], "A");
    assert_eq!(first["relationships"]["warehouse"]["id"], w.main.as_str());
    assert_eq!(
        first["relationships"]["warehouse"]["slug"], "main",
        "full WarehouseResource"
    );

    // Only stores go negative (via order flows); a negative non-store row is left out.
    sqlx::query(
        "UPDATE stocks SET stock_lvl = CASE warehouse_id WHEN $1::uuid THEN -3 ELSE -1 END",
    )
    .bind(&w.shop)
    .execute(&pool)
    .await
    .unwrap();
    let negative = list("/negative").await;
    assert_eq!(negative["data"].as_array().unwrap().len(), 1);
    assert_eq!(negative["data"][0]["stock_lvl"], "-3.00");
    assert_eq!(
        negative["data"][0]["relationships"]["warehouse"]["name"],
        "Shop"
    );
    for (q, n) in [("zzz", 0), ("a", 1), ("SHO", 1), ("PRO-0", 1)] {
        let res = list(Box::leak(format!("/negative?q={q}").into_boxed_str())).await;
        assert_eq!(res["data"].as_array().unwrap().len(), n, "q={q}");
    }

    let viewer = member_with(
        &w.api.app,
        &pool,
        &w.api.ws,
        "bob@example.com",
        &["stock.mutate"],
    )
    .await;
    for path in ["/stocks", "/stocks/negative"] {
        let (status, _) = w.api.call(Method::GET, path, None, &viewer).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{path}");
    }
}

#[sqlx::test]
async fn stock_list_shows_what_orders_hold(pool: PgPool) {
    let w = world(pool.clone()).await;
    w.mutate(json!({ "warehouse_id": w.main, "mutation_value": 5 }))
        .await;
    // An order's hold lives in `stocks.reserved` (reserve.rs is the only writer).
    sqlx::query("UPDATE stocks SET reserved = 1.5 WHERE warehouse_id = $1::uuid")
        .bind(&w.main)
        .execute(&pool)
        .await
        .unwrap();

    let all = w.api.with_base("/products/stocks").list("").await;
    let row = &all["data"][0];
    assert_eq!(row["stock_lvl"], "5.00");
    assert_eq!(row["reserved"], "1.50");
    assert_eq!(row["available"], "3.50", "level minus held, from the API");
}

#[sqlx::test]
async fn utilization_counts_bins_with_available_stock(pool: PgPool) {
    let w = world(pool.clone()).await;
    let wh = w.api.with_base("/warehouses");
    let (status, res) = wh
        .update(
            &w.main,
            json!({ "name": "Main", "sections": 1, "rows_per_sections": 1, "shelves_per_row": 1,
                    "bins_per_shelf": 4 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{res}");
    assert_eq!(wh.get(&w.main).await["utilization"], json!(0));
    assert_eq!(wh.get(&w.shop).await["utilization"], Value::Null, "no grid");

    let (bin, _) = &w.bins[0];
    w.mutate(json!({ "warehouse_id": w.main, "bin_id": bin, "mutation_value": 1 }))
        .await;
    let other = w
        .api
        .create(json!({ "name": "B", "price": 1 }), "product_id")
        .await;
    let (status, _) = w
        .api
        .call(
            Method::POST,
            &format!("/{other}/stocks"),
            Some(json!({ "warehouse_id": w.main, "bin_id": bin, "mutation_value": 1 })),
            &w.api.owner,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        wh.get(&w.main).await["utilization"],
        json!(25),
        "one bin of 4, counted once for two products"
    );
    let listed = wh.list("?roots_only=0").await;
    let main = listed["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == w.main.as_str())
        .unwrap()
        .clone();
    assert_eq!(main["utilization"], json!(25));

    let section: String = sqlx::query_scalar("SELECT id::text FROM warehouse_sections LIMIT 1")
        .fetch_one(&pool)
        .await
        .unwrap();
    let rows = wh
        .list(Box::leak(
            format!("/{}/sections/{section}/rows", w.main).into_boxed_str(),
        ))
        .await;
    assert_eq!(
        rows["data"][0]["utilization"],
        json!(50),
        "1 of the row's 2 bins"
    );

    sqlx::query("UPDATE stocks SET reserved = stock_lvl")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        wh.get(&w.main).await["utilization"],
        json!(0),
        "fully reserved = not occupied"
    );
}

/// Review round 1: bounds that used to end in a 500 or a silent change.
#[sqlx::test]
async fn stock_inputs_stay_in_range(pool: PgPool) {
    let w = world(pool.clone()).await;
    let (status, res) = w
        .mutate(json!({ "warehouse_id": w.main, "mutation_value": "10000000000000" }))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{res}");
    assert_eq!(
        res["errors"]["mutation_value"],
        json!(["The mutation value must not be greater than 1000000000000."])
    );

    let (status, _) = w
        .mutate(json!({ "warehouse_id": w.main, "mutation_value": "0.004" }))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(w.movements().await.is_empty(), "rounds to 0.00: no-op");

    let (status, res) = w
        .post(
            "set-stock-requirements",
            json!({ "warehouses": [{ "warehouse_id": w.main, "minimal_stock_level": 1,
                                     "maximum_stock_level": "2147483647.5" }] }),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{res}");
    assert_eq!(
        res["errors"]["warehouses.0.maximum_stock_level"],
        json!(["The warehouses.0.maximum stock level must not be greater than 2147483647."])
    );

    // A full-length reason plus the min/max prefix still fits the 255-char column.
    let (status, res) = w
        .post(
            "set-stock-levels",
            json!({ "warehouses": [{ "warehouse_id": w.main, "stock_lvl": 0,
                                     "minimal_stock_level": 3, "reason": "r".repeat(255) }] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{res}");
    let reason = w.movements().await.last().unwrap().4.clone().unwrap();
    assert_eq!(reason.chars().count(), 255);
    assert!(reason.starts_with("Min: Not set → 3.00. rrr"), "{reason}");

    // A huge grid can't overflow the utilization maths.
    let (status, res) = w
        .api
        .with_base("/warehouses")
        .update(
            &w.main,
            json!({ "name": "Main", "sections": 2147483647, "rows_per_sections": 2147483647,
                    "shelves_per_row": 2147483647, "bins_per_shelf": 2147483647 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{res}");
    let wh = w.api.with_base("/warehouses").get(&w.main).await;
    assert_eq!(wh["utilization"], json!(0));
}

/// Entries lock in one order (warehouse row first, then by bin), like moves: two calls with
/// the same slots in opposite order queue instead of deadlocking.
#[sqlx::test]
async fn parallel_set_levels_in_opposite_order_finish(pool: PgPool) {
    let w = world(pool).await;
    let (a, b) = (&w.bins[0].0, &w.bins[1].0);
    for (bin, value) in [(a, 5), (b, 5)] {
        w.mutate(json!({ "warehouse_id": w.main, "bin_id": bin, "mutation_value": value }))
            .await;
    }
    let mut set = tokio::task::JoinSet::new();
    for i in 0..12 {
        let (first, second) = if i % 2 == 0 { (a, b) } else { (b, a) };
        let entries = json!([
            { "warehouse_id": w.main, "bin_id": first, "stock_lvl": i, "reason": "x" },
            { "warehouse_id": w.main, "bin_id": second, "stock_lvl": i, "reason": "x" },
            { "warehouse_id": w.main, "stock_lvl": i, "reason": "x" },
        ]);
        let (app, token) = (w.api.app.clone(), w.api.owner.clone());
        let uri = format!(
            "/v1/workspace/{}/products/{}/set-stock-levels",
            w.api.ws, w.product
        );
        set.spawn(async move {
            send(
                &app,
                Method::POST,
                &uri,
                Some(json!({ "warehouses": entries })),
                Some(&token),
            )
            .await
        });
        let (app, token) = (w.api.app.clone(), w.api.owner.clone());
        let uri = format!(
            "/v1/workspace/{}/products/{}/move-stock-between-bins",
            w.api.ws, w.product
        );
        let body = json!({ "warehouse_id": w.main, "bin_id_from": second, "bin_id_to": first,
                           "quantity": "0.01", "reason": "m" });
        set.spawn(async move { send(&app, Method::POST, &uri, Some(body), Some(&token)).await });
    }
    let results = set.join_all().await;
    assert!(
        results
            .iter()
            .all(|(s, _)| *s == StatusCode::OK || *s == StatusCode::UNPROCESSABLE_ENTITY),
        "no deadlock 500s: {results:?}"
    );
}

/// Ids of another workspace never reach a write: 422 (or 404 for a storage location place).
#[sqlx::test]
async fn foreign_ids_are_rejected(pool: PgPool) {
    let w = world(pool).await;
    let (eve, eve_ws) = signup(&w.api.app, "eve@example.com", "evil").await;
    let uri = format!("/v1/workspace/{eve_ws}/warehouses");
    let (_, res) = send(
        &w.api.app,
        Method::POST,
        &uri,
        Some(json!({ "name": "Eve" })),
        Some(&eve),
    )
    .await;
    let foreign = res["data"]["warehouse_id"].as_str().unwrap().to_owned();

    let (status, res) = w
        .mutate(json!({ "warehouse_id": foreign, "mutation_value": 1 }))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{res}");
    let (status, res) = w
        .post(
            "set-stock-levels",
            json!({ "warehouses": [{ "warehouse_id": foreign, "stock_lvl": 1, "reason": "x" }] }),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{res}");
    let (status, res) = w
        .post(
            "set-stock-requirements",
            json!({ "warehouses": [{ "warehouse_id": w.main, "minimal_stock_level": 0,
                                     "maximum_stock_level": 1 }], "default_warehouse_id": foreign }),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{res}");
    let (status, res) = w
        .post(
            "move-stock-between-bins",
            json!({ "warehouse_id": foreign, "bin_id_to": w.bins[0].0, "quantity": 1, "reason": "x" }),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{res}");
    let (status, res) = w.delete(&format!("warehouse_id={foreign}")).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{res}");
    assert!(w.levels().await.is_empty());
}

/// Parallel first writes on a slot without a row meet on the unique index: no lost update.
#[sqlx::test]
async fn parallel_first_writes_on_an_empty_slot(pool: PgPool) {
    let w = world(pool).await;
    let bin = w.bins[1].0.clone();
    let mut set = tokio::task::JoinSet::new();
    for _ in 0..16 {
        let (app, token) = (w.api.app.clone(), w.api.owner.clone());
        let uri = format!("/v1/workspace/{}/products/{}/stocks", w.api.ws, w.product);
        let body = json!({ "warehouse_id": w.main, "bin_id": bin, "mutation_value": 1 });
        set.spawn(async move { send(&app, Method::POST, &uri, Some(body), Some(&token)).await });
    }
    let results = set.join_all().await;
    assert!(
        results.iter().all(|(s, _)| *s == StatusCode::OK),
        "{results:?}"
    );
    assert_eq!(w.levels().await, [(w.main.clone(), Some(bin), s("16.00"))]);
}

/// A row held past `lock_timeout` answers 503 with a retry hint instead of a logged 500.
#[sqlx::test]
async fn a_long_held_row_answers_busy(pool: PgPool) {
    let w = world(pool.clone()).await;
    w.mutate(json!({ "warehouse_id": w.main, "mutation_value": 1 }))
        .await;
    let mut holder = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM stocks FOR UPDATE")
        .execute(&mut *holder)
        .await
        .unwrap();

    let (status, res) = w
        .mutate(json!({ "warehouse_id": w.main, "mutation_value": 1 }))
        .await;

    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{res}");
    assert_eq!(
        res,
        json!({ "message": "The record is busy, please try again." })
    );
    holder.rollback().await.unwrap();
}

#[sqlx::test]
async fn stock_movements_filter_by_type(pool: PgPool) {
    let w = world(pool).await;
    w.mutate(json!({ "warehouse_id": w.main, "mutation_value": 3 }))
        .await;
    w.mutate(json!({ "warehouse_id": w.main, "mutation_value": 2 }))
        .await;
    w.mutate(json!({ "warehouse_id": w.main, "mutation_value": -1 }))
        .await;
    let (status, _) = w
        .post(
            "set-stock-requirements",
            json!({ "warehouses": [{ "warehouse_id": w.main, "minimal_stock_level": 1,
                                     "maximum_stock_level": 5 }] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    for (q, n) in [
        ("type=increase", 2),
        ("type=decrease", 1),
        ("type=set_requirements", 1),
        ("type=set_level", 0),
        ("type=increase,decrease", 3),
        ("type=decrease&warehouse_id=", 1),
    ] {
        let res = w.read(&format!("stock-movements?{q}")).await;
        assert_eq!(res["meta"]["total"], n, "{q}");
        assert_eq!(res["data"].as_array().unwrap().len(), n as usize, "{q}");
    }
    let res = w.read("stock-movements?type=decrease").await;
    assert_eq!(res["data"][0]["movement_type"], "decrease");

    for q in ["type=sold", "type=increase,,x"] {
        let (status, res) = w
            .api
            .call(
                Method::GET,
                &format!("/{}/stock-movements?{q}", w.product),
                None,
                &w.api.owner,
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{q}: {res}");
        assert!(res["errors"]["type"].is_array(), "{res}");
    }
}

/// A stock change retried with its Idempotency-Key (lost reply) moves stock once; another
/// body under the key is refused; without a key nothing changes.
#[sqlx::test]
async fn a_retried_stock_change_moves_stock_once(pool: PgPool) {
    let w = world(pool).await;
    let uri = format!("/v1/workspace/{}/products/{}/stocks", w.api.ws, w.product);
    let keyed = |body: Value, key: &'static str| {
        let (app, uri, token) = (w.api.app.clone(), uri.clone(), w.api.owner.clone());
        async move {
            let headers = [("idempotency-key", key)];
            common::send_raw(&app, Method::POST, &uri, Some(body), Some(&token), &headers).await
        }
    };
    let body = json!({ "warehouse_id": w.main, "mutation_value": 3 });
    let mut answers = Vec::new();
    for _ in 0..2 {
        let (status, res) = keyed(body.clone(), "k-stock-1").await;
        assert_eq!(status, StatusCode::OK, "{res:?}");
        answers.push(res);
    }
    assert_eq!(
        answers[0], answers[1],
        "the replay answers the first before/after"
    );
    assert_eq!(w.movements().await.len(), 1, "moved once");
    let (status, _) = keyed(
        json!({ "warehouse_id": w.main, "mutation_value": 4 }),
        "k-stock-1",
    )
    .await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "another body under the key"
    );
    assert_eq!(w.movements().await.len(), 1);
    // No key: every call moves, as before.
    w.mutate(body.clone()).await;
    w.mutate(body).await;
    assert_eq!(w.movements().await.len(), 3);

    let eve = w.api.as_new_owner("eve@example.com", "evil").await;
    let headers = [("idempotency-key", "k-stock-1")];
    let (status, _) = common::send_raw(
        &w.api.app,
        Method::POST,
        &format!("/v1/workspace/{}/products/{}/stocks", eve.ws, w.product),
        Some(json!({ "warehouse_id": w.main, "mutation_value": 3 })),
        Some(&eve.owner),
        &headers,
    )
    .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "acme's product under evil, never a replay"
    );
}

#[sqlx::test]
async fn set_stock_levels_keeps_holds_and_needs_a_tracked_product(pool: PgPool) {
    let w = world(pool.clone()).await;
    w.mutate(json!({ "warehouse_id": w.main, "mutation_value": 5 }))
        .await;
    sqlx::query(
        "UPDATE stocks SET reserved = 2
         WHERE warehouse_id = $1::uuid AND bin_id IS NULL AND lot_id IS NULL",
    )
    .bind(&w.main)
    .execute(&pool)
    .await
    .unwrap();
    let level = |v: &str| json!({ "warehouses": [{ "warehouse_id": w.main, "stock_lvl": v, "reason": "count" }] });

    let (status, res) = w.post("set-stock-levels", level("1.5")).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{res}");
    assert_eq!(
        res["errors"]["warehouses.0.stock_lvl"],
        json!(["The stock level can't be set below the 2 held for orders."])
    );
    let (status, res) = w.post("set-stock-levels", level("2")).await;
    assert_eq!(status, StatusCode::OK, "exactly what is held: {res}");

    let service = w
        .api
        .create(
            json!({ "name": "Fix", "price": 1, "type": "service" }),
            "product_id",
        )
        .await;
    let (status, res) = w
        .api
        .call(
            Method::POST,
            &format!("/{service}/set-stock-levels"),
            Some(level("4")),
            &w.api.owner,
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{res}");
    assert_eq!(
        res["errors"]["warehouses"],
        json!(["This product doesn't track stock."])
    );
    let rows: i64 =
        sqlx::query_scalar("SELECT count(*) FROM stock_movements WHERE product_id = $1::uuid")
            .bind(&service)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(rows, 0, "nothing written for an untracked product");
}
