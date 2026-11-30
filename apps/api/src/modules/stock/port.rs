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
