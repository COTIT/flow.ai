//! Shipments port for in-process callers (Office provider, workflows; contracts §15.4).

use chrono::NaiveDate;
use rust_decimal::Decimal;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::modules::permissions::port::PortError;

/// A posted shipment's recognition no invoice holds yet (WF-05 with Sayla Office, §15.10).
#[derive(Debug, Clone)]
pub struct Unbilled {
    pub shipment_id: Uuid,
    /// Order number (the row shows the accounting date beside it).
    pub label: String,
    pub accounting_date: NaiveDate,
    pub currency_code: String,
    /// Net (after discount, before tax) in major units of the order currency.
    pub net: Decimal,
}

/// Unbilled shipment recognitions with an accounting date in `from..=to`; major units in SQL.
pub async fn unbilled(
    conn: &mut PgConnection,
    ws: Uuid,
    (from, to): (NaiveDate, NaiveDate),
) -> Result<Vec<Unbilled>, PortError> {
    Ok(sqlx::query_as!(
        Unbilled,
        r#"SELECT r.shipment_id AS "shipment_id!",
                  o.number AS label,
                  r.accounting_date,
                  upper(c.asset_type) AS "currency_code!",
                  round(r.net::numeric / power(10::numeric, c.decimals), c.decimals) AS "net!"
           FROM sales_recognitions r
           JOIN orders o ON o.workspace_id = r.workspace_id AND o.id = r.order_id
           JOIN currencies c ON c.workspace_id = r.workspace_id AND c.id = r.currency_id
           WHERE r.workspace_id = $1 AND r.source_kind = 'shipment'
             AND r.accounting_date BETWEEN $2 AND $3
             AND NOT EXISTS (SELECT 1 FROM invoice_recognition_links l
                             WHERE l.workspace_id = r.workspace_id AND l.recognition_id = r.id)
           ORDER BY r.accounting_date, r.id"#,
        ws,
        from,
        to
    )
    .fetch_all(&mut *conn)
    .await?)
}
