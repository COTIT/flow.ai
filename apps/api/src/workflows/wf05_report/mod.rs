//! WF-05 cross-ERP reports (contracts §11.9, PLAN-WF02-07 §6): one `wf05_report_run` job reads
//! Odoo, then NetSuite, into the snapshot and joins them in one SQL statement. Read-only on both
//! sides. Odoo amounts are operational; NetSuite holds the final accounting values (D-52).
//! `shipped_not_invoiced` reads one Zoho Inventory connection (single-system pair, §12.9) or the
//! workspace's own Sayla Office (Office-only pair, §15.10).

pub mod office;
pub mod read;
pub mod repo;
#[cfg(test)]
mod tests;
pub mod zoho;
#[cfg(test)]
mod zoho_tests;

use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    error::AppError,
    integrations::{
        capability::{ErrorClass, ProviderError},
        connections,
        fetch::ROW_CEILING,
        providers::{Mode, SinkClient, SourceClient, netsuite, odoo, zoho as zoho_p},
        snapshot::{self, End},
    },
    jobs::{kinds::Ctx, repo::Claimed, runner::Step},
    workflows::wf01_purchase::conn_ctx,
};
use read::{ReadError, Tally};
use repo::RunRow;

/// `workflow_key` of WF-05 pairs and `ext_read_runs.purpose`.
pub const WORKFLOW_KEY: &str = "wf05_report";
/// Templates (`report_definitions.template_key`).
pub const FULFILLED: &str = "fulfilled_without_invoice";
pub const RFQ_VS_PO: &str = "rfq_vs_po";
pub const SHIPPED: &str = "shipped_not_invoiced";

/// Page size and row ceiling of one read.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub page: usize,
    pub ceiling: usize,
}

/// Production limits: NetSuite pages of 1000 (R2-N8), 100,000 rows.
pub const LIMITS: Limits = Limits {
    page: 1000,
    ceiling: ROW_CEILING,
};

fn not_live(provider: &str) -> ProviderError {
    ProviderError {
        class: ErrorClass::Validation,
        detail: format!("Reports need a live {provider} connection."),
        code: None,
        http_status: None,
    }
}

/// Job entry: payload `{"report_run_id"}`.
pub async fn run(ctx: &Ctx, job: &Claimed) -> Result<Step, AppError> {
    let ws = job
        .workspace_id
        .ok_or_else(|| AppError::Internal("wf05 job without workspace".into()))?;
    let id = job
        .payload
        .get("report_run_id")
        .and_then(Value::as_str)
        .and_then(|s| Uuid::parse_str(s).ok())
        .ok_or_else(|| AppError::Internal("wf05 job without report_run_id".into()))?;
    let Some(r) = repo::start(&ctx.db, ws, id).await? else {
        return Ok(Step::Done);
    };
    let res = read_and_join(ctx, ws, &r, job).await;
    // Last attempt: never leave the run `running` (the screen would poll for good).
    if res.is_err() && job.attempts >= job.max_attempts {
        repo::fail(&ctx.db, ws, r.id).await?;
    }
    res
}

async fn read_and_join(ctx: &Ctx, ws: Uuid, r: &RunRow, job: &Claimed) -> Result<Step, AppError> {
    let cc = conn_ctx(ctx)?;
    let src = connections::load(&ctx.db, ws, r.source_connection_id).await?;
    if r.template_key == SHIPPED && src.provider == "office" {
        return office::execute(&ctx.db, ws, r, (job.attempts, job.max_attempts)).await;
    }
    if r.template_key == SHIPPED {
        // fake provider (debug builds, e2e stack) holds no Zoho orders
        let c = if matches!(cc.mode, Mode::Fake(_)) || src.provider != "zoho_inventory" {
            Err(not_live("Zoho Inventory"))
        } else {
            let budget = src.config["daily_call_budget"]
                .as_i64()
                .unwrap_or(zoho_p::budget::DEFAULT_DAILY);
            zoho_p::Client::for_connection(&cc, &src).map(|c| (c, budget))
        };
        let c = c.as_ref().map(|(c, b)| (c, *b));
        return execute_zoho(&ctx.db, ws, r, c, (job.attempts, job.max_attempts)).await;
    }
    let tgt = connections::load(&ctx.db, ws, r.target_connection_id).await?;
    let odoo = match SourceClient::for_connection(&cc, &src) {
        Ok(SourceClient::Odoo(c)) => Ok(c),
        Ok(_) => Err(not_live("Odoo")),
        Err(e) => Err(e),
    };
    let ns = match SinkClient::for_connection(&cc, &tgt) {
        Ok(SinkClient::NetSuite(c)) => Ok(c),
        Ok(_) => Err(not_live("NetSuite")),
        Err(e) => Err(e),
    };
    execute(
        &ctx.db,
        ws,
        r,
        odoo.as_ref(),
        ns.as_ref(),
        &LIMITS,
        (job.attempts, job.max_attempts),
    )
    .await
}

/// Close one read run. `Ok(None)`: go on. `Ok(Some(Done))`: the report run failed.
/// `Err`: a transient failure with attempts left (the rail retries; the next try reads afresh).
async fn settle(
    db: &PgPool,
    ws: Uuid,
    run: Uuid,
    read_run: Uuid,
    res: Result<Tally, ReadError>,
    (attempt, max): (i32, i32),
) -> Result<Option<Step>, AppError> {
    let e = match res {
        Ok(t) => {
            let end = t.partial.map_or(End::Succeeded, End::Partial);
            snapshot::finish(db, ws, read_run, t.pages, t.rows, end).await?;
            return Ok(None);
        }
        Err(ReadError::Db(e)) => {
            snapshot::finish(db, ws, read_run, 0, 0, End::Failed(ErrorClass::Unknown)).await?;
            return Err(e.into());
        }
        Err(ReadError::Provider(e)) => e,
    };
    snapshot::finish(db, ws, read_run, 0, 0, End::Failed(e.class)).await?;
    if e.class == ErrorClass::Transient && attempt < max {
        return Err(AppError::Internal(format!("wf05 read failed: {e}")));
    }
    repo::fail(db, ws, run).await?;
    Ok(Some(Step::Done))
}

/// Read both sides and join. Provider clients are passed in (tests use the doc-copied fakes).
pub async fn execute(
    db: &PgPool,
    ws: Uuid,
    r: &RunRow,
    odoo: Result<&odoo::Client, &ProviderError>,
    ns: Result<&netsuite::Client, &ProviderError>,
    lim: &Limits,
    attempts: (i32, i32),
) -> Result<Step, AppError> {
    let fulfilled = r.template_key == FULFILLED;
    let bounds = repo::utc_bounds(db, &r.tz, r.date_from, r.date_to).await?;
    let o_run = snapshot::start_run(db, ws, r.source_connection_id, WORKFLOW_KEY).await?;
    repo::attach(db, ws, r.id, Some(o_run), None).await?;
    let res = match odoo {
        Err(e) => Err(ReadError::Provider(e.clone())),
        Ok(c) if fulfilled => read::odoo_deliveries(db, ws, o_run, c, &bounds, lim).await,
        Ok(c) => read::odoo_rfqs(db, ws, o_run, c, &bounds, lim).await,
    };
    if let Some(s) = settle(db, ws, r.id, o_run, res, attempts).await? {
        return Ok(s);
    }
    let n_run = snapshot::start_run(db, ws, r.target_connection_id, WORKFLOW_KEY).await?;
    repo::attach(db, ws, r.id, None, Some(n_run)).await?;
    let template = if fulfilled {
        repo::so_template(db, ws, r.pair_id).await?
    } else {
        None
    };
    let res = match (ns, fulfilled, &template) {
        (Err(e), _, _) => Err(ReadError::Provider(e.clone())),
        (Ok(_), true, None) => Err(ReadError::Provider(ProviderError {
            class: ErrorClass::Validation,
            detail: "No sales-order join rule is set for this pair.".into(),
            code: None,
            http_status: None,
        })),
        (Ok(c), true, Some(t)) => read::netsuite_invoices(db, ws, n_run, o_run, c, t, lim).await,
        (Ok(c), false, _) => {
            let ids = repo::linked_targets(
                db,
                ws,
                o_run,
                r.source_connection_id,
                r.target_connection_id,
            )
            .await?;
            read::netsuite_linked_pos(db, ws, n_run, &ids, c).await
        }
    };
    if let Some(s) = settle(db, ws, r.id, n_run, res, attempts).await? {
        return Ok(s);
    }
    // One transaction: a retry after a failed close never doubles the rows.
    let mut tx = db.begin().await?;
    match &template {
        Some(t) => repo::join_fulfilled(&mut *tx, ws, r.id, o_run, n_run, t).await?,
        None => repo::join_rfq(&mut *tx, ws, r.id, o_run, n_run).await?,
    }
    repo::close(&mut *tx, ws, r.id).await?;
    tx.commit().await?;
    Ok(Step::Done)
}

/// `shipped_not_invoiced` (§12.9): budget check, Zoho sales-order read, SQL rows, close.
pub async fn execute_zoho(
    db: &PgPool,
    ws: Uuid,
    r: &RunRow,
    c: Result<(&zoho_p::Client, i64), &ProviderError>,
    attempts: (i32, i32),
) -> Result<Step, AppError> {
    execute_zoho_capped(db, ws, r, c, attempts, zoho_p::RUN_CALL_CAP).await
}

/// [`execute_zoho`] with the per-run call cap passed in (tests use a small one).
pub async fn execute_zoho_capped(
    db: &PgPool,
    ws: Uuid,
    r: &RunRow,
    c: Result<(&zoho_p::Client, i64), &ProviderError>,
    attempts: (i32, i32),
    cap: usize,
) -> Result<Step, AppError> {
    let conn = r.source_connection_id;
    let read_run = snapshot::start_run(db, ws, conn, WORKFLOW_KEY).await?;
    // The single read sits in the source slot; close() reads both slots.
    repo::attach(db, ws, r.id, Some(read_run), None).await?;
    let res = match c {
        Err(e) => Err(ReadError::Provider(e.clone())),
        Ok((c, budget)) => {
            if zoho_p::budget::allows(db, ws, conn, cap as i64, budget).await? {
                zoho::sales_orders(db, ws, read_run, c, (r.date_from, r.date_to), cap).await
            } else {
                Err(ReadError::Provider(zoho_p::budget::exhausted()))
            }
        }
    };
    if let Some(s) = settle(db, ws, r.id, read_run, res, attempts).await? {
        return Ok(s);
    }
    let mut tx = db.begin().await?;
    zoho::join_shipped(&mut *tx, ws, r.id, read_run).await?;
    repo::close(&mut *tx, ws, r.id).await?;
    tx.commit().await?;
    Ok(Step::Done)
}
