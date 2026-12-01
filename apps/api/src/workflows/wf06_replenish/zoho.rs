//! WF-06 with Zoho Inventory (PLAN-ZOHO §14.2, contracts §12.12). The scan reads active items,
//! each item's per-location replenishment rules and the location stock into the snapshot; SQL
//! sizes the order (`max_stock_level − on_hand`, rounded up to `order_multiple`, clamped to the
//! min/max order quantity, all `numeric`) for active manual purchase rules at or below their
//! reorder level. An approved proposal becomes one Zoho draft PO through the ZW7 sink
//! (`purchaseorder_number` = correlation id), at most once: attempt row before the call, an
//! unclear answer goes to reconciliation, which finds the PO by number and never sends again.

use chrono::Utc;
use rust_decimal::Decimal;
use serde_json::{Value, json};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::{
    WORKFLOW_KEY,
    execute::{
        Loaded, approver_holds, awaiting, before_run, block, cancel, conn_reason, evidence, load,
        next, own, provider_fail, refused, settle, stale, succeed_as,
    },
    office,
    repo::Pair,
};
use crate::{
    error::AppError,
    integrations::{
        capability::{
            CreateOutcome, ErrorClass, NewPo, NewPoLine, ProviderError, PurchaseOrderSink, TargetPo,
        },
        connections,
        fetch::Partial,
        providers::{Mode, zoho as zi},
        snapshot::{self, End, NewRecord},
    },
    jobs::{kinds::Ctx, runner::Step},
    workflows::{
        events::{self, Actor, EventRef},
        executions::{self, Patch, Status},
        recovery::{category, expectations},
        wf01_purchase::{conn_ctx, execute::Job},
        wf04_stock::read::ZOHO_ITEMDETAILS_BATCH,
        wf05_report::read::{ReadError, Tally, dec, unreadable},
    },
};

/// Readable reason when the connection runs on the fake provider (e2e stack).
pub const NOT_LIVE: &str = "Replenishment needs a live Zoho Inventory connection.";

const OWNER_LOST: &str = "A run stopped while sending the purchase order to Zoho Inventory. Sayla is checking whether Zoho created it.";
const AMBIGUOUS: &str = "Zoho Inventory did not answer in time. Sayla is checking whether the purchase order was created.";
const CHANGED_AFTER_SEND: &str = "The replenishment rule or stock changed after Sayla sent the purchase order. Sayla is checking Zoho before anything else happens.";
const DIFFERS: &str = "Zoho Inventory shows a purchase order with this number that differs from the approved one. Check it in Zoho before anything else happens.";

/// Pages of `GET /items` one scan reads; the rest of the call cap goes to per-item reads.
const ITEM_PAGES: usize = 5;

/// Zoho client (with the connection's daily call budget) when `connection` is Zoho Inventory;
/// None for any other provider. The fake provider holds no Zoho rules.
pub async fn client(
    ctx: &Ctx,
    ws: Uuid,
    connection: Uuid,
) -> Result<Option<Result<(zi::Client, i64), ProviderError>>, AppError> {
    let row = connections::load(&ctx.db, ws, connection).await?;
    if row.provider != "zoho_inventory" {
        return Ok(None);
    }
    let cc = conn_ctx(ctx)?;
    if matches!(cc.mode, Mode::Fake(_)) {
        return Ok(Some(Err(ProviderError {
            class: ErrorClass::Validation,
            detail: NOT_LIVE.into(),
            code: None,
            http_status: None,
        })));
    }
    let budget = row.config["daily_call_budget"]
        .as_i64()
        .unwrap_or(zi::budget::DEFAULT_DAILY);
    Ok(Some(
        zi::Client::for_connection(&cc, &row).map(|c| (c, budget)),
    ))
}

fn record(kind: &'static str, ext_id: String, item: &str, raw: &Value) -> NewRecord {
    NewRecord {
        kind,
        ext_id,
        parent_ext_id: Some(item.to_owned()),
        item_ref: Some(item.to_owned()),
        uom_ref: None,
        location_ref: None,
        currency_ref: None,
        qty: None,
        amount: None,
        doc_date: None,
        event_at: None,
        state: None,
        source_modified_at: None,
        raw: raw.clone(),
    }
}

/// Read into `run`: items (`only` = one item by id), their location rules (`orderpoint`), item
/// unit and purchase rate (`product_policy`), location stock (`inventory_location`; `""` or a
/// missing row leaves no number, never 0).
async fn read(
    db: &PgPool,
    ws: Uuid,
    run: Uuid,
    c: &zi::Client,
    only: Option<&str>,
) -> Result<Tally, ReadError> {
    let mut t = Tally::default();
    let items = match only {
        Some(id) => {
            t.pages += 1;
            vec![c.get_json(&format!("/items/{id}"), &[]).await?["item"].clone()]
        }
        None => {
            let q = [("filter_by", "Status.Active")];
            let p = c
                .pages("/items", "items", &q, zi::PER_PAGE, ITEM_PAGES)
                .await?;
            t.pages += p.pages;
            t.partial = p.partial;
            p.rows
        }
    };
    let mut recs = Vec::new();
    let mut wanted: Vec<(String, String)> = Vec::new();
    for item in &items {
        if t.pages as usize >= zi::RUN_CALL_CAP {
            t.partial = Some(Partial::PageLimit);
            break;
        }
        let id = zi::num::id(&item["item_id"]).ok_or_else(|| unreadable("item_id"))?;
        t.pages += 1;
        t.rows += 1;
        let body = c
            .get_json(&format!("/items/{id}/locations/replenishments"), &[])
            .await?;
        let mut policy = record("product_policy", id.clone(), &id, item);
        policy.uom_ref = item["unit"]
            .as_str()
            .filter(|u| !u.is_empty())
            .map(str::to_owned);
        policy.amount = dec(&item["purchase_rate"]);
        recs.push(policy);
        let locations = body["replenishment_configurations"]["locations"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        for l in &locations {
            let r = &l["replenishment_configuration"];
            let rule = zi::num::id(&r["replenishment_configuration_id"]);
            let loc = zi::num::id(&r["location_id"]);
            let (Some(rule), Some(loc)) = (rule, loc) else {
                return Err(unreadable("replenishment_configuration").into());
            };
            let mut op = record("orderpoint", rule, &id, r);
            op.location_ref = Some(loc.clone());
            recs.push(op);
            wanted.push((id.clone(), loc));
        }
    }
    let mut ids: Vec<String> = wanted.iter().map(|(i, _)| i.clone()).collect();
    ids.dedup();
    for chunk in ids.chunks(ZOHO_ITEMDETAILS_BATCH) {
        if t.pages as usize >= zi::RUN_CALL_CAP {
            t.partial = Some(Partial::PageLimit);
            break;
        }
        t.pages += 1;
        let body = c
            .get_json("/itemdetails", &[("item_ids", &chunk.join(","))])
            .await?;
        let rows = body["items"]
            .as_array()
            .ok_or_else(|| unreadable("items"))?;
        for row in rows {
            let id = zi::num::id(&row["item_id"]).ok_or_else(|| unreadable("item_id"))?;
            for (_, loc) in wanted.iter().filter(|(i, _)| *i == id) {
                let Some(l) = row["locations"].as_array().and_then(|ls| {
                    ls.iter()
                        .find(|l| zi::num::id(&l["location_id"]).as_deref() == Some(loc))
                }) else {
                    continue;
                };
                let mut s = record("inventory_location", format!("{id}:{loc}"), &id, l);
                s.location_ref = Some(loc.clone());
                s.qty = dec(&l["location_stock_on_hand"]);
                s.state = s.qty.is_none().then(|| "unknown".to_owned());
                recs.push(s);
            }
        }
    }
    snapshot::insert_records(db, ws, run, Utc::now(), &recs).await?;
    Ok(t)
}

/// One sized need of a read run (all figures from SQL).
#[derive(Debug)]
struct Need {
    config: String,
    item: String,
    location: String,
    vendor: Option<String>,
    qty: Decimal,
    unit: Option<String>,
    unit_price: Option<Decimal>,
    est_cost: Option<Decimal>,
    reorder: Option<String>,
    max_level: Option<String>,
    on_hand: Option<String>,
    item_name: Option<String>,
    location_name: Option<String>,
    vendor_name: Option<String>,
}

/// Needs of `run` (`rule` = one rule only). The estimate is rounded to 2 decimals.
// shortcut: 2 decimals, not the org's `price_precision`; read it when Z-L19 runs on a real org.
async fn needs(
    db: &PgPool,
    ws: Uuid,
    run: Uuid,
    rule: Option<&str>,
) -> Result<Vec<Need>, AppError> {
    Ok(sqlx::query_as!(
        Need,
        r#"WITH rec AS (
             SELECT * FROM ext_records WHERE workspace_id = $1 AND read_run_id = $2
           ), r AS (
             SELECT ext_id, item_ref, location_ref, raw,
                    nullif(raw->>'reorder_level', '')::numeric AS reorder,
                    nullif(raw->>'max_stock_level', '')::numeric AS max_level,
                    nullif(nullif(raw->>'order_multiple', '')::numeric, 0) AS multiple,
                    coalesce(nullif(raw->>'min_order_quantity', '')::numeric, 0) AS min_q,
                    nullif(nullif(raw->>'max_order_quantity', '')::numeric, 0) AS max_q
             FROM rec
             WHERE kind = 'orderpoint' AND raw->>'status' = 'active' AND raw->>'type' = 'manual'
               AND raw->>'order_type' = 'purchase_order'
               AND ($3::text IS NULL OR ext_id = $3)
           ), q AS (
             SELECT r.*, s.qty AS on_hand, p.uom_ref, p.amount AS rate,
                    greatest(CASE WHEN r.multiple IS NULL THEN r.max_level - s.qty
                                  ELSE ceil((r.max_level - s.qty) / r.multiple) * r.multiple END,
                             r.min_q) AS raised
             FROM r
             JOIN rec s ON s.kind = 'inventory_location' AND s.item_ref = r.item_ref
                       AND s.location_ref = r.location_ref
             LEFT JOIN rec p ON p.kind = 'product_policy' AND p.item_ref = r.item_ref
             WHERE s.qty IS NOT NULL AND s.qty <= r.reorder AND r.max_level > s.qty
           ), v AS (
             SELECT q.*, least(q.raised, coalesce(q.max_q, q.raised)) AS order_qty FROM q
           )
           SELECT ext_id AS "config!", item_ref AS "item!", location_ref AS "location!",
                  nullif(raw->>'preferred_vendor_id', '') AS vendor,
                  order_qty AS "qty!", uom_ref AS unit, rate AS unit_price,
                  round(rate * order_qty, 2) AS est_cost,
                  reorder::text AS reorder, max_level::text AS max_level,
                  on_hand::text AS on_hand,
                  raw->>'item_name' AS item_name, raw->>'location_name' AS location_name,
                  raw->>'preferred_vendor_name' AS vendor_name
           FROM v ORDER BY ext_id"#,
        ws,
        run,
        rule,
    )
    .fetch_all(db)
    .await?)
}

/// Insert or refresh one proposal per need (figures pass through). No vendor or no purchase
/// rate → `blocked` (`missing_supplier`); a rejected proposal is not re-proposed at the same
/// quantity (Q3, as Odoo).
async fn propose(
    tx: &mut PgConnection,
    ws: Uuid,
    pair: Uuid,
    conn: Uuid,
    run: Uuid,
    needs: &[Need],
) -> Result<u64, AppError> {
    let text = |f: fn(&Need) -> &String| needs.iter().map(|n| f(n).clone()).collect::<Vec<_>>();
    let opt =
        |f: fn(&Need) -> &Option<String>| needs.iter().map(|n| f(n).clone()).collect::<Vec<_>>();
    let num = |f: fn(&Need) -> Option<Decimal>| needs.iter().map(f).collect::<Vec<_>>();
    let configs = text(|n| &n.config);
    let items = text(|n| &n.item);
    let locations = text(|n| &n.location);
    let vendors = opt(|n| &n.vendor);
    let qty: Vec<Decimal> = needs.iter().map(|n| n.qty).collect();
    let units = opt(|n| &n.unit);
    let prices = num(|n| n.unit_price);
    let costs = num(|n| n.est_cost);
    let reorders = opt(|n| &n.reorder);
    let maxes = opt(|n| &n.max_level);
    let on_hand = opt(|n| &n.on_hand);
    let item_names = opt(|n| &n.item_name);
    let location_names = opt(|n| &n.location_name);
    let vendor_names = opt(|n| &n.vendor_name);
    Ok(sqlx::query!(
        r#"WITH v AS (
             SELECT x.*, 'zoho_inventory:' || $3::uuid::text || ':replenishment:' || x.config AS ref,
                    CASE WHEN x.vendor IS NULL OR x.unit_price IS NULL
                         THEN ARRAY['missing_supplier'] ELSE '{}'::text[] END AS reasons
             FROM unnest($5::text[], $6::text[], $7::text[], $8::text[], $9::numeric[],
                         $10::text[], $11::numeric[], $12::numeric[], $13::text[], $14::text[],
                         $15::text[], $16::text[], $17::text[], $18::text[])
                  AS x(config, item, location, vendor, qty, unit, unit_price, est_cost, reorder,
                       max_level, on_hand, item_name, location_name, vendor_name)
             WHERE NOT EXISTS (
               SELECT 1 FROM replenish_proposals z
               WHERE z.workspace_id = $1 AND z.pair_id = $2
                 AND z.orderpoint_ref = 'zoho_inventory:' || $3::uuid::text || ':replenishment:' || x.config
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
                  'zoho_inventory:' || $3::uuid::text || ':item:' || v.item,
                  'zoho_inventory:' || $3::uuid::text || ':location:' || v.location,
                  'zoho_inventory:' || $3::uuid::text || ':vendor:' || v.vendor,
                  v.qty,
                  'zoho_inventory:' || $3::uuid::text || ':unit:' || coalesce(v.unit, ''),
                  v.unit_price, NULL, v.est_cost,
                  jsonb_build_object(
                    'min', v.reorder, 'max', v.max_level, 'available', v.on_hand,
                    'qty_to_order', v.qty::text,
                    'read_run_ids', jsonb_build_array($4::uuid),
                    'labels', jsonb_build_object('product', v.item_name,
                        'location', v.location_name, 'supplier', v.vendor_name,
                        'uom', v.unit)),
                  CASE WHEN cardinality(v.reasons) > 0 THEN 'blocked' ELSE 'draft' END,
                  v.reasons
           FROM v
           ON CONFLICT (workspace_id, pair_id, orderpoint_ref)
               WHERE status IN ('draft', 'blocked', 'pending_approval', 'approved', 'executing')
           DO UPDATE SET supplier_ref = EXCLUDED.supplier_ref, qty = EXCLUDED.qty,
               uom_ref = EXCLUDED.uom_ref, unit_price = EXCLUDED.unit_price,
               est_cost = EXCLUDED.est_cost, rationale = EXCLUDED.rationale,
               blocked_reasons = EXCLUDED.blocked_reasons, status = EXCLUDED.status,
               updated_at = now()
           WHERE replenish_proposals.status IN ('draft', 'blocked')"#,
        ws,
        pair,
        conn,
        run,
        &configs,
        &items,
        &locations,
        &vendors as &[Option<String>],
        &qty,
        &units as &[Option<String>],
        &prices as &[Option<Decimal>],
        &costs as &[Option<Decimal>],
        &reorders as &[Option<String>],
        &maxes as &[Option<String>],
        &on_hand as &[Option<String>],
        &item_names as &[Option<String>],
        &location_names as &[Option<String>],
        &vendor_names as &[Option<String>],
    )
    .execute(&mut *tx)
    .await?
    .rows_affected())
}

/// Zoho scan of one pair. `Err` = transient failure (budget spent included) with attempts
/// left; the rail retries. A partial read supersedes nothing.
pub async fn scan_pair(
    db: &PgPool,
    pair: &Pair,
    c: Result<&zi::Client, &ProviderError>,
    budget: i64,
    (attempt, max): (i32, i32),
) -> Result<Step, AppError> {
    let ws = pair.workspace_id;
    let conn = pair.source_connection_id;
    let cap = zi::RUN_CALL_CAP as i64;
    let c = match c {
        Ok(c) if zi::budget::allows(db, ws, conn, cap, budget).await? => Ok(c),
        Ok(_) => Err(zi::budget::exhausted()),
        Err(e) => Err(e.clone()),
    };
    let run = snapshot::start_run(db, ws, conn, WORKFLOW_KEY).await?;
    let res = match &c {
        Ok(c) => read(db, ws, run, c, None).await,
        Err(e) => Err(ReadError::Provider(e.clone())),
    };
    let mut tally = match res {
        Ok(t) => t,
        Err(ReadError::Db(e)) => {
            snapshot::finish(db, ws, run, 0, 0, End::Failed(ErrorClass::Unknown)).await?;
            return Err(e.into());
        }
        Err(ReadError::Provider(e)) => {
            snapshot::finish(db, ws, run, 0, 0, End::Failed(e.class)).await?;
            if e.class == ErrorClass::Transient && attempt < max {
                return Err(AppError::Internal(format!("wf06 zoho scan: {e}")));
            }
            return Ok(Step::Done);
        }
    };
    let mut found = needs(db, ws, run, None).await?;
    if let Ok(c) = &c {
        let (open, calls) = open_orders(db, ws, pair.id, conn, c, &found).await?;
        tally.pages += calls;
        found.retain(|n| !open.contains(&n.config));
    }
    let end = tally.partial.map_or(End::Succeeded, End::Partial);
    snapshot::finish(db, ws, run, tally.pages, tally.rows, end).await?;
    let mut tx = db.begin().await?;
    propose(&mut tx, ws, pair.id, conn, run, &found).await?;
    if tally.partial.is_none() {
        let refs: Vec<String> = found
            .iter()
            .map(|n| format!("zoho_inventory:{conn}:replenishment:{}", n.config))
            .collect();
        office::supersede(&mut tx, ws, pair.id, &refs).await?;
    }
    tx.commit().await?;
    Ok(Step::Done)
}

/// Rules of `needs` whose newest PO sent by Sayla Zoho still shows open (`GET
/// /purchaseorders/{id}`): no new proposal until it is received, closed, cancelled or billed.
/// A failed read counts as open (never order twice on doubt). Returns (rule ids, calls made).
// shortcut: the open/closed split of Zoho PO statuses is Z-L6; `partially_billed` stays open.
async fn open_orders(
    db: &PgPool,
    ws: Uuid,
    pair: Uuid,
    conn: Uuid,
    c: &zi::Client,
    needs: &[Need],
) -> Result<(Vec<String>, i32), AppError> {
    let refs: Vec<String> = needs
        .iter()
        .map(|n| format!("zoho_inventory:{conn}:replenishment:{}", n.config))
        .collect();
    let sent = sqlx::query!(
        r#"SELECT DISTINCT ON (orderpoint_ref) orderpoint_ref, result_rfq_ref AS "po!"
           FROM replenish_proposals
           WHERE workspace_id = $1 AND pair_id = $2 AND orderpoint_ref = ANY($3)
             AND status = 'done' AND result_rfq_ref IS NOT NULL
           ORDER BY orderpoint_ref, updated_at DESC"#,
        ws,
        pair,
        &refs,
    )
    .fetch_all(db)
    .await?;
    let mut open = Vec::new();
    for s in &sent {
        let status = c
            .get_json(&format!("/purchaseorders/{}", tail(&s.po)), &[])
            .await
            .map(|v| {
                v["purchase_order"]["status"]
                    .as_str()
                    .unwrap_or_default()
                    .to_ascii_lowercase()
            });
        let finished = matches!(
            status.as_deref(),
            Ok("received" | "closed" | "cancelled" | "billed")
        );
        if !finished {
            open.push(tail(&s.orderpoint_ref).to_owned());
        }
    }
    Ok((open, i32::try_from(sent.len()).unwrap_or(i32::MAX)))
}

/// The approved figures, as stored on the proposal.
struct Approved {
    supplier_ref: Option<String>,
    location_ref: String,
    unit_price: Option<Decimal>,
    qty: Decimal,
}

async fn approved(db: &PgPool, ws: Uuid, proposal: Uuid) -> Result<Approved, AppError> {
    Ok(sqlx::query_as!(
        Approved,
        "SELECT supplier_ref, location_ref, unit_price, qty FROM replenish_proposals
         WHERE workspace_id = $1 AND id = $2",
        ws,
        proposal,
    )
    .fetch_one(db)
    .await?)
}

/// Last `:`-part of a ref (the Zoho id).
fn tail(r: &str) -> &str {
    r.rsplit(':').next().unwrap_or_default()
}

/// The PO the approved proposal sends; None when it has no vendor or rate.
fn new_po(c: &zi::Client, e: &Loaded, a: &Approved) -> Option<NewPo> {
    Some(NewPo {
        external_id: e.correlation_id.clone(),
        vendor_id: tail(a.supplier_ref.as_deref()?).to_owned(),
        subsidiary_id: c.organization_id().to_owned(),
        currency_id: String::new(), // not sent: Zoho takes the vendor's
        location_id: Some(tail(&a.location_ref).to_owned()),
        lines: vec![NewPoLine {
            item_id: tail(&e.product_ref).to_owned(),
            unit_id: None,
            quantity: a.qty,
            rate: a.unit_price?,
            date: None, // Zoho has no required-by date on a PO line
        }],
    })
}

/// The Zoho PO is the one sent: number, vendor, one line with the same item, quantity and rate.
fn same(sent: &NewPo, got: &TargetPo) -> bool {
    got.external_id.as_deref() == Some(sent.external_id.as_str())
        && got.vendor_id == sent.vendor_id
        && got.lines.len() == 1
        && sent
            .lines
            .iter()
            .zip(&got.lines)
            .all(|(a, b)| a.item_id == b.item_id && a.quantity == b.quantity && a.rate == b.rate)
}

async fn succeed(db: &PgPool, j: &Job, e: &Loaded, id: &str) -> Result<Step, AppError> {
    let target = format!("zoho_inventory:{}:purchaseorder:{id}", e.conn);
    succeed_as(db, j, e, &target, id).await
}

/// One execute run. Testable with the fake Zoho.
pub async fn execute(
    db: &PgPool,
    j: &Job,
    c: Result<&zi::Client, ProviderError>,
) -> Result<Step, AppError> {
    if !own(db, j).await? {
        return Ok(Step::Done);
    }
    let Some(e) = load(db, j.ws, j.execution_id).await? else {
        return Ok(Step::Done);
    };
    // W1: a call may be in flight or done; never call again, reconcile.
    if e.phase != "prechecking" || (e.latest_no.is_some() && e.latest_outcome.is_none()) {
        return awaiting(db, j, &e, "ambiguous", OWNER_LOST, None).await;
    }
    if e.pair_status != "active" {
        return block(db, j, &e, "pair_paused", None, None).await;
    }
    let row = connections::load(db, j.ws, e.conn).await?;
    if let Some(reason) = conn_reason(&row.status) {
        return block(db, j, &e, reason, None, None).await;
    }
    let c = match c {
        Ok(c) => c,
        Err(err) => {
            let class = Some(category::code(err.class));
            return block(db, j, &e, "connection_inactive", class, Some(err.detail)).await;
        }
    };
    if !approver_holds(db, j.ws, &e).await? {
        return block(db, j, &e, "approver_revoked", None, None).await;
    }
    let was = approved(db, j.ws, e.proposal_id).await?;
    let run = snapshot::start_run(db, j.ws, e.conn, WORKFLOW_KEY).await?;
    match read(db, j.ws, run, c, Some(tail(&e.product_ref))).await {
        Ok(t) => snapshot::finish(db, j.ws, run, t.pages, t.rows, End::Succeeded).await?,
        Err(ReadError::Db(err)) => {
            snapshot::finish(db, j.ws, run, 0, 0, End::Failed(ErrorClass::Unknown)).await?;
            return Err(err.into());
        }
        Err(ReadError::Provider(err)) => {
            snapshot::finish(db, j.ws, run, 0, 0, End::Failed(err.class)).await?;
            return provider_fail(db, j, &e, err).await;
        }
    }
    let now = needs(db, j.ws, run, Some(tail(&e.orderpoint_ref)))
        .await?
        .pop();
    let po = new_po(c, &e, &was).filter(|_| {
        now.as_ref().is_some_and(|n| {
            n.qty == was.qty
                && n.unit_price == was.unit_price
                && n.vendor.as_deref() == was.supplier_ref.as_deref().map(tail)
        })
    });
    let Some(po) = po else {
        // I2: once a call may have left, never cancel; reconcile decides.
        if e.remote_attempts > 0 {
            return awaiting(db, j, &e, "conflict", CHANGED_AFTER_SEND, None).await;
        }
        return cancel(db, j, &e, "source_changed").await;
    };
    let attempt = {
        let mut tx = db.begin().await?;
        let grant = if e.remote_attempts > 0 {
            executions::grant_for(&mut *tx, j.ws, e.id, e.remote_attempts + 1).await?
        } else {
            None
        };
        let Some(n) = executions::begin_attempt(&mut tx, j.ws, e.id, j.token, grant).await? else {
            drop(tx);
            return awaiting(db, j, &e, "ambiguous", OWNER_LOST, None).await;
        };
        let watch = expectations::New {
            workflow_key: WORKFLOW_KEY,
            correlation_id: &e.correlation_id,
            execution_id: Some(e.id),
            source_ref: &e.orderpoint_ref,
            target_kind: "purchaseorder",
            target_external_id: &e.correlation_id,
        };
        expectations::register(&mut tx, j.ws, &watch).await?;
        let at = EventRef {
            attempt_no: Some(n),
            ..e.at()
        };
        let p = json!({"attempt_no": n, "before_run": run});
        events::record(&mut *tx, j.ws, at, "write_intent", p, Actor::System).await?;
        tx.commit().await?;
        n
    };
    {
        let mut tx = db.begin().await?;
        let sent = Patch {
            phase: Some("write_sent".into()),
            ..Patch::default()
        };
        let running = &[Status::Running];
        if !executions::transition(
            &mut *tx,
            j.ws,
            e.id,
            j.token,
            running,
            Status::Running,
            sent,
        )
        .await?
        {
            return Ok(Step::Done); // lost ownership before sending: no call
        }
        let now = Some(Utc::now());
        executions::record_attempt_result(&mut *tx, j.ws, e.id, attempt, now, None, None).await?;
        let at = EventRef {
            attempt_no: Some(attempt),
            ..e.at()
        };
        let p = json!({"attempt_no": attempt, "method": "POST", "record": "purchaseorder"});
        events::record(&mut *tx, j.ws, at, "api_request", p, Actor::System).await?;
        tx.commit().await?;
    }
    match c.create(&po).await {
        CreateOutcome::Created { id, .. } => created(db, j, &e, attempt, c, &po, &id).await,
        CreateOutcome::Ambiguous(err) | CreateOutcome::Conflict(err) => {
            let at = Some((attempt, "ambiguous", evidence(&err)));
            awaiting(db, j, &e, "ambiguous", AMBIGUOUS, at).await
        }
        CreateOutcome::Rejected(err) => {
            let how = match err.class {
                ErrorClass::Auth => {
                    connections::mark(db, j.ws, e.conn, "unauthorized", Some("auth_failed"))
                        .await?;
                    (Status::Blocked, "connection_unauthorized", ErrorClass::Auth)
                }
                ErrorClass::Permission => {
                    connections::mark(db, j.ws, e.conn, "degraded", Some("permission_denied"))
                        .await?;
                    (Status::Blocked, "permission_denied", ErrorClass::Permission)
                }
                _ => (
                    Status::Failed,
                    "validation_rejected",
                    ErrorClass::Validation,
                ),
            };
            refused(db, j, &e, attempt, &err, how, &err.detail).await
        }
    }
}

/// Zoho answered 201: phase `verifying`, attempt `created`, then read the PO back.
async fn created(
    db: &PgPool,
    j: &Job,
    e: &Loaded,
    n: i16,
    c: &zi::Client,
    po: &NewPo,
    id: &str,
) -> Result<Step, AppError> {
    let ev = json!({"http_status": 201, "target_id": id});
    let mut tx = db.begin().await?;
    let verifying = Patch {
        phase: Some("verifying".into()),
        ..Patch::default()
    };
    let running = &[Status::Running];
    if !executions::transition(
        &mut *tx,
        j.ws,
        e.id,
        j.token,
        running,
        Status::Running,
        verifying,
    )
    .await?
    {
        drop(tx);
        stale(db, j, e, n, ev).await?;
        return Ok(Step::Done);
    }
    settle(&mut tx, j, e, n, "created", ev).await?;
    tx.commit().await?;
    match c.read(id).await {
        Ok(got) if same(po, &got) => succeed(db, j, e, id).await,
        Ok(_) => awaiting(db, j, e, "conflict", DIFFERS, None).await,
        Err(err) => awaiting(db, j, e, category::code(err.class), &err.detail, None).await,
    }
}

/// One reconcile check (reads only): the PO found by number and equal to the approved one
/// succeeds; anything else asks the rail for another check, then a human.
pub async fn reconcile(
    db: &PgPool,
    j: &Job,
    c: Result<&zi::Client, ProviderError>,
) -> Result<Step, AppError> {
    let Some(e) = load(db, j.ws, j.execution_id).await? else {
        return Ok(Step::Done);
    };
    if e.status != "awaiting_reconciliation" {
        return Ok(Step::Done);
    }
    if before_run(db, j.ws, e.id).await?.is_none() {
        // No write intent: no call ever left, so nothing to find.
        return next(j, "no write intent");
    }
    let was = approved(db, j.ws, e.proposal_id).await?;
    let found = match c {
        Ok(c) => match new_po(c, &e, &was) {
            Some(po) => c
                .find_by_external_id(&e.correlation_id)
                .await
                .map(|got| got.filter(|g| same(&po, g))),
            None => Ok(None),
        },
        Err(err) => Err(err),
    };
    let p = match &found {
        Ok(Some(g)) => json!({"found": true, "target_id": g.id, "check_no": j.attempt}),
        Ok(None) => json!({"found": false, "check_no": j.attempt}),
        Err(err) => {
            json!({"found": null, "error_class": category::code(err.class), "check_no": j.attempt})
        }
    };
    events::record(db, j.ws, e.at(), "reconcile_check", p, Actor::System).await?;
    match found {
        Ok(Some(g)) => succeed(db, j, &e, &g.id).await,
        _ => next(j, "not found"),
    }
}
