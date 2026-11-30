//! WF-08 order dispatch (PLAN-WF08-DISPATCH, contracts §14): "can this order ship?" in the
//! customer's Odoo or NetSuite. `check` reads the order into the snapshot and builds a plan with
//! options in SQL; an approved Odoo plan reserves, splits off a backorder and notes the order
//! (execute). NetSuite plans read and wait only until live gate L18 (Q5).

pub mod execute;
#[cfg(test)]
pub mod fake_odoo;
#[cfg(test)]
mod ns_tests;
pub mod read;
pub mod repo;
#[cfg(test)]
mod tests;

use axum::http::StatusCode;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::{
    error::AppError,
    integrations::{
        capability::ProviderError,
        providers::{netsuite, odoo},
        snapshot::{self, End},
    },
    workflows::wf05_report::{Limits, read::ReadError},
};

/// `workflow_key` of WF-08 pairs, approvals, executions and `ext_read_runs.purpose`.
pub const WORKFLOW_KEY: &str = "wf08_dispatch";

fn reason(status: StatusCode, code: &'static str, message: &str) -> AppError {
    AppError::Reason {
        status,
        code,
        message: message.into(),
    }
}

/// 422 `pair_not_active`: a paused or draft pair reads nothing.
pub fn pair_not_active() -> AppError {
    reason(
        StatusCode::UNPROCESSABLE_ENTITY,
        "pair_not_active",
        "This dispatch connection is paused. Ask an admin to turn it on.",
    )
}

/// The ERP a dispatch pair works in (its source connection).
#[derive(Clone, Copy)]
pub enum Erp<'a> {
    Odoo(&'a odoo::Client),
    NetSuite(&'a netsuite::Client),
}

impl Erp<'_> {
    pub fn name(self) -> &'static str {
        match self {
            Erp::Odoo(_) => "Odoo",
            Erp::NetSuite(_) => "NetSuite",
        }
    }
}

/// The ERP name of a plan's `order_ref` (`odoo:…` or `netsuite:…`).
fn erp_of(order_ref: &str) -> &'static str {
    if order_ref.starts_with("netsuite:") {
        "NetSuite"
    } else {
        "Odoo"
    }
}

/// 422 `erp_unreachable` with the ERP's readable detail (never a raw code).
pub fn erp_error(erp: &str, e: &ProviderError) -> AppError {
    reason(
        StatusCode::UNPROCESSABLE_ENTITY,
        "erp_unreachable",
        &format!("{erp} could not answer: {}", e.detail),
    )
}

fn in_progress() -> AppError {
    reason(
        StatusCode::CONFLICT,
        "dispatch_in_progress",
        "This order is already waiting for approval or being prepared.",
    )
}

/// Read order `name` through `c` and store a `proposed` plan (engine tests; the route holds an
/// idempotency key across both halves).
#[cfg(test)]
pub async fn check(
    db: &PgPool,
    ws: Uuid,
    pair: &repo::Pair,
    erp: Erp<'_>,
    name: &str,
    user: Uuid,
    lim: &Limits,
) -> Result<Uuid, AppError> {
    let read = read_order(db, ws, pair, erp, name, lim).await?;
    let mut tx = db.begin().await?;
    let plan = store_plan(&mut tx, ws, pair, read, user).await?;
    tx.commit().await?;
    Ok(plan)
}

/// A finished read of one order.
pub struct Read {
    run: Uuid,
    order_id: String,
    netsuite: bool,
}

/// Read order `name` into a new read run. Readable 422 when it is missing, too big or the ERP
/// fails.
pub async fn read_order(
    db: &PgPool,
    ws: Uuid,
    pair: &repo::Pair,
    erp: Erp<'_>,
    name: &str,
    lim: &Limits,
) -> Result<Read, AppError> {
    let run = snapshot::start_run(db, ws, pair.source_connection_id, WORKFLOW_KEY).await?;
    let found = match erp {
        Erp::Odoo(c) => read::order(db, ws, run, c, name, lim).await,
        Erp::NetSuite(c) => read::netsuite_order(db, ws, run, c, name).await,
    };
    let failed = match found {
        Ok(read::Found::Order { order_id, tally }) => {
            let end = tally.partial.map_or(End::Succeeded, End::Partial);
            snapshot::finish(db, ws, run, tally.pages, tally.rows, end).await?;
            let netsuite = matches!(erp, Erp::NetSuite(_));
            return Ok(Read {
                run,
                order_id,
                netsuite,
            });
        }
        Ok(read::Found::NoOrder) => reason(
            StatusCode::UNPROCESSABLE_ENTITY,
            "order_not_found",
            &format!("No sales order with that number in {}.", erp.name()),
        ),
        Ok(read::Found::TooLarge) => reason(
            StatusCode::UNPROCESSABLE_ENTITY,
            "order_too_large",
            &format!(
                "This order has too many lines to prepare here. Use {}.",
                erp.name()
            ),
        ),
        Err(ReadError::Provider(e)) => {
            snapshot::finish(db, ws, run, 0, 0, End::Failed(e.class)).await?;
            return Err(erp_error(erp.name(), &e));
        }
        Err(ReadError::Db(e)) => return Err(e.into()),
    };
    snapshot::finish(db, ws, run, 1, 0, End::Succeeded).await?;
    Err(failed)
}

/// Store the plan for `read` in `tx`; refused while the order waits for approval or runs.
pub async fn store_plan(
    tx: &mut PgConnection,
    ws: Uuid,
    pair: &repo::Pair,
    read: Read,
    user: Uuid,
) -> Result<Uuid, AppError> {
    let conn = pair.source_connection_id;
    let order_ref = if read.netsuite {
        format!("netsuite:{conn}:salesOrder:{}", read.order_id)
    } else {
        repo::odoo_ref(conn, "sale.order", &read.order_id)
    };
    if let Some((_, status)) = repo::open_status(&mut *tx, ws, pair.id, &order_ref).await?
        && status != "proposed"
    {
        return Err(in_progress());
    }
    repo::supersede_proposed(tx, ws, pair.id, &order_ref).await?;
    let built = if read.netsuite {
        repo::build_netsuite(tx, ws, pair.id, conn, read.run, user).await
    } else {
        repo::build(tx, ws, pair.id, conn, read.run, user).await
    };
    built.map_err(|e| {
        // A concurrent check won the one-open index.
        if e.as_database_error().and_then(|d| d.constraint()) == Some("dispatch_plans_one_open") {
            in_progress()
        } else {
            AppError::Database(e)
        }
    })
}

/// Submit `option` for plan `id` in `tx`: `wait` closes the plan; `ship_all` / `split` create the
/// approval request. The ERP is untouched until another person approves (four-eyes).
pub async fn submit(
    tx: &mut PgConnection,
    ws: Uuid,
    id: Uuid,
    option: &str,
    user: Uuid,
) -> Result<(), AppError> {
    let plan = repo::lock(tx, ws, id).await?.ok_or(AppError::NotFound)?;
    if plan.status != "proposed" {
        return Err(reason(
            StatusCode::CONFLICT,
            "dispatch_plan_changed",
            "This plan changed. Check the order again.",
        ));
    }
    if plan.blocked {
        return Err(reason(
            StatusCode::UNPROCESSABLE_ENTITY,
            "dispatch_blocked",
            &format!(
                "This order cannot be prepared here. Open it in {}.",
                erp_of(&plan.order_ref)
            ),
        ));
    }
    if !plan.options.iter().any(|o| o == option) {
        return Err(reason(
            StatusCode::UNPROCESSABLE_ENTITY,
            "dispatch_option_unavailable",
            "That option is not possible for this order now.",
        ));
    }
    if option == "wait" {
        repo::wait(tx, ws, id, user).await?;
        return Ok(());
    }
    // Q5: a NetSuite fulfillment may also invoice (R2-N7); no write before L18 proves it.
    if erp_of(&plan.order_ref) == "NetSuite" {
        return Err(reason(
            StatusCode::UNPROCESSABLE_ENTITY,
            "gate_not_passed",
            "Preparing NetSuite orders is not verified yet.",
        ));
    }
    let approve = "integration.approve";
    if !crate::modules::approvals::requests::eligible_approver_exists(tx, ws, approve, Some(user))
        .await?
    {
        return Err(reason(
            StatusCode::UNPROCESSABLE_ENTITY,
            "no_eligible_approver",
            "Nobody else in this workspace can approve this. Give a second person approval rights first.",
        ));
    }
    let request = repo::submit(tx, ws, id, option, user).await?;
    crate::workflows::events::record(
        &mut *tx,
        ws,
        crate::workflows::events::EventRef {
            approval_request_id: Some(request),
            ..Default::default()
        },
        "proposal",
        serde_json::json!({ "plan_id": id, "option": option }),
        crate::workflows::events::Actor::User(user),
    )
    .await?;
    Ok(())
}
