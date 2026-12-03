//! WF-20 group receivables (WAVE2-PLAN §4.12, contracts §16): read-only on every ERP. `wf20_run`
//! reads each entity's open invoices and unapplied customer payments of confirmed group customers
//! (Y2; one read run per entity, Y4). SQL matches an unapplied payment in entity A to an open
//! invoice of the same group customer in entity B (same currency, equal amount, no FX) and opens
//! one `payment_other_entity` case per single match. The group statement (open items per entity,
//! ageing buckets) is SQL at read time and is mailed by the `group_customer_statement` scheduled
//! report, which queues a fresh run. Sayla books no journal (D-W18).

pub mod dto;
pub mod fake_rows;
pub mod fetch;
pub mod handlers;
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
        fetch::Partial,
        group_runs,
        snapshot::{self, End},
    },
    jobs::{
        kinds::{Ctx, WF20_RUN},
        repo::{self as jobs, Claimed, NewJob},
        runner::Step,
    },
    workflows::wf11_customer_view::sources::{self, Source},
};

/// `workflow_key` of WF-20 group runs, review cases and `ext_read_runs.purpose`.
pub const WORKFLOW_KEY: &str = "wf20_group_ar";

fn job(ws: Uuid, run: Uuid) -> NewJob {
    NewJob {
        workspace_id: Some(ws),
        payload: json!({ "group_run_id": run }),
        dedupe_key: Some(run.to_string()),
        concurrency_key: Some(format!("group:{ws}")),
        ..NewJob::new(WF20_RUN)
    }
}

/// Start (or join) the run for `party` (None = every group customer) at `as_of`, one source per
/// entity with confirmed customer records, and queue its job; nothing to read finishes it now.
pub async fn begin(
    db: &mut PgConnection,
    ws: Uuid,
    party: Option<Uuid>,
    as_of: Option<NaiveDate>,
    user: Option<Uuid>,
) -> Result<Uuid, AppError> {
    let params = json!({ "party_id": party, "as_of": as_of });
    let (run, new) = group_runs::start(&mut *db, ws, WORKFLOW_KEY, as_of, &params, user).await?;
    if new {
        let targets = repo::targets(&mut *db, ws, party).await?;
        for (e, skip) in &targets {
            group_runs::add_source(&mut *db, ws, run, *e, skip.as_deref()).await?;
        }
        if targets.iter().all(|(_, s)| s.is_some()) {
            close(db, ws, run, party).await?;
        } else {
            jobs::enqueue(&mut *db, &job(ws, run)).await?;
        }
    }
    Ok(run)
}

/// `wf20_run`: read every running source, then match and finish in SQL.
pub async fn run(ctx: &Ctx, job: &Claimed) -> Result<Step, AppError> {
    let ws = job
        .workspace_id
        .ok_or_else(|| AppError::Internal("wf20 job without workspace".into()))?;
    let id = job
        .payload
        .get("group_run_id")
        .and_then(Value::as_str)
        .and_then(|s| Uuid::parse_str(s).ok())
        .ok_or_else(|| AppError::Internal("wf20 job without group_run_id".into()))?;
    let Some(r) = repo::run(&ctx.db, ws, id).await? else {
        return Ok(Step::Done);
    };
    for p in repo::pending(&ctx.db, ws, id, r.party_id).await? {
        let erp = sources::client(ctx, ws, p.connection_id).await?;
        read_source(&ctx.db, ws, id, &p, erp.as_ref()).await?;
    }
    finish(&ctx.db, ws, id, r.party_id).await?;
    Ok(Step::Done)
}

/// Matches, cases and the run status in `db`; cases a fully read run no longer shows resolve.
async fn close(
    db: &mut PgConnection,
    ws: Uuid,
    run: Uuid,
    party: Option<Uuid>,
) -> Result<String, AppError> {
    repo::store_matches(&mut *db, ws, run, party).await?;
    repo::open_cases(&mut *db, ws, run).await?;
    let st = group_runs::finish(&mut *db, ws, run).await?;
    if st == "succeeded" {
        repo::resolve_gone(&mut *db, ws, run, party).await?;
    }
    Ok(st)
}

/// Close the run (one transaction). Returns its status.
pub async fn finish(
    db: &PgPool,
    ws: Uuid,
    run: Uuid,
    party: Option<Uuid>,
) -> Result<String, AppError> {
    let mut tx = db.begin().await?;
    let st = close(&mut tx, ws, run, party).await?;
    tx.commit().await?;
    Ok(st)
}

/// Read one entity's open invoices and unapplied payments into a read run and close its source.
/// The client is passed in so tests can use the fake rows or a fake ERP.
pub async fn read_source(
    db: &PgPool,
    ws: Uuid,
    run: Uuid,
    p: &repo::Pending,
    erp: Result<&Source, &ProviderError>,
) -> Result<(), AppError> {
    let read = snapshot::start_run(db, ws, p.connection_id, WORKFLOW_KEY).await?;
    let got = match erp {
        Ok(erp) => {
            fetch::open_items(db, ws, p.connection_id, erp, &p.scope_ref, &p.customers).await?
        }
        Err(e) => Err(e.clone()),
    };
    // shortcut: a failed read is final for this run (no rail retry); the next run reads again.
    let (status, reason) = match got {
        Ok(f) => {
            snapshot::insert_records(db, ws, read, chrono::Utc::now(), &f.records).await?;
            let end = f.tally.partial.map_or(End::Succeeded, End::Partial);
            snapshot::finish(db, ws, read, f.tally.pages, f.tally.rows, end).await?;
            match f.tally.partial {
                None => ("succeeded", None),
                Some(Partial::RowCeiling) => ("partial", Some("row_ceiling")),
                Some(_) => ("partial", Some("page_limit")),
            }
        }
        Err(e) => {
            snapshot::finish(db, ws, read, 0, 0, End::Failed(e.class)).await?;
            ("failed", Some("read_failed"))
        }
    };
    group_runs::finish_source(db, ws, run, p.entity_id, Some(read), status, reason).await?;
    Ok(())
}

/// `group_customer_statement` mail text: each group customer's open total and past-due part per
/// currency from the latest finished every-customer run, then queue a fresh run for the next mail.
/// None when nothing is open (`skipped_empty`).
pub async fn mail_text(db: &PgPool, ws: Uuid, user: Uuid) -> Result<Option<String>, AppError> {
    let lines = repo::mail_lines(db, ws).await?;
    // A failed refresh must not lose this mail.
    if let Err(e) = queue_all(db, ws, user).await {
        tracing::warn!(error = %e, "group receivables refresh not queued");
    }
    let Some(first) = lines.first() else {
        return Ok(None);
    };
    let mut out = format!(
        "Open customer invoices across the group, as of {} (each currency on its own, never converted):\n",
        first.as_of.format("%Y-%m-%d %H:%M UTC")
    );
    for l in &lines {
        out.push_str(&format!(
            "- {}: {} {} open, {} {} past due\n",
            l.party_label, l.total, l.currency_ref, l.overdue, l.currency_ref
        ));
    }
    Ok(Some(out))
}

async fn queue_all(db: &PgPool, ws: Uuid, user: Uuid) -> Result<(), AppError> {
    let mut tx = db.begin().await?;
    begin(&mut tx, ws, None, None, Some(user)).await?;
    tx.commit().await?;
    Ok(())
}
