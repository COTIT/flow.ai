//! Relations port for in-process callers (Office provider, WF-11; contracts §15, §16.3): customer
//! masters and one customer's documents. Amounts in major units, converted in SQL.

use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::modules::permissions::port::PortError;

/// A relation as a group customer key source (G5: name, tax id, email only).
#[derive(Debug, Clone)]
pub struct Customer {
    pub id: Uuid,
    pub name: Option<String>,
    pub vat_number: Option<String>,
    pub email: Option<String>,
    pub updated_at: DateTime<Utc>,
}

/// Live relations (not deleted, not leads).
pub async fn customers(conn: &mut PgConnection, ws: Uuid) -> Result<Vec<Customer>, PortError> {
    Ok(sqlx::query_as!(
        Customer,
        r#"SELECT id, coalesce(nullif(company_name, ''), nullif(alias, '')) AS name,
                  nullif(vat_number, '') AS vat_number, nullif(email, '') AS email, updated_at
           FROM relations
           WHERE workspace_id = $1 AND deleted_at IS NULL AND NOT is_lead
           ORDER BY id"#,
        ws
    )
    .fetch_all(&mut *conn)
    .await?)
}

/// One Office document of a customer.
#[derive(Debug, Clone)]
pub struct Doc {
    /// `sales_order`, `delivery` or `invoice`.
    pub kind: String,
    pub id: Uuid,
    pub relation_id: Uuid,
    pub label: String,
    pub doc_date: NaiveDate,
    pub state: String,
    pub currency_code: String,
    /// Major units of the document currency (gross for orders and invoices, net for shipments).
    pub amount: Decimal,
}

/// Orders, shipment recognitions and invoices of `relations` dated `from..=to` (UTC day).
pub async fn documents(
    conn: &mut PgConnection,
    ws: Uuid,
    relations: &[Uuid],
    (from, to): (NaiveDate, NaiveDate),
) -> Result<Vec<Doc>, PortError> {
    Ok(sqlx::query_as!(
        Doc,
        r#"SELECT 'sales_order' AS "kind!", o.id AS "id!", o.relation_id AS "relation_id!",
                  o.number AS "label!", (o.created_at AT TIME ZONE 'UTC')::date AS "doc_date!",
                  o.status AS "state!", upper(c.asset_type) AS "currency_code!",
                  round(o.total::numeric / power(10::numeric, c.decimals), c.decimals) AS "amount!"
           FROM orders o JOIN currencies c ON c.workspace_id = o.workspace_id AND c.id = o.currency_id
           WHERE o.workspace_id = $1 AND o.relation_id = ANY($2) AND o.status <> 'draft'
             AND (o.created_at AT TIME ZONE 'UTC')::date BETWEEN $3 AND $4
           UNION ALL
           SELECT 'delivery', r.shipment_id, r.relation_id, o.number, r.accounting_date, 'posted',
                  upper(c.asset_type),
                  round(r.net::numeric / power(10::numeric, c.decimals), c.decimals)
           FROM sales_recognitions r
           JOIN orders o ON o.workspace_id = r.workspace_id AND o.id = r.order_id
           JOIN currencies c ON c.workspace_id = r.workspace_id AND c.id = r.currency_id
           WHERE r.workspace_id = $1 AND r.source_kind = 'shipment' AND r.shipment_id IS NOT NULL
             AND r.relation_id = ANY($2) AND r.accounting_date BETWEEN $3 AND $4
           UNION ALL
           SELECT 'invoice', i.id, i.relation_id, coalesce(i.reference, i.id::text),
                  (coalesce(i.send_date, i.created_at) AT TIME ZONE 'UTC')::date, i.status,
                  upper(c.asset_type),
                  round(i.total::numeric / power(10::numeric, c.decimals), c.decimals)
           FROM invoices i JOIN currencies c ON c.workspace_id = i.workspace_id AND c.id = i.currency_id
           WHERE i.workspace_id = $1 AND i.relation_id = ANY($2) AND i.deleted_at IS NULL
             AND i.status NOT IN ('draft', 'cancelled')
             AND (coalesce(i.send_date, i.created_at) AT TIME ZONE 'UTC')::date BETWEEN $3 AND $4
           ORDER BY 5, 2"#,
        ws,
        relations,
        from,
        to
    )
    .fetch_all(&mut *conn)
    .await?)
}
