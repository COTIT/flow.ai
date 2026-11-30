//! Purchasing port for in-process callers (Office provider, workflows; contracts §15.4). Wraps
//! this module's service/repo code; callers never use those directly.

use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use super::{dto::OrderPayload, service};
use crate::{
    error::AppError,
    http::json::{Rules, Validate},
    modules::permissions::port::{Actor, PortError, require},
};

/// Permission a draft create needs (same as `POST /purchase-orders`).
pub const CREATE: &str = "purchaseorder.create";

/// The purchase order tables answer for `ws` (probe; reads no rows).
pub async fn ready(conn: &mut PgConnection, ws: Uuid) -> Result<(), PortError> {
    sqlx::query_scalar!(
        "SELECT id FROM purchase_orders WHERE workspace_id = $1 LIMIT 0",
        ws
    )
    .fetch_optional(&mut *conn)
    .await?;
    Ok(())
}

/// One order as a provider sees it. Money is computed in SQL (major units of the order currency).
#[derive(Debug, Clone)]
pub struct PoView {
    pub id: Uuid,
    pub external_ref: Option<String>,
    pub state: String,
    pub supplier_id: Uuid,
    pub currency_id: Uuid,
    pub currency_code: String,
    pub currency_decimals: i16,
    pub default_warehouse_id: Option<Uuid>,
    pub purchase_date: NaiveDate,
    pub created_by: Uuid,
    pub untaxed: Decimal,
    pub lines: Vec<PoLineView>,
}

/// One order line: input quantity in the purchase unit (or base unit when none).
#[derive(Debug, Clone)]
pub struct PoLineView {
    pub id: Uuid,
    pub product_id: Uuid,
    pub purchase_unit_id: Option<Uuid>,
    pub quantity: Decimal,
    pub unit_price: Decimal,
    pub subtotal: Decimal,
}

/// A draft to create. Ids are text as mapped; they are validated like `POST /purchase-orders`.
pub struct NewDraft {
    pub external_ref: String,
    pub supplier_id: String,
    pub currency_id: String,
    pub default_warehouse_id: Option<String>,
    pub lines: Vec<NewDraftLine>,
}

/// One line of a draft to create.
pub struct NewDraftLine {
    pub product_id: String,
    pub purchase_unit_id: Option<String>,
    pub quantity: Decimal,
    pub unit_price: Decimal,
}

fn port_error(e: AppError) -> PortError {
    match e {
        AppError::Validation(fields) => PortError::Invalid(fields),
        AppError::NotFound => PortError::NotFound,
        other => PortError::Db(other.to_string()),
    }
}

/// Orders by id or by external ref, lines included.
async fn views(
    conn: &mut PgConnection,
    ws: Uuid,
    ids: &[Uuid],
    external_ref: Option<&str>,
) -> Result<Vec<PoView>, PortError> {
    let heads = sqlx::query!(
        r#"SELECT o.id, o.external_ref, o.state, o.supplier_id, o.currency_id,
                  upper(c.asset_type) AS "currency_code!", c.decimals, o.default_warehouse_id,
                  o.purchase_date, o.created_by,
                  coalesce((SELECT sum(l.extension) FROM purchase_order_lines l
                            WHERE l.workspace_id = o.workspace_id AND l.purchase_order_id = o.id), 0)
                      / power(10::numeric, c.decimals) AS "untaxed!"
           FROM purchase_orders o
           JOIN currencies c ON c.workspace_id = o.workspace_id AND c.id = o.currency_id
           WHERE o.workspace_id = $1 AND (o.id = ANY($2) OR o.external_ref = $3)
           ORDER BY o.id"#,
        ws,
        ids,
        external_ref,
    )
    .fetch_all(&mut *conn)
    .await?;
    let found: Vec<Uuid> = heads.iter().map(|h| h.id).collect();
    let lines = sqlx::query!(
        r#"SELECT l.purchase_order_id, l.id, l.product_id, l.purchase_unit_id, l.input_quantity,
                  l.unit_price, l.extension / power(10::numeric, c.decimals) AS "subtotal!"
           FROM purchase_order_lines l
           JOIN purchase_orders o ON o.workspace_id = l.workspace_id AND o.id = l.purchase_order_id
           JOIN currencies c ON c.workspace_id = o.workspace_id AND c.id = o.currency_id
           WHERE l.workspace_id = $1 AND l.purchase_order_id = ANY($2)
           ORDER BY l.purchase_order_id, l.line_no"#,
        ws,
        &found,
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(heads
        .into_iter()
        .map(|h| PoView {
            lines: lines
                .iter()
                .filter(|l| l.purchase_order_id == h.id)
                .map(|l| PoLineView {
                    id: l.id,
                    product_id: l.product_id,
                    purchase_unit_id: l.purchase_unit_id,
                    quantity: l.input_quantity,
                    unit_price: l.unit_price,
                    subtotal: l.subtotal,
                })
                .collect(),
            id: h.id,
            external_ref: h.external_ref,
            state: h.state,
            supplier_id: h.supplier_id,
            currency_id: h.currency_id,
            currency_code: h.currency_code,
            currency_decimals: h.decimals,
            default_warehouse_id: h.default_warehouse_id,
            purchase_date: h.purchase_date,
            created_by: h.created_by,
            untaxed: h.untaxed,
        })
        .collect())
}

/// The order carrying `external_ref` in `ws`.
pub async fn find_by_external_ref(
    conn: &mut PgConnection,
    ws: Uuid,
    external_ref: &str,
) -> Result<Option<PoView>, PortError> {
    Ok(views(conn, ws, &[], Some(external_ref)).await?.pop())
}

/// Orders by id in `ws`; absent ids are left out.
pub async fn get_many(
    conn: &mut PgConnection,
    ws: Uuid,
    ids: &[Uuid],
) -> Result<Vec<PoView>, PortError> {
    views(conn, ws, ids, None).await
}

/// Create a numbered draft as `actor` on the caller's transaction. The actor's membership and
/// `purchaseorder.create` are re-checked here; an `external_ref` already used is `Conflict`.
pub async fn create_draft_in(
    conn: &mut PgConnection,
    ws: Uuid,
    actor: &Actor,
    draft: &NewDraft,
) -> Result<Uuid, PortError> {
    require(&mut *conn, ws, actor, CREATE).await?;
    let today = sqlx::query_scalar!(
        r#"SELECT (now() AT TIME ZONE coalesce(
                      (SELECT a.timezone FROM accounting_settings a WHERE a.workspace_id = $1),
                      'UTC'))::date AS "d!""#,
        ws
    )
    .fetch_one(&mut *conn)
    .await?;
    let lines: Vec<_> = draft
        .lines
        .iter()
        .map(|l| {
            json!({
                "product_id": l.product_id,
                "purchase_unit_id": l.purchase_unit_id,
                "quantity": l.quantity.to_string(),
                "unit_price": l.unit_price.to_string(),
            })
        })
        .collect();
    let payload: OrderPayload = serde_json::from_value(json!({
        "supplier_id": draft.supplier_id,
        "currency_id": draft.currency_id,
        "purchase_date": today.to_string(),
        "default_warehouse_id": draft.default_warehouse_id,
        "lines": lines,
    }))
    .map_err(|e| PortError::Db(e.to_string()))?;
    let mut r = Rules::default();
    let input = payload.validate(&mut r);
    r.into_result().map_err(port_error)?;
    let input = input.ok_or_else(|| PortError::Db("validated input incomplete".into()))?;
    let id = service::create_in(&mut *conn, ws, &input, actor.user_id)
        .await
        .map_err(port_error)?;
    sqlx::query!(
        "UPDATE purchase_orders SET external_ref = $3 WHERE workspace_id = $1 AND id = $2",
        ws,
        id,
        draft.external_ref
    )
    .execute(&mut *conn)
    .await
    .map_err(
        |e| match e.as_database_error().and_then(|d| d.constraint()) {
            Some("purchase_orders_external_ref") => {
                PortError::Conflict("Sayla Office already has an order for this request.".into())
            }
            _ => e.into(),
        },
    )?;
    Ok(id)
}

/// Draft orders changed after (`ts`, `id`), oldest first: (id, updated_at).
pub async fn drafts_changed(
    conn: &mut PgConnection,
    ws: Uuid,
    ts: DateTime<Utc>,
    id: &str,
    limit: i64,
) -> Result<Vec<(Uuid, DateTime<Utc>)>, PortError> {
    let rows = sqlx::query!(
        "SELECT id, updated_at FROM purchase_orders
         WHERE workspace_id = $1 AND state = 'draft' AND (updated_at, id::text) > ($2, $3)
         ORDER BY updated_at, id::text LIMIT $4",
        ws,
        ts,
        id,
        limit
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows.into_iter().map(|r| (r.id, r.updated_at)).collect())
}

/// Draft order ids after `id` (text order), for a full scan.
pub async fn draft_ids_after(
    conn: &mut PgConnection,
    ws: Uuid,
    id: &str,
    limit: i64,
) -> Result<Vec<Uuid>, PortError> {
    Ok(sqlx::query_scalar!(
        "SELECT id FROM purchase_orders
         WHERE workspace_id = $1 AND state = 'draft' AND id::text > $2
         ORDER BY id::text LIMIT $3",
        ws,
        id,
        limit
    )
    .fetch_all(&mut *conn)
    .await?)
}
