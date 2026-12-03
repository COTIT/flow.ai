//! WF-21 exchange-rate consistency across ERPs (WAVE2-PLAN §4.13, contracts §16): read-only.
//! `wf21_run` reads every entity's rates dated the run's date (one read run per entity, Y4); SQL
//! normalises each to "1 base = rate quote" (G10 orientation per ERP), compares the entities' rates
//! of each pair against the group tolerance (no row = exact) and opens one `fx_rate_differs` case
//! per pair and date beyond it. Missing rates are listed, not cased. Never writes or picks a rate
//! (D-W19). On demand only.

pub mod dto;
#[cfg(test)]
pub(crate) mod fake_odoo;
pub mod fake_rows;
pub mod handlers;
pub mod read;
pub mod repo;
pub mod routes;
pub mod service;
#[cfg(test)]
mod tests;

use chrono::NaiveDate;
use serde_json::{Value, json};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::{
    error::AppError,
    integrations::{
        capability::ProviderError,
        connections,
        fetch::Partial,
        group_runs,
        providers::zoho,
        snapshot::{self, End},
    },
    jobs::{
        kinds::{Ctx, WF21_RUN},
        repo::{Claimed, NewJob},
        runner::Step,
    },
    workflows::{
        wf01_purchase::conn_ctx,
        wf05_report::LIMITS,
        wf09_ic_recon::{Client, Reader},
        wf11_customer_view::fetch::Fetched,
        wf14_vendor_dedupe::repo::{Pending, entities, pending},
    },
};

/// `workflow_key` of WF-21 group runs, review cases and `ext_read_runs.purpose`.
pub const WORKFLOW_KEY: &str = "wf21_fx_rates";

/// The run job of one group run.
pub fn run_job(ws: Uuid, gr: Uuid) -> NewJob {
    NewJob {
        workspace_id: Some(ws),
        payload: json!({ "group_run_id": gr }),
        dedupe_key: Some(gr.to_string()),
        concurrency_key: Some(format!("group:{ws}")),
        ..NewJob::new(WF21_RUN)
    }
}

/// Start (or join) the run for `date` and `pairs` (none = tolerance pairs plus every pair read),
/// one source per entity. `(run, new, any to read)`.
pub async fn start(
    db: &mut PgConnection,
    ws: Uuid,
    date: NaiveDate,
    pairs: Option<&[(String, String)]>,
    user: Option<Uuid>,
) -> Result<(Uuid, bool, bool), sqlx::Error> {
    let pairs = pairs.map(|p| {
        p.iter()
            .map(|(b, q)| json!({ "base_ref": b, "quote_ref": q }))
            .collect::<Vec<_>>()
    });
    let params = json!({ "rate_date": date, "pairs": pairs });
    let (gr, new) =
        group_runs::start(&mut *db, ws, WORKFLOW_KEY, Some(date), &params, user).await?;
    if !new {
        return Ok((gr, false, true));
    }
    let ents = entities(&mut *db, ws).await?;
    for (e, skip) in &ents {
        group_runs::add_source(&mut *db, ws, gr, *e, skip.as_deref()).await?;
    }
    let any = ents.iter().any(|(_, s)| s.is_none());
    if !any {
        // nothing to read: finish now (failed when no entity, as §16.4)
        group_runs::finish(&mut *db, ws, gr).await?;
    }
    Ok((gr, true, any))
}

/// `wf21_run`: payload `{"group_run_id"}`; read every running source, then finish.
pub async fn run(ctx: &Ctx, job: &Claimed) -> Result<Step, AppError> {
    let ws = job
        .workspace_id
        .ok_or_else(|| AppError::Internal("wf21 job without workspace".into()))?;
    let Some(gr) = job
        .payload
        .get("group_run_id")
        .and_then(Value::as_str)
        .and_then(|s| Uuid::parse_str(s).ok())
    else {
        return Err(AppError::Internal("wf21 job without group_run_id".into()));
    };
    let Some(run) = repo::run(&ctx.db, ws, gr).await? else {
        return Ok(Step::Done);
    };
    let cc = conn_ctx(ctx)?;
    for p in pending(&ctx.db, ws, gr).await? {
        let row = connections::load(&ctx.db, ws, p.connection_id).await?;
        let client = Client::build(&cc, &row);
        read_source(&ctx.db, ws, gr, run.rate_date, &p, client.reader()).await?;
    }
    finish(&ctx.db, ws, gr).await?;
    Ok(Step::Done)
}

/// Read one entity's rates dated `date` into its own read run, close its source.
pub async fn read_source(
    db: &PgPool,
    ws: Uuid,
    gr: Uuid,
    date: NaiveDate,
    p: &Pending,
    reader: Reader<'_>,
) -> Result<(), AppError> {
    if matches!(reader, Reader::NotSupported) {
        group_runs::finish_source(
            db,
            ws,
            gr,
            p.entity_id,
            None,
            "skipped",
            Some("not_supported"),
        )
        .await?;
        return Ok(());
    }
    let rr = snapshot::start_run(db, ws, p.connection_id, WORKFLOW_KEY).await?;
    let scope = p.scope_ref.as_str();
    let got: Result<Fetched, ProviderError> = match reader {
        Reader::Odoo(c) => read::odoo(c, scope, date, &LIMITS).await,
        Reader::ErpNext(c) => read::erpnext(c, date, &LIMITS).await,
        Reader::NetSuite(c) => read::netsuite(c, date, &LIMITS).await,
        Reader::Zoho(c) => read::zoho(c, date, zoho::RUN_CALL_CAP).await,
        Reader::Fake(provider) => Ok(fake_rows::read(provider, date)),
        Reader::Broken(e) => Err(e),
        Reader::NotSupported => unreachable!("skipped above"),
    };
    // shortcut: a failed read is final for this run (no rail retry); the next run reads again.
    let (status, reason) = match got {
        Ok(f) => {
            snapshot::insert_records(db, ws, rr, chrono::Utc::now(), &f.records).await?;
            let t = &f.tally;
            let end = t.partial.map_or(End::Succeeded, End::Partial);
            snapshot::finish(db, ws, rr, t.pages, t.rows, end).await?;
            match t.partial {
                None => ("succeeded", None),
                Some(Partial::RowCeiling) => ("partial", Some("row_ceiling")),
                Some(_) => ("partial", Some("page_limit")),
            }
        }
        Err(e) => {
            snapshot::finish(db, ws, rr, 0, 0, End::Failed(e.class)).await?;
            ("failed", Some("read_failed"))
        }
    };
    group_runs::finish_source(db, ws, gr, p.entity_id, Some(rr), status, reason).await?;
    Ok(())
}

/// Fill the rate lines, open cases, finish the run; resolve cases a fully succeeded run no longer
/// shows. Returns the run status.
pub async fn finish(db: &PgPool, ws: Uuid, gr: Uuid) -> Result<String, AppError> {
    let mut tx = db.begin().await?;
    repo::fill_lines(&mut tx, ws, gr).await?;
    repo::open_cases(&mut tx, ws, gr).await?;
    let status = group_runs::finish(&mut *tx, ws, gr).await?;
    if status == "succeeded" {
        repo::resolve_gone(&mut tx, ws, gr).await?;
    }
    tx.commit().await?;
    Ok(status)
}
