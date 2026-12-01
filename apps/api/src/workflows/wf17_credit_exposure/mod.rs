//! WF-17 group credit exposure check (WAVE2-PLAN §4.9, contracts §16): read-only on every ERP. A
//! group limit per customer party and currency lives in Sayla (D-W16). `wf17_run` reads each
//! entity's open invoices and open orders of the party's confirmed records (one read run per
//! entity, Y4); SQL sums them per entity and currency and compares with the limit (no FX, D-W04).
//! A WF-08 dispatch check of a limited customer starts a run and shows the credit line (never
//! blocks). No review cases (W-18), no concurrency key (W-28: voice answers stay fast).

pub mod dto;
pub mod fake_rows;
pub mod fetch;
pub mod handlers;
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
        fetch::Partial,
        group_runs,
        snapshot::{self, End},
    },
    jobs::{
        kinds::{Ctx, WF17_RUN},
        repo::{self as jobs, Claimed, NewJob},
        runner::Step,
    },
    workflows::wf11_customer_view::{
        repo::{Pending, pending},
        sources::{self, Source},
    },
};

/// `workflow_key` of WF-17 group runs and `ext_read_runs.purpose`.
pub const WORKFLOW_KEY: &str = "wf17_credit_exposure";

fn job(ws: Uuid, run: Uuid) -> NewJob {
    NewJob {
        workspace_id: Some(ws),
        payload: json!({ "group_run_id": run }),
        dedupe_key: Some(run.to_string()),
        ..NewJob::new(WF17_RUN)
    }
}

/// Start (or join) the party's run in `db`, one source per entity with confirmed records, and
/// queue its job; nothing to read finishes it now (failed when no entity, §16.4).
pub async fn begin(
    db: &mut PgConnection,
    ws: Uuid,
    party: Uuid,
    user: Option<Uuid>,
) -> Result<Uuid, AppError> {
    let (run, new) = group_runs::start(
        &mut *db,
        ws,
        WORKFLOW_KEY,
        None,
        &json!({ "party_id": party }),
        user,
    )
    .await?;
    if new {
        let targets = repo::targets(&mut *db, ws, party).await?;
        for (e, skip) in &targets {
            group_runs::add_source(&mut *db, ws, run, *e, skip.as_deref()).await?;
        }
        if targets.iter().all(|(_, s)| s.is_some()) {
            repo::store_lines(&mut *db, ws, run, party).await?;
            group_runs::finish(&mut *db, ws, run).await?;
        } else {
            jobs::enqueue(&mut *db, &job(ws, run)).await?;
        }
    }
    Ok(run)
}

/// `wf17_run`: read every running source, store the exposure lines, finish the run in SQL.
pub async fn run(ctx: &Ctx, job: &Claimed) -> Result<Step, AppError> {
    let ws = job
        .workspace_id
        .ok_or_else(|| AppError::Internal("wf17 job without workspace".into()))?;
    let id = job
        .payload
        .get("group_run_id")
        .and_then(Value::as_str)
        .and_then(|s| Uuid::parse_str(s).ok())
        .ok_or_else(|| AppError::Internal("wf17 job without group_run_id".into()))?;
    let Some(r) = repo::run(&ctx.db, ws, id).await? else {
        return Ok(Step::Done);
    };
    for p in pending(&ctx.db, ws, id, r.party_id).await? {
        let erp = sources::client(ctx, ws, p.connection_id).await?;
        read_source(&ctx.db, ws, id, &p, erp.as_ref()).await?;
    }
    finish(&ctx.db, ws, id, r.party_id).await?;
    Ok(Step::Done)
}

/// Store the lines and close the run (one transaction).
pub async fn finish(db: &PgPool, ws: Uuid, run: Uuid, party: Uuid) -> Result<String, AppError> {
    let mut tx = db.begin().await?;
    repo::store_lines(&mut *tx, ws, run, party).await?;
    let st = group_runs::finish(&mut *tx, ws, run).await?;
    tx.commit().await?;
    Ok(st)
}

/// Read one entity's open documents into a read run and close its source. The client is passed
/// in so tests can use the fake rows or a fake ERP.
pub async fn read_source(
    db: &PgPool,
    ws: Uuid,
    run: Uuid,
    p: &Pending,
    erp: Result<&Source, &ProviderError>,
) -> Result<(), AppError> {
    let read = snapshot::start_run(db, ws, p.connection_id, WORKFLOW_KEY).await?;
    let got = match erp {
        Ok(erp) => {
            fetch::open_docs(db, ws, p.connection_id, erp, &p.scope_ref, &p.customers).await?
        }
        Err(e) => Err(e.clone()),
    };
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

/// WF-08 check of plan `plan` in `tx`: when the order's customer is a confirmed group customer
/// with a group limit, start (or join) its exposure run. Informational; never blocks the plan.
pub async fn start_for_plan(
    tx: &mut PgConnection,
    ws: Uuid,
    plan: Uuid,
    user: Uuid,
) -> Result<(), AppError> {
    let Some(party) = repo::plan_party(&mut *tx, ws, plan).await? else {
        return Ok(());
    };
    if !repo::limits(&mut *tx, ws, party).await?.is_empty() {
        begin(tx, ws, party, Some(user)).await?;
    }
    Ok(())
}

/// The credit line of WF-08 plan `plan`: null when its customer is not a confirmed group
/// customer; else the party's latest run against its limits.
pub async fn credit_line(
    db: &mut PgConnection,
    ws: Uuid,
    plan: Uuid,
) -> Result<Option<dto::CreditLine>, AppError> {
    let Some(party) = repo::plan_party(&mut *db, ws, plan).await? else {
        return Ok(None);
    };
    let has_limits = !repo::limits(&mut *db, ws, party).await?.is_empty();
    let last = repo::latest_run(&mut *db, ws, party).await?;
    let per_currency = if has_limits {
        let complete = last.as_ref().is_some_and(|r| r.status == "succeeded");
        repo::per_currency(&mut *db, ws, last.as_ref().map(|r| r.id), party, complete).await?
    } else {
        vec![]
    };
    Ok(Some(dto::CreditLine {
        party_id: party,
        state: dto::state(has_limits, &per_currency).into(),
        group_run_id: last.filter(|_| has_limits).map(|r| r.id),
        per_currency,
    }))
}
