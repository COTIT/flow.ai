//! SQL for orders and their lines. Writes run in the service's transaction; lines are written
//! in one statement (UNNEST) whatever the count. Web shipping: method prices per country, the
//! fee split over lines, and the shop's view of the parcel.

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde_json::Value;
use sqlx::{PgConnection, PgExecutor};

use crate::modules::{
    orders::dto::{CurrencySales, StorefrontShipping, StorefrontTracking},
    shipments::labels::TrackingEventResource,
};
use uuid::Uuid;

/// A catalog product as an order line prices it.
pub struct CatalogProduct {
    pub id: Uuid,
    pub name: String,
    /// Catalog price in minor units at the order's decimals; None past bigint.
    pub price_minor: Option<i64>,
    pub currency_id: Uuid,
    pub has_stock: bool,
    /// Sellable on the web shop: active, not archived.
    pub sellable: bool,
    pub vat: Decimal,
}

/// A live variant.
pub struct CatalogVariant {
    pub id: Uuid,
    pub product_id: Uuid,
    pub sku: Option<String>,
    /// Price in minor units at the order's decimals; None past bigint.
    pub price_minor: Option<i64>,
}

/// Live products of `ids` with their VAT rate (0 without a VAT group), price in minor units
/// at `dp` decimals rounded half away from zero.
pub async fn products(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    ids: &[Uuid],
    dp: i32,
) -> Result<Vec<CatalogProduct>, sqlx::Error> {
    sqlx::query_as!(
        CatalogProduct,
        r#"SELECT p.id, p.name,
                  CASE WHEN m.v BETWEEN -9223372036854775808 AND 9223372036854775807
                       THEN m.v::bigint END AS price_minor,
                  p.currency_id, p.has_stock,
                  (p.status = 'active' AND NOT p.archived) AS "sellable!",
                  coalesce(v.vat_amount, 0) AS "vat!"
           FROM products p
           CROSS JOIN LATERAL (SELECT money_round_div(p.price * 10::numeric ^ $3::int, 1) AS v) m
           LEFT JOIN vat_groups v ON v.workspace_id = p.workspace_id AND v.id = p.vat_group_id
                AND v.deleted_at IS NULL
           WHERE p.workspace_id = $1 AND p.id = ANY($2) AND p.deleted_at IS NULL"#,
        workspace_id,
        ids,
        dp,
    )
    .fetch_all(db)
    .await
}

/// Live variants of `ids`, price as in `products`.
pub async fn variants(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    ids: &[Uuid],
    dp: i32,
) -> Result<Vec<CatalogVariant>, sqlx::Error> {
    sqlx::query_as!(
        CatalogVariant,
        r#"SELECT id, product_id, sku,
                  CASE WHEN m.v BETWEEN -9223372036854775808 AND 9223372036854775807
                       THEN m.v::bigint END AS price_minor
           FROM product_variants
           CROSS JOIN LATERAL (SELECT money_round_div(price * 10::numeric ^ $3::int, 1) AS v) m
           WHERE workspace_id = $1 AND id = ANY($2) AND deleted_at IS NULL"#,
        workspace_id,
        ids,
        dp,
    )
    .fetch_all(db)
    .await
}

/// The main (default) live warehouse.
pub async fn default_warehouse(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        "SELECT id FROM warehouses
         WHERE workspace_id = $1 AND default_warehouse AND deleted_at IS NULL
         ORDER BY id LIMIT 1",
        workspace_id,
    )
    .fetch_optional(db)
    .await
}

/// A live warehouse of the workspace.
pub async fn warehouse_exists(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM warehouses
                          WHERE workspace_id = $1 AND id = $2 AND deleted_at IS NULL) AS "e!""#,
        workspace_id,
        id,
    )
    .fetch_one(db)
    .await
}

/// A header to insert.
pub struct NewOrder<'a> {
    pub number: &'a str,
    pub status: &'a str,
    pub source: &'a str,
    pub relation_id: Option<Uuid>,
    pub currency_id: Uuid,
    pub warehouse_id: Uuid,
    pub customer: Option<&'a Value>,
    pub reference: Option<&'a str>,
    pub note: Option<&'a str>,
    pub expires_at: Option<DateTime<Utc>>,
    pub created_by: Option<Uuid>,
    pub app_key_id: Option<Uuid>,
}

/// Insert a header; its id.
pub async fn insert(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    o: &NewOrder<'_>,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar!(
        "INSERT INTO orders (workspace_id, number, status, source, relation_id, currency_id,
                             warehouse_id, customer, reference, note, expires_at, created_by,
                             app_key_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)
         RETURNING id",
        workspace_id,
        o.number,
        o.status,
        o.source,
        o.relation_id,
        o.currency_id,
        o.warehouse_id,
        o.customer,
        o.reference,
        o.note,
        o.expires_at,
        o.created_by,
        o.app_key_id,
    )
    .fetch_one(conn)
    .await
}

/// A priced line to write.
pub struct NewLine {
    pub product_id: Uuid,
    pub product_variant_id: Option<Uuid>,
    pub title: String,
    pub quantity: Decimal,
    pub unit_price: i64,
    pub vat_rate: Decimal,
    pub discount: Decimal,
    pub line_excl: i64,
    pub line_vat: i64,
    pub tracked: bool,
    /// Active books: the line's tax components (`tax_profiles::sale`), snapshotted on write.
    pub taxes: Option<Value>,
}

/// Replace the order's lines with `lines` (positions 1..) and store its totals.
pub async fn write_lines(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    order_id: Uuid,
    lines: &[NewLine],
    totals: (i64, i64, i64),
    summary: &Value,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "DELETE FROM order_lines WHERE workspace_id = $1 AND order_id = $2",
        workspace_id,
        order_id,
    )
    .execute(&mut *conn)
    .await?;
    let col = |f: fn(&NewLine) -> Uuid| lines.iter().map(f).collect::<Vec<_>>();
    let positions: Vec<i32> = (1..=i32::try_from(lines.len()).unwrap_or(i32::MAX)).collect();
    sqlx::query!(
        "INSERT INTO order_lines (workspace_id, order_id, position, product_id,
                                  product_variant_id, title, quantity, unit_price, vat_rate,
                                  discount_percentage, line_excl, line_vat, tracked)
         SELECT $1, $2, * FROM UNNEST($3::int[], $4::uuid[], $5::uuid[], $6::text[],
                                      $7::numeric[], $8::bigint[], $9::numeric[], $10::numeric[],
                                      $11::bigint[], $12::bigint[], $13::bool[])",
        workspace_id,
        order_id,
        &positions,
        &col(|l| l.product_id),
        &lines
            .iter()
            .map(|l| l.product_variant_id)
            .collect::<Vec<_>>() as &[Option<Uuid>],
        &lines.iter().map(|l| l.title.clone()).collect::<Vec<_>>(),
        &lines.iter().map(|l| l.quantity).collect::<Vec<_>>(),
        &lines.iter().map(|l| l.unit_price).collect::<Vec<_>>(),
        &lines.iter().map(|l| l.vat_rate).collect::<Vec<_>>(),
        &lines.iter().map(|l| l.discount).collect::<Vec<_>>(),
        &lines.iter().map(|l| l.line_excl).collect::<Vec<_>>(),
        &lines.iter().map(|l| l.line_vat).collect::<Vec<_>>(),
        &lines.iter().map(|l| l.tracked).collect::<Vec<_>>(),
    )
    .execute(&mut *conn)
    .await?;
    let taxes: Vec<Value> = lines.iter().filter_map(|l| l.taxes.clone()).collect();
    if !taxes.is_empty() {
        let ids = sqlx::query_scalar!(
            "SELECT id FROM order_lines WHERE workspace_id = $1 AND order_id = $2 ORDER BY position",
            workspace_id,
            order_id,
        )
        .fetch_all(&mut *conn)
        .await?;
        crate::modules::tax_profiles::sale::snapshot_order_lines(conn, workspace_id, &ids, &taxes)
            .await?;
    }
    sqlx::query!(
        "UPDATE orders SET subtotal = $3, vat = $4, total = $5, summary = $6, updated_at = now()
         WHERE workspace_id = $1 AND id = $2",
        workspace_id,
        order_id,
        totals.0,
        totals.1,
        totals.2,
        summary,
    )
    .execute(conn)
    .await
    .map(|_| ())
}

/// An order header.
pub struct OrderRow {
    pub id: Uuid,
    pub number: String,
    pub status: String,
    pub source: String,
    pub relation_id: Option<Uuid>,
    pub currency_id: Uuid,
    pub currency: String,
    pub decimals: i16,
    pub warehouse_id: Uuid,
    pub customer: Option<Value>,
    pub reference: Option<String>,
    pub note: Option<String>,
    pub subtotal: i64,
    pub vat: i64,
    pub total: i64,
    pub summary: Value,
    pub expires_at: Option<DateTime<Utc>>,
    pub paid_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
    pub cancelled_at: Option<DateTime<Utc>>,
    pub confirmed_at: Option<DateTime<Utc>>,
    pub picked_at: Option<DateTime<Utc>>,
    pub invoice_id: Option<Uuid>,
    /// The linked invoice's status, read with the order (no order state of its own).
    pub invoice_status: Option<String>,
    /// Relation company name or alias, else the web customer's name.
    pub customer_name: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// The header under a row lock (first in every write's lock order).
pub async fn lock(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    id: Uuid,
) -> Result<Option<OrderRow>, sqlx::Error> {
    sqlx::query_as!(
        OrderRow,
        r#"SELECT o.id, o.number, o.status, o.source, o.relation_id, o.currency_id,
                  upper(c.asset_type) AS "currency!", c.decimals, o.warehouse_id, o.customer,
                  o.reference, o.note, o.subtotal, o.vat, o.total, o.summary, o.expires_at,
                  o.paid_at, o.completed_at, o.cancelled_at, o.invoice_id,
                  (SELECT i.status FROM invoices i
                   WHERE i.workspace_id = o.workspace_id AND i.id = o.invoice_id) AS invoice_status,
                  coalesce((SELECT coalesce(nullif(r.company_name, ''), nullif(r.alias, ''))
                            FROM relations r
                            WHERE r.workspace_id = o.workspace_id AND r.id = o.relation_id),
                           nullif(o.customer ->> 'name', '')) AS customer_name,
                  o.created_at,
                  o.confirmed_at, o.picked_at,
                  o.updated_at
           FROM orders o JOIN currencies c ON c.workspace_id = o.workspace_id AND c.id = o.currency_id
           WHERE o.workspace_id = $1 AND o.id = $2
           FOR UPDATE OF o"#,
        workspace_id,
        id,
    )
    .fetch_optional(conn)
    .await
}

/// One header.
pub async fn find(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    id: Uuid,
) -> Result<Option<OrderRow>, sqlx::Error> {
    sqlx::query_as!(
        OrderRow,
        r#"SELECT o.id, o.number, o.status, o.source, o.relation_id, o.currency_id,
                  upper(c.asset_type) AS "currency!", c.decimals, o.warehouse_id, o.customer,
                  o.reference, o.note, o.subtotal, o.vat, o.total, o.summary, o.expires_at,
                  o.paid_at, o.completed_at, o.cancelled_at, o.invoice_id,
                  (SELECT i.status FROM invoices i
                   WHERE i.workspace_id = o.workspace_id AND i.id = o.invoice_id) AS invoice_status,
                  coalesce((SELECT coalesce(nullif(r.company_name, ''), nullif(r.alias, ''))
                            FROM relations r
                            WHERE r.workspace_id = o.workspace_id AND r.id = o.relation_id),
                           nullif(o.customer ->> 'name', '')) AS customer_name,
                  o.created_at,
                  o.confirmed_at, o.picked_at,
                  o.updated_at
           FROM orders o JOIN currencies c ON c.workspace_id = o.workspace_id AND c.id = o.currency_id
           WHERE o.workspace_id = $1 AND o.id = $2"#,
        workspace_id,
        id,
    )
    .fetch_optional(db)
    .await
}

/// List filter: one status, created in `[created_from, created_to)`.
pub struct ListFilter<'a> {
    /// One status.
    pub status: Option<&'a str>,
    /// One customer.
    pub relation_id: Option<Uuid>,
    /// Created at or after.
    pub created_from: Option<DateTime<Utc>>,
    /// Created before.
    pub created_to: Option<DateTime<Utc>>,
}

/// A page of headers, newest first; `total` counts every match.
pub async fn list(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    f: &ListFilter<'_>,
    limit: i64,
    offset: i64,
) -> Result<(Vec<OrderRow>, i64), sqlx::Error> {
    let rows = sqlx::query!(
        r#"SELECT o.id, o.number, o.status, o.source, o.relation_id, o.currency_id,
                  upper(c.asset_type) AS "currency!", c.decimals, o.warehouse_id, o.customer,
                  o.reference, o.note, o.subtotal, o.vat, o.total, o.summary, o.expires_at,
                  o.paid_at, o.completed_at, o.cancelled_at, o.invoice_id,
                  (SELECT i.status FROM invoices i
                   WHERE i.workspace_id = o.workspace_id AND i.id = o.invoice_id) AS invoice_status,
                  coalesce((SELECT coalesce(nullif(r.company_name, ''), nullif(r.alias, ''))
                            FROM relations r
                            WHERE r.workspace_id = o.workspace_id AND r.id = o.relation_id),
                           nullif(o.customer ->> 'name', '')) AS customer_name,
                  o.created_at,
                  o.confirmed_at, o.picked_at,
                  o.updated_at, count(*) OVER () AS "total_rows!"
           FROM orders o JOIN currencies c ON c.workspace_id = o.workspace_id AND c.id = o.currency_id
           WHERE o.workspace_id = $1 AND ($2::text IS NULL OR o.status = $2)
             AND ($5::timestamptz IS NULL OR o.created_at >= $5)
             AND ($6::timestamptz IS NULL OR o.created_at < $6)
             AND ($7::uuid IS NULL OR o.relation_id = $7)
           ORDER BY o.created_at DESC, o.id DESC
           LIMIT $3 OFFSET $4"#,
        workspace_id,
        f.status,
        limit,
        offset,
        f.created_from,
        f.created_to,
        f.relation_id,
    )
    .fetch_all(db)
    .await?;
    let total = rows.first().map_or(0, |r| r.total_rows);
    let rows = rows
        .into_iter()
        .map(|r| OrderRow {
            id: r.id,
            number: r.number,
            status: r.status,
            source: r.source,
            relation_id: r.relation_id,
            currency_id: r.currency_id,
            currency: r.currency,
            decimals: r.decimals,
            warehouse_id: r.warehouse_id,
            customer: r.customer,
            reference: r.reference,
            note: r.note,
            subtotal: r.subtotal,
            vat: r.vat,
            total: r.total,
            summary: r.summary,
            expires_at: r.expires_at,
            paid_at: r.paid_at,
            completed_at: r.completed_at,
            cancelled_at: r.cancelled_at,
            confirmed_at: r.confirmed_at,
            picked_at: r.picked_at,
            invoice_id: r.invoice_id,
            invoice_status: r.invoice_status,
            customer_name: r.customer_name,
            created_at: r.created_at,
            updated_at: r.updated_at,
        })
        .collect();
    Ok((rows, total))
}

/// Count of orders matching (page past the end).
pub async fn count(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    f: &ListFilter<'_>,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM orders
           WHERE workspace_id = $1 AND ($2::text IS NULL OR status = $2)
             AND ($3::timestamptz IS NULL OR created_at >= $3)
             AND ($4::timestamptz IS NULL OR created_at < $4)
             AND ($5::uuid IS NULL OR relation_id = $5)"#,
        workspace_id,
        f.status,
        f.created_from,
        f.created_to,
        f.relation_id,
    )
    .fetch_one(db)
    .await
}

/// An order line.
pub struct LineRow {
    pub id: Uuid,
    pub order_id: Uuid,
    pub product_id: Uuid,
    pub product_variant_id: Option<Uuid>,
    pub title: String,
    pub quantity: Decimal,
    pub unit_price: i64,
    pub vat_rate: Decimal,
    pub discount_percentage: Decimal,
    pub line_excl: i64,
    pub line_vat: i64,
    pub tracked: bool,
    pub picked: Decimal,
    pub deducted: Decimal,
    pub returned: Decimal,
    /// One unit incl VAT at the order's decimals (`money_unit_gross`); None past range.
    pub unit_price_gross: Option<i64>,
}

/// Lines of `order_ids` in display order.
pub async fn lines(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    order_ids: &[Uuid],
) -> Result<Vec<LineRow>, sqlx::Error> {
    sqlx::query_as!(
        LineRow,
        "SELECT l.id, l.order_id, l.product_id, l.product_variant_id, l.title, l.quantity,
                l.unit_price, l.vat_rate, l.discount_percentage, l.line_excl, l.line_vat,
                l.tracked, l.picked, l.deducted, l.returned,
                money_unit_gross(l.unit_price, l.vat_rate, c.decimals) AS unit_price_gross
         FROM order_lines l
         JOIN orders o ON o.workspace_id = l.workspace_id AND o.id = l.order_id
         JOIN currencies c ON c.workspace_id = o.workspace_id AND c.id = o.currency_id
         WHERE l.workspace_id = $1 AND l.order_id = ANY($2)
         ORDER BY l.order_id, l.position, l.id",
        workspace_id,
        order_ids,
    )
    .fetch_all(db)
    .await
}

/// Move an order to `status` and stamp the matching time. `confirmed_at` is stamped the first
/// time it becomes `open` or `completed`.
pub async fn set_status(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    id: Uuid,
    status: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE orders SET status = $3, updated_at = now(),
             expires_at = CASE WHEN $3 = 'awaiting_payment' THEN expires_at END,
             completed_at = CASE WHEN $3 = 'completed' THEN now() ELSE completed_at END,
             confirmed_at = CASE WHEN $3 IN ('open', 'completed') THEN coalesce(confirmed_at, now())
                                 ELSE confirmed_at END,
             cancelled_at = CASE WHEN $3 = 'cancelled' THEN now()
                                 WHEN $3 = 'open' THEN NULL ELSE cancelled_at END
         WHERE workspace_id = $1 AND id = $2",
        workspace_id,
        id,
        status,
    )
    .execute(conn)
    .await
    .map(|_| ())
}

/// Stamp `picked_at` once: every line is now picked in full.
pub async fn stamp_picked(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE orders SET picked_at = coalesce(picked_at, now()), updated_at = now()
         WHERE workspace_id = $1 AND id = $2",
        workspace_id,
        id,
    )
    .execute(conn)
    .await
    .map(|_| ())
}

/// Set lines' picked/deducted/returned to the given absolute values.
pub async fn set_line_quantities(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    rows: &[(Uuid, Decimal, Decimal, Decimal)],
) -> Result<(), sqlx::Error> {
    let ids: Vec<Uuid> = rows.iter().map(|r| r.0).collect();
    let picked: Vec<Decimal> = rows.iter().map(|r| r.1).collect();
    let deducted: Vec<Decimal> = rows.iter().map(|r| r.2).collect();
    let returned: Vec<Decimal> = rows.iter().map(|r| r.3).collect();
    sqlx::query!(
        "UPDATE order_lines l SET picked = u.p, deducted = u.d, returned = u.r, updated_at = now()
         FROM UNNEST($2::uuid[], $3::numeric[], $4::numeric[], $5::numeric[]) AS u(id, p, d, r)
         WHERE l.workspace_id = $1 AND l.id = u.id",
        workspace_id,
        &ids,
        &picked,
        &deducted,
        &returned,
    )
    .execute(conn)
    .await
    .map(|_| ())
}

/// Header fields any status may change.
pub async fn update_header(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    id: Uuid,
    relation_id: Option<Uuid>,
    warehouse_id: Uuid,
    reference: Option<&str>,
    note: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE orders SET relation_id = $3, warehouse_id = $4, reference = $5, note = $6,
                           updated_at = now()
         WHERE workspace_id = $1 AND id = $2",
        workspace_id,
        id,
        relation_id,
        warehouse_id,
        reference,
        note,
    )
    .execute(conn)
    .await
    .map(|_| ())
}

/// Delete a draft (its lines cascade).
pub async fn delete(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "DELETE FROM orders WHERE workspace_id = $1 AND id = $2",
        workspace_id,
        id,
    )
    .execute(conn)
    .await
    .map(|_| ())
}

/// Link the order to the invoice made from it.
pub async fn set_invoice(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    id: Uuid,
    invoice_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE orders SET invoice_id = $3, updated_at = now() WHERE workspace_id = $1 AND id = $2",
        workspace_id,
        id,
        invoice_id,
    )
    .execute(conn)
    .await
    .map(|_| ())
}

/// How a page's orders were paid: `cash`/`card` (till sale) or `online` (a paid provider
/// payment); orders without either are absent.
pub async fn payment_methods(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    order_ids: &[Uuid],
) -> Result<Vec<(Uuid, String)>, sqlx::Error> {
    let rows = sqlx::query!(
        r#"SELECT s.order_id AS "order_id!", s.method AS "method!" FROM till_sales s
           WHERE s.workspace_id = $1 AND s.order_id = ANY($2)
           UNION
           SELECT p.order_id, 'online' FROM order_payments p
           WHERE p.workspace_id = $1 AND p.order_id = ANY($2) AND p.kind = 'payment'
             AND p.status = 'paid'"#,
        workspace_id,
        order_ids,
    )
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|r| (r.order_id, r.method)).collect())
}

/// A lot an order holds or took units of, per product.
pub struct OrderLotRow {
    pub order_id: Uuid,
    pub product_id: Uuid,
    pub lot_id: Uuid,
    pub code: String,
    pub quantity: Decimal,
}

/// The lots a page's orders hold (reservations) or took (ledger decreases), per product, by
/// lot code. No-lot stock is left out.
pub async fn order_lots(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    order_ids: &[Uuid],
) -> Result<Vec<OrderLotRow>, sqlx::Error> {
    sqlx::query_as!(
        OrderLotRow,
        r#"SELECT x.order_id AS "order_id!", x.product_id AS "product_id!",
                  l.id AS lot_id, l.code, sum(x.q)::numeric(19,2) AS "quantity!"
           FROM (SELECT m.related_id AS order_id, m.product_id, m.lot_id, -m.quantity_change AS q
                 FROM stock_movements m
                 WHERE m.workspace_id = $1 AND m.related_domain = 'order'
                   AND m.related_id = ANY($2) AND m.lot_id IS NOT NULL
                   AND m.quantity_change < 0
                 UNION ALL
                 SELECT r.related_id, r.product_id, s.lot_id, r.quantity
                 FROM stock_reservations r
                 JOIN stocks s ON s.workspace_id = r.workspace_id AND s.id = r.stock_id
                 WHERE r.workspace_id = $1 AND r.related_domain = 'order'
                   AND r.related_id = ANY($2) AND s.lot_id IS NOT NULL) x
           JOIN lots l ON l.workspace_id = $1 AND l.id = x.lot_id
           GROUP BY x.order_id, x.product_id, l.id, l.code
           ORDER BY l.code, l.id"#,
        workspace_id,
        order_ids,
    )
    .fetch_all(db)
    .await
}

// shortcut: scans the workspace's orders (no index on the sold-at expression); add one when a
// workspace passes ~100k orders.
/// Orders sold in `[from, to)` per currency: status `open`, `completed`, `partially_returned`
/// or `returned`, at `confirmed_at`, else `paid_at`, `completed_at`, `created_at` (older
/// orders have no `confirmed_at`).
pub async fn sales_summary(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
    source: Option<&str>,
) -> Result<Vec<CurrencySales>, sqlx::Error> {
    sqlx::query_as!(
        CurrencySales,
        r#"SELECT upper(c.asset_type) AS "currency!", c.decimals, count(*) AS "orders!",
                  sum(o.total)::bigint AS "gross_total!",
                  sum(o.subtotal)::bigint AS "net_total!", sum(o.vat)::bigint AS "vat_total!",
                  coalesce(sum(r.amount), 0)::bigint AS "refunded_total!"
           FROM orders o
           JOIN currencies c ON c.workspace_id = o.workspace_id AND c.id = o.currency_id
           LEFT JOIN LATERAL (
               SELECT sum(p.amount) AS amount FROM order_payments p
               WHERE p.workspace_id = o.workspace_id AND p.order_id = o.id
                 AND p.kind = 'refund' AND p.status = 'refunded') r ON true
           WHERE o.workspace_id = $1
             AND o.status IN ('open', 'completed', 'partially_returned', 'returned')
             AND coalesce(o.confirmed_at, o.paid_at, o.completed_at, o.created_at) >= $2
             AND coalesce(o.confirmed_at, o.paid_at, o.completed_at, o.created_at) < $3
             AND ($4::text IS NULL OR o.source = $4)
           GROUP BY c.asset_type, c.decimals
           ORDER BY 1"#,
        workspace_id,
        from,
        to,
        source,
    )
    .fetch_all(db)
    .await
}

/// One `price_lines` row in minor units (`money_minor`); None past bigint.
pub struct MinorLine {
    pub n: i32,
    pub excl: Option<i64>,
    pub line_vat: Option<i64>,
    pub rate: Decimal,
    pub rate_first: i32,
    pub rate_base: Option<i64>,
    pub rate_vat: Option<i64>,
    pub excl_total: Option<i64>,
    pub vat_total: Option<i64>,
    pub total: Option<i64>,
    pub overflow_at: Option<i32>,
}

/// Price order lines in Postgres (`price_lines`) and return minor units at `dp`.
pub async fn price_lines_minor(
    db: impl PgExecutor<'_>,
    dp: u32,
    lines: &[crate::modules::pricing::engine::Line],
) -> Result<Vec<MinorLine>, sqlx::Error> {
    let col = |f: fn(&crate::modules::pricing::engine::Line) -> Decimal| {
        lines.iter().map(f).collect::<Vec<_>>()
    };
    let no_purchase: Vec<Option<Decimal>> = vec![None; lines.len()];
    sqlx::query_as!(
        MinorLine,
        r#"SELECT n AS "n!", money_minor(excl, $1) AS excl,
                  money_minor(line_vat, $1) AS line_vat, rate AS "rate!",
                  rate_first AS "rate_first!", money_minor(rate_base, $1) AS rate_base,
                  money_minor(rate_vat, $1) AS rate_vat, money_minor(excl_total, $1) AS excl_total,
                  money_minor(vat_total, $1) AS vat_total, money_minor(total, $1) AS total,
                  overflow_at
           FROM price_lines($1, $2, $3, $4, $5, $6, $7) ORDER BY n"#,
        dp as i32,
        &col(|l| l.quantity),
        &col(|l| l.price),
        &col(|l| l.vat),
        &col(|l| l.discount),
        &no_purchase as &[Option<Decimal>],
        &vec![false; lines.len()],
    )
    .fetch_all(db)
    .await
}

/// A selectable shipment method priced for one country.
pub struct ShippingOption {
    pub id: Uuid,
    pub name: String,
    /// Country price excl tax in minor units at the order's decimals; None past bigint.
    pub price_minor: Option<i64>,
    pub lead_time_hours: Option<i32>,
    pub delivery_days: Option<i32>,
}

/// Live selectable methods (`method` = only that one) with a price for `country`, its first
/// `countries` row; price in minor units at `dp`, cheapest first.
pub async fn shipping_options(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    country: &str,
    dp: i32,
    method: Option<Uuid>,
) -> Result<Vec<ShippingOption>, sqlx::Error> {
    sqlx::query_as!(
        ShippingOption,
        r#"SELECT m.id, m.name,
                  CASE WHEN x.v BETWEEN -9223372036854775808 AND 9223372036854775807
                       THEN x.v::bigint END AS price_minor,
                  c.lead AS lead_time_hours, ceil(c.lead / 24.0)::int AS delivery_days
           FROM shipment_methods m
           CROSS JOIN LATERAL (
               SELECT e -> 'price' AS price,
                      CASE WHEN (e ->> 'lead_time_hours')::numeric <= 2147483647
                           THEN (e ->> 'lead_time_hours')::int END AS lead
               FROM jsonb_array_elements(coalesce(m.countries, '[]')) WITH ORDINALITY r(e, i)
               WHERE e ->> 'country' = $2 AND jsonb_typeof(e -> 'price') IN ('number', 'string')
               ORDER BY i LIMIT 1) c
           CROSS JOIN LATERAL (
               SELECT money_round_div((c.price #>> '{}')::numeric * 10::numeric ^ $3::int, 1) AS v) x
           WHERE m.workspace_id = $1 AND m.can_be_selected AND m.deleted_at IS NULL
             AND ($4::uuid IS NULL OR m.id = $4)
           ORDER BY 3, m.name, m.id"#,
        workspace_id,
        country,
        dp,
        method,
    )
    .fetch_all(db)
    .await
}

/// `net` split over `amounts` in proportion (equal shares when all are 0), cumulative rounding
/// half away from zero so the shares sum to `net` exactly.
pub async fn split_shipping(
    db: impl PgExecutor<'_>,
    net: i64,
    amounts: &[i64],
) -> Result<Vec<i64>, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT coalesce(array_agg(
                      (money_round_div($1::int8 * cum, tot)
                       - money_round_div($1::int8 * (cum - w), tot))::int8 ORDER BY o),
                  '{}') AS "shares!"
           FROM (SELECT o, w, sum(w) OVER (ORDER BY o) AS cum, sum(w) OVER () AS tot
                 FROM (SELECT o, CASE WHEN sum(x) OVER () > 0 THEN x ELSE 1 END::numeric AS w
                       FROM unnest($2::int8[]) WITH ORDINALITY u(x, o)) a) b"#,
        net,
        amounts,
    )
    .fetch_one(db)
    .await
}

/// Σ `amounts`, in SQL.
pub async fn sum_minor(db: impl PgExecutor<'_>, amounts: &[i64]) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT coalesce(sum(x), 0)::int8 AS "sum!" FROM unnest($1::int8[]) u(x)"#,
        amounts
    )
    .fetch_one(db)
    .await
}

/// Store the order's delivery speed and its fee (already in its totals).
pub async fn set_shipping(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    id: Uuid,
    method: Uuid,
    net: i64,
    vat: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE orders SET shipment_method_id = $3, shipping_net = $4, shipping_vat = $5
         WHERE workspace_id = $1 AND id = $2",
        workspace_id,
        id,
        method,
        net,
        vat,
    )
    .execute(db)
    .await
    .map(|_| ())
}

/// The order's delivery speed and fee; lead time read now from the method for the order's
/// country (shipping address, else billing).
// shortcut: name and lead time are live, not snapshotted; snapshot them if methods get edited mid-order.
pub async fn order_shipping(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    id: Uuid,
) -> Result<Option<StorefrontShipping>, sqlx::Error> {
    sqlx::query_as!(
        StorefrontShipping,
        r#"SELECT m.id AS "shipment_method_id!", m.name AS "name!",
                  c.lead AS lead_time_hours, o.shipping_net AS "net!", o.shipping_vat AS "vat!",
                  (o.shipping_net + o.shipping_vat)::int8 AS "gross!"
           FROM orders o
           JOIN shipment_methods m ON m.workspace_id = o.workspace_id AND m.id = o.shipment_method_id
           LEFT JOIN LATERAL (
               SELECT CASE WHEN (e ->> 'lead_time_hours')::numeric <= 2147483647
                           THEN (e ->> 'lead_time_hours')::int END AS lead
               FROM jsonb_array_elements(coalesce(m.countries, '[]')) WITH ORDINALITY r(e, i)
               WHERE e ->> 'country' = coalesce(o.customer -> 'shipping_address' ->> 'country',
                                                o.customer -> 'billing_address' ->> 'country')
               ORDER BY i LIMIT 1) c ON true
           WHERE o.workspace_id = $1 AND o.id = $2"#,
        workspace_id,
        id,
    )
    .fetch_optional(db)
    .await
}

/// The order's live label (newest), header only.
struct LiveLabel {
    id: Uuid,
    carrier: String,
    service: String,
    tracking_code: Option<String>,
    public_url: Option<String>,
    status: String,
    status_detail: Option<String>,
    updated_at: Option<DateTime<Utc>>,
}

/// The parcel of the order's newest live label with its latest 100 scans, newest first.
// shortcut: one parcel per web order shown; list every label once split shipments reach the shop.
pub async fn order_tracking(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    order_id: Uuid,
) -> Result<Option<StorefrontTracking>, sqlx::Error> {
    let Some(l) = sqlx::query_as!(
        LiveLabel,
        r#"SELECT l.id, l.carrier, l.service, l.tracking_code, l.public_url, l.tracker_status AS status,
                  l.tracker_status_detail AS status_detail, l.provider_updated_at AS updated_at
           FROM shipment_labels l
           JOIN shipments s ON s.workspace_id = l.workspace_id AND s.id = l.shipment_id
           WHERE l.workspace_id = $1 AND s.order_id = $2 AND l.status = 'purchased'
           ORDER BY l.purchased_at DESC, l.id DESC LIMIT 1"#,
        workspace_id,
        order_id,
    )
    .fetch_optional(&mut *conn)
    .await?
    else {
        return Ok(None);
    };
    let events = sqlx::query_as!(
        TrackingEventResource,
        "SELECT occurred_at, status, status_detail, message, city, country
         FROM shipment_tracking_events WHERE workspace_id = $1 AND label_id = $2
         ORDER BY occurred_at DESC, id DESC LIMIT 100",
        workspace_id,
        l.id,
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(Some(StorefrontTracking {
        carrier: l.carrier,
        service: l.service,
        tracking_code: l.tracking_code,
        public_url: l.public_url,
        status: l.status,
        status_detail: l.status_detail,
        updated_at: l.updated_at,
        events,
    }))
}

/// The order's shipping fee split over its lines like checkout did ([`split_shipping`] over
/// `line_excl` in position order), summed per VAT rate in first-seen order: (rate, net).
pub async fn shipping_per_rate(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    order_id: Uuid,
) -> Result<Vec<(Decimal, i64)>, sqlx::Error> {
    let lines = sqlx::query!(
        r#"SELECT l.line_excl, l.vat_rate, o.shipping_net
           FROM order_lines l
           JOIN orders o ON o.workspace_id = l.workspace_id AND o.id = l.order_id
           WHERE l.workspace_id = $1 AND l.order_id = $2 AND o.shipping_net > 0
           ORDER BY l.position"#,
        workspace_id,
        order_id,
    )
    .fetch_all(&mut *conn)
    .await?;
    let Some(net) = lines.first().map(|l| l.shipping_net) else {
        return Ok(Vec::new());
    };
    let amounts: Vec<i64> = lines.iter().map(|l| l.line_excl).collect();
    let rates: Vec<Decimal> = lines.iter().map(|l| l.vat_rate).collect();
    let shares = split_shipping(&mut *conn, net, &amounts).await?;
    let rows = sqlx::query!(
        r#"SELECT r AS "rate!", sum(x)::int8 AS "net!"
           FROM unnest($1::numeric[], $2::int8[]) WITH ORDINALITY u(r, x, o)
           GROUP BY r ORDER BY min(o)"#,
        &rates,
        &shares,
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows.into_iter().map(|r| (r.rate, r.net)).collect())
}
