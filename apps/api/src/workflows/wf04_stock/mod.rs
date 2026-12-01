//! WF-04 cross-system inventory discrepancy monitoring (PLAN-WF02-07 §5, contracts §11.8):
//! read-only. `wf04_stock_check` reads Odoo quants and the target's per-location on-hand stock
//! (NetSuite, or Zoho Inventory per contracts §12.10) into the snapshot, compares `on_hand` per mapped item and location scope in SQL, and moves review
//! cases. Nothing is adjusted in either system (D-44).

#[cfg(test)]
pub mod fake_odoo;
pub mod read;
pub mod repo;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod zoho_tests;

use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    error::AppError,
    integrations::{
        capability::{ErrorClass, ProviderError},
        connections,
        providers::{Mode, SinkClient, SourceClient, netsuite, odoo, office, zoho},
        snapshot::{self, End},
    },
    jobs::{
        kinds::{Ctx, WF04_STOCK_CHECK},
        repo::{self as jobs, Claimed, NewJob},
        runner::Step,
    },
    workflows::{
        wf01_purchase::conn_ctx,
        wf05_report::{
            LIMITS, Limits,
            read::{ReadError, Tally},
        },
    },
};

/// `workflow_key` of WF-04 pairs, review cases and `ext_read_runs.purpose`.
pub const WORKFLOW_KEY: &str = "wf04_stock";

/// Discrepancy lines per check whose recent moves are read.
/// shortcut: one Odoo call per line, capped; upgrade to one batched read if checks grow.
const MOVE_READS: i64 = 50;

/// The per-pair job (hourly fan-out, run-now route); keys per contracts §11.5.
pub fn check_job(ws: Uuid, pair: Uuid, netsuite_connection: Uuid) -> NewJob {
    NewJob {
        workspace_id: Some(ws),
        payload: json!({"pair_id": pair}),
        dedupe_key: Some(format!("wf04_stock_check:{pair}")),
        concurrency_key: Some(format!("netsuite:{netsuite_connection}")),
        ..NewJob::new(WF04_STOCK_CHECK)
    }
}

/// Source side of a stock check: Odoo or Sayla Office (contracts §15.8).
pub enum Source {
    Odoo(odoo::Client),
    Office(office::Client),
}

/// Target side of a stock check: NetSuite, Sayla Office, or Zoho Inventory with its daily call
/// budget (contracts §12.10).
pub enum Target {
    NetSuite(netsuite::Client),
    Office(office::Client),
    Zoho(zoho::Client, i64),
}

/// Both live clients of a pair, or why not.
pub struct Clients {
    pub source: Result<Source, ProviderError>,
    pub target: Result<Target, ProviderError>,
}

async fn clients(ctx: &Ctx, ws: Uuid, pair: &repo::Pair) -> Result<Clients, AppError> {
    let cc = conn_ctx(ctx)?;
    let src = connections::load(&ctx.db, ws, pair.source_connection_id).await?;
    let dst = connections::load(&ctx.db, ws, pair.target_connection_id).await?;
    Ok(Clients {
        source: match SourceClient::for_connection(&cc, &src) {
            Ok(SourceClient::Odoo(c)) => Ok(Source::Odoo(c)),
            Ok(SourceClient::Office(c)) => Ok(Source::Office(c)),
            Ok(SourceClient::Fake(_)) => Err(read::not_live("Odoo")),
            // WF-04 pairs refuse ERPNext until EW4 adds its Bin read.
            Ok(SourceClient::ErpNext(_)) => Err(read::not_live("Odoo")),
            Err(e) => Err(e),
        },
        target: if dst.provider == "zoho_inventory" {
            // fake provider (debug builds, e2e stack) holds no Zoho stock
            if matches!(cc.mode, Mode::Fake(_)) {
                Err(read::not_live("Zoho Inventory"))
            } else {
                let budget = dst.config["daily_call_budget"]
                    .as_i64()
                    .unwrap_or(zoho::budget::DEFAULT_DAILY);
                zoho::Client::for_connection(&cc, &dst).map(|c| Target::Zoho(c, budget))
            }
        } else {
            match SinkClient::for_connection(&cc, &dst) {
                Ok(SinkClient::NetSuite(c)) => Ok(Target::NetSuite(c)),
                Ok(SinkClient::Office(s)) => Ok(Target::Office(s.client)),
                Ok(SinkClient::Fake(_) | SinkClient::Zoho(_) | SinkClient::ErpNext(_)) => {
                    Err(read::not_live("NetSuite"))
                }
                Err(e) => Err(e),
            }
        },
    })
}

/// `wf04_stock_check`: as a system job, one workspace job per active pair (R-20); as a pair job,
/// run the pair's open check (or a new one).
pub async fn run(ctx: &Ctx, job: &Claimed) -> Result<Step, AppError> {
    let Some(ws) = job.workspace_id else {
        fan_out(&ctx.db).await?;
        return Ok(Step::Done);
    };
    let pair_id = job
        .payload
        .get("pair_id")
        .and_then(Value::as_str)
        .and_then(|s| Uuid::parse_str(s).ok())
        .ok_or_else(|| AppError::Internal("wf04 job without pair_id".into()))?;
    let Some(pair) = repo::pair(&ctx.db, ws, pair_id).await? else {
        return Ok(Step::Done);
    };
    let c = clients(ctx, ws, &pair).await?;
    execute(
        &ctx.db,
        ws,
        &pair,
        &c,
        &LIMITS,
        (job.attempts, job.max_attempts),
    )
    .await
}

/// System part (R-20): fan out per active pair.
pub async fn fan_out(db: &PgPool) -> Result<usize, AppError> {
    let pairs = repo::active_pairs(db).await?;
    let mut tx = db.begin().await?;
    for (ws, pair, ns) in &pairs {
        jobs::enqueue(&mut tx, &check_job(*ws, *pair, *ns)).await?;
    }
    tx.commit().await?;
    Ok(pairs.len())
}

enum Failed {
    Db(sqlx::Error),
    Provider(ProviderError),
}

impl From<ReadError> for Failed {
    fn from(e: ReadError) -> Self {
        match e {
            ReadError::Db(e) => Self::Db(e),
            ReadError::Provider(e) => Self::Provider(e),
        }
    }
}

async fn end(
    db: &PgPool,
    ws: Uuid,
    run: Uuid,
    r: &Result<Tally, ReadError>,
) -> Result<(), sqlx::Error> {
    let (pages, rows, end) = match r {
        Ok(t) => (
            t.pages,
            t.rows,
            t.partial.map_or(End::Succeeded, End::Partial),
        ),
        Err(ReadError::Provider(e)) => (0, 0, End::Failed(e.class)),
        Err(ReadError::Db(_)) => (0, 0, End::Failed(ErrorClass::Unknown)),
    };
    snapshot::finish(db, ws, run, pages, rows, end).await
}

/// Read both sides, compare and move cases for the pair's open check. `Err` = transient with
/// attempts left (the rail retries; the check stays `running` and the retry picks it up).
pub async fn execute(
    db: &PgPool,
    ws: Uuid,
    pair: &repo::Pair,
    c: &Clients,
    lim: &Limits,
    (attempt, max): (i32, i32),
) -> Result<Step, AppError> {
    let check = repo::open_check(db, ws, pair).await?;
    let setup = repo::setup(db, ws, pair.id).await?;
    let odoo_run = snapshot::start_run(db, ws, pair.source_connection_id, WORKFLOW_KEY).await?;
    repo::set_runs(db, ws, check, odoo_run, None).await?;
    let res = match &c.source {
        Ok(Source::Odoo(oc)) => read::odoo_stock(db, ws, odoo_run, oc, &setup, lim).await,
        Ok(Source::Office(oc)) => read::office_source(db, ws, odoo_run, oc, &setup).await,
        Err(e) => Err(ReadError::Provider(e.clone())),
    };
    let fail = match res {
        Err(e) => {
            let r = Err(e);
            end(db, ws, odoo_run, &r).await?;
            r.err().map(Failed::from)
        }
        Ok(mut odoo_tally) => {
            let ns_run =
                snapshot::start_run(db, ws, pair.target_connection_id, WORKFLOW_KEY).await?;
            repo::set_runs(db, ws, check, odoo_run, Some(ns_run)).await?;
            let res = match &c.target {
                Ok(Target::NetSuite(nc)) => read::netsuite_stock(db, ws, ns_run, nc, &setup).await,
                Ok(Target::Office(oc)) => read::office_target(db, ws, ns_run, oc, &setup).await,
                Ok(Target::Zoho(zc, budget)) => {
                    let calls = read::zoho_calls(&setup) as i64;
                    let conn = pair.target_connection_id;
                    if zoho::budget::allows(db, ws, conn, calls, *budget).await? {
                        read::zoho_stock(db, ws, ns_run, zc, &setup).await
                    } else {
                        Err(ReadError::Provider(zoho::budget::exhausted()))
                    }
                }
                Err(e) => Err(ReadError::Provider(e.clone())),
            };
            end(db, ws, ns_run, &res).await?;
            match res {
                Err(e) => {
                    snapshot::finish(
                        db,
                        ws,
                        odoo_run,
                        odoo_tally.pages,
                        odoo_tally.rows,
                        End::Succeeded,
                    )
                    .await?;
                    Some(Failed::from(e))
                }
                Ok(_) => {
                    repo::fill_lines(db, ws, check, pair.id, odoo_run, ns_run).await?;
                    // explanations are best effort: a failed move read leaves the quants as evidence
                    if let Ok(Source::Odoo(oc)) = &c.source {
                        for (product, locs) in
                            repo::discrepancies(db, ws, check, MOVE_READS).await?
                        {
                            match read::odoo_moves(
                                db,
                                ws,
                                odoo_run,
                                oc,
                                &product,
                                &locs,
                                &mut odoo_tally,
                            )
                            .await
                            {
                                Ok(()) | Err(ReadError::Provider(_)) => {}
                                Err(ReadError::Db(e)) => return Err(e.into()),
                            }
                        }
                    }
                    end(db, ws, odoo_run, &Ok(odoo_tally)).await?;
                    let mut tx = db.begin().await?;
                    repo::close(&mut tx, ws, check, pair.id, odoo_run).await?;
                    tx.commit().await?;
                    None
                }
            }
        }
    };
    let e = match fail {
        None => return Ok(Step::Done),
        Some(Failed::Db(e)) => {
            repo::failed(db, ws, check, "unknown").await?;
            return Err(e.into());
        }
        Some(Failed::Provider(e)) => e,
    };
    if e.class == ErrorClass::Transient && attempt < max {
        return Err(AppError::Internal(format!("wf04 read failed: {e}")));
    }
    // Q5: a permanent read failure is a failed check with its class; the screen says why.
    let class = crate::workflows::recovery::category::code(e.class);
    repo::failed(db, ws, check, class).await?;
    Ok(Step::Done)
}
