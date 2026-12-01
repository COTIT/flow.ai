//! WF-09 intercompany balance reconciliation (WAVE2-PLAN §4.1, contracts §16.4–16.7): read-only.
//! `wf09_run` reads both entities' IC lines as of the period end (one read run per entity, Y4),
//! matches them in SQL, opens one case per difference and finishes the group run.

pub mod dto;
pub mod fake_ledger;
#[cfg(test)]
pub mod fake_odoo;
pub mod handlers;
pub mod read;
pub mod repo;
pub mod routes;
pub mod service;
#[cfg(test)]
mod tests;

use chrono::Duration;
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
        providers::{ConnCtx, Mode, SinkClient, SourceClient, erpnext, netsuite, odoo, zoho},
        snapshot::{self, End},
    },
    jobs::{
        kinds::{Ctx, WF09_RUN},
        repo::{Claimed, NewJob},
        runner::Step,
    },
    workflows::{wf01_purchase::conn_ctx, wf05_report::read::ReadError},
};

/// `workflow_key` of WF-09 group runs, review cases and `ext_read_runs.purpose`.
pub const WORKFLOW_KEY: &str = "wf09_ic_recon";

/// The run job for one group run.
pub fn run_job(ws: Uuid, group_run: Uuid) -> NewJob {
    NewJob {
        workspace_id: Some(ws),
        payload: json!({ "group_run_id": group_run }),
        dedupe_key: Some(group_run.to_string()),
        concurrency_key: Some(format!("group:{ws}")),
        ..NewJob::new(WF09_RUN)
    }
}

/// How one side is read.
pub enum Reader<'a> {
    Odoo(&'a odoo::Client),
    NetSuite(&'a netsuite::Client),
    ErpNext(&'a erpnext::Client),
    /// Documents only (D-W01).
    Zoho(&'a zoho::Client),
    /// The fake provider (debug builds, e2e stack): fixed ledger rows per provider.
    Fake(&'a str),
    /// No ledger read exists for this provider (Office until a journals port).
    NotSupported,
    /// The client could not be built.
    Broken(ProviderError),
}

/// One side of the run as the job sees it.
pub struct Side<'a> {
    pub entity: Uuid,
    pub connection: Uuid,
    pub active: bool,
    pub connection_active: bool,
    pub scope: &'a str,
    pub partner: &'a str,
    pub accounts: &'a [String],
    pub currency: &'a str,
}

fn unavailable() -> ProviderError {
    ProviderError {
        class: ErrorClass::Validation,
        detail: "This connection cannot be read.".into(),
        code: None,
        http_status: None,
    }
}

/// `wf09_run`: payload `{"group_run_id"}`.
pub async fn run(ctx: &Ctx, job: &Claimed) -> Result<Step, AppError> {
    let ws = job
        .workspace_id
        .ok_or_else(|| AppError::Internal("wf09 job without workspace".into()))?;
    let gr = job
        .payload
        .get("group_run_id")
        .and_then(Value::as_str)
        .and_then(|s| Uuid::parse_str(s).ok())
        .ok_or_else(|| AppError::Internal("wf09 job without group_run_id".into()))?;
    let Some(run) = repo::run(&ctx.db, ws, gr).await? else {
        return Ok(Step::Done);
    };
    let Some(setup) = repo::setup(&ctx.db, ws, run.entity_id, run.counterparty_entity_id).await?
    else {
        return Ok(Step::Done);
    };
    let cc = conn_ctx(ctx)?;
    let a_row = connections::load(&ctx.db, ws, setup.a_connection).await?;
    let b_row = connections::load(&ctx.db, ws, setup.b_connection).await?;
    let (ca, cb) = (Client::build(&cc, &a_row), Client::build(&cc, &b_row));
    let a = Side {
        entity: run.entity_id,
        connection: setup.a_connection,
        active: setup.a_status == "active",
        connection_active: a_row.status == "active",
        scope: &setup.a_scope,
        partner: setup.a_partner.as_deref().unwrap_or_default(),
        accounts: &setup.a_accounts,
        currency: &setup.a_currency,
    };
    let b = Side {
        entity: run.counterparty_entity_id,
        connection: setup.b_connection,
        active: setup.b_status == "active",
        connection_active: b_row.status == "active",
        scope: &setup.b_scope,
        partner: setup.b_partner.as_deref().unwrap_or_default(),
        accounts: &setup.b_accounts,
        currency: &setup.b_currency,
    };
    execute(&ctx.db, ws, &run, (&a, ca.reader()), (&b, cb.reader())).await?;
    Ok(Step::Done)
}

/// An owned client for one connection.
pub(crate) enum Client {
    Odoo(odoo::Client),
    NetSuite(netsuite::Client),
    ErpNext(erpnext::Client),
    Zoho(zoho::Client),
    Fake(String),
    NotSupported,
    Broken(ProviderError),
}

impl Client {
    pub(crate) fn build(cc: &ConnCtx, row: &connections::repo::ConnectionRow) -> Self {
        if matches!(cc.mode, Mode::Fake(_)) {
            return match row.provider.as_str() {
                "odoo" | "erpnext" => Self::Fake(row.provider.clone()),
                _ => Self::NotSupported,
            };
        }
        let res = match row.provider.as_str() {
            "office" => return Self::NotSupported,
            "zoho_inventory" => zoho::Client::for_connection(cc, row).map(Self::Zoho),
            "netsuite" => match SinkClient::for_connection(cc, row) {
                Ok(SinkClient::NetSuite(c)) => Ok(Self::NetSuite(c)),
                Ok(_) => Err(unavailable()),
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

    pub(crate) fn reader(&self) -> Reader<'_> {
        match self {
            Self::Odoo(c) => Reader::Odoo(c),
            Self::NetSuite(c) => Reader::NetSuite(c),
            Self::ErpNext(c) => Reader::ErpNext(c),
            Self::Zoho(c) => Reader::Zoho(c),
            Self::Fake(p) => Reader::Fake(p),
            Self::NotSupported => Reader::NotSupported,
            Self::Broken(e) => Reader::Broken(e.clone()),
        }
    }
}

/// Read one side into its own read run and close its source. Returns the read run when one ran.
async fn read_side(
    db: &PgPool,
    ws: Uuid,
    gr: Uuid,
    until: chrono::NaiveDate,
    side: &Side<'_>,
    reader: Reader<'_>,
    ceiling: usize,
) -> Result<Option<Uuid>, AppError> {
    let skip = if !side.active {
        Some("entity_paused")
    } else if !side.connection_active {
        Some("connection_inactive")
    } else if matches!(reader, Reader::NotSupported) {
        Some("not_supported")
    } else {
        None
    };
    group_runs::add_source(db, ws, gr, side.entity, skip).await?;
    if skip.is_some() {
        return Ok(None);
    }
    let rr = snapshot::start_run(db, ws, side.connection, WORKFLOW_KEY).await?;
    let spec = read::Spec {
        scope: side.scope,
        partner: side.partner,
        accounts: side.accounts,
        until,
    };
    let docs = matches!(reader, Reader::Zoho(_));
    let res = match reader {
        Reader::Odoo(c) => read::odoo(db, ws, rr, c, &spec).await,
        Reader::NetSuite(c) => read::netsuite(db, ws, rr, c, &spec, side.currency, ceiling).await,
        Reader::ErpNext(c) => read::erpnext(db, ws, rr, c, &spec).await,
        Reader::Zoho(c) => read::zoho(db, ws, rr, c, &spec).await,
        Reader::Fake(p) => fake_ledger::read(db, ws, rr, p, &spec).await,
        Reader::Broken(e) => Err(ReadError::Provider(e)),
        Reader::NotSupported => unreachable!("skipped above"),
    };
    // shortcut: a failed read is final for this run (no rail retry); ask again to re-read.
    let (status, reason) = match res {
        Ok(t) => {
            let end = t.partial.map_or(End::Succeeded, End::Partial);
            snapshot::finish(db, ws, rr, t.pages, t.rows, end).await?;
            match t.partial {
                Some(Partial::RowCeiling) => ("partial", Some("row_ceiling")),
                Some(Partial::PageLimit) => ("partial", Some("page_limit")),
                None if docs => ("partial", Some("not_supported")),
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
    group_runs::finish_source(db, ws, gr, side.entity, Some(rr), status, reason).await?;
    Ok(Some(rr))
}

/// Read both sides, match, open cases, finish the group run (tests pass fake clients).
pub async fn execute(
    db: &PgPool,
    ws: Uuid,
    run: &repo::RunRow,
    (a, ra): (&Side<'_>, Reader<'_>),
    (b, rb): (&Side<'_>, Reader<'_>),
) -> Result<String, AppError> {
    execute_capped(db, ws, run, (a, ra), (b, rb), ROW_CEILING).await
}

/// [`execute`] with the row ceiling given (tests use a small one).
pub async fn execute_capped(
    db: &PgPool,
    ws: Uuid,
    run: &repo::RunRow,
    (a, ra): (&Side<'_>, Reader<'_>),
    (b, rb): (&Side<'_>, Reader<'_>),
    ceiling: usize,
) -> Result<String, AppError> {
    let until = run.period_end + Duration::days(i64::from(run.window_days));
    let docs_only = matches!(ra, Reader::Zoho(_)) || matches!(rb, Reader::Zoho(_));
    let gr = run.group_run_id;
    let read_a = read_side(db, ws, gr, until, a, ra, ceiling).await?;
    let read_b = read_side(db, ws, gr, until, b, rb, ceiling).await?;
    let mut tx = db.begin().await?;
    if read_a.is_some() || read_b.is_some() {
        repo::fill_lines(&mut tx, ws, run, read_a, read_b, docs_only).await?;
        repo::open_cases(&mut tx, ws, run).await?;
    }
    let status = group_runs::finish(&mut *tx, ws, gr).await?;
    if status == "succeeded" {
        repo::resolve_gone(&mut tx, ws, run).await?;
    }
    tx.commit().await?;
    Ok(status)
}
