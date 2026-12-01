//! WF-12 group close pack (WAVE2-PLAN §4.4, contracts §16.7): read-only. `wf12_run` reads every
//! active entity's posted ledger up to the period end (one read run per entity, Y4), sums each
//! account's closing balance in SQL, flags unbalanced and unmapped entities, and settles the pack.
//! No translation (D-W09), eliminations listed from WF-09 never posted (D-W10), no cases (W-18).

pub mod dto;
pub mod handlers;
pub mod read;
pub mod repo;
pub mod routes;
pub mod service;
#[cfg(test)]
mod tests;

use chrono::NaiveDate;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    error::AppError,
    integrations::{
        capability::{ErrorClass, ProviderError},
        connections,
        fetch::{Partial, ROW_CEILING},
        group_runs,
        providers::{ConnCtx, Mode, SinkClient, SourceClient, erpnext, netsuite, odoo},
        snapshot::{self, End},
    },
    jobs::{
        kinds::{Ctx, WF12_RUN},
        repo::{Claimed, NewJob},
        runner::Step,
    },
    workflows::{wf01_purchase::conn_ctx, wf05_report::read::ReadError},
};

/// `workflow_key` of WF-12 group runs and `ext_read_runs.purpose`.
pub const WORKFLOW_KEY: &str = "wf12_close_pack";

/// The run job for one group run.
pub fn run_job(ws: Uuid, group_run: Uuid) -> NewJob {
    NewJob {
        workspace_id: Some(ws),
        payload: json!({ "group_run_id": group_run }),
        dedupe_key: Some(group_run.to_string()),
        concurrency_key: Some(format!("group:{ws}")),
        ..NewJob::new(WF12_RUN)
    }
}

/// How one entity's ledger is read.
pub enum Reader<'a> {
    Odoo(&'a odoo::Client),
    NetSuite(&'a netsuite::Client),
    ErpNext(&'a erpnext::Client),
    /// This workspace's own book (accounting trial-balance port).
    Office,
    /// The fake provider (debug builds, e2e stack): fixed ledger rows per provider.
    Fake(&'a str),
    /// No ledger read exists (Zoho Inventory, D-W01).
    NotSupported,
    /// The client could not be built.
    Broken(ProviderError),
}

/// One entity of the pack as the job sees it.
pub struct Source {
    pub entity: Uuid,
    pub connection: Uuid,
    pub connection_active: bool,
    pub scope: String,
    pub currency: String,
}

/// An owned client for one connection.
enum Client {
    Odoo(odoo::Client),
    NetSuite(netsuite::Client),
    ErpNext(erpnext::Client),
    Office,
    Fake(String),
    NotSupported,
    Broken(ProviderError),
}

impl Client {
    fn build(cc: &ConnCtx, row: &connections::repo::ConnectionRow) -> Self {
        if row.provider == "office" {
            return Self::Office;
        }
        if matches!(cc.mode, Mode::Fake(_)) {
            return match row.provider.as_str() {
                "odoo" | "erpnext" => Self::Fake(row.provider.clone()),
                _ => Self::NotSupported,
            };
        }
        let res = match row.provider.as_str() {
            "zoho_inventory" => return Self::NotSupported,
            "netsuite" => match SinkClient::for_connection(cc, row) {
                Ok(SinkClient::NetSuite(c)) => Ok(Self::NetSuite(c)),
                Ok(_) => return Self::NotSupported,
                Err(e) => Err(e),
            },
            _ => match SourceClient::for_connection(cc, row) {
                Ok(SourceClient::Odoo(c)) => Ok(Self::Odoo(c)),
                Ok(SourceClient::ErpNext(c)) => Ok(Self::ErpNext(c)),
                Ok(_) => Ok(Self::NotSupported),
                Err(e) => Err(e),
            },
        };
        res.unwrap_or_else(Self::Broken)
    }

    fn reader(&self) -> Reader<'_> {
        match self {
            Self::Odoo(c) => Reader::Odoo(c),
            Self::NetSuite(c) => Reader::NetSuite(c),
            Self::ErpNext(c) => Reader::ErpNext(c),
            Self::Office => Reader::Office,
            Self::Fake(p) => Reader::Fake(p),
            Self::NotSupported => Reader::NotSupported,
            Self::Broken(e) => Reader::Broken(e.clone()),
        }
    }
}

/// `wf12_run`: payload `{"group_run_id"}`.
pub async fn run(ctx: &Ctx, job: &Claimed) -> Result<Step, AppError> {
    let ws = job
        .workspace_id
        .ok_or_else(|| AppError::Internal("wf12 job without workspace".into()))?;
    let gr = job
        .payload
        .get("group_run_id")
        .and_then(Value::as_str)
        .and_then(|s| Uuid::parse_str(s).ok())
        .ok_or_else(|| AppError::Internal("wf12 job without group_run_id".into()))?;
    let Some(pack) = repo::pack(&ctx.db, ws, gr).await? else {
        return Ok(Step::Done);
    };
    if pack.run_status != "running" {
        return Ok(Step::Done);
    }
    let cc = conn_ctx(ctx)?;
    let (mut srcs, mut clients) = (Vec::new(), Vec::new());
    for e in repo::active_entities(&ctx.db, ws).await? {
        let row = connections::load(&ctx.db, ws, e.connection_id).await?;
        clients.push(Client::build(&cc, &row));
        srcs.push(Source {
            entity: e.id,
            connection: e.connection_id,
            connection_active: row.status == "active",
            scope: e.scope_ref,
            currency: e.functional_currency_ref,
        });
    }
    let sources = srcs
        .into_iter()
        .zip(clients.iter().map(Client::reader))
        .collect();
    execute(&ctx.db, ws, &pack, sources).await?;
    Ok(Step::Done)
}

/// Read one entity into its own read run and close its source.
async fn read_entity(
    db: &PgPool,
    ws: Uuid,
    gr: Uuid,
    until: NaiveDate,
    s: &Source,
    reader: Reader<'_>,
    ceiling: usize,
) -> Result<(), AppError> {
    let skip = if !s.connection_active {
        Some("connection_inactive")
    } else if matches!(reader, Reader::NotSupported) {
        Some("not_supported")
    } else {
        None
    };
    group_runs::add_source(db, ws, gr, s.entity, skip).await?;
    if skip.is_some() {
        return Ok(());
    }
    let rr = snapshot::start_run(db, ws, s.connection, WORKFLOW_KEY).await?;
    let res = match reader {
        Reader::Odoo(c) => read::odoo(db, ws, rr, c, s, until, ceiling).await,
        Reader::NetSuite(c) => read::netsuite(db, ws, rr, c, s, until, ceiling).await,
        Reader::ErpNext(c) => read::erpnext(db, ws, rr, c, s, until, ceiling).await,
        Reader::Office => read::office(db, ws, rr, until).await,
        Reader::Fake(p) => read::fake(db, ws, rr, p, s, until).await,
        Reader::Broken(e) => Err(ReadError::Provider(e)),
        Reader::NotSupported => unreachable!("skipped above"),
    };
    // shortcut: a failed read is final for this pack (no rail retry); prepare the pack again.
    let (status, reason) = match res {
        Ok(t) => {
            let end = t.partial.map_or(End::Succeeded, End::Partial);
            snapshot::finish(db, ws, rr, t.pages, t.rows, end).await?;
            match t.partial {
                Some(Partial::RowCeiling) => ("partial", Some("row_ceiling")),
                Some(Partial::PageLimit) => ("partial", Some("page_limit")),
                None => ("succeeded", None),
            }
        }
        Err(ReadError::Db(e)) => {
            snapshot::finish(db, ws, rr, 0, 0, End::Failed(ErrorClass::Unknown)).await?;
            return Err(e.into());
        }
        Err(ReadError::Provider(e)) => {
            snapshot::finish(db, ws, rr, 0, 0, End::Failed(e.class)).await?;
            ("failed", Some("read_failed"))
        }
    };
    group_runs::finish_source(db, ws, gr, s.entity, Some(rr), status, reason).await?;
    Ok(())
}

/// Read every entity, fill and settle the pack, finish the group run; returns the pack status.
pub async fn execute(
    db: &PgPool,
    ws: Uuid,
    pack: &repo::PackRow,
    sources: Vec<(Source, Reader<'_>)>,
) -> Result<String, AppError> {
    execute_capped(db, ws, pack, sources, ROW_CEILING).await
}

/// [`execute`] with the row ceiling given (tests use a small one).
pub async fn execute_capped(
    db: &PgPool,
    ws: Uuid,
    pack: &repo::PackRow,
    sources: Vec<(Source, Reader<'_>)>,
    ceiling: usize,
) -> Result<String, AppError> {
    let gr = pack.group_run_id;
    for (s, r) in sources {
        read_entity(db, ws, gr, pack.period_end, &s, r, ceiling).await?;
    }
    let mut tx = db.begin().await?;
    repo::fill(&mut tx, ws, pack).await?;
    group_runs::finish(&mut *tx, ws, gr).await?;
    let status = repo::settle(&mut tx, ws, pack).await?;
    tx.commit().await?;
    Ok(status)
}
