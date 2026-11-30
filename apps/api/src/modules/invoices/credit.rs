//! Credit notes (Laravel CreditInvoice from an invoice): a draft credit note whose lines take
//! back what is left of the source's lines, at minus the quantity. Lock order: the source
//! invoice row first (credits of one invoice queue, so they can't take the same quantity
//! twice), then the new credit note. Stock and the number come when the credit note is sent.

use rust_decimal::Decimal;
use serde_json::Value;
use uuid::Uuid;

use crate::{
    AppState,
    error::AppError,
    http::json::human,
    modules::{
        invoices::{
            actions::{self, Facts, InvoiceAction},
            dto::{CreditInput, CreditLine},
            repo::{self, ItemRow, NewInvoice, NewLines},
            service::{Errors, parse, store_totals},
        },
        pricing::{self, engine},
        sales_returns::legacy,
        settings,
        stock::value,
    },
};

const NO_ITEMS: &str = "There are no items to credit.";
const CREDIT_NOTE: &str = "A credit note can not be credited.";
const NOT_IN_INVOICE: &str = "item does not belong to given domain";

/// A credit line to write: its source, quantity taken back and unit price/discount.
struct Taken<'a> {
    source: &'a ItemRow,
    quantity: Decimal,
    price: Decimal,
    discount: Decimal,
}

/// POST /invoices/{id}/credit: the new credit note's id.
pub async fn credit(
    state: &AppState,
    workspace_id: Uuid,
    user_id: Uuid,
    id: &str,
    input: &CreditInput,
) -> Result<Uuid, AppError> {
    let id = parse(id)?;
    let mut tx = state.db.begin().await?;
    let locked = repo::lock(&mut tx, workspace_id, id)
        .await?
        .ok_or(AppError::NotFound)?;
    super::approval::check(&mut tx, workspace_id, id, None).await?;
    if locked.is_credit {
        return Err(AppError::Unprocessable(CREDIT_NOTE.into()));
    }
    // Laravel allowed on-account drafts of the till too (F15); an unsent one moved no stock.
    let on_account = repo::relation_terms(&mut *tx, workspace_id, locked.relation_id)
        .await?
        .is_some_and(|t| t.allow_invoicing_on_account);
    if !actions::allows(InvoiceAction::Credit, &Facts::of(&locked, on_account)) {
        return Err(AppError::Unprocessable(format!(
            "This Invoice has the status {} and does not have the correct status to be credited.",
            locked.status
        )));
    }
    let source = repo::find(&mut *tx, workspace_id, id)
        .await?
        .ok_or(AppError::NotFound)?;
    let lines = repo::lines(&mut *tx, workspace_id, id).await?;
    let dp = match locked.dp {
        Some(dp) => u32::try_from(dp).unwrap_or(2),
        None => u32::try_from(
            repo::currency_decimals(&mut *tx, workspace_id, locked.currency_id).await?,
        )
        .unwrap_or(2),
    };
    let taken = credit_lines(&mut tx, &lines, input, dp).await?;
    if taken.is_empty() {
        return Err(AppError::Unprocessable(NO_ITEMS.into()));
    }
    let credit_settings =
        settings::service::section_or_default(&mut *tx, workspace_id, "credit").await?;
    let credit_id = repo::insert(
        &mut tx,
        workspace_id,
        &NewInvoice {
            relation_id: source.relation_id,
            currency_id: source.currency_id,
            is_credit: true,
            payment_method: "bank_transfer",
            reference: source.reference.as_deref(),
            note: credit_settings.get("default_note").and_then(Value::as_str),
            billing_address: None,
            addressed_contact: None,
            meta: None,
            created_by: user_id,
            previous_invoice_id: Some(id),
            customer_ref: source.customer_ref.as_ref(),
        },
    )
    .await?;
    let mut n = NewLines::default();
    for (i, t) in taken.iter().enumerate() {
        let l = t.source;
        n.product_id.push(l.product_id);
        n.product_variant_id.push(l.product_variant_id);
        n.warehouse_id.push(l.mutate_from_warehouse_id);
        n.title.push(l.title.clone());
        n.description.push(l.description.clone());
        n.quantity.push(-t.quantity);
        n.price.push(t.price);
        n.vat.push(l.vat);
        n.discount.push(t.discount);
        n.purchase_price.push(l.purchase_price);
        n.position.push(i32::try_from(i).unwrap_or(i32::MAX));
        n.parent_item_id.push(Some(l.id));
    }
    repo::insert_lines(&mut tx, workspace_id, credit_id, &n).await?;
    let ids: Vec<Uuid> = taken.iter().map(|t| t.source.id).collect();
    let quantities: Vec<Decimal> = taken.iter().map(|t| t.quantity).collect();
    repo::add_credited(&mut tx, workspace_id, id, &ids, &quantities).await?;
    store_totals(&mut tx, workspace_id, credit_id, source.currency_id).await?;
    // Active book: the draft aliases one canonical credit draft (capacity only); the source's
    // status stays (masterplan §12: a draft credit changes nothing posted).
    let active = value::active(&mut tx, workspace_id).await?;
    if active {
        let wanted: Vec<legacy::Taken> = taken
            .iter()
            .map(|t| {
                let sel = input.items.iter().find(|s| s.id == t.source.id);
                legacy::Taken {
                    index: sel.map_or(0, |s| s.index),
                    item: t.source.id,
                    quantity: t.quantity,
                    return_amount: sel
                        .filter(|_| !input.credit_all)
                        .and_then(|s| s.return_amount)
                        .filter(|r| !r.is_zero()),
                }
            })
            .collect();
        legacy::credit_note(&mut tx, workspace_id, (id, credit_id), &wanted, user_id).await?;
    }
    // Laravel cancelFullyCreditedUnpaidInvoice: an unpaid source with nothing left goes.
    if !active && matches!(locked.status.as_str(), "draft" | "pending") {
        let left = lines.iter().any(|l| {
            let now = taken
                .iter()
                .find(|t| t.source.id == l.id)
                .map_or(Decimal::ZERO, |t| t.quantity);
            l.quantity > Decimal::ZERO && l.quantity - l.credit_amount - now > Decimal::ZERO
        });
        if !left {
            repo::set_status(&mut tx, workspace_id, id, "cancelled").await?;
        }
    }
    tx.commit().await?;
    Ok(credit_id)
}

/// The lines Laravel's `formatItemsAndModifyTotal(fromInvoice)` credits, after the request
/// checks (run here, under the source lock, on the current amounts):
/// - `credit_all`: every line's remaining quantity at its price and discount.
/// - Else each selected line with `credit_amount` > 0: that quantity; with a `return_amount`
///   (incl. VAT, for that quantity) the unit price becomes return / (1 + VAT) / quantity and
///   the discount goes.
async fn credit_lines<'a>(
    conn: &mut sqlx::PgConnection,
    lines: &'a [ItemRow],
    input: &CreditInput,
    dp: u32,
) -> Result<Vec<Taken<'a>>, AppError> {
    // Caps of every selection with a refund, priced in one query.
    let capped: Vec<(Uuid, Decimal)> = input
        .items
        .iter()
        .filter_map(|sel| match (sel.return_amount, sel.credit_amount) {
            (Some(_), Some(q)) if q > Decimal::ZERO => Some((sel.id, q)),
            _ => None,
        })
        .collect();
    let caps = paid_for(conn, lines, &capped, dp).await?;
    let mut errors = Errors::default();
    for sel in &input.items {
        let field = |k: &str| format!("items.{}.{k}", sel.index);
        let Some(l) = lines.iter().find(|l| l.id == sel.id) else {
            errors.add(&field("id"), NOT_IN_INVOICE);
            continue;
        };
        let left = l.quantity - l.credit_amount;
        if sel.credit_amount.is_some_and(|q| q > left) {
            errors.add(
                &field("credit_amount"),
                format!(
                    "more items are being credited while the maximum amount is: {}",
                    left.normalize()
                ),
            );
            continue;
        }
        // Laravel's cap (`abs(...) < 0`) never fired; this one holds the refund to what the
        // credited quantity cost, priced as the invoice was.
        if let (Some(ret), Some(q)) = (sel.return_amount, sel.credit_amount)
            && q > Decimal::ZERO
        {
            let f = field("return_amount");
            let cap = capped
                .iter()
                .position(|&(i, cq)| i == sel.id && cq == q)
                .map(|n| caps[n])
                .ok_or_else(out_of_range)?;
            if ret < Decimal::ZERO {
                errors.add(&f, format!("The {} must be at least 0.", human(&f)));
            } else if ret > cap {
                errors.add(
                    &f,
                    format!("The {} may not be greater than {cap}.", human(&f)),
                );
            }
        }
    }
    errors.into_result()?;
    // Refund unit prices of every selection, in one query (`money_refund_unit`).
    let units = if input.credit_all {
        Vec::new()
    } else {
        let vat = |id| {
            lines
                .iter()
                .find(|l| l.id == id)
                .map_or(Decimal::ZERO, |l| l.vat)
        };
        let (rets, vats, qs): (Vec<_>, Vec<_>, Vec<_>) = input
            .items
            .iter()
            .map(|s| {
                (
                    s.return_amount.unwrap_or_default(),
                    vat(s.id),
                    s.credit_amount.unwrap_or_default(),
                )
            })
            .collect();
        repo::refund_units(&mut *conn, &rets, &vats, &qs).await?
    };
    let mut taken = Vec::new();
    for l in lines {
        let left = l.quantity - l.credit_amount;
        let (quantity, price, discount) = if input.credit_all {
            (left, l.price, l.discount_percentage)
        } else {
            // Laravel took the first selection of a line.
            let Some((n, quantity)) = input
                .items
                .iter()
                .enumerate()
                .find(|(_, s)| s.id == l.id)
                .and_then(|(n, s): (usize, &CreditLine)| {
                    s.credit_amount.map(|q| (n, (q, s.return_amount)))
                })
            else {
                continue;
            };
            match quantity {
                (q, Some(ret)) if !ret.is_zero() && q > Decimal::ZERO => (
                    q,
                    units.get(n).copied().flatten().ok_or_else(out_of_range)?,
                    Decimal::ZERO,
                ),
                (q, _) => (q, l.price, l.discount_percentage),
            }
        };
        if quantity > Decimal::ZERO && quantity <= left {
            taken.push(Taken {
                source: l,
                quantity,
                price,
                discount,
            });
        }
    }
    Ok(taken)
}

fn out_of_range() -> AppError {
    AppError::field("items", "The item totals are out of range.")
}

/// Incl. VAT total of each `(item, quantity)` of `lines` at `dp`, as the invoice priced it
/// (Postgres `price_lines`: gross, discount and the line's VAT each rounded, summed in SQL).
/// 422 out of range.
async fn paid_for(
    conn: &mut sqlx::PgConnection,
    lines: &[ItemRow],
    wanted: &[(Uuid, Decimal)],
    dp: u32,
) -> Result<Vec<Decimal>, AppError> {
    let priced: Vec<engine::Line> = wanted
        .iter()
        .map(|&(id, quantity)| {
            let l = lines.iter().find(|l| l.id == id);
            engine::Line {
                quantity,
                price: l.map_or(Decimal::ZERO, |l| l.price),
                vat: l.map_or(Decimal::ZERO, |l| l.vat),
                discount: l.map_or(Decimal::ZERO, |l| l.discount_percentage),
                purchase_price: None,
                set_child: false,
            }
        })
        .collect();
    pricing::repo::line_incl(&mut *conn, dp, &priced)
        .await?
        .into_iter()
        .map(|v| v.ok_or_else(out_of_range))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    fn d(s: &str) -> Decimal {
        Decimal::from_str(s).unwrap()
    }

    #[sqlx::test]
    async fn the_refund_cap_is_the_line_as_priced(pool: sqlx::PgPool) {
        let line = |id: u128, price: &str, discount: &str| ItemRow {
            id: Uuid::from_u128(id),
            product_id: None,
            product_variant_id: None,
            mutate_from_warehouse_id: None,
            title: String::new(),
            description: None,
            quantity: d("3"),
            price: d(price),
            vat: d("21"),
            discount_percentage: d(discount),
            purchase_price: Decimal::ZERO,
            position: 0,
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
            credit_amount: Decimal::ZERO,
            mutated_from_stock: Decimal::ZERO,
        };
        let lines = [line(1, "0.125", "0"), line(2, "10", "10")];
        let mut conn = pool.acquire().await.unwrap();
        let mut cap = async |id: u128, q: &str, dp: u32| {
            let wanted = [(Uuid::from_u128(id), d(q))];
            paid_for(&mut conn, &lines, &wanted, dp).await.unwrap()[0]
        };
        // 0.375 -> 0.38 excl, 0.08 VAT: the line shows 0.46 (a single rounding gave 0.45).
        assert_eq!(cap(1, "3", 2).await, d("0.46"));
        assert_eq!(cap(1, "3", 3).await, d("0.454"));
        assert_eq!(cap(2, "2", 2).await, d("21.78"));
    }

    #[sqlx::test]
    async fn a_refund_cap_past_decimal_range_is_422(pool: sqlx::PgPool) {
        // excl fits; excl + 100 % VAT does not.
        let big = d("50000000000000000000000000000");
        let line = ItemRow {
            id: Uuid::from_u128(1),
            product_id: None,
            product_variant_id: None,
            mutate_from_warehouse_id: None,
            title: String::new(),
            description: None,
            quantity: d("1"),
            price: big,
            vat: d("100"),
            discount_percentage: Decimal::ZERO,
            purchase_price: Decimal::ZERO,
            position: 0,
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
            credit_amount: Decimal::ZERO,
            mutated_from_stock: Decimal::ZERO,
        };
        let mut conn = pool.acquire().await.unwrap();
        let got = paid_for(&mut conn, &[line], &[(Uuid::from_u128(1), d("1"))], 0).await;
        assert!(got.is_err());
    }
}
