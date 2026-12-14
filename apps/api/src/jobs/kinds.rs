//! The job kinds this build runs, their handlers and their schedules. A new kind is a const
//! here, a match arm in `dispatch` and, when recurring, a `SCHEDULES` entry.

use std::sync::Arc;

use sqlx::PgPool;

use crate::{
    cleanup,
    error::AppError,
    jobs::{
        repo::Claimed,
        runner::{Handler, Step},
        scheduler::{Every, Schedule},
    },
    modules::{
        messages::repo as messages, orders, shipping_tracking::service as tracking, stock::sweep,
        webhooks::deliver,
    },
    outbound::Outbound,
    storage::Store,
};

/// Marks email sends a dead request left open as `unknown` (every 5 min).
pub const CLOSE_STUCK_SENDS: &str = "close_stuck_sends";
/// Deletes stale rows: tokens, invites, login quotas, old jobs and slots (hourly).
pub const PRUNE: &str = "prune";
/// Finishes file rows a crash left half written or half deleted (hourly).
pub const FILE_SWEEP: &str = "file_sweep";
/// Send a survey voucher only to its original respondent.
pub const FARM_VOUCHER_SMS: &str = "farm_voucher_sms";
/// Runs one durable invoice delivery intent.
pub const INVOICE_DELIVERY: &str = "invoice_delivery";
/// Reconcile interrupted invoice transport attempts without replay.
pub const INVOICE_DELIVERY_SWEEP: &str = "invoice_delivery_sweep";
/// Removes ended/orphaned provider conversations every minute.
pub const ASSISTANT_CLEANUP: &str = "assistant_cleanup";
/// Zero stock rows for every product in a new main or store warehouse (`stock::sweep`).
pub const STOCK_SEED: &str = "stock_seed";

/// Turns a workspace's pending webhook events into deliveries (`webhooks::deliver`).
pub const WEBHOOK_FANOUT: &str = "webhook_fanout";

/// POSTs one signed webhook delivery (`webhooks::deliver`).
pub const WEBHOOK_DELIVER: &str = "webhook_deliver";

/// Re-queues fan-outs for events left pending (every minute, `webhooks::deliver::sweep`).
pub const WEBHOOK_SWEEP: &str = "webhook_sweep";

/// Cancels web orders whose payment window passed and gives their stock back (every minute,
/// `orders::checkout::expire`).
pub const ORDER_EXPIRE: &str = "order_expire";

/// Re-fetches payments named by provider webhooks and applies what the provider says
/// (`orders::payments::drain`).
pub const PAYMENT_INBOX: &str = "payment_inbox";

/// Retries payment and refund creates a dead request left behind (same idempotency key) and
/// re-fetches payments left open (every minute, `orders::payments::sweep`).
pub const PAYMENT_SWEEP: &str = "payment_sweep";

/// Re-fetches trackers named by carrier webhooks or queued by the sweep
/// (`shipping_tracking::service::drain`).
pub const SHIPPING_INBOX: &str = "shipping_inbox";

/// Queues trackers due by cadence or silent for 6 h; re-drives pending inboxes (every 15 min,
/// `shipping_tracking::service::sweep`).
pub const SHIPPING_SWEEP: &str = "shipping_sweep";

/// Registers or re-enables each connected workspace's tracking webhook (hourly; per workspace
/// when an API key is saved, `shipping_tracking::service::health`).
pub const SHIPPING_WEBHOOK_HEALTH: &str = "shipping_webhook_health";

/// Daily and change-triggered financial checks.
pub const ADVISOR: &str = "financial_advisor";

/// Mails due scheduled reports (every 5 min, `scheduled_reports::runner`).
pub const SCHEDULED_REPORTS: &str = "scheduled_reports";
/// Revisioned product preparation and approved native writes.
pub const PRODUCT_BULK: &str = "product_bulk";
/// Expire drafts and remove private sources/audit within the import retention policy.
pub const PRODUCT_BULK_PRUNE: &str = "product_bulk_prune";
/// Applies a validated master-data import, one row per transaction (`imports::worker`).
pub const IMPORT_APPLY: &str = "import_apply";

/// WF-01: system job each minute enqueueing the due per-pair jobs (`wf01_purchase::tick`).
pub const WF01_TICK: &str = "wf01_tick";
/// WF-01: cursor poll of one pair's Odoo RFQs (`wf01_purchase::poll`).
pub const WF01_POLL: &str = "wf01_poll";
/// WF-01: re-read live requests of one pair (`wf01_purchase::sweep`).
pub const WF01_SWEEP: &str = "wf01_sweep";
/// WF-01: id scan of every eligible RFQ of one pair (`wf01_purchase::full_scan`).
pub const WF01_FULL_SCAN: &str = "wf01_full_scan";
/// WF-01: one approved execution (`wf01_purchase::execute`).
pub const WF01_EXECUTE: &str = "wf01_execute";
/// WF-01: settle an ambiguous write (`wf01_purchase::reconcile`).
pub const WF01_RECONCILE: &str = "wf01_reconcile";
/// WF-03: system job checking due exchange expectations (`recovery::sweep`).
pub const WF03_EXPECT_SWEEP: &str = "wf03_expect_sweep";
/// WF-03: system job probing every live connection (`recovery::health`).
pub const WF03_HEALTH: &str = "wf03_health";
/// WF-05: one cross-ERP report run (`wf05_report`); dedupe key = the run id.
pub const WF05_REPORT_RUN: &str = "wf05_report_run";
/// WF-02: hourly scan; system run fans out per active pair (`{"pair_id"}`), §11.5.
pub const WF02_MATCH_SCAN: &str = "wf02_match_scan";
/// WF-02: read and compare one PO; dedupe `<pair>:<po_ref>`, concurrency `wf02:<pair>`.
pub const WF02_MATCH_PO: &str = "wf02_match_po";
/// WF-04: hourly stock check; system run fans out per active pair (`{"pair_id"}`), §11.5.
pub const WF04_STOCK_CHECK: &str = "wf04_stock_check";
/// WF-06: hourly scan; system run fans out per active pair (`{"pair_id"}`), §11.5.
pub const WF06_SCAN: &str = "wf06_scan";
/// WF-06: one `action_replenish` execution (W1); dedupe = execution id.
pub const WF06_EXECUTE: &str = "wf06_execute";
/// WF-06: read-only reconcile of an ambiguous replenish; dedupe `wf06_reconcile:<execution>`.
pub const WF06_RECONCILE: &str = "wf06_reconcile";
/// WF-07: system job each minute; polls triggers, moves each live run one step (`wf07_custom`).
pub const WF07_TICK: &str = "wf07_tick";
/// WF-07: one invoice-step execution (`wf07_custom::execute`); dedupe = execution id.
pub const WF07_EXECUTE: &str = "wf07_execute";
/// WF-07: settle an unclear invoice transform (`wf07_custom::execute::reconcile`).
pub const WF07_RECONCILE: &str = "wf07_reconcile";
/// WF-08: one approved dispatch plan (`wf08_dispatch::execute`); dedupe on the execution id.
pub const WF08_EXECUTE: &str = "wf08_execute";
/// WF-08: settle an unanswered Odoo call by reading, then finish; dedupe `wf08_reconcile:<exec>`.
pub const WF08_RECONCILE: &str = "wf08_reconcile";
/// WF-09: one intercompany group run (`wf09_ic_recon::run`); dedupe on the group run id.
pub const WF09_RUN: &str = "wf09_run";
/// WF-10: one in-transit group run; system fan-out daily 05:00 UTC (dedupe `wf10_run:daily`).
pub const WF10_RUN: &str = "wf10_run";
/// Y2 party scan (contracts §16.12): system fan-out daily 02:00 UTC, workspace job per group.
pub const GROUP_PARTY_SCAN: &str = "group_party_scan";
/// WF-11: one customer-view group run; dedupe on the group run id, no concurrency key (voice).
pub const WF11_RUN: &str = "wf11_run";
/// WF-12: one group close pack (`wf12_close_pack::run`); dedupe on the group run id.
pub const WF12_RUN: &str = "wf12_run";
/// WF-13: read posted IC invoices of one pair into bill proposals; system fan-out every 15 min.
pub const WF13_SCAN: &str = "wf13_scan";
/// WF-13: one approved draft bill (`wf13_ic_bill::execute`); dedupe on the execution id.
pub const WF13_EXECUTE: &str = "wf13_execute";
/// WF-13: read-only reconcile by correlation id; dedupe `wf13_reconcile:<execution>`.
pub const WF13_RECONCILE: &str = "wf13_reconcile";
/// WF-14: one vendor dedupe group run; system fan-out daily 03:00 UTC (dedupe `wf14_run:daily`).
pub const WF14_RUN: &str = "wf14_run";
/// WF-15: one item create per target execution (`wf15_item_onboard::execute`); dedupe = execution.
pub const WF15_EXECUTE: &str = "wf15_execute";
/// WF-15: read-only reconcile of an unclear item create; dedupe `wf15_reconcile:<execution>`.
pub const WF15_RECONCILE: &str = "wf15_reconcile";
/// WF-16: read confirmed IC purchase orders of one pair into sales order proposals; fan-out every 15 min.
pub const WF16_SCAN: &str = "wf16_scan";
/// WF-16: one approved draft sales order (`wf16_ic_order::execute`); dedupe on the execution id.
pub const WF16_EXECUTE: &str = "wf16_execute";
/// WF-16: read-only reconcile by correlation id; dedupe `wf16_reconcile:<execution>`.
pub const WF16_RECONCILE: &str = "wf16_reconcile";
/// WF-22: one return receipt or credit note per step execution (`wf22_return::execute`).
pub const WF22_EXECUTE: &str = "wf22_execute";
/// WF-22: read-only reconcile (also the wait for the goods); dedupe `wf22_reconcile:<execution>`.
pub const WF22_RECONCILE: &str = "wf22_reconcile";
/// WF-17: one credit exposure group run; dedupe on the group run id, no concurrency key (W-28).
pub const WF17_RUN: &str = "wf17_run";
/// WF-18: one bank-change group run per workspace; system fan-out daily 04:00 UTC (dedupe `wf18_run:daily`).
pub const WF18_RUN: &str = "wf18_run";
/// WF-19: one access review group run; dedupe on the group run id, `group:<ws>` concurrency.
pub const WF19_RUN: &str = "wf19_run";
/// WF-20: one group receivables run; dedupe on the group run id, `group:<ws>` concurrency.
pub const WF20_RUN: &str = "wf20_run";
/// WF-21: one exchange-rate group run; dedupe on the group run id, `group:<ws>` concurrency.
pub const WF21_RUN: &str = "wf21_run";

/// Every kind this build can run; the claim never takes another.
pub const KINDS: &[&str] = &[
    FARM_VOUCHER_SMS,
    INVOICE_DELIVERY,
    INVOICE_DELIVERY_SWEEP,
    CLOSE_STUCK_SENDS,
    PRUNE,
    FILE_SWEEP,
    ASSISTANT_CLEANUP,
    STOCK_SEED,
    WEBHOOK_FANOUT,
    WEBHOOK_DELIVER,
    WEBHOOK_SWEEP,
    ORDER_EXPIRE,
    PAYMENT_INBOX,
    PAYMENT_SWEEP,
    SHIPPING_INBOX,
    SHIPPING_SWEEP,
    SHIPPING_WEBHOOK_HEALTH,
    ADVISOR,
    SCHEDULED_REPORTS,
    PRODUCT_BULK,
    PRODUCT_BULK_PRUNE,
    IMPORT_APPLY,
    WF01_TICK,
    WF01_POLL,
    WF01_SWEEP,
    WF01_FULL_SCAN,
    WF01_EXECUTE,
    WF01_RECONCILE,
    WF03_EXPECT_SWEEP,
    WF03_HEALTH,
    WF05_REPORT_RUN,
    WF02_MATCH_SCAN,
    WF02_MATCH_PO,
    WF04_STOCK_CHECK,
    WF06_SCAN,
    WF06_EXECUTE,
    WF06_RECONCILE,
    WF07_TICK,
    WF07_EXECUTE,
    WF07_RECONCILE,
    WF08_EXECUTE,
    WF08_RECONCILE,
    WF09_RUN,
    WF10_RUN,
    GROUP_PARTY_SCAN,
    WF11_RUN,
    WF12_RUN,
    WF13_SCAN,
    WF13_EXECUTE,
    WF13_RECONCILE,
    WF14_RUN,
    WF15_EXECUTE,
    WF15_RECONCILE,
    WF16_SCAN,
    WF16_EXECUTE,
    WF16_RECONCILE,
    WF22_EXECUTE,
    WF22_RECONCILE,
    WF17_RUN,
    WF18_RUN,
    WF19_RUN,
    WF20_RUN,
    WF21_RUN,
];

/// One sweep chunk outside the rail (tests, load tests): see `stock::repo::seed_chunk`.
pub use crate::modules::stock::repo::seed_chunk;

/// Recurring jobs.
pub static SCHEDULES: [Schedule; 26] = [
    Schedule {
        name: WF01_TICK,
        kind: WF01_TICK,
        every: Every::Minutes(1),
    },
    Schedule {
        name: PRODUCT_BULK_PRUNE,
        kind: PRODUCT_BULK_PRUNE,
        every: Every::Minutes(1),
    },
    Schedule {
        name: INVOICE_DELIVERY_SWEEP,
        kind: INVOICE_DELIVERY_SWEEP,
        every: Every::Minutes(5),
    },
    Schedule {
        name: ASSISTANT_CLEANUP,
        kind: ASSISTANT_CLEANUP,
        every: Every::Minutes(1),
    },
    Schedule {
        name: CLOSE_STUCK_SENDS,
        kind: CLOSE_STUCK_SENDS,
        every: Every::Minutes(5),
    },
    Schedule {
        name: PRUNE,
        kind: PRUNE,
        every: Every::Minutes(60),
    },
    Schedule {
        name: FILE_SWEEP,
        kind: FILE_SWEEP,
        every: Every::Minutes(60),
    },
    Schedule {
        name: WEBHOOK_SWEEP,
        kind: WEBHOOK_SWEEP,
        every: Every::Minutes(1),
    },
    Schedule {
        name: ORDER_EXPIRE,
        kind: ORDER_EXPIRE,
        every: Every::Minutes(1),
    },
    Schedule {
        name: PAYMENT_SWEEP,
        kind: PAYMENT_SWEEP,
        every: Every::Minutes(1),
    },
    Schedule {
        name: SHIPPING_SWEEP,
        kind: SHIPPING_SWEEP,
        every: Every::Minutes(15),
    },
    Schedule {
        name: SHIPPING_WEBHOOK_HEALTH,
        kind: SHIPPING_WEBHOOK_HEALTH,
        every: Every::Minutes(60),
    },
    Schedule {
        name: ADVISOR,
        kind: ADVISOR,
        every: Every::Minutes(5),
    },
    Schedule {
        name: SCHEDULED_REPORTS,
        kind: SCHEDULED_REPORTS,
        every: Every::Minutes(5),
    },
    Schedule {
        name: WF03_EXPECT_SWEEP,
        kind: WF03_EXPECT_SWEEP,
        every: Every::Minutes(5),
    },
    Schedule {
        name: WF03_HEALTH,
        kind: WF03_HEALTH,
        every: Every::Minutes(15),
    },
    Schedule {
        name: WF02_MATCH_SCAN,
        kind: WF02_MATCH_SCAN,
        every: Every::Minutes(60),
    },
    Schedule {
        name: WF04_STOCK_CHECK,
        kind: WF04_STOCK_CHECK,
        every: Every::Minutes(60),
    },
    Schedule {
        name: WF06_SCAN,
        kind: WF06_SCAN,
        every: Every::Minutes(60),
    },
    Schedule {
        name: WF07_TICK,
        kind: WF07_TICK,
        every: Every::Minutes(1),
    },
    Schedule {
        name: WF13_SCAN,
        kind: WF13_SCAN,
        every: Every::Minutes(15),
    },
    Schedule {
        name: WF16_SCAN,
        kind: WF16_SCAN,
        every: Every::Minutes(15),
    },
    Schedule {
        name: GROUP_PARTY_SCAN,
        kind: GROUP_PARTY_SCAN,
        every: Every::DailyAt { hour: 2, minute: 0 },
    },
    Schedule {
        name: WF14_RUN,
        kind: WF14_RUN,
        every: Every::DailyAt { hour: 3, minute: 0 },
    },
    Schedule {
        name: WF18_RUN,
        kind: WF18_RUN,
        every: Every::DailyAt { hour: 4, minute: 0 },
    },
    Schedule {
        name: WF10_RUN,
        kind: WF10_RUN,
        every: Every::DailyAt { hour: 5, minute: 0 },
    },
];

/// What handlers reach: the job pool and, when configured, the file bucket.
#[derive(Clone)]
pub struct Ctx {
    /// Full app state for invoice delivery and scheduled report mail; no serialized job
    /// credentials.
    pub invoice_state: Option<crate::AppState>,
    /// Provider cleanup key; never serialized into jobs or traces.
    pub assistant_api_key: Option<Arc<crate::AssistantSecret>>,
    /// The job pool.
    pub db: PgPool,
    /// The file bucket, when configured.
    pub files: Option<Store>,
    /// Outbound HTTP behind the address guard (webhook deliveries).
    pub http: Outbound,
    /// Opens webhook secrets; None fails deliveries until configured.
    pub credentials: Option<std::sync::Arc<crate::CredentialKey>>,
    /// Web payments (re-fetches, retried creates, refunds); None leaves them waiting.
    pub payments: crate::payments::Payments,
    /// Carrier shipping (`SHIPPING_PROVIDER`): tracker re-fetch, sweep, webhook health; None skips.
    pub shipping: Option<crate::shipping::Provider>,
}

/// The runner's handler over `dispatch`.
pub fn handler(ctx: Ctx) -> Handler {
    Arc::new(move |job| {
        let ctx = ctx.clone();
        Box::pin(async move { dispatch(&ctx, job).await })
    })
}

/// Run one job (or one chunk) of a known kind.
pub async fn dispatch(ctx: &Ctx, job: Claimed) -> Result<Step, AppError> {
    match job.kind.as_str() {
        IMPORT_APPLY => return crate::modules::imports::worker::run(ctx, &job).await,
        PRODUCT_BULK => return crate::modules::product_bulk_runs::worker::run(ctx, &job).await,
        PRODUCT_BULK_PRUNE => {
            if crate::modules::product_bulk_runs::worker::prune(&ctx.db, ctx.files.as_ref()).await?
                > 0
            {
                return Ok(Step::More);
            }
        }
        FARM_VOUCHER_SMS => {
            let state = ctx
                .invoice_state
                .as_ref()
                .ok_or_else(|| AppError::Internal("SMS unavailable".into()))?;
            crate::modules::farm_sms::deliver(state, &job).await?;
        }
        INVOICE_DELIVERY => return crate::modules::invoices::delivery::run(ctx, &job).await,
        INVOICE_DELIVERY_SWEEP => return crate::modules::invoices::delivery::sweep(ctx).await,
        ASSISTANT_CLEANUP => return crate::modules::assistant::cleanup::run(ctx).await,
        CLOSE_STUCK_SENDS => {
            messages::close_stuck(&ctx.db).await?;
        }
        PRUNE => {
            let pruned = cleanup::prune(&ctx.db).await?;
            tracing::info!(?pruned, "prune done");
        }
        FILE_SWEEP => {
            if let Some(bucket) = &ctx.files {
                let swept = cleanup::sweep_files(&ctx.db, bucket)
                    .await
                    .map_err(AppError::Internal)?;
                tracing::info!(files = swept, "file sweep done");
            }
        }
        STOCK_SEED => return sweep::run(&ctx.db, &job).await,
        WEBHOOK_FANOUT => return deliver::fanout(&ctx.db, &job).await,
        WEBHOOK_DELIVER => return deliver::deliver(ctx, &job).await,
        WEBHOOK_SWEEP => return deliver::sweep(&ctx.db).await,
        ORDER_EXPIRE => return orders::checkout::expire(&ctx.db).await,
        PAYMENT_INBOX => return orders::payments::drain(ctx, &job).await,
        PAYMENT_SWEEP => return orders::payments::sweep(ctx).await,
        SHIPPING_INBOX => return tracking::drain(ctx, &job).await,
        SHIPPING_SWEEP => return tracking::sweep(ctx).await,
        SHIPPING_WEBHOOK_HEALTH => return tracking::health(ctx, &job).await,
        ADVISOR => return crate::modules::attention::advisor::sweep(&ctx.db).await,
        SCHEDULED_REPORTS => match &ctx.invoice_state {
            Some(state) => return crate::modules::scheduled_reports::runner::run(state).await,
            None => tracing::warn!("scheduled reports wait: no mailer in the job context"),
        },
        WF01_TICK => return crate::workflows::wf01_purchase::tick::run(&ctx.db).await,
        WF01_POLL => return crate::workflows::wf01_purchase::poll::run(ctx, &job).await,
        WF01_SWEEP => return crate::workflows::wf01_purchase::sweep::run(ctx, &job).await,
        WF01_FULL_SCAN => return crate::workflows::wf01_purchase::full_scan::run(ctx, &job).await,
        WF01_EXECUTE => return crate::workflows::wf01_purchase::execute::run(ctx, &job).await,
        WF01_RECONCILE => return crate::workflows::wf01_purchase::reconcile::run(ctx, &job).await,
        WF03_EXPECT_SWEEP => return crate::workflows::recovery::sweep::run(ctx).await,
        WF03_HEALTH => return crate::workflows::recovery::health::run(ctx).await,
        WF05_REPORT_RUN => return crate::workflows::wf05_report::run(ctx, &job).await,
        WF02_MATCH_SCAN => return crate::workflows::wf02_match::scan(ctx, &job).await,
        WF02_MATCH_PO => return crate::workflows::wf02_match::match_po(ctx, &job).await,
        WF04_STOCK_CHECK => return crate::workflows::wf04_stock::run(ctx, &job).await,
        WF06_SCAN => return crate::workflows::wf06_replenish::scan(ctx, &job).await,
        WF06_EXECUTE => return crate::workflows::wf06_replenish::execute::run(ctx, &job).await,
        WF06_RECONCILE => {
            return crate::workflows::wf06_replenish::execute::run_reconcile(ctx, &job).await;
        }
        WF07_TICK => return crate::workflows::wf07_custom::tick(ctx).await,
        WF07_EXECUTE => return crate::workflows::wf07_custom::execute::run(ctx, &job).await,
        WF07_RECONCILE => {
            return crate::workflows::wf07_custom::execute::run_reconcile(ctx, &job).await;
        }
        WF11_RUN => return crate::workflows::wf11_customer_view::run::execute(ctx, &job).await,
        GROUP_PARTY_SCAN => {
            return crate::workflows::wf11_customer_view::party_scan(ctx, &job).await;
        }
        WF08_EXECUTE | WF08_RECONCILE => {
            return crate::workflows::wf08_dispatch::execute::run(ctx, &job).await;
        }
        WF09_RUN => return crate::workflows::wf09_ic_recon::run(ctx, &job).await,
        WF12_RUN => return crate::workflows::wf12_close_pack::run(ctx, &job).await,
        WF10_RUN => return crate::workflows::wf10_in_transit::run(ctx, &job).await,
        WF13_SCAN => return crate::workflows::wf13_ic_bill::scan(ctx, &job).await,
        WF13_EXECUTE | WF13_RECONCILE => {
            return crate::workflows::wf13_ic_bill::execute::run(ctx, &job).await;
        }
        WF14_RUN => return crate::workflows::wf14_vendor_dedupe::run(ctx, &job).await,
        WF17_RUN => return crate::workflows::wf17_credit_exposure::run(ctx, &job).await,
        WF18_RUN => return crate::workflows::wf18_bank_change::run(ctx, &job).await,
        WF15_EXECUTE => return crate::workflows::wf15_item_onboard::execute::run(ctx, &job).await,
        WF15_RECONCILE => {
            return crate::workflows::wf15_item_onboard::execute::run_reconcile(ctx, &job).await;
        }
        WF16_SCAN => return crate::workflows::wf16_ic_order::scan(ctx, &job).await,
        WF16_EXECUTE | WF16_RECONCILE => {
            return crate::workflows::wf16_ic_order::execute::run(ctx, &job).await;
        }
        WF19_RUN => return crate::workflows::wf19_access_review::run(ctx, &job).await,
        WF20_RUN => return crate::workflows::wf20_group_ar::run(ctx, &job).await,
        WF21_RUN => return crate::workflows::wf21_fx_rates::run(ctx, &job).await,
        WF22_EXECUTE => return crate::workflows::wf22_return::execute::run(ctx, &job).await,
        WF22_RECONCILE => {
            return crate::workflows::wf22_return::execute::run_reconcile(ctx, &job).await;
        }
        // The claim only takes `KINDS`, so this means a kind was listed without an arm.
        other => {
            return Err(AppError::Internal(format!(
                "no handler for job kind {other}"
            )));
        }
    }
    Ok(Step::Done)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use serde_json::json;
    use sqlx::PgPool;
    use uuid::Uuid;

    use super::*;

    fn claimed(kind: &str) -> Claimed {
        Claimed {
            id: Uuid::now_v7(),
            kind: kind.into(),
            workspace_id: None,
            payload: json!({}),
            attempts: 1,
            max_attempts: 5,
            created_by: None,
            token: Uuid::now_v7(),
        }
    }

    fn ctx(db: &PgPool) -> Ctx {
        Ctx {
            invoice_state: None,
            assistant_api_key: None,
            db: db.clone(),
            files: None,
            http: Outbound::new(&[]).unwrap(),
            credentials: None,
            shipping: None,
            payments: Default::default(),
        }
    }

    async fn count(db: &PgPool, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql).fetch_one(db).await.unwrap()
    }

    #[test]
    fn every_schedule_runs_a_kind_this_build_knows() {
        let names: HashSet<_> = SCHEDULES.iter().map(|s| s.name).collect();
        assert_eq!(names.len(), SCHEDULES.len(), "schedule names are unique");
        assert!(SCHEDULES.iter().all(|s| KINDS.contains(&s.kind)));
    }

    #[test]
    fn every_schedule_is_a_valid_time() {
        for s in &SCHEDULES {
            match s.every {
                Every::Minutes(n) => assert!((1..=1440).contains(&n), "{}", s.name),
                Every::DailyAt { hour, minute } => {
                    assert!(hour < 24 && minute < 60, "{}", s.name);
                }
            }
        }
    }

    #[sqlx::test]
    async fn prune_kind_also_prunes_jobs_and_slots(db: PgPool) {
        sqlx::query(
            "INSERT INTO jobs (kind, status, finished_at) VALUES ('x', 'succeeded', now() - interval '8 days')",
        )
        .execute(&db)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO scheduled_runs (name, slot, created_at) VALUES ('x', now(), now() - interval '31 days')",
        )
        .execute(&db)
        .await
        .unwrap();

        assert_eq!(
            dispatch(&ctx(&db), claimed(PRUNE)).await.unwrap(),
            Step::Done
        );

        assert_eq!(count(&db, "SELECT count(*) FROM jobs").await, 0);
        assert_eq!(count(&db, "SELECT count(*) FROM scheduled_runs").await, 0);
    }

    #[sqlx::test]
    async fn close_stuck_sends_kind_closes_open_sends(db: PgPool) {
        sqlx::query(
            "WITH u AS (INSERT INTO users (email, first_name, last_name, password_hash)
                        VALUES ('o@x.io', 'O', 'W', 'h') RETURNING id),
                  w AS (INSERT INTO workspaces (name, created_by_user_id)
                        SELECT 'acme', id FROM u RETURNING id)
             INSERT INTO email_send_logs (id, workspace_id, provider, from_email, subject, updated_at)
             SELECT uuidv7(), id, 'smtp', 'a@b.co', 's', now() - interval '11 minutes' FROM w",
        )
        .execute(&db)
        .await
        .unwrap();

        assert_eq!(
            dispatch(&ctx(&db), claimed(CLOSE_STUCK_SENDS))
                .await
                .unwrap(),
            Step::Done
        );

        let open = count(
            &db,
            "SELECT count(*) FROM email_send_logs WHERE status IN ('pending', 'sending')",
        )
        .await;
        assert_eq!(open, 0);
    }

    #[sqlx::test]
    async fn file_sweep_without_a_bucket_does_nothing(db: PgPool) {
        assert_eq!(
            dispatch(&ctx(&db), claimed(FILE_SWEEP)).await.unwrap(),
            Step::Done
        );
    }
}
