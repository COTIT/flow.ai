//! WF-06 with Sayla Office (contracts §15.9): proposals from the workspace's own stock (all
//! maths in `stock::port::replenish_needs`), and an approved proposal becomes one Office draft
//! PO keyed by the proposal id. The draft and the execution's `succeeded` commit in one
//! transaction, so an Office write is never ambiguous: no attempt, expectation or reconcile.

use rust_decimal::Decimal;
use serde_json::json;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::{
    WORKFLOW_KEY,
    execute::{Loaded, block, cancel, load, own, set_proposal},
    repo::{self, Pair},
};
use crate::{
    error::AppError,
    integrations::snapshot::{self, End},
    jobs::runner::Step,
    modules::{
        permissions::port::{Actor, PortError},
        purchasing::port::{self as purchasing, NewDraft, NewDraftLine},
        stock::port::{self as stock, Need},
    },
    workflows::{
        events::{self, Actor as EventActor},
        executions::{self, Patch, Status},
        wf01_purchase::execute::Job,
    },
};

/// Reference of one Office product × warehouse need (`orderpoint_ref`).
fn need_ref(conn: Uuid, product: Uuid, warehouse: Uuid) -> String {
    format!("office:{conn}:stock:{product}:{warehouse}")
}

/// (product, warehouse) of an Office `orderpoint_ref`.
fn parse_ref(r: &str) -> Option<(Uuid, Uuid)> {
    let mut parts = r.rsplit(':');
    let warehouse = parts.next()?.parse().ok()?;
    let product = parts.next()?.parse().ok()?;
    Some((product, warehouse))
}

/// Office scan of one pair: needs → proposals; proposals no longer needed are superseded.
pub async fn scan_pair(db: &PgPool, pair: &Pair) -> Result<Step, AppError> {
    let ws = pair.workspace_id;
    let conn = pair.source_connection_id;
    let run = snapshot::start_run(db, ws, conn, WORKFLOW_KEY).await?;
    let mut tx = db.begin().await?;
    let needs = match stock::replenish_needs(&mut tx, ws, None).await {
        Ok(n) => n,
        Err(e) => {
            drop(tx);
            let class = crate::integrations::capability::ErrorClass::Unknown;
            snapshot::finish(db, ws, run, 0, 0, End::Failed(class)).await?;
            return Err(AppError::Internal(format!("wf06 office scan: {e:?}")));
        }
    };
    propose(&mut tx, ws, pair.id, conn, run, &needs).await?;
    let refs: Vec<String> = needs
        .iter()
        .map(|n| need_ref(conn, n.product_id, n.warehouse_id))
        .collect();
    supersede(&mut tx, ws, pair.id, &refs).await?;
    tx.commit().await?;
    let rows = i32::try_from(needs.len()).unwrap_or(i32::MAX);
    snapshot::finish(db, ws, run, 1, rows, End::Succeeded).await?;
    Ok(Step::Done)
}

/// Insert or refresh one proposal per need. The figures come from SQL (`replenish_needs`) and
/// pass through. Without a last supplier the proposal is `blocked` (`missing_supplier`); a
/// rejected proposal is not re-proposed while the quantity is the same (as Odoo, Q3).
async fn propose(
    tx: &mut PgConnection,
    ws: Uuid,
    pair: Uuid,
    conn: Uuid,
    run: Uuid,
    needs: &[Need],
) -> Result<u64, AppError> {
    let col = |f: fn(&Need) -> Uuid| needs.iter().map(f).collect::<Vec<_>>();
    let dec = |f: fn(&Need) -> Decimal| needs.iter().map(f).collect::<Vec<_>>();
    let products = col(|n| n.product_id);
    let warehouses = col(|n| n.warehouse_id);
    let names: Vec<String> = needs.iter().map(|n| n.product_name.clone()).collect();
    let places: Vec<String> = needs.iter().map(|n| n.warehouse_name.clone()).collect();
    let available = dec(|n| n.available);
    let minimum = dec(|n| n.minimum);
    let maximum = dec(|n| n.maximum);
    let on_order = dec(|n| n.on_order);
    let qty = dec(|n| n.qty);
    let suppliers: Vec<Option<Uuid>> = needs.iter().map(|n| n.supplier_id).collect();
    let supplier_names: Vec<Option<String>> =
        needs.iter().map(|n| n.supplier_name.clone()).collect();
    let prices: Vec<Option<Decimal>> = needs.iter().map(|n| n.unit_price).collect();
    let currencies: Vec<Option<String>> = needs.iter().map(|n| n.currency_code.clone()).collect();
    let costs: Vec<Option<Decimal>> = needs.iter().map(|n| n.est_cost).collect();
    Ok(sqlx::query!(
        r#"WITH v AS (
             SELECT x.*, 'office:' || $3::uuid::text || ':stock:' || x.product || ':' || x.warehouse AS ref,
                    CASE WHEN x.supplier IS NULL THEN ARRAY['missing_supplier']
                         ELSE '{}'::text[] END AS reasons
             FROM unnest($5::uuid[], $6::uuid[], $7::text[], $8::text[], $9::numeric[],
                         $10::numeric[], $11::numeric[], $12::numeric[], $13::numeric[],
                         $14::uuid[], $15::text[], $16::numeric[], $17::text[], $18::numeric[])
                  AS x(product, warehouse, product_name, warehouse_name, available, minimum,
                       maximum, on_order, qty, supplier, supplier_name, unit_price, currency,
                       est_cost)
             WHERE NOT EXISTS (
               SELECT 1 FROM replenish_proposals z
               WHERE z.workspace_id = $1 AND z.pair_id = $2
                 AND z.orderpoint_ref = 'office:' || $3::uuid::text || ':stock:' || x.product || ':' || x.warehouse
                 AND z.status = 'rejected' AND z.qty = x.qty
                 AND NOT EXISTS (SELECT 1 FROM replenish_proposals y
                                 WHERE y.workspace_id = $1 AND y.pair_id = $2
                                   AND y.orderpoint_ref = z.orderpoint_ref
                                   AND y.created_at > z.created_at))
           )
           INSERT INTO replenish_proposals (workspace_id, pair_id, orderpoint_ref, product_ref,
               location_ref, supplier_ref, qty, uom_ref, unit_price, currency_ref, est_cost,
               rationale, status, blocked_reasons)
           SELECT $1, $2, v.ref,
                  'office:' || $3::uuid::text || ':product:' || v.product,
                  'office:' || $3::uuid::text || ':warehouse:' || v.warehouse,
                  'office:' || $3::uuid::text || ':relation:' || v.supplier,
                  v.qty,
                  'office:' || $3::uuid::text || ':uom:base',
                  v.unit_price, v.currency, v.est_cost,
                  jsonb_build_object(
                    'min', v.minimum::text, 'max', v.maximum::text,
                    'available', v.available::text, 'in_progress', v.on_order::text,
                    'qty_to_order', v.qty::text,
                    'read_run_ids', jsonb_build_array($4::uuid),
                    'labels', jsonb_build_object('product', v.product_name,
                        'location', v.warehouse_name, 'supplier', v.supplier_name,
                        'uom', 'base unit')),
                  CASE WHEN cardinality(v.reasons) > 0 THEN 'blocked' ELSE 'draft' END,
                  v.reasons
           FROM v
           ON CONFLICT (workspace_id, pair_id, orderpoint_ref)
               WHERE status IN ('draft', 'blocked', 'pending_approval', 'approved', 'executing')
           DO UPDATE SET supplier_ref = EXCLUDED.supplier_ref, qty = EXCLUDED.qty,
               unit_price = EXCLUDED.unit_price, currency_ref = EXCLUDED.currency_ref,
               est_cost = EXCLUDED.est_cost, rationale = EXCLUDED.rationale,
               blocked_reasons = EXCLUDED.blocked_reasons, status = EXCLUDED.status,
               updated_at = now()
           WHERE replenish_proposals.status IN ('draft', 'blocked')"#,
        ws,
        pair,
        conn,
        run,
        &products,
        &warehouses,
        &names,
        &places,
        &available,
        &minimum,
        &maximum,
        &on_order,
        &qty,
        &suppliers as &[Option<Uuid>],
        &supplier_names as &[Option<String>],
        &prices as &[Option<Decimal>],
        &currencies as &[Option<String>],
        &costs as &[Option<Decimal>],
    )
    .execute(&mut *tx)
    .await?
    .rows_affected())
}

/// Not-yet-approved proposals whose need is gone → `superseded`; a pending request with them.
pub(super) async fn supersede(
    tx: &mut PgConnection,
    ws: Uuid,
    pair: Uuid,
    refs: &[String],
) -> Result<u64, AppError> {
    let rows = sqlx::query!(
        "UPDATE replenish_proposals SET status = 'superseded', blocked_reasons = '{}',
             updated_at = now()
         WHERE workspace_id = $1 AND pair_id = $2
           AND status IN ('draft', 'blocked', 'pending_approval')
           AND NOT (orderpoint_ref = ANY($3))
         RETURNING approval_request_id",
        ws,
        pair,
        refs,
    )
    .fetch_all(&mut *tx)
    .await?;
    for r in &rows {
        if let Some(req) = r.approval_request_id {
            repo::invalidate(tx, ws, req).await?;
        }
    }
    Ok(rows.len() as u64)
}

/// The approved figures, as stored on the proposal.
struct Approved {
    supplier_ref: Option<String>,
    unit_price: Option<Decimal>,
}

async fn approved(db: &PgPool, ws: Uuid, proposal: Uuid) -> Result<Approved, AppError> {
    Ok(sqlx::query_as!(
        Approved,
        "SELECT supplier_ref, unit_price FROM replenish_proposals WHERE workspace_id = $1 AND id = $2",
        ws,
        proposal,
    )
    .fetch_one(db)
    .await?)
}

/// One Office execute run: pre-checks, then the draft PO and `succeeded` in one transaction.
pub async fn execute(db: &PgPool, j: &Job) -> Result<Step, AppError> {
    if !own(db, j).await? {
        return Ok(Step::Done);
    }
    let Some(e) = load(db, j.ws, j.execution_id).await? else {
        return Ok(Step::Done);
    };
    if e.pair_status != "active" {
        return block(db, j, &e, "pair_paused", None, None).await;
    }
    let (Some(user), Some((product, warehouse))) = (e.decided_by, parse_ref(&e.orderpoint_ref))
    else {
        return Err(AppError::Internal("wf06 office proposal unreadable".into()));
    };
    let was = approved(db, j.ws, e.proposal_id).await?;
    let mut tx = db.begin().await?;
    let need = stock::replenish_needs(&mut tx, j.ws, Some((product, warehouse)))
        .await
        .map_err(|e| AppError::Internal(format!("wf06 office needs: {e:?}")))?
        .pop();
    let qty: Option<Decimal> = e.qty.parse().ok();
    let Some(need) = need.filter(|n| {
        Some(n.qty) == qty
            && n.unit_price == was.unit_price
            && n.supplier_id
                .map(|s| format!("office:{}:relation:{s}", e.conn))
                == was.supplier_ref
    }) else {
        drop(tx);
        return cancel(db, j, &e, "source_changed").await;
    };
    let (Some(supplier), Some(currency), Some(price)) =
        (need.supplier_id, need.currency_id, need.unit_price)
    else {
        drop(tx);
        return cancel(db, j, &e, "source_changed").await;
    };
    let draft = NewDraft {
        external_ref: e.proposal_id.to_string(),
        supplier_id: supplier.to_string(),
        currency_id: currency.to_string(),
        default_warehouse_id: Some(warehouse.to_string()),
        lines: vec![NewDraftLine {
            product_id: product.to_string(),
            purchase_unit_id: None,
            quantity: need.qty,
            unit_price: price,
        }],
    };
    let actor = Actor {
        user_id: user,
        execution_id: Some(e.id),
    };
    let id = match purchasing::create_draft_in(&mut tx, j.ws, &actor, &draft).await {
        Ok(id) => id,
        Err(PortError::Forbidden) => {
            drop(tx);
            return block(db, j, &e, "approver_revoked", None, None).await;
        }
        Err(err) => {
            drop(tx);
            let text = match err {
                PortError::Invalid(fields) => {
                    fields.into_values().flatten().collect::<Vec<_>>().join(" ")
                }
                other => format!("{other:?}"),
            };
            return fail(db, j, &e, &text).await;
        }
    };
    let target = format!("office:{}:purchase_order:{id}", e.conn);
    if !executions::finish_succeeded(&mut tx, j.ws, e.id, j.token, &target, false).await? {
        return Ok(Step::Done); // lost ownership: the rollback leaves no draft behind
    }
    set_proposal(&mut *tx, j.ws, e.proposal_id, "done", Some(&target)).await?;
    tx.commit().await?;
    Ok(Step::Done)
}

/// Office refused the draft (data): execution `failed`, proposal `failed`.
async fn fail(db: &PgPool, j: &Job, e: &Loaded, text: &str) -> Result<Step, AppError> {
    let mut tx = db.begin().await?;
    let patch = Patch {
        reason: Some("validation_rejected".into()),
        error_class: Some("validation".into()),
        error_detail: Some(text.chars().take(1000).collect()),
        ..Patch::default()
    };
    if executions::transition(
        &mut *tx,
        j.ws,
        e.id,
        j.token,
        &[Status::Running],
        Status::Failed,
        patch,
    )
    .await?
    {
        set_proposal(&mut *tx, j.ws, e.proposal_id, "failed", None).await?;
        let p = json!({"reason": "validation_rejected"});
        events::record(
            &mut *tx,
            j.ws,
            e.at(),
            "precheck_failed",
            p,
            EventActor::System,
        )
        .await?;
    }
    tx.commit().await?;
    Ok(Step::Done)
}
