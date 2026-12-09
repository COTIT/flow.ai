//! Carrier label flow (docs/api/shipping.md): quote a draft shipment, buy the picked label
//! once (provider call outside any DB transaction), record it, post the shipment, void it.
//! Postage is never paid twice: a buy is never retried; after a timeout or refusal the
//! provider's shipment is read back and existing postage is recorded instead.

use std::collections::BTreeMap;

use axum::http::StatusCode;
use chrono::{NaiveDate, Utc};
use rust_decimal::Decimal;
use serde_json::{Value, json};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::{
    AppState,
    error::AppError,
    http::{json::Rules, workspace::WorkspaceAccess},
    idempotency::{self, Answer, Command},
    modules::{
        accounting::{
            dto::Action,
            service::{ok, stale},
        },
        files::service::{self as files, NewFile},
        orders::repo::{LineRow as OrderLine, OrderRow},
        purchasing::dto::CancelPayload,
        relations::{address::Address as Location, countries},
        settings,
        shipments::{
            dto::{ShipmentInput, ShipmentPostReview},
            label_repo::{self as repo, Config, NewLabel, Offered, QuoteRow},
            labels::{AddressCheck, ShipmentLabelPayload, ShippingQuote, ShippingRateResource},
            repo as shipments, service,
        },
        webhooks::events,
    },
    shipping::{
        Address, ApiKey, Customs, CustomsItem, Error, Label, LabelFormat, NewShipment, Parcel,
        Provider, ShipmentState, VoidStatus,
    },
};

const KEY_PATH: &str = "integrations.shipping.easypost.api_key";
const NO_PROVIDER: &str = "Carrier shipping isn't available on this server.";
const NO_KEY: &str = "Connect EasyPost in Settings → Shipping first.";
const NO_KEY_STORE: &str = "Shipping credentials need their original storage key.";
const DOWN: &str = "The carrier is unavailable. Try again shortly.";
const NO_POSTAGE: &str = "The carrier didn't answer and no postage was bought. You can buy again.";
const UNCONFIRMED: &str =
    "The carrier didn't answer. Buy again only after checking: postage may exist.";
const HAS_LABEL: &str = "This shipment already has a label.";
const BOUGHT_BEFORE: &str =
    "Postage was already bought for this shipment: buy the label to record it.";
const EXPIRED: &str = "These rates expired. Quote again.";
const QUOTE_AGAIN: &str = "The carrier no longer knows this quote. Quote again.";
const NO_ELIGIBLE: &str = "No rate keeps the delivery promise. Pick one.";

/// The quote request, validated.
pub struct QuoteInput {
    pub shipment_id: Option<Uuid>,
    pub lines: Option<ShipmentInput>,
    pub accounting_date: Option<NaiveDate>,
}

/// Provider failure → API error (refusals are readable 422s).
fn provider_err(e: Error) -> AppError {
    match e {
        Error::Refused(m) => AppError::Unprocessable(m),
        Error::NotFound => AppError::Conflict(QUOTE_AGAIN),
        Error::Unavailable { .. } => AppError::Unavailable(DOWN),
    }
}

/// The configured provider and the workspace's EasyPost key.
async fn carrier(state: &AppState, ws: Uuid) -> Result<(Provider, ApiKey), AppError> {
    let provider = state
        .shipping
        .clone()
        .ok_or(AppError::Unavailable(NO_PROVIDER))?;
    let row = settings::repo::credential(&state.db, ws, KEY_PATH)
        .await?
        .ok_or_else(|| AppError::Unprocessable(NO_KEY.into()))?;
    let key = state
        .credentials
        .as_ref()
        .ok_or(AppError::Unavailable(NO_KEY_STORE))?;
    if key.id() != row.0 {
        return Err(AppError::Unavailable(NO_KEY_STORE));
    }
    let plain = key.open(ws, KEY_PATH, &row.1)?;
    Ok((provider, ApiKey(plain.expose().to_owned())))
}

fn one(field: &str, msg: String) -> AppError {
    AppError::Validation(BTreeMap::from([(field.to_owned(), vec![msg])]))
}

fn text(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// Ship-from address from a warehouse location; None when incomplete.
fn from_address(location: Option<Value>, company: String) -> Option<Address> {
    postal(serde_json::from_value(location?).ok()?, Some(company), None)
}

/// Office ship-to from the order's relation; address attn/phone first, then the relation's.
fn relation_address(r: repo::RelationEnd) -> Option<Address> {
    let mut a = postal(serde_json::from_value(r.address).ok()?, r.company, r.email)?;
    a.name = a.name.or(r.name);
    a.phone = a.phone.or(r.phone);
    Some(a)
}

/// Provider address from a stored relations-model address; None when incomplete.
fn postal(l: Location, company: Option<String>, email: Option<String>) -> Option<Address> {
    let street1 = [&l.address, &l.house_number, &l.house_number_addition]
        .into_iter()
        .flatten()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let a = Address {
        name: l.attn.filter(|s| !s.trim().is_empty()),
        company,
        street1,
        street2: l.address2.filter(|s| !s.trim().is_empty()),
        city: l.city.unwrap_or_default(),
        state: l.state.filter(|s| !s.trim().is_empty()),
        zip: l.zipcode.unwrap_or_default(),
        country: l.country.unwrap_or_default().trim().to_ascii_uppercase(),
        phone: l.phone_number.filter(|s| !s.trim().is_empty()),
        email,
    };
    complete(a)
}

/// Customer address from the order snapshot (`shipping_address`: line1, line2, postal_code,
/// city, state, country); None when incomplete.
fn to_address(customer: Option<Value>) -> Option<Address> {
    let c = customer?;
    let s = c.get("shipping_address")?;
    complete(Address {
        name: text(&c, "name"),
        company: text(s, "company"),
        street1: text(s, "line1").unwrap_or_default(),
        street2: text(s, "line2"),
        city: text(s, "city").unwrap_or_default(),
        state: text(s, "state"),
        zip: text(s, "postal_code").unwrap_or_default(),
        country: text(s, "country").unwrap_or_default().to_ascii_uppercase(),
        phone: text(&c, "phone"),
        email: text(&c, "email"),
    })
}

fn complete(a: Address) -> Option<Address> {
    let filled = [&a.street1, &a.city, &a.zip, &a.country]
        .iter()
        .all(|s| !s.trim().is_empty());
    (filled && countries::find(&a.country).is_some()).then_some(a)
}

/// ISO code of a stored origin: a code or an English country name.
fn origin(raw: &str) -> Option<&'static str> {
    countries::find(raw).map(|c| c.code).or_else(|| {
        countries::ALL
            .iter()
            .find(|c| c.name.eq_ignore_ascii_case(raw.trim()))
            .map(|c| c.code)
    })
}

/// What the provider needs to rate shipment `id`.
struct Facts {
    from: Address,
    to: Address,
    parcel: Parcel,
    customs: Option<Customs>,
}

async fn facts(
    conn: &mut PgConnection,
    ws: Uuid,
    (order, id): (Uuid, Uuid),
    cfg: &Config,
    by: Uuid,
) -> Result<Facts, AppError> {
    let ends = repo::ends(&mut *conn, ws, order, cfg.ship_from)
        .await?
        .ok_or(AppError::NotFound)?;
    let from = from_address(ends.location, ends.company).ok_or_else(|| {
        one(
            "ship_from",
            "Add a full address to the ship-from warehouse (Settings → Shipping).".into(),
        )
    })?;
    // Web snapshot first; office orders ship to their relation.
    let to = match to_address(ends.customer) {
        Some(a) => Some(a),
        None => repo::relation_end(&mut *conn, ws, order)
            .await?
            .and_then(relation_address),
    };
    let to = to.ok_or_else(|| {
        one(
            "shipping_address",
            "This order has no complete shipping address.".into(),
        )
    })?;
    let lines = repo::parcel(&mut *conn, ws, id, cfg.box_kg).await?;
    let mut r = Rules::default();
    for (i, l) in lines.iter().enumerate() {
        r.check(
            &format!("lines.{i}"),
            l.weighed,
            format!("Add a weight to {} before buying a label.", l.title),
        );
    }
    r.into_result()?;
    let abroad = from.country != to.country;
    let mut items = Vec::new();
    if abroad {
        let mut r = Rules::default();
        for (i, l) in lines.iter().enumerate() {
            let field = format!("lines.{i}");
            let hs = l.hs_code.clone();
            let from = l.country_of_origin.as_deref().and_then(origin);
            r.check(
                &field,
                hs.is_some(),
                format!("Add an HS code to {} before shipping abroad.", l.title),
            );
            r.check(
                &field,
                from.is_some(),
                format!(
                    "Add a country of origin to {} before shipping abroad.",
                    l.title
                ),
            );
            if let (Some(hs), Some(from), Some(w)) = (hs, from, l.weight_oz.clone()) {
                items.push(CustomsItem {
                    description: l.title.clone(),
                    quantity: l.units,
                    value: l.value.clone(),
                    currency: l.currency.clone(),
                    weight_oz: w,
                    hs_tariff_number: hs,
                    origin_country: from.to_owned(),
                });
            }
        }
        r.into_result()?;
    }
    let weight_oz = lines
        .first()
        .and_then(|l| l.parcel_oz.clone())
        .ok_or_else(|| AppError::Unprocessable("This shipment has no lines.".into()))?;
    let customs = if abroad {
        Some(Customs {
            signer: repo::signer(&mut *conn, by).await?,
            items,
        })
    } else {
        None
    };
    Ok(Facts {
        from,
        to,
        parcel: Parcel {
            weight_oz,
            length_in: cfg.length_in.clone(),
            width_in: cfg.width_in.clone(),
            height_in: cfg.height_in.clone(),
        },
        customs,
    })
}

/// The draft to quote: the given one, a new one of `lines`, the order's open draft, or one
/// planned for everything not yet shipped.
async fn draft_for(
    conn: &mut PgConnection,
    ws: Uuid,
    (o, lines): (&OrderRow, &[OrderLine]),
    q: &QuoteInput,
    by: Uuid,
) -> Result<Uuid, AppError> {
    if let Some(id) = q.shipment_id {
        let (st, _) = shipments::lock(&mut *conn, ws, o.id, id)
            .await?
            .ok_or(AppError::NotFound)?;
        if st != "draft" {
            return Err(service::not_draft());
        }
        if repo::live(&mut *conn, ws, id).await?.is_some() {
            return Err(AppError::Conflict(HAS_LABEL));
        }
        return Ok(id);
    }
    if let Some(input) = &q.lines {
        return service::create_locked(conn, ws, (o, lines), input, by).await;
    }
    if o.status != "open" {
        return Err(AppError::Conflict(service::NOT_OPEN));
    }
    if let Some(id) = repo::open_draft(&mut *conn, ws, o.id).await? {
        return Ok(id);
    }
    let planned = shipments::planned(&mut *conn, ws, o.id, None).await?;
    let left: Vec<(Uuid, Decimal)> = lines
        .iter()
        .filter_map(|l| {
            let used = planned
                .iter()
                .find(|p| p.0 == l.id)
                .map_or(Decimal::ZERO, |p| p.1);
            let q = l.quantity - l.returned - used;
            (q > Decimal::ZERO).then_some((l.id, q))
        })
        .collect();
    if left.is_empty() {
        return Err(AppError::Unprocessable(
            "Nothing is left to ship on this order.".into(),
        ));
    }
    let input = ShipmentInput {
        lines: left,
        note: None,
    };
    service::create_locked(conn, ws, (o, lines), &input, by).await
}

/// POST /orders/{order}/shipping/quote.
pub async fn quote(
    state: &AppState,
    access: &WorkspaceAccess,
    order: Uuid,
    q: QuoteInput,
) -> Result<ShippingQuote, AppError> {
    let ws = access.workspace_id;
    let mut tx = state.db.begin().await?;
    // Unknown order (or another workspace's) is 404 before any key question.
    let (o, lines) = service::lock_order(&mut tx, ws, order).await?;
    let (provider, key) = carrier(state, ws).await?;
    let id = draft_for(&mut tx, ws, (&o, &lines), &q, access.user_id).await?;
    let cfg = repo::config(&mut *tx, ws).await?;
    let f = facts(&mut tx, ws, (order, id), &cfg, access.user_id).await?;
    let date = match q.accounting_date {
        Some(d) => d,
        None => shipments::book_today(&mut *tx, ws).await?,
    };
    let review = service::prepare(&mut tx, ws, &o, id, (date, "accounting_date")).await?;
    let earlier = repo::quoted_provider_shipment(&mut *tx, ws, id).await?;
    // The draft (when new) is kept even if the carrier fails below.
    tx.commit().await?;
    if let Some(prev) = earlier {
        match provider.shipment(&key, &prev).await {
            Ok(s) if s.label.is_some() => return Err(AppError::Conflict(BOUGHT_BEFORE)),
            Ok(_) | Err(Error::NotFound) => {}
            Err(e) => return Err(provider_err(e)),
        }
    }
    let reference = id.to_string();
    let quoted = provider
        .rates(
            &key,
            &NewShipment {
                workspace_id: ws,
                from: &f.from,
                to: &f.to,
                parcel: &f.parcel,
                customs: f.customs.as_ref(),
                reference: &reference,
                carrier_accounts: &[],
            },
        )
        .await
        .map_err(provider_err)?;
    let r = &quoted.rates;
    let offered = Offered {
        provider: provider.name(),
        provider_shipment_id: &quoted.shipment_id,
        ids: r.iter().map(|x| x.id.clone()).collect(),
        carriers: r.iter().map(|x| x.carrier.clone()).collect(),
        services: r.iter().map(|x| x.service.clone()).collect(),
        amounts: r.iter().map(|x| x.amount.clone()).collect(),
        currencies: r.iter().map(|x| x.currency.to_ascii_uppercase()).collect(),
        days: r.iter().map(|x| x.delivery_days).collect(),
    };
    let mut tx = state.db.begin().await?;
    repo::store_quote(&mut tx, ws, (order, id), &f.to.country, &offered).await?;
    let rows = repo::quotes(&mut *tx, ws, id).await?;
    let pick = repo::pick(&mut *tx, ws, (order, id), &cfg.rule).await?;
    tx.commit().await?;
    Ok(answer(
        id,
        rows,
        pick,
        quoted.address_ok,
        quoted.address_messages,
        review,
    ))
}

fn answer(
    id: Uuid,
    rows: Vec<QuoteRow>,
    pick: repo::Pick,
    ok: bool,
    messages: Vec<String>,
    review: ShipmentPostReview,
) -> ShippingQuote {
    let expires_at = rows.first().map_or_else(Utc::now, |r| r.expires_at);
    ShippingQuote {
        shipment_id: id,
        shipment_version: review.version,
        rates: rows
            .into_iter()
            .map(|r| ShippingRateResource {
                id: r.id,
                carrier: r.carrier,
                service: r.service,
                rate_minor: r.rate_minor,
                currency: r.currency,
                delivery_days: r.delivery_days,
                eligible: r.eligible,
            })
            .collect(),
        recommended_rate_id: pick.recommended,
        address: AddressCheck { ok, messages },
        charged_net: pick.charged_net,
        margin_minor: pick.margin_minor,
        expires_at,
        post_review: review,
    }
}

/// The reviewed post still matches `fingerprint` (draft, open order, same lines and date).
async fn check_review(
    conn: &mut PgConnection,
    ws: Uuid,
    o: &OrderRow,
    id: Uuid,
    (date, fingerprint): (NaiveDate, &str),
) -> Result<(), AppError> {
    let review = service::prepare(conn, ws, o, id, (date, "payload.accounting_date")).await?;
    if review.review_fingerprint != fingerprint {
        return Err(stale());
    }
    Ok(())
}

/// Buy once; on a refusal or no answer read the provider's shipment back and take postage
/// that exists. Never a second POST.
async fn purchase(p: &Provider, key: &ApiKey, q: &QuoteRow, idem: &str) -> Result<Label, AppError> {
    let read_back = || async { p.shipment(key, &q.provider_shipment_id).await };
    match p
        .buy(key, &q.provider_shipment_id, &q.provider_rate_id, idem)
        .await
    {
        Ok(label) => Ok(label),
        Err(Error::NotFound) => Err(AppError::Conflict(QUOTE_AGAIN)),
        Err(Error::Refused(m)) => match read_back().await {
            Ok(ShipmentState {
                label: Some(label), ..
            }) => Ok(label),
            _ => Err(AppError::Unprocessable(m)),
        },
        Err(Error::Unavailable { .. }) => match read_back().await {
            Ok(s) => s.label.ok_or_else(|| AppError::Reason {
                status: StatusCode::CONFLICT,
                code: "check_done_no_postage",
                message: NO_POSTAGE.into(),
            }),
            Err(_) => Err(AppError::Unavailable(UNCONFIRMED)),
        },
    }
}

/// Label files (PDF, ZPL) into the file store. A failure keeps the bought label without
/// that file. shortcut: no re-fetch route yet; add one when a missing file is reported.
async fn store_files(
    state: &AppState,
    (p, key): (&Provider, &ApiKey),
    (ws, by): (Uuid, Uuid),
    label: &Label,
) -> (Option<Uuid>, Option<Uuid>) {
    let mut ids = [None, None];
    for (slot, format) in [LabelFormat::Pdf, LabelFormat::Zpl].into_iter().enumerate() {
        let ext = format.as_str().to_ascii_lowercase();
        let name = format!("label-{}.{ext}", label.tracking_code);
        let stored = match p.label_file(key, &label.shipment_id, format).await {
            Ok(bytes) => {
                let f = NewFile {
                    document_name: &name,
                    description: Some("Shipping label"),
                    meta: None,
                    bytes,
                    expires_at: None,
                };
                files::create(state, ws, by, f)
                    .await
                    .map_err(|e| e.to_string())
            }
            Err(e) => Err(e.to_string()),
        };
        match stored {
            Ok(id) => ids[slot] = Some(id),
            Err(e) => {
                tracing::warn!(%ws, format = format.as_str(), error = %e, "label file not stored")
            }
        }
    }
    (ids[0], ids[1])
}

/// POST .../shipments/{id}/label: buy (or take the label a failed post left), record it,
/// post the shipment.
pub async fn buy(
    state: &AppState,
    access: &WorkspaceAccess,
    (order, id): (Uuid, Uuid),
    cmd: Command<Action<ShipmentLabelPayload>>,
) -> Result<Answer, AppError> {
    const OP: &str = "shipments_buy_label";
    let ws = access.workspace_id;
    let (rate, date, fingerprint) = &cmd.input.payload;
    let review = (*date, fingerprint.as_str());
    let mut tx = state.db.begin().await?;
    if let Some(a) = idempotency::command_replay(&mut tx, ws, OP, access.user_id, &cmd).await? {
        return Ok(a);
    }
    let (o, _, st) =
        service::lock_both(&mut tx, ws, (order, id), cmd.input.expected_version).await?;
    let (provider, key) = carrier(state, ws).await?;
    if st != "draft" {
        return Err(service::not_draft());
    }
    check_review(&mut tx, ws, &o, id, review).await?;
    let to_buy = if repo::live(&mut *tx, ws, id).await?.is_some() {
        None
    } else {
        let cfg = repo::config(&mut *tx, ws).await?;
        match (
            repo::rate_to_buy(&mut *tx, ws, id, *rate, &cfg.rule).await?,
            rate,
        ) {
            (None, Some(_)) => return Err(AppError::NotFound),
            (None, None) => return Err(AppError::Unprocessable(NO_ELIGIBLE.into())),
            (Some(q), _) if q.expired => return Err(AppError::Conflict(EXPIRED)),
            (Some(q), _) => Some(q),
        }
    };
    tx.rollback().await?;
    if let Some(q) = to_buy {
        let idem = format!("{id}:{}", cmd.input.client_ref);
        let label = purchase(&provider, &key, &q, &idem).await?;
        let (pdf, zpl) = store_files(state, (&provider, &key), (ws, access.user_id), &label).await;
        // Record first, in its own commit: a post that fails below keeps the paid label.
        let mut tx = state.db.begin().await?;
        service::lock_order(&mut tx, ws, order).await?;
        shipments::lock(&mut tx, ws, order, id)
            .await?
            .ok_or(AppError::NotFound)?;
        let n = NewLabel {
            provider: provider.name(),
            label: &label,
            pdf,
            zpl,
            by: access.user_id,
        };
        let label_id = repo::insert_label(&mut tx, ws, id, &n).await?;
        let payload = json!({ "shipment_id": id, "order_id": order, "label_id": label_id,
                              "carrier": label.carrier, "service": label.service,
                              "tracking_code": label.tracking_code });
        events::emit(&mut tx, ws, events::SHIPMENT_LABEL_PURCHASED, payload).await?;
        tx.commit().await?;
    }
    let mut tx = state.db.begin().await?;
    // The first check's row went with its rollback: claim the client_ref here, where the
    // answer is stored (a concurrent twin that finished first is replayed).
    if let Some(a) = idempotency::command_replay(&mut tx, ws, OP, access.user_id, &cmd).await? {
        return Ok(a);
    }
    let (o, lines, st) =
        service::lock_both(&mut tx, ws, (order, id), cmd.input.expected_version).await?;
    if st != "draft" {
        return Err(service::not_draft());
    }
    check_review(&mut tx, ws, &o, id, review).await?;
    service::post_locked(&mut tx, ws, (&o, &lines), id, (*date, access.user_id)).await?;
    let answer = ok(&service::get(&mut tx, ws, order, id).await?);
    idempotency::command_finish(&mut tx, ws, OP, &cmd, &answer, &[id]).await?;
    tx.commit().await?;
    Ok(answer)
}

/// POST .../shipments/{id}/label/void: refund the live label's postage, then mark it voided.
pub async fn void(
    state: &AppState,
    access: &WorkspaceAccess,
    (order, id): (Uuid, Uuid),
    cmd: Command<Action<CancelPayload>>,
) -> Result<Answer, AppError> {
    const OP: &str = "shipments_void_label";
    let ws = access.workspace_id;
    let mut tx = state.db.begin().await?;
    if let Some(a) = idempotency::command_replay(&mut tx, ws, OP, access.user_id, &cmd).await? {
        return Ok(a);
    }
    service::lock_both(&mut tx, ws, (order, id), cmd.input.expected_version).await?;
    let (provider, key) = carrier(state, ws).await?;
    let live = repo::live(&mut *tx, ws, id)
        .await?
        .ok_or(AppError::NotFound)?;
    tx.rollback().await?;
    match provider.void(&key, &live.provider_shipment_id).await {
        Ok(VoidStatus::Rejected) => {
            return Err(AppError::Unprocessable(
                "The carrier refused the refund.".into(),
            ));
        }
        Ok(_) => {}
        Err(e) => return Err(provider_err(e)),
    }
    let mut tx = state.db.begin().await?;
    if let Some(a) = idempotency::command_replay(&mut tx, ws, OP, access.user_id, &cmd).await? {
        return Ok(a);
    }
    service::lock_both(&mut tx, ws, (order, id), cmd.input.expected_version).await?;
    repo::void(&mut *tx, ws, live.id).await?;
    let answer = ok(&service::get(&mut tx, ws, order, id).await?);
    idempotency::command_finish(&mut tx, ws, OP, &cmd, &answer, &[id]).await?;
    tx.commit().await?;
    tracing::info!(%ws, shipment = %id, reason = %cmd.input.payload, "label voided");
    Ok(answer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origin_takes_a_code_or_an_english_name() {
        assert_eq!(origin("tz"), Some("TZ"));
        assert_eq!(origin(" tanzania "), Some("TZ"));
        assert_eq!(origin("Atlantis"), None);
    }

    #[test]
    fn a_customer_address_needs_street_city_zip_and_a_real_country() {
        let c = json!({ "name": "Ann", "shipping_address": {
            "line1": "5 Oak", "postal_code": "1", "city": "X", "country": "de" } });
        assert_eq!(to_address(Some(c.clone())).unwrap().country, "DE");
        let mut no_city = c.clone();
        no_city["shipping_address"]["city"] = json!(" ");
        assert!(to_address(Some(no_city)).is_none());
        let mut bad = c;
        bad["shipping_address"]["country"] = json!("XX");
        assert!(to_address(Some(bad)).is_none());
    }
}
