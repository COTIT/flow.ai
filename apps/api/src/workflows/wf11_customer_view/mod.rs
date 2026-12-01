//! WF-11 customer view across every ERP (contracts §16, plan §4.3): the nightly party scan
//! (customer masters → Y2 suggestions) and per-party document runs. Read-only on every ERP.

pub mod dto;
pub mod fake_rows;
pub mod fetch;
pub mod handlers;
pub mod read;
pub mod repo;
pub mod run;
pub mod sources;
#[cfg(test)]
mod tests;

use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    error::AppError,
    integrations::{
        parties::scan,
        snapshot::{self, End},
    },
    jobs::{
        kinds::{Ctx, GROUP_PARTY_SCAN},
        repo::{self as jobs, Claimed, NewJob},
        runner::Step,
    },
};

pub const WORKFLOW_KEY: &str = "wf11_customer_view";

/// Workspace job of the party scan (contracts §16.12).
pub fn scan_job(ws: Uuid, kind: &str) -> NewJob {
    NewJob {
        workspace_id: Some(ws),
        payload: json!({ "kind": kind }),
        dedupe_key: Some(format!("group_party_scan:{kind}")),
        concurrency_key: Some(format!("group:{ws}")),
        ..NewJob::new(GROUP_PARTY_SCAN)
    }
}

/// Connections behind the workspace's active entities.
async fn connections(db: &PgPool, ws: Uuid) -> Result<Vec<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        "SELECT DISTINCT connection_id FROM group_entities
         WHERE workspace_id = $1 AND status = 'active' ORDER BY connection_id",
        ws
    )
    .fetch_all(db)
    .await
}

/// `group_party_scan`: as a system job, one workspace job per workspace with an active entity;
/// as a workspace job, read each connection's customers, then suggest links in SQL.
pub async fn party_scan(ctx: &Ctx, job: &Claimed) -> Result<Step, AppError> {
    let Some(ws) = job.workspace_id else {
        let all = sqlx::query_scalar!(
            "SELECT DISTINCT workspace_id FROM group_entities WHERE status = 'active'"
        )
        .fetch_all(&ctx.db)
        .await?;
        let mut tx = ctx.db.begin().await?;
        for ws in all {
            jobs::enqueue(&mut tx, &scan_job(ws, "customer")).await?;
        }
        tx.commit().await?;
        return Ok(Step::Done);
    };
    for conn in connections(&ctx.db, ws).await? {
        let erp = sources::client(ctx, ws, conn).await?;
        read_partners(&ctx.db, ws, conn, erp.as_ref()).await?;
    }
    let mut c = ctx.db.acquire().await?;
    scan::suggest_customers(&mut c, ws).await?;
    Ok(Step::Done)
}

/// One `wf11_customer_view` read of `conn`'s customer masters. A failed ERP is recorded on the
/// read run and skipped: the scan suggests from the connections that answered.
pub async fn read_partners(
    db: &PgPool,
    ws: Uuid,
    conn: Uuid,
    erp: Result<&sources::Source, &crate::integrations::capability::ProviderError>,
) -> Result<(), AppError> {
    let run = snapshot::start_run(db, ws, conn, WORKFLOW_KEY).await?;
    let got = match erp {
        Ok(erp) => sources::partners(db, ws, conn, erp).await?,
        Err(e) => Err(e.clone()),
    };
    match got {
        Ok(f) => {
            snapshot::insert_records(db, ws, run, chrono::Utc::now(), &f.records).await?;
            let end = f.tally.partial.map_or(End::Succeeded, End::Partial);
            snapshot::finish(db, ws, run, f.tally.pages, f.tally.rows, end).await?;
        }
        Err(e) => snapshot::finish(db, ws, run, 0, 0, End::Failed(e.class)).await?,
    }
    Ok(())
}
