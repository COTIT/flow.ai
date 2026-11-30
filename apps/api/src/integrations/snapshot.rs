//! X1 + X2 read snapshot (contracts §11.2): one `ext_read_runs` row per provider read and its
//! `ext_records`, stored as read. Records are never updated; every query filters `workspace_id`.

use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

use crate::integrations::{capability::ErrorClass, fetch::Partial};

/// One record as read, before it is stored.
#[derive(Debug, Clone)]
pub struct NewRecord {
    pub kind: &'static str,
    pub ext_id: String,
    pub parent_ext_id: Option<String>,
    /// Source product id (WF-02 lines).
    pub item_ref: Option<String>,
    /// Source unit id (WF-02 lines, WF-04 product units).
    pub uom_ref: Option<String>,
    /// Source location id (WF-04 quants and NetSuite item locations).
    pub location_ref: Option<String>,
    pub currency_ref: Option<String>,
    /// Exact quantity as read.
    pub qty: Option<Decimal>,
    pub amount: Option<Decimal>,
    pub doc_date: Option<NaiveDate>,
    pub event_at: Option<DateTime<Utc>>,
    pub state: Option<String>,
    pub source_modified_at: Option<DateTime<Utc>>,
    pub raw: Value,
}

/// How a read ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Succeeded,
    Partial(Partial),
    Failed(ErrorClass),
}

/// Open a `running` read run on one connection.
pub async fn start_run(
    db: &PgPool,
    ws: Uuid,
    connection_id: Uuid,
    purpose: &str,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar!(
        "INSERT INTO ext_read_runs (workspace_id, connection_id, purpose) VALUES ($1, $2, $3)
         RETURNING id",
        ws,
        connection_id,
        purpose,
    )
    .fetch_one(db)
    .await
}

/// Store `records` under `run` in one statement. A record already stored in this run (same kind
/// and id) is kept as first read.
pub async fn insert_records(
    db: &PgPool,
    ws: Uuid,
    run: Uuid,
    fetched_at: DateTime<Utc>,
    records: &[NewRecord],
) -> Result<(), sqlx::Error> {
    // Bounded statements: at most CHUNK rows (and their raw JSON) per insert.
    for chunk in records.chunks(CHUNK) {
        insert_chunk(db, ws, run, fetched_at, chunk).await?;
    }
    Ok(())
}

const CHUNK: usize = 1000;

async fn insert_chunk(
    db: &PgPool,
    ws: Uuid,
    run: Uuid,
    fetched_at: DateTime<Utc>,
    records: &[NewRecord],
) -> Result<(), sqlx::Error> {
    let col = |f: fn(&NewRecord) -> Option<String>| records.iter().map(f).collect::<Vec<_>>();
    let kinds: Vec<String> = records.iter().map(|r| r.kind.to_owned()).collect();
    let ids: Vec<String> = records.iter().map(|r| r.ext_id.clone()).collect();
    let parents = col(|r| r.parent_ext_id.clone());
    let items = col(|r| r.item_ref.clone());
    let uoms = col(|r| r.uom_ref.clone());
    let locations = col(|r| r.location_ref.clone());
    let qtys: Vec<Option<Decimal>> = records.iter().map(|r| r.qty).collect();
    let currencies = col(|r| r.currency_ref.clone());
    let states = col(|r| r.state.clone());
    let amounts: Vec<Option<Decimal>> = records.iter().map(|r| r.amount).collect();
    let dates: Vec<Option<NaiveDate>> = records.iter().map(|r| r.doc_date).collect();
    let events: Vec<Option<DateTime<Utc>>> = records.iter().map(|r| r.event_at).collect();
    let modified: Vec<Option<DateTime<Utc>>> =
        records.iter().map(|r| r.source_modified_at).collect();
    let raws: Vec<Value> = records.iter().map(|r| r.raw.clone()).collect();
    sqlx::query!(
        "INSERT INTO ext_records (workspace_id, connection_id, read_run_id, kind, ext_id,
             parent_ext_id, currency_ref, amount, doc_date, event_at, state, source_modified_at,
             fetched_at, raw, item_ref, uom_ref, qty, location_ref)
         SELECT $1, rr.connection_id, rr.id, u.kind, u.ext_id, u.parent, u.currency, u.amount,
                u.doc_date, u.event_at, u.state, u.modified, $3, u.raw, u.item, u.uom, u.qty, u.location
         FROM ext_read_runs rr,
              unnest($4::text[], $5::text[], $6::text[], $7::text[], $8::numeric[], $9::date[],
                     $10::timestamptz[], $11::text[], $12::timestamptz[], $13::jsonb[],
                     $14::text[], $15::text[], $16::numeric[], $17::text[])
                  AS u (kind, ext_id, parent, currency, amount, doc_date, event_at, state,
                        modified, raw, item, uom, qty, location)
         WHERE rr.workspace_id = $1 AND rr.id = $2
         ON CONFLICT (workspace_id, connection_id, kind, ext_id, read_run_id) DO NOTHING",
        ws,
        run,
        fetched_at,
        &kinds,
        &ids,
        &parents as &[Option<String>],
        &currencies as &[Option<String>],
        &amounts as &[Option<Decimal>],
        &dates as &[Option<NaiveDate>],
        &events as &[Option<DateTime<Utc>>],
        &states as &[Option<String>],
        &modified as &[Option<DateTime<Utc>>],
        &raws,
        &items as &[Option<String>],
        &uoms as &[Option<String>],
        &qtys as &[Option<Decimal>],
        &locations as &[Option<String>],
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Close a running read run with its page and row counts.
pub async fn finish(
    db: &PgPool,
    ws: Uuid,
    run: Uuid,
    pages: i32,
    rows: i32,
    end: End,
) -> Result<(), sqlx::Error> {
    let (status, reason, class) = match end {
        End::Succeeded => ("succeeded", None, None),
        End::Partial(p) => ("partial", Some(p.as_str()), None),
        End::Failed(c) => (
            "failed",
            None,
            Some(crate::workflows::recovery::category::code(c)),
        ),
    };
    sqlx::query!(
        "UPDATE ext_read_runs SET status = $3, partial_reason = $4, error_class = $5,
             pages = $6, rows = $7, finished_at = now()
         WHERE workspace_id = $1 AND id = $2 AND status = 'running'",
        ws,
        run,
        status,
        reason,
        class,
        pages,
        rows,
    )
    .execute(db)
    .await?;
    Ok(())
}
