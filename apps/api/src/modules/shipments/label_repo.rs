//! Carrier label SQL: shipping settings, parcel and customs lines (kg → oz, cm → in, line net
//! value; all in `numeric`), addresses, quote rows with the eligible pick and margin, label
//! rows, tracking reads. Every query is scoped by `workspace_id`.

use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::{PgConnection, PgExecutor};
use uuid::Uuid;

/// `integrations.shipping` settings the flow reads.
pub struct Config {
    /// cheapest or fastest.
    pub rule: String,
    pub ship_from: Option<Uuid>,
    /// Empty box, kg (0 when unset).
    pub box_kg: rust_decimal::Decimal,
    pub length_in: Option<String>,
    pub width_in: Option<String>,
    pub height_in: Option<String>,
}

/// Settings of `ws`; defaults when unset.
pub async fn config(db: impl PgExecutor<'_>, ws: Uuid) -> Result<Config, sqlx::Error> {
    sqlx::query_as!(
        Config,
        r#"WITH c AS (SELECT (SELECT data #> '{integrations,shipping}' FROM settings
                              WHERE workspace_id = $1) AS v)
           SELECT coalesce(v ->> 'rule', 'cheapest') AS "rule!",
                  (v ->> 'ship_from_warehouse_id')::uuid AS ship_from,
                  greatest(coalesce((v #>> '{default_parcel,weight}')::numeric, 0), 0) AS "box_kg!",
                  round((v #>> '{default_parcel,length}')::numeric / 2.54, 1)::text AS length_in,
                  round((v #>> '{default_parcel,width}')::numeric / 2.54, 1)::text AS width_in,
                  round((v #>> '{default_parcel,height}')::numeric / 2.54, 1)::text AS height_in
           FROM c"#,
        ws
    )
    .fetch_one(db)
    .await
}

/// One shipment line as the parcel and customs see it.
pub struct ParcelLine {
    pub title: String,
    /// False when neither variant nor product has a weight.
    pub weighed: bool,
    /// Whole units for the customs form (rounded up).
    pub units: i64,
    /// Line weight, ounces, 1 place.
    pub weight_oz: Option<String>,
    /// Parcel weight (all lines + box), ounces, 1 place; same on every row.
    pub parcel_oz: Option<String>,
    /// Line net value for the shipped quantity, major units of the order currency.
    pub value: String,
    pub currency: String,
    pub hs_code: Option<String>,
    pub country_of_origin: Option<String>,
}

/// Lines of shipment `id` with weights (kg × 35.27396195 = oz) and customs values, in order
/// line position.
pub async fn parcel(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    id: Uuid,
    box_kg: rust_decimal::Decimal,
) -> Result<Vec<ParcelLine>, sqlx::Error> {
    sqlx::query_as!(
        ParcelLine,
        r#"SELECT ol.title,
                  coalesce(v.weight, p.weight) IS NOT NULL AS "weighed!",
                  ceil(sl.quantity)::bigint AS "units!",
                  round(sl.quantity * coalesce(v.weight, p.weight) * 35.27396195, 1)::text AS weight_oz,
                  round((sum(sl.quantity * coalesce(v.weight, p.weight)) OVER () + $3)
                        * 35.27396195, 1)::text AS parcel_oz,
                  round(round(ol.line_excl * sl.quantity / ol.quantity)
                        / power(10::numeric, c.decimals), c.decimals)::text AS "value!",
                  upper(c.asset_type) AS "currency!",
                  nullif(trim(p.hs_code), '') AS hs_code,
                  nullif(trim(p.country_of_origin), '') AS country_of_origin
           FROM shipment_lines sl
           JOIN order_lines ol ON ol.workspace_id = sl.workspace_id AND ol.id = sl.order_line_id
           JOIN orders o ON o.workspace_id = ol.workspace_id AND o.id = ol.order_id
           JOIN currencies c ON c.workspace_id = o.workspace_id AND c.id = o.currency_id
           JOIN products p ON p.workspace_id = ol.workspace_id AND p.id = ol.product_id
           LEFT JOIN product_variants v
             ON v.workspace_id = ol.workspace_id AND v.id = ol.product_variant_id
           WHERE sl.workspace_id = $1 AND sl.shipment_id = $2
           ORDER BY ol.position, sl.id"#,
        ws,
        id,
        box_kg
    )
    .fetch_all(db)
    .await
}

/// Ship-from warehouse location, its workspace name, and the order's customer snapshot.
pub struct Ends {
    pub location: Option<Value>,
    pub company: String,
    pub customer: Option<Value>,
}

/// Addresses of order `order`: warehouse `from` (else the order's own).
pub async fn ends(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    order: Uuid,
    from: Option<Uuid>,
) -> Result<Option<Ends>, sqlx::Error> {
    sqlx::query_as!(
        Ends,
        r#"SELECT w.location, ws.name AS company, o.customer
           FROM orders o
           JOIN workspaces ws ON ws.id = o.workspace_id
           LEFT JOIN warehouses w ON w.workspace_id = o.workspace_id
                AND w.id = coalesce($3, o.warehouse_id) AND w.deleted_at IS NULL
           WHERE o.workspace_id = $1 AND o.id = $2"#,
        ws,
        order,
        from
    )
    .fetch_optional(db)
    .await
}

/// Ship-to of an office order: one `relations.addresses` item plus who receives it.
#[derive(sqlx::FromRow)]
pub struct RelationEnd {
    pub address: Value,
    /// Default (else first live) contact's full name.
    pub name: Option<String>,
    pub company: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
}

/// Order `order`'s relation address: type shipping/delivery, else main, else first.
/// None without relation or address.
pub async fn relation_end(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    order: Uuid,
) -> Result<Option<RelationEnd>, sqlx::Error> {
    // Runtime query: keeps the offline `.sqlx` cache unchanged.
    sqlx::query_as(
        r#"SELECT a.item AS address,
                  nullif(trim(concat_ws(' ', c.first_name, c.middle_name, c.last_name)), '') AS name,
                  nullif(trim(r.company_name), '') AS company,
                  coalesce(nullif(trim(r.phone_number), ''), nullif(trim(c.phone_number), '')) AS phone,
                  coalesce(nullif(trim(r.email), ''), nullif(trim(c.email), '')) AS email
           FROM orders o
           JOIN relations r ON r.workspace_id = o.workspace_id AND r.id = o.relation_id
           CROSS JOIN LATERAL (
               SELECT e.item FROM jsonb_array_elements(r.addresses) WITH ORDINALITY AS e (item, n)
               WHERE jsonb_typeof(e.item) = 'object'
               ORDER BY lower(e.item->>'type') IN ('shipping', 'delivery') DESC,
                        coalesce(e.item->>'main_address', '') IN ('true', '1') DESC, e.n
               LIMIT 1) a
           LEFT JOIN LATERAL (
               SELECT first_name, middle_name, last_name, phone_number, email FROM contacts
               WHERE workspace_id = o.workspace_id AND relation_id = r.id AND deleted_at IS NULL
               ORDER BY default_contact DESC, id LIMIT 1) c ON true
           WHERE o.workspace_id = $1 AND o.id = $2"#,
    )
    .bind(ws)
    .bind(order)
    .fetch_optional(db)
    .await
}

/// Full name of `user` (customs signer).
pub async fn signer(db: impl PgExecutor<'_>, user: Uuid) -> Result<String, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT trim(first_name || ' ' || last_name) AS "n!" FROM users WHERE id = $1"#,
        user
    )
    .fetch_one(db)
    .await
}

/// Provider shipment id of the shipment's current quote, if any.
pub async fn quoted_provider_shipment(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    id: Uuid,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar!(
        "SELECT provider_shipment_id FROM shipment_quotes
         WHERE workspace_id = $1 AND shipment_id = $2 LIMIT 1",
        ws,
        id
    )
    .fetch_optional(db)
    .await
}

/// Offered rates as the provider sent them (columns of one unnest).
pub struct Offered<'a> {
    pub provider: &'a str,
    pub provider_shipment_id: &'a str,
    pub ids: Vec<String>,
    pub carriers: Vec<String>,
    pub services: Vec<String>,
    pub amounts: Vec<String>,
    pub currencies: Vec<String>,
    pub days: Vec<Option<i32>>,
}

/// Replace the shipment's quote rows: amount → minor units (that currency's decimals in this
/// workspace, else 2), eligible = known delivery days within the order's promised lead time
/// for `country` (no promise = any known days).
pub async fn store_quote(
    conn: &mut PgConnection,
    ws: Uuid,
    (order, id): (Uuid, Uuid),
    country: &str,
    o: &Offered<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "DELETE FROM shipment_quotes WHERE workspace_id = $1 AND shipment_id = $2",
        ws,
        id
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        r#"WITH promise AS (
             SELECT (e ->> 'lead_time_hours')::numeric AS hours
             FROM orders od
             JOIN shipment_methods m ON m.workspace_id = od.workspace_id
                  AND m.id = od.shipment_method_id
             CROSS JOIN LATERAL jsonb_array_elements(coalesce(m.countries, '[]')) e
             WHERE od.workspace_id = $1 AND od.id = $3 AND upper(e ->> 'country') = $4
             LIMIT 1)
           INSERT INTO shipment_quotes (workspace_id, shipment_id, provider, provider_shipment_id,
                                        provider_rate_id, carrier, service, rate_minor, currency,
                                        delivery_days, eligible, expires_at)
           SELECT $1, $2, $5, $6, r.id, r.carrier, r.service,
                  round(r.amount::numeric * power(10::numeric, coalesce(cur.decimals, 2)))::bigint,
                  r.currency, r.days,
                  r.days IS NOT NULL AND coalesce(r.days * 24 <= (SELECT hours FROM promise), true),
                  -- shortcut: 1 h rate life until EasyPost confirms its rate expiry.
                  now() + interval '1 hour'
           FROM unnest($7::text[], $8::text[], $9::text[], $10::text[], $11::text[], $12::int4[])
                AS r(id, carrier, service, amount, currency, days)
           LEFT JOIN LATERAL (
             SELECT c.decimals FROM currencies c
             WHERE c.workspace_id = $1 AND upper(c.asset_type) = r.currency AND c.deleted_at IS NULL
             ORDER BY c.default_currency DESC, c.id LIMIT 1) cur ON true"#,
        ws,
        id,
        order,
        country,
        o.provider,
        o.provider_shipment_id,
        &o.ids,
        &o.carriers,
        &o.services,
        &o.amounts,
        &o.currencies,
        &o.days as &[Option<i32>],
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// A stored quote row.
pub struct QuoteRow {
    pub id: Uuid,
    pub provider_shipment_id: String,
    pub provider_rate_id: String,
    pub carrier: String,
    pub service: String,
    pub rate_minor: i64,
    pub currency: String,
    pub delivery_days: Option<i32>,
    pub eligible: bool,
    pub expires_at: DateTime<Utc>,
    pub expired: bool,
}

/// The shipment's quote rows, cheapest first.
pub async fn quotes(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    id: Uuid,
) -> Result<Vec<QuoteRow>, sqlx::Error> {
    sqlx::query_as!(
        QuoteRow,
        r#"SELECT id, provider_shipment_id, provider_rate_id, carrier, service, rate_minor,
                  currency, delivery_days, eligible, expires_at, expires_at <= now() AS "expired!"
           FROM shipment_quotes WHERE workspace_id = $1 AND shipment_id = $2
           ORDER BY rate_minor, delivery_days NULLS LAST, id"#,
        ws,
        id
    )
    .fetch_all(db)
    .await
}

/// Recommended row (`rule`: cheapest or fastest, eligible only), the shipping the customer
/// paid, and margin = paid − rate when both are in the same currency.
pub struct Pick {
    pub recommended: Option<Uuid>,
    pub charged_net: i64,
    pub margin_minor: Option<i64>,
}

pub async fn pick(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    (order, id): (Uuid, Uuid),
    rule: &str,
) -> Result<Pick, sqlx::Error> {
    sqlx::query_as!(
        Pick,
        r#"WITH p AS (
             SELECT q.id, q.rate_minor, q.currency FROM shipment_quotes q
             WHERE q.workspace_id = $1 AND q.shipment_id = $2 AND q.eligible
             ORDER BY CASE WHEN $4 = 'fastest' THEN q.delivery_days END, q.rate_minor, q.id
             LIMIT 1)
           SELECT p.id AS "recommended?", o.shipping_net AS charged_net,
                  CASE WHEN upper(c.asset_type) = p.currency
                       THEN o.shipping_net - p.rate_minor END AS margin_minor
           FROM orders o
           JOIN currencies c ON c.workspace_id = o.workspace_id AND c.id = o.currency_id
           LEFT JOIN p ON true
           WHERE o.workspace_id = $1 AND o.id = $3"#,
        ws,
        id,
        order,
        rule
    )
    .fetch_one(db)
    .await
}

/// The quote row to buy: `rate` when given (None if not this shipment's), else the
/// recommended one by `rule`.
pub async fn rate_to_buy(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    id: Uuid,
    rate: Option<Uuid>,
    rule: &str,
) -> Result<Option<QuoteRow>, sqlx::Error> {
    sqlx::query_as!(
        QuoteRow,
        r#"SELECT id, provider_shipment_id, provider_rate_id, carrier, service, rate_minor,
                  currency, delivery_days, eligible, expires_at, expires_at <= now() AS "expired!"
           FROM shipment_quotes
           WHERE workspace_id = $1 AND shipment_id = $2
             AND CASE WHEN $3::uuid IS NULL THEN eligible ELSE id = $3 END
           ORDER BY CASE WHEN $4 = 'fastest' THEN delivery_days END, rate_minor, id
           LIMIT 1"#,
        ws,
        id,
        rate,
        rule
    )
    .fetch_optional(db)
    .await
}

/// A label row.
pub struct LabelRow {
    pub id: Uuid,
    pub shipment_id: Uuid,
    pub provider_shipment_id: String,
    pub status: String,
    pub carrier: String,
    pub service: String,
    pub rate_minor: i64,
    pub currency: String,
    pub tracking_code: Option<String>,
    pub public_url: Option<String>,
    pub label_pdf_file_id: Option<Uuid>,
    pub label_zpl_file_id: Option<Uuid>,
    pub purchased_at: DateTime<Utc>,
    pub tracker_status: String,
    pub tracker_status_detail: Option<String>,
    pub provider_updated_at: Option<DateTime<Utc>>,
    pub last_checked_at: Option<DateTime<Utc>>,
    pub stale: bool,
}

/// Per shipment of `ids`: the live label, else the newest voided one.
pub async fn labels(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    ids: &[Uuid],
) -> Result<Vec<LabelRow>, sqlx::Error> {
    sqlx::query_as!(
        LabelRow,
        r#"SELECT DISTINCT ON (shipment_id)
                  id, shipment_id, provider_shipment_id, status, carrier, service, rate_minor,
                  currency, tracking_code, public_url, label_pdf_file_id, label_zpl_file_id,
                  purchased_at, tracker_status, tracker_status_detail, provider_updated_at,
                  last_checked_at,
                  status = 'purchased' AND tracker_status <> 'delivered'
                    AND coalesce(provider_updated_at, purchased_at) < now() - interval '24 hours'
                    AS "stale!"
           FROM shipment_labels
           WHERE workspace_id = $1 AND shipment_id = ANY($2)
           ORDER BY shipment_id, (status = 'purchased') DESC, purchased_at DESC, id DESC"#,
        ws,
        ids
    )
    .fetch_all(db)
    .await
}

/// The live label of shipment `id`.
pub async fn live(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    id: Uuid,
) -> Result<Option<LabelRow>, sqlx::Error> {
    Ok(labels(db, ws, &[id])
        .await?
        .into_iter()
        .find(|l| l.status == "purchased"))
}

/// One tracking scan of a label.
pub struct EventRow {
    pub label_id: Uuid,
    pub occurred_at: DateTime<Utc>,
    pub status: String,
    pub status_detail: Option<String>,
    pub message: String,
    pub city: Option<String>,
    pub country: Option<String>,
}

/// Scans of `labels`, newest first.
pub async fn events(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    labels: &[Uuid],
) -> Result<Vec<EventRow>, sqlx::Error> {
    sqlx::query_as!(
        EventRow,
        "SELECT label_id, occurred_at, status, status_detail, message, city, country
         FROM shipment_tracking_events
         WHERE workspace_id = $1 AND label_id = ANY($2)
         ORDER BY label_id, occurred_at DESC, id DESC",
        ws,
        labels
    )
    .fetch_all(db)
    .await
}

/// A bought label to record.
pub struct NewLabel<'a> {
    pub provider: &'a str,
    pub label: &'a crate::shipping::Label,
    pub pdf: Option<Uuid>,
    pub zpl: Option<Uuid>,
    pub by: Uuid,
}

/// Record the live label (amount → minor units in SQL, sweep due now); the existing live one
/// when another request recorded it first.
pub async fn insert_label(
    conn: &mut PgConnection,
    ws: Uuid,
    id: Uuid,
    n: &NewLabel<'_>,
) -> Result<Uuid, sqlx::Error> {
    let l = n.label;
    let inserted = sqlx::query_scalar!(
        r#"INSERT INTO shipment_labels (workspace_id, shipment_id, provider, provider_shipment_id,
                                        provider_tracker_id, carrier, service, rate_minor,
                                        currency, tracking_code, public_url, label_pdf_file_id,
                                        label_zpl_file_id, purchased_by, next_check_at)
           SELECT $1, $2, $3, $4, $5, $6, $7,
                  round($8::text::numeric * power(10::numeric, coalesce(
                    (SELECT c.decimals FROM currencies c
                     WHERE c.workspace_id = $1 AND upper(c.asset_type) = upper($9)
                       AND c.deleted_at IS NULL
                     ORDER BY c.default_currency DESC, c.id LIMIT 1), 2)))::bigint,
                  upper($9), $10, $11, $12, $13, $14, now()
           ON CONFLICT (workspace_id, shipment_id) WHERE status = 'purchased' DO NOTHING
           RETURNING id"#,
        ws,
        id,
        n.provider,
        l.shipment_id,
        l.tracker_id,
        l.carrier,
        l.service,
        l.amount,
        l.currency,
        l.tracking_code,
        l.public_url,
        n.pdf,
        n.zpl,
        n.by
    )
    .fetch_optional(&mut *conn)
    .await?;
    match inserted {
        Some(id) => Ok(id),
        None => {
            sqlx::query_scalar!(
                "SELECT id FROM shipment_labels
             WHERE workspace_id = $1 AND shipment_id = $2 AND status = 'purchased'",
                ws,
                id
            )
            .fetch_one(conn)
            .await
        }
    }
}

/// Void the live label `label`; false when it was no longer live.
pub async fn void(db: impl PgExecutor<'_>, ws: Uuid, label: Uuid) -> Result<bool, sqlx::Error> {
    let r = sqlx::query!(
        "UPDATE shipment_labels SET status = 'voided', voided_at = now(), next_check_at = NULL
         WHERE workspace_id = $1 AND id = $2 AND status = 'purchased'",
        ws,
        label
    )
    .execute(db)
    .await?;
    Ok(r.rows_affected() == 1)
}

/// Newest draft of `order` with no live label.
pub async fn open_draft(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    order: Uuid,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        "SELECT s.id FROM shipments s
         WHERE s.workspace_id = $1 AND s.order_id = $2 AND s.state = 'draft'
           AND NOT EXISTS (SELECT 1 FROM shipment_labels l
                           WHERE l.workspace_id = s.workspace_id AND l.shipment_id = s.id
                             AND l.status = 'purchased')
         ORDER BY s.created_at DESC, s.id DESC LIMIT 1",
        ws,
        order
    )
    .fetch_optional(db)
    .await
}
