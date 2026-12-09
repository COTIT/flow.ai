//! Order rules: pricing lines from the catalog through the pricing engine (integer minor
//! units), numbering, and the status machine with its stock effects. Every write locks the
//! order row first, then stock through `stock::reserve` (product order), so two orders never
//! deadlock. Wrong status = 409.

use std::collections::HashMap;

use rust_decimal::Decimal;
use serde_json::{Value, json};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::{
    AppState,
    error::AppError,
    idempotency::{self, Actor, Answer, Key},
    modules::{
        assistant::preconditions,
        currencies, farm_supply, invoice_payments,
        invoices::{
            self,
            dto::{InvoiceInput, ItemFields, ItemRow, RowKind},
        },
        lots::public::Link,
        orders::{
            dto::{
                LineInput, LinesQuantity, OrderAction, OrderCreated, OrderInput, OrderLineLot,
                OrderLineResource, OrderPatch, OrderResource, SalesSummary, SummaryRange,
            },
            payments::{Paid, paid_totals},
            repo::{self, LineRow, NewLine, OrderRow},
            trail,
        },
        pricing::engine,
        product_images::service as product_images,
        products, sales_returns, settings, shipments,
        stock::{
            self,
            repo::Cause,
            reserve::{self, Reserved, Want},
            value::Valued,
        },
        tax_profiles::sale as sale_tax,
        webhooks::events,
    },
    numbering::{self, Appendix, Series},
};

const NO_CURRENCY: &str = "No default currency has been found. Please create one";
const NO_WAREHOUSE: &str = "No main warehouse has been set. Choose a warehouse.";
const OTHER_CURRENCY: &str = "This product is priced in another currency.";
const NOT_DRAFT: &str = "Only a draft order can change this.";
const NOT_OPEN: &str = "Only an open order can change this.";
const NOT_PICKED: &str = "Pick every stock line in full before completing.";
const NOT_CANCELLABLE: &str = "This order can no longer be cancelled.";
const SHIPPED: &str = "Goods of this order were already shipped.";
const DRAFT_SHIPMENT: &str = "Post or cancel this order's draft shipments first.";
const NOT_RETURNABLE: &str = "Only a completed order takes returns.";
const NOT_INVOICEABLE: &str = "Only an open or completed order can be invoiced.";
const INVOICED: &str = "This order already has an invoice.";
const NO_RELATION: &str = "Set a relation on the order before invoicing it.";
const NOTHING_TO_REFUND: &str = "Nothing paid on this order is left to refund.";
/// Cancelling a paid order needs its payment refunded first.
pub const REFUND_REQUIRED: &str = "refund_required";

fn conflict(msg: &'static str) -> AppError {
    AppError::Conflict(msg)
}

fn field(key: String, msg: impl Into<String>) -> AppError {
    AppError::field(&key, msg)
}

/// Lines priced in minor units, the order totals and the per-rate summary.
pub struct Priced {
    pub lines: Vec<NewLine>,
    pub subtotal: i64,
    pub vat: i64,
    pub total: i64,
    pub summary: Value,
    /// Tax on the shipping fee (0 without one); the fee and its tax are in the totals.
    pub shipping_vat: i64,
}

/// Exact defaults and minor-unit values shown before assistant order approval.
pub(crate) async fn review_priced(
    conn: &mut PgConnection,
    workspace: Uuid,
    currency_id: Uuid,
    decimals: u32,
    warehouse_id: Uuid,
    priced: &Priced,
) -> Result<Value, AppError> {
    let currency = currencies::repo::find(&mut *conn, workspace, currency_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let warehouse = crate::modules::warehouses::repo::compact(&mut *conn, workspace, warehouse_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let lines: Vec<_> = priced.lines.iter().map(|line|json!({"product_id":line.product_id,"variant_id":line.product_variant_id,"title":line.title,"quantity":line.quantity.normalize().to_string(),"unit_price_minor":line.unit_price,"vat_rate":line.vat_rate.normalize().to_string(),"discount_percentage":line.discount.normalize().to_string(),"line_excl_minor":line.line_excl,"line_vat_minor":line.line_vat,"tracked":line.tracked})).collect();
    // Active books: the tax components (profile + revision) join the facts, so an approval
    // goes stale when the verified profile changes before commit.
    let lines: Vec<Value> = lines
        .into_iter()
        .zip(&priced.lines)
        .map(|(mut l, line)| {
            if let Some(t) = &line.taxes {
                l["tax_components"] = t.clone();
            }
            l
        })
        .collect();
    Ok(
        json!({"currency":{"id":currency_id,"code":currency.asset_type.to_uppercase(),"decimals":decimals},"warehouse":{"id":warehouse_id,"name":warehouse.name},"subtotal_minor":priced.subtotal,"vat_minor":priced.vat,"total_minor":priced.total,"lines":lines}),
    )
}

/// Material order state, read again under the ordinary order lock before mutation.
pub(crate) async fn review_locked(
    conn: &mut PgConnection,
    workspace: Uuid,
    order: &OrderRow,
    lines: &[LineRow],
) -> Result<Value, AppError> {
    let paid = paid_of(conn, workspace, order.id).await?;
    let lines: Vec<_> = lines.iter().map(|line|json!({"id":line.id,"product_id":line.product_id,"variant_id":line.product_variant_id,"quantity":line.quantity.normalize().to_string(),"unit_price_minor":line.unit_price,"vat_rate":line.vat_rate.normalize().to_string(),"discount_percentage":line.discount_percentage.normalize().to_string(),"line_excl_minor":line.line_excl,"line_vat_minor":line.line_vat,"tracked":line.tracked,"picked":line.picked.normalize().to_string(),"deducted":line.deducted.normalize().to_string(),"returned":line.returned.normalize().to_string()})).collect();
    Ok(
        json!({"id":order.id,"number":order.number,"status":order.status,"updated_at":order.updated_at,"relation_id":order.relation_id,"currency_id":order.currency_id,"currency":order.currency,"decimals":order.decimals,"warehouse_id":order.warehouse_id,"invoice_id":order.invoice_id,"invoice_status":order.invoice_status,"subtotal_minor":order.subtotal,"vat_minor":order.vat,"total_minor":order.total,"paid_minor":paid.net,"refundable_minor":paid.refundable,"lines":lines}),
    )
}

/// Price `lines` in the order's currency: catalog price (the variant's when given) unless the
/// office sent one, catalog VAT, then the pricing engine. `web` refuses unsellable products.
pub async fn price(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    currency_id: Uuid,
    dp: u32,
    lines: &[LineInput],
    web: bool,
    facts: sale_tax::Facts,
) -> Result<Priced, AppError> {
    price_shipped(conn, workspace_id, currency_id, dp, lines, web, facts, None).await
}

/// [`price`] plus a shipping fee (`shipping`, net minor units). The fee is split over the lines
/// by their net (SQL) and each share is taxed like its line: the product's VAT group in a
/// legacy book, the product's verified profile in an active one. Shares are no order lines;
/// they only move the totals, the rate buckets and `shipping_vat`.
#[allow(clippy::too_many_arguments)]
pub async fn price_shipped(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    currency_id: Uuid,
    dp: u32,
    lines: &[LineInput],
    web: bool,
    facts: sale_tax::Facts,
    shipping: Option<i64>,
) -> Result<Priced, AppError> {
    let ids: Vec<Uuid> = lines.iter().map(|l| l.product_id).collect();
    let found: HashMap<Uuid, repo::CatalogProduct> =
        repo::products(&mut *conn, workspace_id, &ids, dp as i32)
            .await?
            .into_iter()
            .map(|p| (p.id, p))
            .collect();
    let vids: Vec<Uuid> = lines.iter().filter_map(|l| l.product_variant_id).collect();
    let variants: HashMap<Uuid, repo::CatalogVariant> =
        repo::variants(&mut *conn, workspace_id, &vids, dp as i32)
            .await?
            .into_iter()
            .map(|v| (v.id, v))
            .collect();
    let mut errors = std::collections::BTreeMap::<String, Vec<String>>::new();
    let mut add = |k: String, m: &str| errors.entry(k).or_default().push(m.to_owned());
    let mut priced = Vec::new();
    let mut engine_lines: Vec<engine::Line> = Vec::new();
    for (n, l) in lines.iter().enumerate() {
        let Some(p) = found.get(&l.product_id).filter(|p| !web || p.sellable) else {
            add(
                format!("lines.{n}.product_id"),
                "The selected product is invalid.",
            );
            continue;
        };
        if p.currency_id != currency_id {
            add(format!("lines.{n}.product_id"), OTHER_CURRENCY);
            continue;
        }
        let variant = match l.product_variant_id {
            Some(v) => match variants.get(&v).filter(|v| v.product_id == p.id) {
                Some(v) => Some(v),
                None => {
                    add(
                        format!("lines.{n}.product_variant_id"),
                        "The selected variant is invalid.",
                    );
                    continue;
                }
            },
            None => None,
        };
        let unit = l
            .unit_price
            .or_else(|| variant.map_or(p.price_minor, |v| v.price_minor));
        let Some(unit) = unit else {
            add(
                format!("lines.{n}.unit_price"),
                "The price is out of range.",
            );
            continue;
        };
        let title =
            l.title
                .clone()
                .unwrap_or_else(|| match variant.and_then(|v| v.sku.as_deref()) {
                    Some(sku) => format!("{} ({sku})", p.name),
                    None => p.name.clone(),
                });
        engine_lines.push(engine::Line {
            quantity: l.quantity,
            price: Decimal::new(unit, dp),
            vat: p.vat,
            discount: l.discount,
            purchase_price: None,
            set_child: false,
        });
        priced.push(NewLine {
            product_id: p.id,
            product_variant_id: variant.map(|v| v.id),
            title,
            quantity: l.quantity,
            unit_price: unit,
            vat_rate: p.vat,
            discount: l.discount,
            line_excl: 0,
            line_vat: 0,
            tracked: p.has_stock,
            taxes: None,
        });
    }
    if !errors.is_empty() {
        return Err(AppError::Validation(errors));
    }
    let out_of_range = |n: usize| {
        field(
            format!("lines.{n}"),
            format!("The lines.{n} is out of range."),
        )
    };
    let mut rows = repo::price_lines_minor(&mut *conn, dp, &engine_lines).await?;
    if let Some(i) = rows.first().and_then(|r| r.overflow_at) {
        return Err(out_of_range(i as usize));
    }
    for (n, (line, r)) in priced.iter_mut().zip(&rows).enumerate() {
        line.line_excl = r.excl.ok_or_else(|| out_of_range(n))?;
        line.line_vat = r.line_vat.ok_or_else(|| out_of_range(n))?;
    }
    let goods = priced.len();
    let amounts: Vec<i64> = priced.iter().map(|l| l.line_excl).collect();
    let shares = match shipping {
        Some(net) => repo::split_shipping(&mut *conn, net, &amounts).await?,
        None => Vec::new(),
    };
    if crate::modules::stock::value::active(&mut *conn, workspace_id).await? {
        // Active books: tax per line and component from the verified profile, totals in SQL.
        // Shipping shares carry their line's product, so they hit the same profile.
        let products: Vec<Option<Uuid>> = priced
            .iter()
            .chain(priced.iter().take(shares.len()))
            .map(|l| Some(l.product_id))
            .collect();
        let amounts: Vec<i64> = amounts.iter().chain(&shares).copied().collect();
        let t = sale_tax::lines(&mut *conn, workspace_id, facts, &products, &amounts).await?;
        let shipped = &t.lines[goods.min(t.lines.len())..];
        let shipping_vat = repo::sum_minor(
            &mut *conn,
            &shipped.iter().map(|l| l.tax).collect::<Vec<_>>(),
        )
        .await?;
        let mut summary = json!({ "vats": t.vats.iter().map(|(rate, base, vat)| json!({
            "rate": rate.to_string(), "base": base, "vat": vat })).collect::<Vec<_>>() });
        if shipping.is_some() {
            summary["shipping"] =
                json!({ "components": shipped.iter().map(|l| &l.components).collect::<Vec<_>>() });
        }
        for (line, tax) in priced.iter_mut().zip(t.lines) {
            line.vat_rate = tax.rate;
            line.line_vat = tax.tax;
            line.taxes = Some(tax.components);
        }
        return Ok(Priced {
            lines: priced,
            subtotal: t.subtotal,
            vat: t.vat,
            total: t.total,
            summary,
            shipping_vat,
        });
    }
    let mut shipping_vat = 0;
    if !shares.is_empty() {
        // Legacy books: each share priced as a one-off line at its line's VAT rate.
        let share_lines: Vec<engine::Line> = engine_lines
            .iter()
            .zip(&shares)
            .map(|(l, &share)| engine::Line {
                quantity: Decimal::ONE,
                price: Decimal::new(share, dp),
                vat: l.vat,
                discount: Decimal::ZERO,
                purchase_price: None,
                set_child: false,
            })
            .collect();
        engine_lines.extend(share_lines);
        rows = repo::price_lines_minor(&mut *conn, dp, &engine_lines).await?;
        if rows.first().and_then(|r| r.overflow_at).is_some() {
            return Err(AppError::field(
                "shipment_method_id",
                "The shipping is out of range.",
            ));
        }
        let share_vats = rows[goods.min(rows.len())..]
            .iter()
            .map(|r| r.line_vat)
            .collect::<Option<Vec<i64>>>()
            .ok_or_else(|| {
                AppError::field("shipment_method_id", "The shipping is out of range.")
            })?;
        shipping_vat = repo::sum_minor(&mut *conn, &share_vats).await?;
    }
    let last = priced.len().saturating_sub(1);
    let m = |v: Option<i64>| v.ok_or_else(|| out_of_range(last));
    // Rows come in line order, so rates come in first-seen order.
    let vats = rows
        .iter()
        .filter(|r| r.n == r.rate_first)
        .map(|r| {
            Ok(json!({ "rate": r.rate.normalize().to_string(), "base": m(r.rate_base)?, "vat": m(r.rate_vat)? }))
        })
        .collect::<Result<Vec<_>, AppError>>()?;
    let total = |f: fn(&repo::MinorLine) -> Option<i64>| rows.first().map_or(Ok(0), |r| m(f(r)));
    Ok(Priced {
        lines: priced,
        subtotal: total(|r| r.excl_total)?,
        vat: total(|r| r.vat_total)?,
        total: total(|r| r.total)?,
        summary: json!({ "vats": vats }),
        shipping_vat,
    })
}

/// Currency id and decimals: the sent one or the workspace's main currency.
pub async fn currency(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    sent: Option<Uuid>,
) -> Result<(Uuid, u32), AppError> {
    let id = match sent {
        Some(id) => id,
        None => products::repo::main_currency(&mut *conn, workspace_id)
            .await?
            .ok_or_else(|| AppError::field("currency_id", NO_CURRENCY))?,
    };
    let row = currencies::repo::find(&mut *conn, workspace_id, id)
        .await?
        .ok_or_else(|| AppError::field("currency_id", "The selected currency id is invalid."))?;
    let dp =
        u32::try_from(row.decimals).map_err(|_| AppError::Internal("negative decimals".into()))?;
    Ok((id, dp))
}

/// The sent warehouse (live) or the main one.
pub async fn warehouse(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    sent: Option<Uuid>,
) -> Result<Uuid, AppError> {
    match sent {
        Some(id) if repo::warehouse_exists(&mut *conn, workspace_id, id).await? => Ok(id),
        Some(_) => Err(AppError::field(
            "warehouse_id",
            "The selected warehouse id is invalid.",
        )),
        None => repo::default_warehouse(&mut *conn, workspace_id)
            .await?
            .ok_or_else(|| AppError::field("warehouse_id", NO_WAREHOUSE)),
    }
}

async fn relation(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    id: Option<Uuid>,
) -> Result<(), AppError> {
    if let Some(id) = id
        && !crate::modules::pricing::repo::relation_exists(&mut *conn, workspace_id, id).await?
    {
        return Err(AppError::field(
            "relation_id",
            "The selected relation id is invalid.",
        ));
    }
    Ok(())
}

/// Next order number (`order` settings numbering). Takes the counter lock: call late.
pub async fn number(conn: &mut PgConnection, workspace_id: Uuid) -> Result<String, AppError> {
    let section = settings::service::section_or_default(&mut *conn, workspace_id, "order").await?;
    let n = numbering::next(
        conn,
        workspace_id,
        Series::Order,
        numbering::start_number(&section),
    )
    .await?;
    Ok(Appendix::from_section(&section).format(n))
}

/// `order.created` (ids, number, status and totals; never customer details) and the trail's
/// `created` by `actor` (`at` None = now).
pub async fn created_event(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    order_id: Uuid,
    actor: trail::Actor,
    at: Option<chrono::DateTime<chrono::Utc>>,
) -> Result<(), AppError> {
    trail::log(conn, workspace_id, order_id, "created", actor, None, at).await?;
    let o = repo::find(&mut *conn, workspace_id, order_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let payload = json!({
        "order_id": o.id, "number": o.number, "status": o.status, "source": o.source,
        "currency": o.currency, "subtotal": o.subtotal, "vat": o.vat, "total": o.total,
    });
    events::emit(conn, workspace_id, events::ORDER_CREATED, payload).await?;
    Ok(())
}

fn cause<'a>(o: &'a OrderRow, reason: &'a str) -> Cause<'a> {
    Cause {
        reason: Some(reason),
        related: Some(("order", o.id)),
        ..Cause::default()
    }
}

/// Stock lines as wants (full quantities), with each want's line index.
fn wants(lines: &[LineRow], qty: impl Fn(&LineRow) -> Decimal) -> (Vec<Want>, Vec<usize>) {
    lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.tracked && qty(l) > Decimal::ZERO)
        .map(|(n, l)| {
            (
                Want {
                    product_id: l.product_id,
                    quantity: qty(l),
                },
                n,
            )
        })
        .unzip()
}

/// Hold the order's stock lines; 422 on the first short line.
pub async fn hold(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    o: &OrderRow,
    lines: &[LineRow],
) -> Result<(), AppError> {
    let (wants, index) = wants(lines, |l| l.quantity);
    match reserve::reserve(
        conn,
        workspace_id,
        o.warehouse_id,
        &wants,
        &cause(o, "order"),
    )
    .await?
    {
        Reserved::Done => Ok(()),
        Reserved::Short {
            index: i,
            available,
        } => Err(field(
            format!("lines.{}.quantity", index[i]),
            format!("Not enough stock: {} available.", available.normalize()),
        )),
    }
}

/// Give back the order's hold.
pub async fn unhold(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    o: &OrderRow,
    lines: &[LineRow],
) -> Result<(), AppError> {
    let (wants, _) = wants(lines, |l| l.quantity);
    reserve::release(
        conn,
        workspace_id,
        o.warehouse_id,
        &wants,
        &cause(o, "order"),
    )
    .await?;
    Ok(())
}

/// Why the API refuses `action` on `o` now, else Ok. Every action route runs it under the
/// order lock and `allowed_actions` lists the ones it passes, so the two can't disagree.
pub fn check(
    action: OrderAction,
    o: &OrderRow,
    lines: &[LineRow],
    paid: Paid,
) -> Result<(), AppError> {
    let need = |ok: bool, msg: &'static str| if ok { Ok(()) } else { Err(conflict(msg)) };
    let status = o.status.as_str();
    match action {
        OrderAction::Confirm => need(status == "draft", NOT_DRAFT),
        OrderAction::Pick => need(status == "open", NOT_OPEN),
        OrderAction::Complete => {
            need(status == "open", NOT_OPEN)?;
            let picked = lines.iter().all(|l| !l.tracked || l.picked == l.quantity);
            need(picked, NOT_PICKED)
        }
        OrderAction::Cancel => {
            let open = matches!(status, "draft" | "awaiting_payment" | "open");
            need(open, NOT_CANCELLABLE)?;
            need(lines.iter().all(|l| l.deducted.is_zero()), SHIPPED)?;
            need(o.paid_at.is_none() || paid.net <= 0, REFUND_REQUIRED)
        }
        OrderAction::Return => need(
            matches!(status, "completed" | "partially_returned"),
            NOT_RETURNABLE,
        ),
        OrderAction::Refund => need(paid.refundable > 0, NOTHING_TO_REFUND),
        OrderAction::Invoice => {
            let done = matches!(status, "completed" | "partially_returned" | "returned");
            need(status == "open" || done, NOT_INVOICEABLE)?;
            need(o.invoice_id.is_none(), INVOICED)?;
            match o.relation_id {
                Some(_) => Ok(()),
                None => Err(AppError::field("relation_id", NO_RELATION)),
            }
        }
    }
}

/// [`Paid`] of one order, read in `conn` (fresh under the order lock).
async fn paid_of(conn: &mut PgConnection, workspace_id: Uuid, id: Uuid) -> Result<Paid, AppError> {
    let mut m = paid_totals(conn, workspace_id, &[id]).await?;
    Ok(m.remove(&id).unwrap_or_default())
}

/// The order with its lines as a resource.
/// What a page of orders shows beyond its rows: payment method, lots per (order, product),
/// first image per (product, variant).
#[derive(Default)]
pub struct Extras {
    methods: HashMap<Uuid, String>,
    lots: HashMap<(Uuid, Uuid), Vec<OrderLineLot>>,
    images: HashMap<(Uuid, Option<Uuid>), Link>,
}

impl Extras {
    /// Loaded for `orders` and their `lines`: three statements per page.
    pub async fn load(
        state: &AppState,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        orders: &[Uuid],
        lines: &[LineRow],
    ) -> Result<Self, AppError> {
        let mut x = Self::default();
        if orders.is_empty() {
            return Ok(x);
        }
        x.methods = repo::payment_methods(&mut *conn, workspace_id, orders)
            .await?
            .into_iter()
            .collect();
        for l in repo::order_lots(&mut *conn, workspace_id, orders).await? {
            x.lots
                .entry((l.order_id, l.product_id))
                .or_default()
                .push(OrderLineLot {
                    id: l.lot_id,
                    code: l.code,
                    quantity: format!("{:.2}", l.quantity),
                });
        }
        let mut products: Vec<Uuid> = lines.iter().map(|l| l.product_id).collect();
        products.sort_unstable();
        products.dedup();
        let links =
            product_images::storefront_links_on(state, conn, workspace_id, &products).await?;
        x.images = links
            .into_iter()
            .filter_map(|(k, v)| v.into_iter().next().map(|l| (k, l)))
            .collect();
        Ok(x)
    }
}

pub fn resource(o: OrderRow, lines: Vec<LineRow>, paid: Paid, x: &Extras) -> OrderResource {
    let q = |d: Decimal| format!("{d:.2}");
    let units = q(lines.iter().map(|l| l.quantity).sum());
    let allowed_actions = OrderAction::ALL
        .into_iter()
        .filter(|a| check(*a, &o, &lines, paid).is_ok())
        .collect();
    OrderResource {
        allowed_actions,
        units,
        payment_method: x.methods.get(&o.id).cloned(),
        id: o.id,
        number: o.number,
        status: o.status,
        source: o.source,
        relation_id: o.relation_id,
        customer_name: o.customer_name,
        currency_id: o.currency_id,
        currency: o.currency,
        decimals: o.decimals,
        warehouse_id: o.warehouse_id,
        customer: o.customer,
        reference: o.reference,
        note: o.note,
        subtotal: o.subtotal,
        vat: o.vat,
        total: o.total,
        summary: o.summary,
        expires_at: o.expires_at,
        paid_at: o.paid_at,
        completed_at: o.completed_at,
        cancelled_at: o.cancelled_at,
        confirmed_at: o.confirmed_at,
        picked_at: o.picked_at,
        invoice_id: o.invoice_id,
        invoice_status: o.invoice_status.clone(),
        lines: lines
            .into_iter()
            .map(|l| OrderLineResource {
                id: l.id,
                product_id: l.product_id,
                product_variant_id: l.product_variant_id,
                title: l.title,
                quantity: q(l.quantity),
                unit_price: l.unit_price,
                vat_rate: l.vat_rate.normalize().to_string(),
                discount_percentage: l.discount_percentage.normalize().to_string(),
                line_excl: l.line_excl,
                line_vat: l.line_vat,
                tracked: l.tracked,
                picked: q(l.picked),
                deducted: q(l.deducted),
                returned: q(l.returned),
                lots: x
                    .lots
                    .get(&(o.id, l.product_id))
                    .map_or_else(Vec::new, |v| {
                        v.iter()
                            .map(|t| OrderLineLot {
                                id: t.id,
                                code: t.code.clone(),
                                quantity: t.quantity.clone(),
                            })
                            .collect()
                    }),
                image: l
                    .product_variant_id
                    .and_then(|v| x.images.get(&(l.product_id, Some(v))))
                    .or_else(|| x.images.get(&(l.product_id, None)))
                    .cloned(),
            })
            .collect(),
        created_at: o.created_at,
        updated_at: o.updated_at,
    }
}

/// The order as `{data: ...}`, read in `conn`.
pub async fn data(
    state: &AppState,
    conn: &mut PgConnection,
    workspace_id: Uuid,
    id: Uuid,
) -> Result<Value, AppError> {
    let o = repo::find(&mut *conn, workspace_id, id)
        .await?
        .ok_or(AppError::NotFound)?;
    let lines = repo::lines(&mut *conn, workspace_id, &[id]).await?;
    let paid = paid_of(conn, workspace_id, id).await?;
    let x = Extras::load(state, conn, workspace_id, &[id], &lines).await?;
    serde_json::to_value(json!({ "data": resource(o, lines, paid, &x) }))
        .map_err(|e| AppError::Internal(e.to_string()))
}

fn ok_json(body: &Value) -> Answer {
    Answer {
        status: 200,
        body: body.to_string().into_bytes(),
    }
}

fn parse(id: &str) -> Result<Uuid, AppError> {
    Uuid::parse_str(id).map_err(|_| AppError::NotFound)
}

/// New office draft; 201 `{data: {order_id, number}}`.
pub async fn create(
    state: &AppState,
    workspace_id: Uuid,
    user_id: Uuid,
    input: OrderInput,
    key: Option<Key>,
) -> Result<Answer, AppError> {
    let mut tx = state.db.begin().await?;
    if let Some(a) =
        idempotency::replay(&mut tx, workspace_id, Actor::User(user_id), key.as_ref()).await?
    {
        return Ok(a);
    }
    let (currency_id, dp) = currency(&mut tx, workspace_id, input.currency_id).await?;
    let warehouse_id = warehouse(&mut tx, workspace_id, input.warehouse_id).await?;
    relation(&mut tx, workspace_id, input.relation_id).await?;
    let facts = sale_tax::Facts {
        relation: input.relation_id,
        ..sale_tax::Facts::default()
    };
    let p = price(
        &mut tx,
        workspace_id,
        currency_id,
        dp,
        &input.lines,
        false,
        facts,
    )
    .await?;
    if preconditions::expects("order") {
        let facts = review_priced(&mut tx, workspace_id, currency_id, dp, warehouse_id, &p).await?;
        preconditions::check_priced(workspace_id, "order", &facts)?;
    }
    let number = number(&mut tx, workspace_id).await?;
    let id = repo::insert(
        &mut tx,
        workspace_id,
        &repo::NewOrder {
            number: &number,
            status: "draft",
            source: "office",
            relation_id: input.relation_id,
            currency_id,
            warehouse_id,
            customer: None,
            reference: input.reference.as_deref(),
            note: input.note.as_deref(),
            expires_at: None,
            created_by: Some(user_id),
            app_key_id: None,
        },
    )
    .await?;
    repo::write_lines(
        &mut tx,
        workspace_id,
        id,
        &p.lines,
        (p.subtotal, p.vat, p.total),
        &p.summary,
    )
    .await?;
    created_event(&mut tx, workspace_id, id, trail::Actor::User(user_id), None).await?;
    let answer = Answer::created(&json!({ "data": OrderCreated { order_id: id, number } }));
    idempotency::finish(&mut tx, workspace_id, key.as_ref(), &answer).await?;
    tx.commit().await?;
    Ok(answer)
}

/// One order with lines.
pub async fn get(
    state: &AppState,
    workspace_id: Uuid,
    id: &str,
) -> Result<OrderResource, AppError> {
    let id = parse(id)?;
    let o = repo::find(&state.db, workspace_id, id)
        .await?
        .ok_or(AppError::NotFound)?;
    let lines = repo::lines(&state.db, workspace_id, &[id]).await?;
    let paid = paid_totals(&state.db, workspace_id, &[id]).await?;
    let mut conn = state.db.acquire().await?;
    let x = Extras::load(state, &mut conn, workspace_id, &[id], &lines).await?;
    Ok(resource(
        o,
        lines,
        paid.get(&id).copied().unwrap_or_default(),
        &x,
    ))
}

/// A page of orders with their lines; total matches.
pub async fn list(
    state: &AppState,
    workspace_id: Uuid,
    f: &repo::ListFilter<'_>,
    limit: i64,
    offset: i64,
) -> Result<(Vec<OrderResource>, i64), AppError> {
    let (rows, mut total) = repo::list(&state.db, workspace_id, f, limit, offset).await?;
    if rows.is_empty() && offset > 0 {
        total = repo::count(&state.db, workspace_id, f).await?;
    }
    let ids: Vec<Uuid> = rows.iter().map(|o| o.id).collect();
    let all = repo::lines(&state.db, workspace_id, &ids).await?;
    let mut conn = state.db.acquire().await?;
    let x = Extras::load(state, &mut conn, workspace_id, &ids, &all).await?;
    let mut by_order: HashMap<Uuid, Vec<LineRow>> = HashMap::new();
    for l in all {
        by_order.entry(l.order_id).or_default().push(l);
    }
    let paid = paid_totals(&state.db, workspace_id, &ids).await?;
    let data = rows
        .into_iter()
        .map(|o| {
            let lines = by_order.remove(&o.id).unwrap_or_default();
            let p = paid.get(&o.id).copied().unwrap_or_default();
            resource(o, lines, p, &x)
        })
        .collect();
    Ok((data, total))
}

/// The trail's `kind` by the office user `user_id`.
async fn log(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    order_id: Uuid,
    kind: &str,
    user_id: Uuid,
) -> Result<(), AppError> {
    let actor = trail::Actor::User(user_id);
    Ok(trail::log(conn, workspace_id, order_id, kind, actor, None, None).await?)
}

/// A state change under the order lock: replay, lock, `step`, answer the order.
async fn transition<F>(
    state: &AppState,
    workspace_id: Uuid,
    user_id: Uuid,
    id: &str,
    key: Option<Key>,
    step: F,
) -> Result<Answer, AppError>
where
    F: AsyncFnOnce(&mut PgConnection, OrderRow, Vec<LineRow>) -> Result<(), AppError>,
{
    let id = parse(id)?;
    let mut tx = state.db.begin().await?;
    if let Some(a) =
        idempotency::replay(&mut tx, workspace_id, Actor::User(user_id), key.as_ref()).await?
    {
        return Ok(a);
    }
    let o = repo::lock(&mut tx, workspace_id, id)
        .await?
        .ok_or(AppError::NotFound)?;
    let lines = repo::lines(&mut *tx, workspace_id, &[id]).await?;
    if preconditions::expects("order") {
        let facts = review_locked(&mut tx, workspace_id, &o, &lines).await?;
        preconditions::check_locked(workspace_id, "order", &facts)?;
    }
    step(&mut tx, o, lines).await?;
    let answer = ok_json(&data(state, &mut tx, workspace_id, id).await?);
    idempotency::finish(&mut tx, workspace_id, key.as_ref(), &answer).await?;
    tx.commit().await?;
    Ok(answer)
}

/// PATCH: header any time before an invoice exists; lines and warehouse on drafts only.
pub async fn update(
    state: &AppState,
    workspace_id: Uuid,
    user_id: Uuid,
    id: &str,
    patch: OrderPatch,
    key: Option<Key>,
) -> Result<Answer, AppError> {
    transition(state, workspace_id, user_id, id, key, async |conn, o, _| {
        let draft = o.status == "draft";
        if !draft && (patch.lines.is_some() || patch.warehouse_id.is_some()) {
            return Err(conflict(NOT_DRAFT));
        }
        let relation_id = patch.relation_id.unwrap_or(o.relation_id);
        relation(conn, workspace_id, relation_id).await?;
        let warehouse_id = match patch.warehouse_id {
            Some(w) => warehouse(conn, workspace_id, Some(w)).await?,
            None => o.warehouse_id,
        };
        let reference = patch.reference.unwrap_or(o.reference.clone());
        let note = patch.note.unwrap_or(o.note.clone());
        repo::update_header(
            conn,
            workspace_id,
            o.id,
            relation_id,
            warehouse_id,
            reference.as_deref(),
            note.as_deref(),
        )
        .await?;
        if let Some(lines) = patch.lines {
            let dp = u32::try_from(o.decimals).unwrap_or(2);
            let facts = sale_tax::Facts {
                relation: o.relation_id,
                ..sale_tax::Facts::default()
            };
            let p = price(conn, workspace_id, o.currency_id, dp, &lines, false, facts).await?;
            if preconditions::expects("order") {
                let facts =
                    review_priced(conn, workspace_id, o.currency_id, dp, warehouse_id, &p).await?;
                preconditions::check_priced(workspace_id, "order", &facts)?;
            }
            repo::write_lines(
                conn,
                workspace_id,
                o.id,
                &p.lines,
                (p.subtotal, p.vat, p.total),
                &p.summary,
            )
            .await?;
        }
        Ok(())
    })
    .await
}

/// draft → open: reserve every stock line.
pub async fn confirm(
    state: &AppState,
    workspace_id: Uuid,
    user_id: Uuid,
    id: &str,
    key: Option<Key>,
) -> Result<Answer, AppError> {
    transition(
        state,
        workspace_id,
        user_id,
        id,
        key,
        async |conn, o, lines| {
            check(OrderAction::Confirm, &o, &lines, Paid::default())?;
            hold(conn, workspace_id, &o, &lines).await?;
            repo::set_status(conn, workspace_id, o.id, "open").await?;
            log(conn, workspace_id, o.id, "confirmed", user_id).await
        },
    )
    .await
}

/// Record picked totals on an open order's lines.
pub async fn pick(
    state: &AppState,
    workspace_id: Uuid,
    user_id: Uuid,
    id: &str,
    input: LinesQuantity,
    key: Option<Key>,
) -> Result<Answer, AppError> {
    transition(
        state,
        workspace_id,
        user_id,
        id,
        key,
        async |conn, o, lines| {
            check(OrderAction::Pick, &o, &lines, Paid::default())?;
            let mut rows = Vec::new();
            for (n, (line_id, q)) in input.lines.iter().enumerate() {
                let Some(l) = lines.iter().find(|l| l.id == *line_id) else {
                    return Err(field(
                        format!("lines.{n}.line_id"),
                        "The selected line is invalid.",
                    ));
                };
                if *q > l.quantity {
                    return Err(field(
                        format!("lines.{n}.quantity"),
                        "The quantity must not be greater than the line's quantity.",
                    ));
                }
                rows.push((l.id, *q, l.deducted, l.returned));
            }
            repo::set_line_quantities(conn, workspace_id, &rows).await?;
            // Stock lines only, the ones `complete` needs picked.
            let full = lines.iter().filter(|l| l.tracked).all(|l| {
                let now = rows
                    .iter()
                    .rev()
                    .find(|r| r.0 == l.id)
                    .map_or(l.picked, |r| r.1);
                now == l.quantity
            });
            if full {
                repo::stamp_picked(conn, workspace_id, o.id).await?;
            }
            log(conn, workspace_id, o.id, "picked", user_id).await
        },
    )
    .await
}

/// open → completed: take every stock line's hold off the shelf. In an active book the rest
/// ships as one posted shipment (stock, delivered quantity and sale recognition).
pub async fn complete(
    state: &AppState,
    workspace_id: Uuid,
    user_id: Uuid,
    id: &str,
    key: Option<Key>,
) -> Result<Answer, AppError> {
    transition(
        state,
        workspace_id,
        user_id,
        id,
        key,
        async |conn, o, lines| {
            check(OrderAction::Complete, &o, &lines, Paid::default())?;
            if shipments::repo::has_draft(&mut *conn, workspace_id, o.id).await? {
                return Err(conflict(DRAFT_SHIPMENT));
            }
            // What posted shipments didn't take yet (all of it without shipments).
            let rest: Vec<(Uuid, Decimal)> = lines
                .iter()
                .filter(|l| l.quantity > l.deducted)
                .map(|l| (l.id, l.quantity - l.deducted))
                .collect();
            if stock::value::active(conn, workspace_id).await? {
                if !rest.is_empty() {
                    let input = shipments::dto::ShipmentInput {
                        lines: rest,
                        note: None,
                    };
                    let both = (&o, lines.as_slice());
                    let sid = shipments::service::create_locked(
                        conn,
                        workspace_id,
                        both,
                        &input,
                        user_id,
                    )
                    .await?;
                    let date = shipments::repo::book_today(&mut *conn, workspace_id).await?;
                    shipments::service::post_locked(conn, workspace_id, both, sid, (date, user_id))
                        .await?;
                }
            } else {
                let (wants, _) = wants(&lines, |l| l.quantity - l.deducted);
                let reason = format!("order {}", o.number);
                reserve::commit(
                    conn,
                    workspace_id,
                    o.warehouse_id,
                    &wants,
                    &cause(&o, &reason),
                )
                .await?;
            }
            let rows: Vec<_> = lines
                .iter()
                .map(|l| (l.id, l.picked, l.quantity, l.returned))
                .collect();
            repo::set_line_quantities(conn, workspace_id, &rows).await?;
            farm_supply::sale::on_sale(conn, workspace_id, o.id, &o.number).await?;
            repo::set_status(conn, workspace_id, o.id, "completed").await?;
            log(conn, workspace_id, o.id, "completed", user_id).await
        },
    )
    .await
}

/// draft, awaiting_payment or open → cancelled, giving the hold back. A paid order needs a
/// refund first (409 `refund_required`).
pub async fn cancel(
    state: &AppState,
    workspace_id: Uuid,
    user_id: Uuid,
    id: &str,
    key: Option<Key>,
) -> Result<Answer, AppError> {
    transition(
        state,
        workspace_id,
        user_id,
        id,
        key,
        async |conn, o, lines| {
            cancel_locked(conn, workspace_id, &o, &lines).await?;
            log(conn, workspace_id, o.id, "cancelled", user_id).await
        },
    )
    .await
}

/// Cancel an order the caller holds locked.
pub async fn cancel_locked(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    o: &OrderRow,
    lines: &[LineRow],
) -> Result<(), AppError> {
    let paid = paid_of(conn, workspace_id, o.id).await?;
    check(OrderAction::Cancel, o, lines, paid)?;
    if o.status != "draft" {
        unhold(conn, workspace_id, o, lines).await?;
    }
    repo::set_status(conn, workspace_id, o.id, "cancelled").await?;
    Ok(())
}

/// Delete a draft.
pub async fn delete(
    state: &AppState,
    workspace_id: Uuid,
    user_id: Uuid,
    id: &str,
    key: Option<Key>,
) -> Result<Answer, AppError> {
    let id = parse(id)?;
    let mut tx = state.db.begin().await?;
    if let Some(a) =
        idempotency::replay(&mut tx, workspace_id, Actor::User(user_id), key.as_ref()).await?
    {
        return Ok(a);
    }
    let o = repo::lock(&mut tx, workspace_id, id)
        .await?
        .ok_or(AppError::NotFound)?;
    if preconditions::expects("order") {
        let lines = repo::lines(&mut *tx, workspace_id, &[id]).await?;
        let facts = review_locked(&mut tx, workspace_id, &o, &lines).await?;
        preconditions::check_locked(workspace_id, "order", &facts)?;
    }
    if o.status != "draft" {
        return Err(conflict(NOT_DRAFT));
    }
    repo::delete(&mut tx, workspace_id, id).await?;
    let answer = Answer::ok();
    idempotency::finish(&mut tx, workspace_id, key.as_ref(), &answer).await?;
    tx.commit().await?;
    Ok(answer)
}

/// Take back returned quantities of a completed order (`lines[].quantity` = returned now),
/// optionally putting them back on stock; partially_returned until every line is back.
pub async fn returns(
    state: &AppState,
    workspace_id: Uuid,
    user_id: Uuid,
    id: &str,
    input: LinesQuantity,
    key: Option<Key>,
) -> Result<Answer, AppError> {
    {
        let oid = parse(id)?;
        let mut tx = state.db.begin().await?;
        if stock::value::active(&mut tx, workspace_id).await? {
            return active_returns(state, tx, (workspace_id, user_id), oid, input, key).await;
        }
    }
    transition(
        state,
        workspace_id,
        user_id,
        id,
        key,
        async |conn, o, mut lines| {
            check(OrderAction::Return, &o, &lines, Paid::default())?;
            let returned = |lines: &[LineRow]| {
                let mut m = std::collections::BTreeMap::new();
                for l in lines.iter().filter(|l| l.tracked && !l.returned.is_zero()) {
                    *m.entry(l.product_id).or_insert(Decimal::ZERO) += l.returned;
                }
                m
            };
            let before = returned(&lines);
            let mut back = Vec::new();
            for (n, (line_id, q)) in input.lines.iter().enumerate() {
                let Some(l) = lines.iter_mut().find(|l| l.id == *line_id) else {
                    return Err(field(
                        format!("lines.{n}.line_id"),
                        "The selected line is invalid.",
                    ));
                };
                if q.is_zero() || l.returned + *q > l.deducted {
                    return Err(field(
                        format!("lines.{n}.quantity"),
                        format!(
                            "Return more than 0 and at most {} of this line.",
                            (l.deducted - l.returned).normalize()
                        ),
                    ));
                }
                l.returned += *q;
                if l.tracked {
                    back.push(Want {
                        product_id: l.product_id,
                        quantity: *q,
                    });
                }
            }
            if input.restock && !back.is_empty() {
                let reason = format!("return order {}", o.number);
                // Back into the lots they left (the farmers' debits use the same spread).
                let after = returned(&lines);
                let plan =
                    farm_supply::sale::restock_plan(conn, workspace_id, o.id, &before, &after)
                        .await?;
                reserve::restock_lots(
                    conn,
                    workspace_id,
                    o.warehouse_id,
                    &plan,
                    &cause(&o, &reason),
                )
                .await?;
            }
            let rows: Vec<_> = lines
                .iter()
                .map(|l| (l.id, l.picked, l.deducted, l.returned))
                .collect();
            repo::set_line_quantities(conn, workspace_id, &rows).await?;
            farm_supply::sale::on_return(conn, workspace_id, o.id, &o.number, &returned(&lines))
                .await?;
            let all = lines.iter().all(|l| l.returned == l.quantity);
            let status = if all {
                "returned"
            } else {
                "partially_returned"
            };
            repo::set_status(conn, workspace_id, o.id, status).await?;
            log(conn, workspace_id, o.id, "returned", user_id).await
        },
    )
    .await
}

/// Returns in an active book (masterplan §12 "Existing order-return"): permanent replay, then
/// the same checks and projections as before, with each return a posted canonical credit (and
/// restock at the original booked cost). An order sold before activation (no recognition)
/// comes back physically only, valued at its reviewed legacy return cost.
async fn active_returns(
    state: &AppState,
    mut tx: sqlx::Transaction<'static, sqlx::Postgres>,
    (workspace_id, user_id): (Uuid, Uuid),
    id: Uuid,
    input: LinesQuantity,
    key: Option<Key>,
) -> Result<Answer, AppError> {
    let (replay, done) = stock::value::replay(
        &mut tx,
        workspace_id,
        "orders_returns",
        user_id,
        key.as_ref(),
    )
    .await?;
    if let Some(a) = done {
        return Ok(a);
    }
    let o = repo::lock(&mut tx, workspace_id, id)
        .await?
        .ok_or(AppError::NotFound)?;
    if preconditions::expects("order") {
        let lines = repo::lines(&mut *tx, workspace_id, &[id]).await?;
        let facts = review_locked(&mut tx, workspace_id, &o, &lines).await?;
        preconditions::check_locked(workspace_id, "order", &facts)?;
    }
    let reason = format!("return order {}", o.number);
    return_locked(&mut tx, (workspace_id, user_id), &o, &input, &reason).await?;
    let answer = ok_json(&data(state, &mut tx, workspace_id, id).await?);
    replay
        .finish(&mut tx, workspace_id, key.as_ref(), &answer)
        .await?;
    tx.commit().await?;
    Ok(answer)
}

/// Return `input` of the locked order `o` in an active book: line checks, one posted
/// canonical credit (and restock) per recognition, order projections. The credits' ids;
/// empty when the order was sold before activation (returned physically only).
pub(crate) async fn return_locked(
    tx: &mut PgConnection,
    (workspace_id, user_id): (Uuid, Uuid),
    o: &OrderRow,
    input: &LinesQuantity,
    reason: &str,
) -> Result<Vec<Uuid>, AppError> {
    let id = o.id;
    let mut lines = repo::lines(&mut *tx, workspace_id, &[id]).await?;
    check(OrderAction::Return, o, &lines, Paid::default())?;
    let returned = |lines: &[LineRow]| {
        let mut m = std::collections::BTreeMap::new();
        for l in lines.iter().filter(|l| l.tracked && !l.returned.is_zero()) {
            *m.entry(l.product_id).or_insert(Decimal::ZERO) += l.returned;
        }
        m
    };
    let before = returned(&lines);
    let mut wanted = Vec::new();
    for (n, (line_id, q)) in input.lines.iter().enumerate() {
        let Some(l) = lines.iter_mut().find(|l| l.id == *line_id) else {
            return Err(field(
                format!("lines.{n}.line_id"),
                "The selected line is invalid.",
            ));
        };
        if q.is_zero() || l.returned + *q > l.deducted {
            return Err(field(
                format!("lines.{n}.quantity"),
                format!(
                    "Return more than 0 and at most {} of this line.",
                    (l.deducted - l.returned).normalize()
                ),
            ));
        }
        l.returned += *q;
        wanted.push((l.id, *q, l.tracked));
    }
    let credits = sales_returns::legacy::order_returns(
        &mut *tx,
        workspace_id,
        o,
        (&wanted, input.restock, reason),
        user_id,
    )
    .await?;
    if credits.is_empty() && input.restock {
        let after = returned(&lines);
        let plan =
            farm_supply::sale::restock_plan(&mut *tx, workspace_id, o.id, &before, &after).await?;
        for back in plan {
            // shortcut: a product on two lines takes the first line's reviewed cost.
            let line = wanted
                .iter()
                .find(|w| {
                    lines
                        .iter()
                        .any(|l| l.id == w.0 && l.product_id == back.product_id)
                })
                .map(|w| w.0);
            let legacy = match line {
                Some(l) => {
                    sales_returns::legacy::legacy_cost_for(&mut *tx, workspace_id, l, back.quantity)
                        .await?
                }
                None => None,
            };
            let cause = Cause {
                value: legacy.map_or(Valued::Infer, |l| Valued::SaleReturn {
                    sale: ("order", o.id),
                    legacy: Some(l),
                }),
                ..cause(o, reason)
            };
            reserve::restock_lots(&mut *tx, workspace_id, o.warehouse_id, &[back], &cause).await?;
        }
    }
    let rows: Vec<_> = lines
        .iter()
        .map(|l| (l.id, l.picked, l.deducted, l.returned))
        .collect();
    repo::set_line_quantities(&mut *tx, workspace_id, &rows).await?;
    farm_supply::sale::on_return(&mut *tx, workspace_id, o.id, &o.number, &returned(&lines))
        .await?;
    let status = if lines.iter().all(|l| l.returned == l.quantity) {
        "returned"
    } else {
        "partially_returned"
    };
    repo::set_status(&mut *tx, workspace_id, o.id, status).await?;
    log(&mut *tx, workspace_id, o.id, "returned", user_id).await?;
    Ok(credits)
}

/// Book what the customer paid online (paid − refunded) on the order's new invoice, so its
/// balance is right. A draft keeps its status until it is sent.
async fn book_paid(
    state: &AppState,
    conn: &mut PgConnection,
    workspace_id: Uuid,
    user_id: Uuid,
    o: &OrderRow,
    invoice_id: Uuid,
) -> Result<(), AppError> {
    let environment = state
        .payments
        .globadyme_environment()
        .map(|realm| realm.as_str());
    let foreign: bool = sqlx::query_scalar(
        "SELECT EXISTS(
            SELECT 1 FROM order_payments p
            LEFT JOIN order_payments parent
                ON parent.workspace_id=p.workspace_id AND parent.id=p.parent_id
            WHERE p.workspace_id=$1 AND p.order_id=$2
              AND ((p.kind='payment' AND p.status='paid')
                OR (p.kind='refund' AND p.status='refunded'))
              AND (
                (p.provider='globadyme' AND p.environment IS DISTINCT FROM $3)
                OR (p.kind='refund' AND (p.provider='globadyme' OR parent.provider='globadyme')
                    AND (parent.id IS NULL
                        OR parent.kind<>'payment' OR parent.status<>'paid'
                        OR parent.order_id IS DISTINCT FROM p.order_id
                        OR parent.provider IS DISTINCT FROM p.provider
                        OR parent.environment IS DISTINCT FROM $3
                        OR parent.environment IS DISTINCT FROM p.environment
                        OR parent.merchant_id IS DISTINCT FROM p.merchant_id
                        OR parent.account_revision IS DISTINCT FROM p.account_revision
                        OR parent.currency IS DISTINCT FROM p.currency
                        OR parent.decimals IS DISTINCT FROM p.decimals))
              )
        )",
    )
    .bind(workspace_id)
    .bind(o.id)
    .bind(environment)
    .fetch_one(&mut *conn)
    .await?;
    if foreign {
        return Err(AppError::Unavailable(
            crate::modules::gateway::accounts::REALM_MISMATCH,
        ));
    }
    let (net, paid) = super::payments::net_paid(conn, workspace_id, o.id).await?;
    let Some((provider, provider_id)) = paid.filter(|_| net > 0) else {
        return Ok(());
    };
    let (receipt_id, provider_id, actor) = if provider == "globadyme" {
        let sources:Vec<(Uuid,Option<String>)>=sqlx::query_as("SELECT id,captured_transaction_id FROM order_payments WHERE workspace_id=$1 AND order_id=$2 AND kind='payment' AND status='paid' AND provider='globadyme' AND NOT attention ORDER BY id")
            .bind(workspace_id).bind(o.id).fetch_all(&mut *conn).await?;
        if sources.len() != 1 || sources[0].1.is_none() {
            return Err(AppError::Conflict(
                "Payment requires reconciliation before invoicing.",
            ));
        }
        (sources[0].0, sources[0].1.clone(), None)
    } else {
        (Uuid::now_v7(), provider_id, Some(user_id))
    };
    let description = format!("Paid online for order {}", o.number);
    let row = invoice_payments::repo::NewPayment {
        id: receipt_id,
        invoice_id,
        user_id: actor,
        date: o.paid_at.unwrap_or_else(chrono::Utc::now).date_naive(),
        amount: net,
        description: Some(&description),
        payment_method: "provider",
        provider: Some(&provider),
        provider_id: provider_id.as_deref(),
        meta: None,
        settle_twin_id: None,
    };
    invoice_payments::repo::insert(conn, workspace_id, &[row]).await?;
    // Active books: paid comes from canonical settlement only (deposits are applied there).
    let (paid, _) =
        invoice_payments::service::paid_and_cash(conn, workspace_id, invoice_id).await?;
    invoice_payments::repo::set_balance(conn, workspace_id, invoice_id, paid, None).await?;
    Ok(())
}

/// Build conversion input once for native insertion and material review. A legacy book bills
/// the web shipping fee as one product-less row per VAT rate, so the invoice matches the order.
// shortcut: active books bill from recognised shipments, without the fee; add it there (A3 follow-up).
async fn invoice_input(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    o: &OrderRow,
    lines: &[LineRow],
) -> Result<InvoiceInput, AppError> {
    let Some(relation_id) = o.relation_id else {
        return Err(AppError::field("relation_id", NO_RELATION));
    };
    let dp = u32::try_from(o.decimals).unwrap_or(2);
    let mut items = lines
        .iter()
        .enumerate()
        .map(|(n, l)| ItemRow {
            index: n,
            kind: RowKind::New(ItemFields {
                title: l.title.clone(),
                description: None,
                quantity: l.quantity,
                price: Some(Decimal::new(l.unit_price, dp)),
                vat: l.vat_rate,
                discount: Some(l.discount_percentage),
                purchase_price: None,
                position: i32::try_from(n + 1).ok(),
                product_id: Some(Some(l.product_id)),
                product_variant_id: Some(l.product_variant_id),
                mutate_from_warehouse_id: Some(None),
            }),
        })
        .collect::<Vec<_>>();
    if !stock::value::active(&mut *conn, workspace_id).await? {
        let shipping = repo::shipping_per_rate(conn, workspace_id, o.id).await?;
        let name = if shipping.is_empty() {
            String::new()
        } else {
            repo::order_shipping(&mut *conn, workspace_id, o.id)
                .await?
                .map_or_else(
                    || "Shipping".to_owned(),
                    |s| format!("Shipping: {}", s.name),
                )
        };
        for (rate, net) in shipping {
            let n = items.len();
            items.push(ItemRow {
                index: n,
                kind: RowKind::New(ItemFields {
                    title: name.chars().take(255).collect(),
                    description: None,
                    quantity: Decimal::ONE,
                    price: Some(Decimal::new(net, dp)),
                    vat: rate,
                    discount: Some(Decimal::ZERO),
                    purchase_price: None,
                    position: i32::try_from(n + 1).ok(),
                    product_id: None,
                    product_variant_id: None,
                    mutate_from_warehouse_id: Some(None),
                }),
            });
        }
    }
    let input = InvoiceInput {
        relation_id: Some(relation_id),
        currency_id: Some(Some(o.currency_id)),
        addressed_contact_id: None,
        reference: Some(Some(
            o.reference.clone().unwrap_or_else(|| o.number.clone()),
        )),
        note: o.note.clone().map(Some),
        payment_method: None,
        is_credit: false,
        due_date: None,
        billing_address: None,
        customer_ref: None,
        meta: Some(Some(json!({ "order_id": o.id, "order_number": o.number }))),
        items,
    };
    Ok(input)
}

/// Resolve the invoice defaults conversion will consume under native share locks.
pub(crate) async fn review_invoice(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    order: &OrderRow,
    lines: &[LineRow],
) -> Result<Value, AppError> {
    let input = invoice_input(conn, workspace_id, order, lines).await?;
    invoices::service::review_create(conn, workspace_id, &input).await
}

/// Make a draft invoice of the order's lines (once). The invoice moves no stock: the order
/// already did.
pub async fn invoice(
    state: &AppState,
    workspace_id: Uuid,
    user_id: Uuid,
    id: &str,
    key: Option<Key>,
) -> Result<Answer, AppError> {
    transition(
        state,
        workspace_id,
        user_id,
        id,
        key,
        async |conn, o, lines| {
            check(OrderAction::Invoice, &o, &lines, Paid::default())?;
            let pending_gateway_refund:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM order_payments WHERE workspace_id=$1 AND order_id=$2 AND provider='globadyme' AND kind='refund' AND status IN ('creating','open','unknown'))")
                .bind(workspace_id).bind(o.id).fetch_one(&mut *conn).await?;
            if pending_gateway_refund{return Err(AppError::Conflict("Resolve pending gateway refunds before creating an invoice."));}
            // Active book: bill every recognised, unbilled sale of the order (none → 422).
            let invoice_id = if stock::value::active(conn, workspace_id).await? {
                let relation = o
                    .relation_id
                    .ok_or_else(|| AppError::field("relation_id", NO_RELATION))?;
                let ids = shipments::billing::unbilled(conn, workspace_id, o.id).await?;
                let reference = o.reference.clone().unwrap_or_else(|| o.number.clone());
                shipments::billing::draft(
                    conn,
                    workspace_id,
                    user_id,
                    (o.id, o.currency_id, &reference),
                    (relation, None),
                    &ids,
                )
                .await?
            } else {
                let input = invoice_input(conn, workspace_id, &o, &lines).await?;
                invoices::service::create_in(conn, workspace_id, user_id, input).await?
            };
            repo::set_invoice(conn, workspace_id, o.id, invoice_id).await?;
            book_paid(state, conn, workspace_id, user_id, &o, invoice_id).await?;
            log(conn, workspace_id, o.id, "invoiced", user_id).await
        },
    )
    .await
}

/// A page of the order's events, newest first; 404 for another workspace's order.
pub async fn events(
    state: &AppState,
    workspace_id: Uuid,
    id: &str,
    limit: i64,
    offset: i64,
) -> Result<(Vec<trail::EventRow>, i64), AppError> {
    let id = parse(id)?;
    repo::find(&state.db, workspace_id, id)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(trail::list(&state.db, workspace_id, id, limit, offset).await?)
}

/// Sales of the workspace in the range, per currency.
pub async fn sales_summary(
    state: &AppState,
    workspace_id: Uuid,
    r: SummaryRange,
) -> Result<SalesSummary, AppError> {
    let currencies =
        repo::sales_summary(&state.db, workspace_id, r.from, r.to, r.source.as_deref()).await?;
    Ok(SalesSummary {
        from: r.from,
        to: r.to,
        source: r.source,
        currencies,
    })
}
