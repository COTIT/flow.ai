//! WF-05 `shipped_not_invoiced` on Sayla Office (contracts §15.10): posted shipments whose
//! recognition no invoice holds, read in-process through the shipments port. Labelled "by
//! shipment" (Office bills per shipment recognition, not per line); amounts are the stored net.

use chrono::Utc;
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use super::{WORKFLOW_KEY, read::ReadError, read::Tally, repo, repo::RunRow};
use crate::{
    error::AppError,
    integrations::{
        providers::office::provider_error,
        snapshot::{self, NewRecord},
    },
    jobs::runner::Step,
    modules::shipments::port,
};

async fn read(db: &PgPool, ws: Uuid, run: Uuid, r: &RunRow) -> Result<Tally, ReadError> {
    let mut conn = db.acquire().await.map_err(ReadError::Db)?;
    let found = port::unbilled(&mut conn, ws, (r.date_from, r.date_to))
        .await
        .map_err(|e| ReadError::Provider(provider_error(e)))?;
    let recs: Vec<NewRecord> = found
        .into_iter()
        .map(|u| NewRecord {
            kind: "delivery",
            ext_id: u.shipment_id.to_string(),
            parent_ext_id: None,
            item_ref: None,
            uom_ref: None,
            location_ref: None,
            currency_ref: Some(u.currency_code),
            qty: None,
            amount: Some(u.net),
            doc_date: Some(u.accounting_date),
            event_at: None,
            state: Some("posted".into()),
            source_modified_at: None,
            raw: json!({ "name": u.label }),
        })
        .collect();
    let rows = i32::try_from(recs.len()).unwrap_or(i32::MAX);
    snapshot::insert_records(db, ws, run, Utc::now(), &recs).await?;
    Ok(Tally {
        pages: 1,
        rows,
        ..Tally::default()
    })
}

/// Read, one unmatched row per unbilled shipment, close (one tx: a retry never doubles rows).
pub async fn execute(
    db: &PgPool,
    ws: Uuid,
    r: &RunRow,
    attempts: (i32, i32),
) -> Result<Step, AppError> {
    let read_run = snapshot::start_run(db, ws, r.source_connection_id, WORKFLOW_KEY).await?;
    repo::attach(db, ws, r.id, Some(read_run), None).await?;
    let res = read(db, ws, read_run, r).await;
    if let Some(s) = super::settle(db, ws, r.id, read_run, res, attempts).await? {
        return Ok(s);
    }
    let mut tx = db.begin().await?;
    sqlx::query!(
        "INSERT INTO report_rows (workspace_id, run_id, left_record_id, match_state,
                                  currency_ref, amount)
         SELECT $1, $2, id, 'unmatched', currency_ref, amount FROM ext_records
         WHERE workspace_id = $1 AND read_run_id = $3 AND kind = 'delivery' ORDER BY id",
        ws,
        r.id,
        read_run,
    )
    .execute(&mut *tx)
    .await?;
    repo::close(&mut *tx, ws, r.id).await?;
    tx.commit().await?;
    Ok(Step::Done)
}
