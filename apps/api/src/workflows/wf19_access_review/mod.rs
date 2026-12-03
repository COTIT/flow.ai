//! WF-19 access review across ERPs (WAVE2-PLAN §4.11, contracts §16): read-only. `wf19_run`
//! reads every entity's users and groups / roles (one read run per entity, Y4), suggests person
//! links in SQL (Y2 `person`, e-mail domain + name; never confirmed here, D-W08), applies the
//! customer's conflict rules to confirmed persons' active grants and opens one case per person
//! and rule. Never writes to an ERP. Permission `integration.manage` (D-W17). On demand only.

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
        parties::scan,
        providers::zoho,
        snapshot::{self, End},
    },
    jobs::{
        kinds::{Ctx, WF19_RUN},
        repo::{Claimed, NewJob},
        runner::Step,
    },
    workflows::{
        wf01_purchase::conn_ctx,
        wf05_report::LIMITS,
        wf09_ic_recon::{Client, Reader},
        wf11_customer_view::fetch::Fetched,
    },
};

/// `workflow_key` of WF-19 group runs, review cases and `ext_read_runs.purpose`.
pub const WORKFLOW_KEY: &str = "wf19_access_review";

/// The run job of one group run.
pub fn run_job(ws: Uuid, gr: Uuid) -> NewJob {
    NewJob {
        workspace_id: Some(ws),
        payload: json!({ "group_run_id": gr }),
        dedupe_key: Some(gr.to_string()),
        concurrency_key: Some(format!("group:{ws}")),
        ..NewJob::new(WF19_RUN)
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
    let ents = crate::workflows::wf14_vendor_dedupe::repo::entities(&mut *db, ws).await?;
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

/// `wf19_run`: payload `{"group_run_id"}`; read every running source, then finish.
pub async fn run(ctx: &Ctx, job: &Claimed) -> Result<Step, AppError> {
    let ws = job
        .workspace_id
        .ok_or_else(|| AppError::Internal("wf19 job without workspace".into()))?;
    let Some(gr) = job
        .payload
        .get("group_run_id")
        .and_then(Value::as_str)
        .and_then(|s| Uuid::parse_str(s).ok())
    else {
        return Err(AppError::Internal("wf19 job without group_run_id".into()));
    };
    if repo::run(&ctx.db, ws, gr).await?.is_none() {
        return Ok(Step::Done);
    }
    let cc = conn_ctx(ctx)?;
    for p in crate::workflows::wf14_vendor_dedupe::repo::pending(&ctx.db, ws, gr).await? {
        let row = connections::load(&ctx.db, ws, p.connection_id).await?;
        let client = Client::build(&cc, &row);
        read_source(&ctx.db, ws, gr, &p, client.reader()).await?;
    }
    finish(&ctx.db, ws, gr).await?;
    Ok(Step::Done)
}

/// Read one entity's users and groups into its own read run, close its source.
pub async fn read_source(
    db: &PgPool,
    ws: Uuid,
    gr: Uuid,
    p: &crate::workflows::wf14_vendor_dedupe::repo::Pending,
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
        Reader::Odoo(c) => read::odoo(c, scope, &LIMITS).await,
        Reader::ErpNext(c) => read::erpnext(c, &LIMITS).await,
        Reader::NetSuite(c) => read::netsuite(c, scope, &LIMITS).await,
        Reader::Zoho(c) => read::zoho(c, zoho::RUN_CALL_CAP).await,
        Reader::Fake(provider) => Ok(fake_rows::read(provider)),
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

/// Suggest person links, list conflicts of confirmed persons, open cases, finish the run; resolve
/// cases a fully succeeded run no longer shows. Returns the run status.
pub async fn finish(db: &PgPool, ws: Uuid, gr: Uuid) -> Result<String, AppError> {
    let mut tx = db.begin().await?;
    scan::suggest_persons(&mut tx, ws).await?;
    repo::fill_lines(&mut tx, ws, gr).await?;
    repo::open_cases(&mut tx, ws, gr).await?;
    let status = group_runs::finish(&mut *tx, ws, gr).await?;
    if status == "succeeded" {
        repo::resolve_gone(&mut tx, ws, gr).await?;
    }
    tx.commit().await?;
    Ok(status)
}
