//! Stock port for in-process callers (Office provider, workflows; contracts §15.4).

use rust_decimal::Decimal;
use sqlx::PgConnection;
use uuid::Uuid;

use super::repo;
use crate::modules::permissions::port::PortError;

/// Live warehouses among `ids`.
pub async fn warehouses(
    conn: &mut PgConnection,
    ws: Uuid,
    ids: &[Uuid],
) -> Result<Vec<Uuid>, PortError> {
    Ok(repo::live_warehouses(&mut *conn, ws, ids).await?)
}

/// Live products among `ids`.
pub async fn products(
    conn: &mut PgConnection,
    ws: Uuid,
    ids: &[Uuid],
) -> Result<Vec<Uuid>, PortError> {
    Ok(sqlx::query_scalar!(
        "SELECT id FROM products WHERE workspace_id = $1 AND id = ANY($2) AND deleted_at IS NULL",
        ws,
        ids
    )
    .fetch_all(&mut *conn)
    .await?)
}

/// On hand per (product, warehouse): warehouse, bin and lot rows summed in SQL. Pairs without
/// a stock row are absent.
pub async fn on_hand(
    conn: &mut PgConnection,
    ws: Uuid,
    products: &[Uuid],
    warehouses: &[Uuid],
) -> Result<Vec<(Uuid, Uuid, Decimal)>, PortError> {
    let rows = sqlx::query!(
        r#"SELECT product_id, warehouse_id, sum(stock_lvl) AS "qty!" FROM stocks
           WHERE workspace_id = $1 AND deleted_at IS NULL
             AND product_id = ANY($2) AND warehouse_id = ANY($3)
           GROUP BY product_id, warehouse_id"#,
        ws,
        products,
        warehouses
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| (r.product_id, r.warehouse_id, r.qty))
        .collect())
}

/// One product × warehouse below its minimum (WF-06 with Sayla Office, contracts §15.9).
/// Quantities in the base unit; money in major units of the supplier's last order currency.
#[derive(Debug, Clone)]
pub struct Need {
    pub product_id: Uuid,
    pub product_name: String,
    pub warehouse_id: Uuid,
    pub warehouse_name: String,
    pub available: Decimal,
    pub minimum: Decimal,
    pub maximum: Decimal,
    pub on_order: Decimal,
    pub qty: Decimal,
    pub supplier_id: Option<Uuid>,
    pub supplier_name: Option<String>,
    pub unit_price: Option<Decimal>,
    pub currency_id: Option<Uuid>,
    pub currency_code: Option<String>,
    pub est_cost: Option<Decimal>,
}

/// Replenishment needs, all in SQL: `available = Σ(stock − reserved) < Σ minimum`, `qty = Σ maximum
/// − available − open PO quantity` (draft and confirmed lines not yet received or closed) when
/// above 0. Supplier, base-unit price and currency come from the product's last confirmed order
/// (D-N5); `est_cost` is rounded to that currency. `only` narrows to one product × warehouse.
/// Reads purchase lines too: on-order belongs to the stock question, not to purchasing.
pub async fn replenish_needs(
    conn: &mut PgConnection,
    ws: Uuid,
    only: Option<(Uuid, Uuid)>,
) -> Result<Vec<Need>, PortError> {
    let (product, warehouse) = only.unzip();
    let rows = sqlx::query!(
        r#"WITH s AS (
             SELECT product_id, warehouse_id, sum(stock_lvl - reserved) AS available,
                    sum(minimal_stock_level)::numeric AS minimum,
                    sum(maximum_stock_level)::numeric AS maximum
             FROM stocks
             WHERE workspace_id = $1 AND deleted_at IS NULL
               AND ($2::uuid IS NULL OR (product_id = $2 AND warehouse_id = $3))
             GROUP BY product_id, warehouse_id
           ), o AS (
             SELECT l.product_id, coalesce(l.warehouse_id, po.default_warehouse_id) AS warehouse_id,
                    sum(l.base_quantity - l.received_quantity - l.closed_quantity) AS qty
             FROM purchase_order_lines l
             JOIN purchase_orders po ON po.workspace_id = l.workspace_id AND po.id = l.purchase_order_id
             WHERE l.workspace_id = $1 AND po.state IN ('draft', 'confirmed')
             GROUP BY 1, 2
           ), n AS (
             SELECT s.*, coalesce(o.qty, 0) AS on_order,
                    s.maximum - s.available - coalesce(o.qty, 0) AS qty
             FROM s LEFT JOIN o ON o.product_id = s.product_id AND o.warehouse_id = s.warehouse_id
             WHERE s.available < s.minimum
           )
           SELECT n.product_id, p.name AS product_name, n.warehouse_id, w.name AS warehouse_name,
                  n.available AS "available!", n.minimum AS "minimum!", n.maximum AS "maximum!",
                  n.on_order AS "on_order!", n.qty AS "qty!",
                  last.supplier_id AS "supplier_id?", last.supplier_name AS "supplier_name?",
                  last.unit_price AS "unit_price?", last.currency_id AS "currency_id?",
                  upper(c.asset_type) AS "currency_code?",
                  round(n.qty * last.unit_price, c.decimals) AS "est_cost?"
           FROM n
           JOIN products p ON p.workspace_id = $1 AND p.id = n.product_id AND p.deleted_at IS NULL
           JOIN warehouses w ON w.workspace_id = $1 AND w.id = n.warehouse_id AND w.deleted_at IS NULL
           LEFT JOIN LATERAL (
             SELECT po.supplier_id, coalesce(r.company_name, r.alias) AS supplier_name,
                    po.currency_id, round(l.unit_price / l.ratio, 8) AS unit_price
             FROM purchase_order_lines l
             JOIN purchase_orders po ON po.workspace_id = l.workspace_id AND po.id = l.purchase_order_id
             JOIN relations r ON r.workspace_id = po.workspace_id AND r.id = po.supplier_id
                             AND r.deleted_at IS NULL
             WHERE l.workspace_id = $1 AND l.product_id = n.product_id AND po.state = 'confirmed'
             ORDER BY po.confirmed_at DESC, po.id DESC, l.line_no
             LIMIT 1) last ON true
           LEFT JOIN currencies c ON c.workspace_id = $1 AND c.id = last.currency_id
           WHERE n.qty > 0
           ORDER BY p.name, w.name, n.product_id, n.warehouse_id"#,
        ws,
        product,
        warehouse,
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| Need {
            product_id: r.product_id,
            product_name: r.product_name,
            warehouse_id: r.warehouse_id,
            warehouse_name: r.warehouse_name,
            available: r.available,
            minimum: r.minimum,
            maximum: r.maximum,
            on_order: r.on_order,
            qty: r.qty,
            supplier_id: r.supplier_id,
            supplier_name: r.supplier_name,
            unit_price: r.unit_price,
            currency_id: r.currency_id,
            currency_code: r.currency_code,
            est_cost: r.est_cost,
        })
        .collect())
}
