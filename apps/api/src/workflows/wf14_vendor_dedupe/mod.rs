//! WF-14 group vendor dedupe + duplicate bill check (WAVE2-PLAN §4.6, contracts §16): read-only.
//! `wf14_run` reads every entity's vendors, vendor bank records (Y7: last 4 + salted hash only)
//! and bills (one read run per entity, Y4), suggests vendor links in SQL (Y2, never confirmed
//! here, D-W08), lists duplicate bills of confirmed vendors across entities and opens one case
//! each (D-W13: a case only, never a payment block). Scheduled daily 03:00 UTC (W-27).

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
        masking::{self, Salt},
        parties::scan,
        providers::zoho,
        snapshot::{self, End},
    },
    jobs::{
        kinds::{Ctx, WF14_RUN},
        repo::{self as jobs, Claimed, NewJob},
        runner::Step,
    },
    workflows::{
        wf01_purchase::conn_ctx,
        wf05_report::LIMITS,
        wf09_ic_recon::{Client, Reader},
    },
};

/// `workflow_key` of WF-14 group runs, review cases and `ext_read_runs.purpose`.
pub const WORKFLOW_KEY: &str = "wf14_vendor_dedupe";

/// The run job: one group run (POST), or the scheduled run of a workspace (`None`).
pub fn run_job(ws: Uuid, gr: Option<Uuid>) -> NewJob {
    NewJob {
        workspace_id: Some(ws),
        payload: json!({ "group_run_id": gr }),
        dedupe_key: Some(gr.map_or_else(|| "wf14_run:daily".into(), |g| g.to_string())),
        concurrency_key: Some(format!("group:{ws}")),
        ..NewJob::new(WF14_RUN)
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
        // nothing to read: finish now (failed when no entity, as §16.4)
        group_runs::finish(&mut *db, ws, gr).await?;
    }
    Ok((gr, true, any))
}

/// `wf14_run`: system job = fan out one workspace job per group; workspace job = read, then finish.
pub async fn run(ctx: &Ctx, job: &Claimed) -> Result<Step, AppError> {
    let Some(ws) = job.workspace_id else {
        let all = repo::group_workspaces(&ctx.db).await?;
        let mut tx = ctx.db.begin().await?;
        for ws in all {
            jobs::enqueue(&mut tx, &run_job(ws, None)).await?;
        }
        tx.commit().await?;
        return Ok(Step::Done);
    };
    let gr = match job
        .payload
        .get("group_run_id")
        .and_then(Value::as_str)
        .and_then(|s| Uuid::parse_str(s).ok())
    {
        Some(gr) => gr,
        None => {
            let mut c = ctx.db.acquire().await?;
            match start(&mut c, ws, None).await? {
                (gr, true, true) => gr,
                // already running (that run's job reads it) or nothing to read
                _ => return Ok(Step::Done),
            }
        }
    };
    if repo::run(&ctx.db, ws, gr).await?.is_none() {
        return Ok(Step::Done);
    }
    let salt = match &ctx.credentials {
        Some(k) => Some(masking::salt(&ctx.db, k, ws).await?),
        None => {
            tracing::warn!("wf14: no CREDENTIALS_KEY, bank records are not hashed");
            None
        }
    };
    let cc = conn_ctx(ctx)?;
    for p in repo::pending(&ctx.db, ws, gr).await? {
        let row = connections::load(&ctx.db, ws, p.connection_id).await?;
        let client = Client::build(&cc, &row);
        read_source(&ctx.db, ws, gr, &p, client.reader(), salt.as_ref()).await?;
    }
    finish(&ctx.db, ws, gr).await?;
    Ok(Step::Done)
}

/// Read one entity into its own read run, store masked bank rows, close its source.
pub async fn read_source(
    db: &PgPool,
    ws: Uuid,
    gr: Uuid,
    p: &repo::Pending,
    reader: Reader<'_>,
    salt: Option<&Salt>,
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
    let got: Result<read::Got, ProviderError> = match reader {
        Reader::Odoo(c) => read::odoo(c, scope, &LIMITS).await,
        Reader::ErpNext(c) => read::erpnext(c, scope, &LIMITS).await,
        Reader::NetSuite(c) => read::netsuite(c, scope, &LIMITS).await,
        Reader::Zoho(c) => read::zoho(c, zoho::RUN_CALL_CAP).await,
        Reader::Fake(provider) => Ok(fake_rows::read(provider)),
        Reader::Broken(e) => Err(e),
        Reader::NotSupported => unreachable!("skipped above"),
    };
    // shortcut: a failed read is final for this run (no rail retry); the next run reads again.
    let (status, reason) = match got {
        Ok(got) => {
            snapshot::insert_records(db, ws, rr, chrono::Utc::now(), &got.f.records).await?;
            if let Some(salt) = salt {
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
                repo::insert_banks(db, ws, p.entity_id, rr, &rows).await?;
            }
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

/// Suggest vendor links, list duplicates, open cases, finish the run; resolve cases a fully
/// succeeded run no longer shows. Returns the run status.
pub async fn finish(db: &PgPool, ws: Uuid, gr: Uuid) -> Result<String, AppError> {
    let mut tx = db.begin().await?;
    scan::suggest_vendors(&mut tx, ws).await?;
    repo::fill_candidates(&mut tx, ws, gr).await?;
    repo::open_cases(&mut tx, ws, gr).await?;
    let status = group_runs::finish(&mut *tx, ws, gr).await?;
    if status == "succeeded" {
        repo::resolve_gone(&mut tx, ws, gr).await?;
    }
    tx.commit().await?;
    Ok(status)
}
