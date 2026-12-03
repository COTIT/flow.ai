//! WF-18 vendor bank-detail change control (WAVE2-PLAN §4.10, contracts §16): read-only.
//! `wf18_run` (daily 04:00 UTC fan-out) reads every entity's vendors and vendor bank records with
//! WF-14's reads (one read run per entity, Y4), stores them masked (Y7: last 4 + salted hash in
//! `vendor_bank_snapshots`), and opens one `bank_details_changed` case per bank record whose hash
//! differs from its previous snapshot. The case closes only with a confirming call-back recorded
//! by another person (four eyes, W-19). Sayla edits nothing.

pub mod dto;
pub mod fake_rows;
pub mod handlers;
pub mod repo;
pub mod routes;
pub mod service;
#[cfg(test)]
mod tests;

use serde_json::json;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::{
    error::AppError,
    integrations::{
        capability::ProviderError,
        connections,
        fetch::Partial,
        group_runs,
        masking::{self, Salt},
        snapshot::{self, End},
    },
    jobs::{
        kinds::{Ctx, WF18_RUN},
        repo::{self as jobs, Claimed, NewJob},
        runner::Step,
    },
    workflows::{
        wf01_purchase::conn_ctx,
        wf05_report::LIMITS,
        wf09_ic_recon::{Client, Reader},
        wf14_vendor_dedupe::{self as wf14, read::Got},
    },
};

/// `workflow_key` of WF-18 group runs, review cases and `ext_read_runs.purpose`.
pub const WORKFLOW_KEY: &str = "wf18_bank_change";

/// The scheduled run of one workspace (contracts §16.12: dedupe `wf18_run:daily`).
pub fn run_job(ws: Uuid) -> NewJob {
    NewJob {
        workspace_id: Some(ws),
        payload: json!({}),
        dedupe_key: Some("wf18_run:daily".into()),
        concurrency_key: Some(format!("group:{ws}")),
        ..NewJob::new(WF18_RUN)
    }
}

/// Start (or join) the workspace's run with one source per entity. `(run, new, any to read)`.
pub async fn start(
    db: &mut PgConnection,
    ws: Uuid,
    user: Option<Uuid>,
) -> Result<(Uuid, bool, bool), sqlx::Error> {
    let (gr, new) = group_runs::start(&mut *db, ws, WORKFLOW_KEY, None, &json!({}), user).await?;
    if !new {
        return Ok((gr, false, true));
    }
    let ents = repo::entities(&mut *db, ws).await?;
    for (e, skip) in &ents {
        group_runs::add_source(&mut *db, ws, gr, *e, skip.as_deref()).await?;
    }
    let any = ents.iter().any(|(_, s)| s.is_none());
    if !any {
        group_runs::finish(&mut *db, ws, gr).await?;
    }
    Ok((gr, true, any))
}

/// `wf18_run`: system job = fan out one workspace job per group; workspace job = read, compare.
pub async fn run(ctx: &Ctx, job: &Claimed) -> Result<Step, AppError> {
    let Some(ws) = job.workspace_id else {
        let all = wf14::repo::group_workspaces(&ctx.db).await?;
        let mut tx = ctx.db.begin().await?;
        for ws in all {
            jobs::enqueue(&mut tx, &run_job(ws)).await?;
        }
        tx.commit().await?;
        return Ok(Step::Done);
    };
    let Some(k) = &ctx.credentials else {
        tracing::warn!("wf18: no CREDENTIALS_KEY, bank records cannot be compared");
        return Ok(Step::Done);
    };
    let gr = {
        let mut c = ctx.db.acquire().await?;
        match start(&mut c, ws, None).await? {
            (gr, true, true) => gr,
            // already running or nothing to read
            _ => return Ok(Step::Done),
        }
    };
    let salt = masking::salt(&ctx.db, k, ws).await?;
    let cc = conn_ctx(ctx)?;
    for p in wf14::repo::pending(&ctx.db, ws, gr).await? {
        let row = connections::load(&ctx.db, ws, p.connection_id).await?;
        let client = Client::build(&cc, &row);
        read_source(&ctx.db, ws, gr, &p, client.reader(), &salt).await?;
    }
    finish(&ctx.db, ws, gr).await?;
    Ok(Step::Done)
}

/// Read one entity's vendors and bank records into its own read run; store bank rows masked.
pub async fn read_source(
    db: &PgPool,
    ws: Uuid,
    gr: Uuid,
    p: &wf14::repo::Pending,
    reader: Reader<'_>,
    salt: &Salt,
) -> Result<(), AppError> {
    let got: Result<Got, ProviderError> = match reader {
        Reader::Odoo(c) => wf14::read::odoo_banks(c, &LIMITS).await,
        Reader::ErpNext(c) => wf14::read::erpnext_banks(c, &LIMITS).await,
        Reader::Fake(provider) => Ok(fake_rows::read(provider)),
        Reader::Broken(e) => Err(e),
        // NetSuite bank details sit in a SuiteApp record (W2-L9); Zoho Inventory has none (A-Q2).
        Reader::NetSuite(_) | Reader::Zoho(_) | Reader::NotSupported => {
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
    };
    let rr = snapshot::start_run(db, ws, p.connection_id, WORKFLOW_KEY).await?;
    // shortcut: a failed read is final for this run (no rail retry); the next run reads again.
    let (status, reason) = match got {
        Ok(mut got) => {
            got.f = std::mem::take(&mut got.f).done();
            snapshot::insert_records(db, ws, rr, chrono::Utc::now(), &got.f.records).await?;
            let rows: Vec<_> = got
                .banks
                .iter()
                .map(|b| {
                    (
                        b.partner_ext_id.clone(),
                        b.bank_ext_id.clone(),
                        b.number.last4(),
                        masking::bank_hash(salt, &b.number),
                    )
                })
                .collect();
            wf14::repo::insert_banks(db, ws, p.entity_id, rr, &rows).await?;
            let t = &got.f.tally;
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

/// Open a case per changed bank record, finish the run. Cases are never auto-resolved: only a
/// person closes them after a call-back. Returns the run status.
pub async fn finish(db: &PgPool, ws: Uuid, gr: Uuid) -> Result<String, AppError> {
    let mut tx = db.begin().await?;
    repo::open_cases(&mut tx, ws, gr).await?;
    let status = group_runs::finish(&mut *tx, ws, gr).await?;
    tx.commit().await?;
    Ok(status)
}
