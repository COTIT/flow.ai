//! WF-10 engine (WAVE2-PLAN §4.2 tests): runs over records each test writes for the shipping and
//! receiving entity, SQL links, quantities, states, cases and the cut-off; reads against fakes are
//! read-only. HTTP rules live in `tests/api/wf10_in_transit.rs`.

use chrono::{Days, NaiveDate};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use super::{
    finish,
    read::{self, Want, head, line},
    read_source, repo, start,
};
use crate::{
    integrations::{
        capability::{ErrorClass, ProviderError},
        snapshot::NewRecord,
    },
    workflows::{
        wf05_report::read::Tally,
        wf11_customer_view::{fetch::Fetched, sources::Source},
        wf14_vendor_dedupe::fake_odoo,
    },
};

const AS_OF: &str = "2026-11-30";

fn d(s: &str) -> NaiveDate {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
}

fn back(days: u64) -> NaiveDate {
    d(AS_OF) - Days::new(days)
}

struct T {
    pool: PgPool,
    ws: Uuid,
    user: Uuid,
    /// Shipping entity (Odoo "Retail") and receiving entity (ERPNext "Distribution").
    a: Uuid,
    b: Uuid,
}

/// Odoo company 1 ships to ERPNext "Dist"; each names the other (9 / SUP-RETAIL); items 17 ↔
/// ITEM-001 and 18 ↔ ITEM-002 are confirmed group items; one rule a → b.
async fn t(pool: PgPool, name: &str, link: &str, template: Option<&str>) -> T {
    t_with(pool, name, ("odoo", "erpnext"), link, template).await
}

async fn t_with(
    pool: PgPool,
    name: &str,
    (pa, pb): (&str, &str),
    link: &str,
    template: Option<&str>,
) -> T {
    let (ws, user, a, b): (Uuid, Uuid, Uuid, Uuid) = sqlx::query_as(
        "WITH u AS (INSERT INTO users (email, first_name, last_name, password_hash)
                    VALUES ($1 || '@x.io', 'A', 'P', 'h') RETURNING id),
              w AS (INSERT INTO workspaces (name, created_by_user_id) SELECT $1, id FROM u RETURNING id),
              co AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by, status)
                     SELECT w.id, $2, 'a', '{}', u.id, 'active' FROM w, u RETURNING id, workspace_id),
              ce AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by, status)
                     SELECT w.id, $3, 'b', '{}', u.id, 'active' FROM w, u RETURNING id),
              a AS (INSERT INTO group_entities (workspace_id, connection_id, scope_ref, legal_name,
                        functional_currency_ref, created_by)
                    SELECT co.workspace_id, co.id, '1', 'Retail', 'KES', u.id FROM co, u RETURNING id),
              b AS (INSERT INTO group_entities (workspace_id, connection_id, scope_ref, legal_name,
                        functional_currency_ref, created_by)
                    SELECT co.workspace_id, ce.id, 'Dist', 'Distribution', 'KES', u.id FROM co, ce, u RETURNING id)
         SELECT co.workspace_id, u.id, a.id, b.id FROM co, u, a, b",
    )
    .bind(name)
    .bind(pa)
    .bind(pb)
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO group_entity_counterparties (workspace_id, entity_id, counterparty_entity_id,
             partner_ext_id, created_by)
         VALUES ($1, $2, $3, '9', $4), ($1, $3, $2, 'SUP-RETAIL', $4)",
    )
    .bind(ws)
    .bind(a)
    .bind(b)
    .bind(user)
    .execute(&pool)
    .await
    .unwrap();
    for (label, ia, ib) in [("Maize", "17", "ITEM-001"), ("Oil", "18", "ITEM-002")] {
        sqlx::query(
            "WITH p AS (INSERT INTO group_parties (workspace_id, kind, label) VALUES ($1, 'item', $2) RETURNING id)
             INSERT INTO group_party_links (workspace_id, party_id, kind, entity_id, ext_id, match_basis,
                 status, decided_by, decided_at)
             SELECT $1, p.id, 'item', x.e, x.ext, 'manual', 'confirmed', $7, now()
             FROM p, (VALUES ($3::uuid, $4::text), ($5::uuid, $6::text)) AS x(e, ext)",
        )
        .bind(ws)
        .bind(label)
        .bind(a)
        .bind(ia)
        .bind(b)
        .bind(ib)
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();
    }
    let t = T {
        pool,
        ws,
        user,
        a,
        b,
    };
    t.rule(t.a, t.b, link, template, 7).await;
    t
}

fn fetched(records: Vec<NewRecord>) -> Fetched {
    Fetched {
        records,
        tally: Tally::default(),
    }
    .done()
}

/// Shipment `id` named `WH/OUT/<id>` to partner 9, `back` days before the cut-off, with lines
/// `(line id, item, qty)`.
fn ship(id: &str, back_days: u64, lines: &[(&str, &str, &str)]) -> Vec<NewRecord> {
    let mut v = vec![head(
        true,
        id.into(),
        "9",
        Some(format!("WH/OUT/{id}")),
        Some(back(back_days)),
        None,
        None,
        None,
    )];
    for (lid, item, qty) in lines {
        v.push(line(
            true,
            (*lid).into(),
            id,
            Some((*item).into()),
            Some(format!("item {item}")),
            &json!(qty),
        ));
    }
    v
}

/// Receipt `id` from SUP-RETAIL on `date` naming `r#ref`, with lines `(line id, item, qty)`.
fn rcpt(id: &str, date: NaiveDate, r#ref: &str, lines: &[(&str, &str, &str)]) -> Vec<NewRecord> {
    let mut v = vec![head(
        false,
        id.into(),
        "SUP-RETAIL",
        Some(id.into()),
        Some(date),
        Some(r#ref.into()),
        None,
        None,
    )];
    for (lid, item, qty) in lines {
        v.push(line(
            false,
            (*lid).into(),
            id,
            Some((*item).into()),
            None,
            &json!(qty),
        ));
    }
    v
}

/// Line as `(shipment, item, shipped, received, open, days, late, state, group item?)`.
type Row = (
    String,
    String,
    String,
    String,
    String,
    i32,
    bool,
    String,
    bool,
);

impl T {
    async fn rule(&self, a: Uuid, b: Uuid, link: &str, template: Option<&str>, days: i16) {
        sqlx::query(
            "INSERT INTO in_transit_rules (workspace_id, entity_id, counterparty_entity_id, link_rule,
                 template, window_days)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (workspace_id, entity_id, counterparty_entity_id) DO UPDATE
             SET link_rule = $4, template = $5, window_days = $6",
        )
        .bind(self.ws)
        .bind(a)
        .bind(b)
        .bind(link)
        .bind(template)
        .bind(days)
        .execute(&self.pool)
        .await
        .unwrap();
    }

    /// One run as of `as_of`: entity a reads `ra`, b reads `rb` (`None` = the read fails).
    async fn go_at(
        &self,
        as_of: NaiveDate,
        ra: Option<Vec<NewRecord>>,
        rb: Option<Vec<NewRecord>>,
    ) -> (Uuid, String) {
        let mut c = self.pool.acquire().await.unwrap();
        let (gr, new, any) = start(&mut c, self.ws, None, as_of, Some(self.user))
            .await
            .unwrap();
        assert!(new && any);
        let run = repo::run(&self.pool, self.ws, gr).await.unwrap().unwrap();
        for p in repo::pending(&self.pool, self.ws, &run).await.unwrap() {
            let recs = if p.entity_id == self.a { &ra } else { &rb };
            let got = match recs {
                Some(r) => Ok(fetched(r.clone())),
                None => Err(ProviderError {
                    class: ErrorClass::Transient,
                    detail: "down".into(),
                    code: None,
                    http_status: None,
                }),
            };
            read_source(&self.pool, self.ws, gr, &p, got).await.unwrap();
        }
        (gr, finish(&self.pool, self.ws, gr).await.unwrap())
    }

    async fn go(&self, ra: Vec<NewRecord>, rb: Vec<NewRecord>) -> (Uuid, String) {
        self.go_at(d(AS_OF), Some(ra), Some(rb)).await
    }

    async fn rows(&self, gr: Uuid) -> Vec<Row> {
        repo::lines(&self.pool, self.ws, gr, None)
            .await
            .unwrap()
            .into_iter()
            .map(|l| {
                (
                    l.shipment_label,
                    l.item_label,
                    l.shipped_qty,
                    l.received_qty,
                    l.open_qty,
                    l.days_in_transit,
                    l.late,
                    l.state,
                    l.item_party_id.is_some(),
                )
            })
            .collect()
    }

    async fn receipts(&self, gr: Uuid) -> Vec<i32> {
        sqlx::query_scalar(
            "SELECT cardinality(receipt_record_ids) FROM in_transit_lines
             WHERE workspace_id = $1 AND group_run_id = $2 ORDER BY shipped_on, id",
        )
        .bind(self.ws)
        .bind(gr)
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    /// `(subject, reason, status, entity, cites b's read run)`.
    async fn cases(&self) -> Vec<(String, String, String, Uuid, bool)> {
        sqlx::query_as(
            "SELECT rc.subject_ref, rc.reason, rc.status, rc.entity_id,
                    EXISTS (SELECT 1 FROM group_run_sources s WHERE s.workspace_id = rc.workspace_id
                            AND s.group_run_id = rc.group_run_id AND s.entity_id = rc.entity_id
                            AND s.read_run_id = rc.read_run_id)
             FROM review_cases rc WHERE rc.workspace_id = $1 AND rc.workflow_key = 'wf10_in_transit'
             ORDER BY rc.subject_ref, rc.reason",
        )
        .bind(self.ws)
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    fn subject(&self, ext: &str) -> String {
        format!("transit:{}:{ext}", self.a)
    }
}

fn state(rows: &[Row]) -> Vec<(&str, &str, &str, &str)> {
    rows.iter()
        .map(|r| (r.0.as_str(), r.3.as_str(), r.4.as_str(), r.7.as_str()))
        .collect()
}

#[sqlx::test]
async fn wf10_shipped_not_received_open(pool: PgPool) {
    let t = t(pool, "w1", "ref_template", Some("{shipment}")).await;
    let (gr, st) = t.go(ship("21", 3, &[("2101", "17", "10")]), vec![]).await;
    assert_eq!(st, "succeeded");
    let rows = t.rows(gr).await;
    assert_eq!(state(&rows), [("WH/OUT/21", "0", "10", "open")]);
    assert_eq!((rows[0].5, rows[0].6, rows[0].8), (3, false, true));
    assert_eq!(rows[0].1, "item 17");
    assert!(t.cases().await.is_empty(), "within the window");
}

#[sqlx::test]
async fn wf10_partial_receipt_open_qty_sql(pool: PgPool) {
    let t = t(pool, "w2", "ref_template", Some("IC {shipment}")).await;
    let (gr, _) = t
        .go(
            ship("21", 2, &[("2101", "17", "10.5"), ("2102", "18", "3")]),
            rcpt(
                "PR1",
                back(1),
                "IC WH/OUT/21",
                &[("p1", "ITEM-001", "6.25")],
            ),
        )
        .await;
    let rows = t.rows(gr).await;
    let mut s = state(&rows);
    s.sort();
    // exact decimals from SQL; the oil line is linked but nothing of it was booked yet
    assert_eq!(
        s,
        [
            ("WH/OUT/21", "0", "3", "open"),
            ("WH/OUT/21", "6.25", "4.25", "partly_received")
        ]
    );
    assert_eq!(t.receipts(gr).await, [1, 1]);
    // a reference naming another shipment ("WH/OUT/210") is not this one
    let (gr, _) = t
        .go(
            ship("21", 2, &[("2101", "17", "10")]),
            rcpt("PR2", back(1), "IC WH/OUT/210", &[("p2", "ITEM-001", "10")]),
        )
        .await;
    assert_eq!(state(&t.rows(gr).await), [("WH/OUT/21", "0", "10", "open")]);
}

#[sqlx::test]
async fn wf10_over_receipt_opens_case(pool: PgPool) {
    let t = t(pool, "w3", "ref_template", Some("{shipment}")).await;
    let ra = ship("23", 2, &[("2301", "18", "4")]);
    let rb = rcpt("PR2", back(1), "WH/OUT/23", &[("p2", "ITEM-002", "5")]);
    let (gr, _) = t.go(ra.clone(), rb.clone()).await;
    assert_eq!(
        state(&t.rows(gr).await),
        [("WH/OUT/23", "5", "0", "over_received")]
    );
    let cases = t.cases().await;
    assert_eq!(cases.len(), 1);
    assert_eq!(
        (
            cases[0].0.as_str(),
            cases[0].1.as_str(),
            cases[0].3,
            cases[0].4
        ),
        (
            t.subject("23").as_str(),
            "in_transit_over_received",
            t.b,
            true
        ),
        "on the receiving entity, citing its read run"
    );
    // a second run opens no second case
    t.go(ra, rb).await;
    assert_eq!(t.cases().await.len(), 1);
}

#[sqlx::test]
async fn wf10_late_past_window_one_case(pool: PgPool) {
    let t = t(pool, "w4", "ref_template", Some("{shipment}")).await;
    // two open lines past the 7-day window → one case for the shipment; 7 days exactly is on time
    let ra = [
        ship("21", 12, &[("2101", "17", "10"), ("2102", "18", "2")]),
        ship("22", 7, &[("2201", "17", "5")]),
    ]
    .concat();
    let rb = rcpt("PR1", back(5), "WH/OUT/21", &[("p1", "ITEM-001", "6")]);
    let (gr, _) = t.go(ra.clone(), rb).await;
    let rows = t.rows(gr).await;
    assert_eq!(
        rows.iter()
            .map(|r| (r.0.as_str(), r.5, r.6))
            .collect::<Vec<_>>(),
        [
            ("WH/OUT/21", 12, true),
            ("WH/OUT/21", 12, true),
            ("WH/OUT/22", 7, false)
        ]
    );
    let cases = t.cases().await;
    assert_eq!(cases.len(), 1);
    assert_eq!(
        (
            cases[0].0.as_str(),
            cases[0].1.as_str(),
            cases[0].2.as_str()
        ),
        (t.subject("21").as_str(), "in_transit_late", "open")
    );
    let summary: String =
        sqlx::query_scalar("SELECT evidence->>'summary' FROM review_cases WHERE workspace_id = $1")
            .bind(t.ws)
            .fetch_one(&t.pool)
            .await
            .unwrap();
    assert_eq!(summary, "Retail · WH/OUT/21");
    // still late next run: still one case; fully received later: resolved by the system
    t.go(
        ra.clone(),
        rcpt("PR1", back(5), "WH/OUT/21", &[("p1", "ITEM-001", "6")]),
    )
    .await;
    assert_eq!(t.cases().await.len(), 1);
    let all = rcpt(
        "PR1",
        back(1),
        "WH/OUT/21",
        &[("p1", "ITEM-001", "10"), ("p1b", "ITEM-002", "2")],
    );
    let (_, st) = t.go(ra.clone(), all.clone()).await;
    assert_eq!(st, "succeeded");
    assert_eq!(t.cases().await[0].2, "resolved_verified");
    // a failed receiving read proves nothing: no lines for the rule, the case set is untouched
    let (gr, st) = t.go_at(d(AS_OF), Some(ra), None).await;
    assert_eq!(st, "partial");
    assert!(t.rows(gr).await.is_empty());
}

#[sqlx::test]
async fn wf10_ambiguous_link_never_picked(pool: PgPool) {
    let t = t(pool, "w5", "ref_template", Some("{shipment}")).await;
    let rb = [
        rcpt("PR3", back(2), "WH/OUT/24", &[("p3", "ITEM-001", "1")]),
        rcpt(
            "PR4",
            back(1),
            "WH/OUT/24, partial",
            &[("p4", "ITEM-001", "1")],
        ),
    ]
    .concat();
    let (gr, _) = t.go(ship("24", 9, &[("2401", "17", "2")]), rb).await;
    let rows = t.rows(gr).await;
    // listed with both receipts, nothing counted, never late, never cased
    assert_eq!(state(&rows), [("WH/OUT/24", "0", "2", "ambiguous")]);
    assert!(!rows[0].6);
    assert_eq!(t.receipts(gr).await, [2]);
    assert!(t.cases().await.is_empty());
    let counts = repo::counts(&t.pool, t.ws, gr).await.unwrap();
    assert_eq!(counts, [("ambiguous".to_owned(), 1)]);
}

#[sqlx::test]
async fn wf10_unmapped_item_listed(pool: PgPool) {
    let t = t(pool, "w6", "ref_template", Some("{shipment}")).await;
    let (gr, _) = t
        .go(
            ship("25", 2, &[("2501", "19", "3")]),
            rcpt("PR5", back(1), "WH/OUT/25", &[("p5", "ITEM-009", "3")]),
        )
        .await;
    let rows = t.rows(gr).await;
    // no group item: listed with its ERP label, the receipt line cannot count against it
    assert_eq!(state(&rows), [("WH/OUT/25", "0", "3", "open")]);
    assert_eq!((rows[0].1.as_str(), rows[0].8), ("item 19", false));
    assert_eq!(t.receipts(gr).await, [1]);
}

#[sqlx::test]
async fn wf10_same_connection_matches_item_ids(pool: PgPool) {
    // two Odoo companies in one database: one product id in both, no group item needed
    let t = t(pool, "w6b", "ref_template", Some("{shipment}")).await;
    sqlx::query("UPDATE group_entities SET connection_id = (SELECT connection_id FROM group_entities WHERE id = $1) WHERE id = $2")
        .bind(t.a)
        .bind(t.b)
        .execute(&t.pool)
        .await
        .unwrap();
    let (gr, _) = t
        .go(
            ship("25", 2, &[("2501", "19", "3")]),
            rcpt("PR5", back(1), "WH/OUT/25", &[("p5", "19", "3")]),
        )
        .await;
    assert_eq!(
        state(&t.rows(gr).await),
        [("WH/OUT/25", "3", "0", "received")]
    );
}

#[sqlx::test]
async fn wf10_erpnext_inter_company_reference_links(pool: PgPool) {
    let t = t_with(
        pool,
        "w7",
        ("erpnext", "erpnext"),
        "erpnext_reference",
        None,
    )
    .await;
    sqlx::query("UPDATE group_party_links SET ext_id = 'ITEM-001' WHERE workspace_id = $1 AND entity_id = $2 AND ext_id = '17'")
        .bind(t.ws)
        .bind(t.a)
        .execute(&t.pool)
        .await
        .unwrap();
    let dn = |id: &str, icr: Option<&str>| {
        let mut v = ship(id, 2, &[(&format!("{id}-1"), "ITEM-001", "4")]);
        v[0].raw = json!({"name": id, "ref": null, "icr": icr});
        v
    };
    let pr = |id: &str, icr: Option<&str>, qty: &str| {
        let mut v = rcpt(id, back(1), "", &[(&format!("{id}-1"), "ITEM-001", qty)]);
        v[0].raw = json!({"name": id, "ref": null, "icr": icr});
        v
    };
    // PR names the DN; DN names the PR; neither names the other
    let ra = [dn("DN-1", None), dn("DN-2", Some("PR-2")), dn("DN-3", None)].concat();
    let rb = [
        pr("PR-1", Some("DN-1"), "4"),
        pr("PR-2", None, "1"),
        pr("PR-9", None, "4"),
    ]
    .concat();
    let (gr, _) = t.go(ra.clone(), rb.clone()).await;
    let rows = t.rows(gr).await;
    let mut s = state(&rows);
    s.sort();
    assert_eq!(
        s,
        [
            ("DN-1", "4", "0", "received"),
            ("DN-2", "1", "3", "partly_received"),
            ("DN-3", "0", "4", "open")
        ]
    );
    // the same rule with an Odoo side cannot link: unlinked, not open
    sqlx::query("UPDATE integration_connections SET provider = 'odoo' WHERE workspace_id = $1 AND label = 'b'")
        .bind(t.ws)
        .execute(&t.pool)
        .await
        .unwrap();
    let (gr, _) = t.go(ra, rb).await;
    let rows = t.rows(gr).await;
    let s = state(&rows);
    assert!(s.iter().all(|r| r.3 == "unlinked"), "{s:?}");
}

/// Header raw `order` set (the SO a shipment fulfils, the PO a receipt receives).
fn ordered(mut v: Vec<NewRecord>, order: Option<&str>) -> Vec<NewRecord> {
    v[0].raw["order"] = json!(order);
    v
}

impl T {
    /// Connection of entity `e`.
    async fn conn(&self, e: Uuid) -> Uuid {
        sqlx::query_scalar("SELECT connection_id FROM group_entities WHERE id = $1")
            .bind(e)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    /// A WF-16-shaped PO → SO link (as `wf16_ic_order::execute::succeed` writes it).
    async fn link(&self, (src, po): (Uuid, &str), (tgt, so): (Uuid, &str), state: &str) {
        sqlx::query(
            "INSERT INTO external_links (workspace_id, correlation_id, source_connection_id,
                 source_model, source_id, target_connection_id, target_type, target_id, state)
             VALUES ($1, 'vz-' || replace(gen_random_uuid()::text, '-', ''), $2,
                     'purchase_order', $3, $4, 'Sales Order', $5, $6)",
        )
        .bind(self.ws)
        .bind(src)
        .bind(po)
        .bind(tgt)
        .bind(so)
        .bind(state)
        .execute(&self.pool)
        .await
        .unwrap();
    }
}

/// `(entity, sayla_out, sayla_in)` per source of a fresh run.
async fn sayla_flags(t: &T) -> Vec<(Uuid, bool, bool)> {
    let mut c = t.pool.acquire().await.unwrap();
    let (gr, ..) = start(&mut c, t.ws, None, d(AS_OF), Some(t.user))
        .await
        .unwrap();
    let run = repo::run(&t.pool, t.ws, gr).await.unwrap().unwrap();
    let mut v: Vec<_> = repo::pending(&t.pool, t.ws, &run)
        .await
        .unwrap()
        .into_iter()
        .map(|p| (p.entity_id, p.sayla_out, p.sayla_in))
        .collect();
    v.sort();
    v
}

#[sqlx::test]
async fn wf10_order_fields_read_only_for_sayla_link(pool: PgPool) {
    // the shipping side reads its SO, the receiving side its PO; other rules read neither
    let t = t(pool.clone(), "w12", "sayla_link", None).await;
    let mut want = vec![(t.a, true, false), (t.b, false, true)];
    want.sort();
    assert_eq!(sayla_flags(&t).await, want);
    let r = self::t(pool, "w12r", "ref_template", Some("{shipment}")).await;
    let mut want = vec![(r.a, false, false), (r.b, false, false)];
    want.sort();
    assert_eq!(sayla_flags(&r).await, want);
}

#[sqlx::test]
async fn wf10_sayla_link_uses_wf16_links(pool: PgPool) {
    let t = t(pool.clone(), "w11", "sayla_link", None).await;
    let (ca, cb) = (t.conn(t.a).await, t.conn(t.b).await);
    // buyer PO (receiving connection) → seller SO (shipping connection)
    for (po, so, st) in [
        ("PO-1", "SO-1", "linked"),
        ("PO-2", "SO-2", "linked"),
        ("PO-3", "SO-3", "linked"),
        ("PO-4", "SO-4", "pending"),
        ("PO-5", "SO-5", "conflict"),
        ("PO-8", "SO-8", "linked"),
    ] {
        t.link((cb, po), (ca, so), st).await;
    }
    t.link((ca, "PO-6"), (cb, "SO-6"), "linked").await;
    // another workspace's link for the same ids links nothing here
    let other = self::t(pool, "w11x", "sayla_link", None).await;
    let (oa, ob) = (other.conn(other.a).await, other.conn(other.b).await);
    other.link((ob, "PO-7"), (oa, "SO-7"), "linked").await;
    let s = |id: &str, so: Option<&str>, qty: &str| {
        ordered(ship(id, 2, &[(&format!("{id}-1"), "17", qty)]), so)
    };
    let r = |id: &str, po: &str, qty: &str| {
        ordered(
            rcpt(id, back(1), "", &[(&format!("{id}-1"), "ITEM-001", qty)]),
            Some(po),
        )
    };
    let ra = [
        s("1", Some("SO-1"), "10"),
        s("2", Some("SO-2"), "5"),
        s("3", Some("SO-3"), "4"),
        s("4", Some("SO-4"), "4"),
        s("5", Some("SO-5"), "4"),
        s("6", Some("SO-6"), "4"),
        s("7", Some("SO-7"), "4"),
        s("8", Some("SO-8"), "4"),
        s("9", None, "4"),
    ]
    .concat();
    let rb = [
        r("R1", "PO-1", "10"),
        r("R2", "PO-2", "2"),
        r("R4", "PO-4", "4"),
        r("R5", "PO-5", "4"),
        r("R6", "PO-6", "4"),
        r("R7", "PO-7", "4"),
        r("R8a", "PO-8", "1"),
        r("R8b", "PO-8", "1"),
        // its PO has no link: names no shipment
        r("R9", "PO-9", "4"),
    ]
    .concat();
    let (gr, st) = t.go(ra, rb).await;
    assert_eq!(st, "succeeded");
    let rows = t.rows(gr).await;
    let mut got = state(&rows);
    got.sort();
    assert_eq!(
        got,
        [
            ("WH/OUT/1", "10", "0", "received"),
            ("WH/OUT/2", "2", "3", "partly_received"),
            // linked, nothing received yet
            ("WH/OUT/3", "0", "4", "open"),
            // pending / conflict link, swapped connections, other workspace's link: no link
            ("WH/OUT/4", "0", "4", "open"),
            ("WH/OUT/5", "0", "4", "open"),
            ("WH/OUT/6", "0", "4", "open"),
            ("WH/OUT/7", "0", "4", "open"),
            // two receipts of the linked PO: listed, never picked
            ("WH/OUT/8", "0", "4", "ambiguous"),
            // no order on the shipment: the rule cannot link it
            ("WH/OUT/9", "0", "4", "unlinked")
        ]
    );
    assert_eq!(t.receipts(gr).await.iter().sum::<i32>(), 1 + 1 + 2);
}

#[sqlx::test]
async fn wf10_period_end_cutoff_uses_dates_not_fetch_time(pool: PgPool) {
    let t = t(pool, "w8", "ref_template", Some("{shipment}")).await;
    let end = d("2026-10-31");
    // read today: a shipment before the period end, one after; the receipt came after the end
    let ra = [
        ship("21", 40, &[("2101", "17", "10")]),
        ship("22", 10, &[("2201", "17", "5")]),
    ]
    .concat();
    let rb = rcpt(
        "PR1",
        d("2026-11-03"),
        "WH/OUT/21",
        &[("p1", "ITEM-001", "10")],
    );
    let (gr, _) = t.go_at(end, Some(ra.clone()), Some(rb.clone())).await;
    let rows = t.rows(gr).await;
    assert_eq!(state(&rows), [("WH/OUT/21", "0", "10", "open")]);
    // days counted to the period end, not to today
    assert_eq!((rows[0].5, rows[0].6), (10, true));
    let run = repo::run(&t.pool, t.ws, gr).await.unwrap().unwrap();
    assert_eq!(run.as_of, end);
    // as of today it was received
    let (gr, _) = t.go(ra, rb).await;
    let rows = t.rows(gr).await;
    let mut s = state(&rows);
    s.sort();
    assert_eq!(
        s,
        [
            ("WH/OUT/21", "10", "0", "received"),
            ("WH/OUT/22", "0", "5", "open")
        ]
    );
}

#[sqlx::test]
async fn wf10_fake_rows_give_every_state(pool: PgPool) {
    let t = t(pool, "w9", "ref_template", Some("{shipment}")).await;
    let want = |p: &str| {
        if p == "a" {
            Want::new(vec!["9".into()], vec![], d(AS_OF))
        } else {
            Want::new(vec![], vec!["SUP-RETAIL".into()], d(AS_OF))
        }
    };
    let ra = super::fake_rows::read("odoo", &want("a")).records;
    let rb = super::fake_rows::read("erpnext", &want("b")).records;
    let (gr, _) = t.go(ra, rb).await;
    let mut c = repo::counts(&t.pool, t.ws, gr).await.unwrap();
    c.sort();
    assert_eq!(
        c,
        [
            ("ambiguous".to_owned(), 1),
            ("open".to_owned(), 2),
            ("over_received".to_owned(), 1),
            ("partly_received".to_owned(), 1),
            ("received".to_owned(), 1)
        ]
    );
    let cases: Vec<(String, String)> = t.cases().await.into_iter().map(|c| (c.0, c.1)).collect();
    assert_eq!(
        cases,
        [
            (t.subject("21"), "in_transit_late".to_owned()),
            (t.subject("23"), "in_transit_over_received".to_owned())
        ]
    );
    let only = repo::lines(&t.pool, t.ws, gr, Some("over_received"))
        .await
        .unwrap();
    assert_eq!(only.len(), 1);
    assert!(only[0].case_id.is_some());
}

#[sqlx::test]
async fn wf10_no_writes(pool: PgPool) {
    use crate::integrations::providers::erpnext::fake as ef;
    let t = t(pool, "w10", "ref_template", Some("{shipment}")).await;
    let (oc, odoo) = fake_odoo::start().await;
    let (base, e) = ef::start().await;
    ef::script(
        &e,
        200,
        json!({"data": [{"name": "MAT-PRE-1", "supplier": "SUP-RETAIL", "posting_date": "2026-11-29"}]}),
    );
    ef::script(
        &e,
        200,
        json!({"data": {"name": "MAT-PRE-1", "supplier": "SUP-RETAIL", "posting_date": "2026-11-29",
            "supplier_delivery_note": "WH/OUT/00021", "inter_company_reference": null,
            "items": [{"name": "a1b2c3d4e5", "item_code": "ITEM-001", "item_name": "Maize",
                       "qty": 6.0, "received_stock_qty": 6.0, "stock_qty": 6.0,
                       "purchase_order": "PUR-ORD-1"}]}}),
    );
    let ec = ef::client(&base);
    let w = Want::new(vec!["9".into()], vec![], d(AS_OF));
    let got = read::fetch(&Source::Odoo(oc), "1", &w)
        .await
        .unwrap()
        .unwrap();
    assert!(got.records.is_empty());
    let w = Want::new(vec![], vec!["SUP-RETAIL".into()], d(AS_OF));
    let got = read::fetch(&Source::ErpNext(ec), "Dist", &w)
        .await
        .unwrap()
        .unwrap();
    let kinds: Vec<_> = got
        .records
        .iter()
        .map(|r| (r.kind, r.ext_id.as_str()))
        .collect();
    assert_eq!(
        kinds,
        [("receipt", "MAT-PRE-1"), ("receipt_line", "a1b2c3d4e5")]
    );
    assert_eq!(got.records[0].raw["ref"], "WH/OUT/00021");
    // the PO the receipt's items point at, in WF-16's `source_id` form (the PO name)
    assert_eq!(got.records[0].raw["order"], "PUR-ORD-1");
    // read-only: Odoo search_read only, ERPNext GET only
    let calls = odoo.lock().unwrap().calls.clone();
    assert!(
        calls.iter().all(|(m, _)| m.ends_with("/search_read")),
        "{calls:?}"
    );
    assert!(
        calls.iter().any(|(m, b)| m == "stock.picking/search_read"
            && b["domain"].to_string().contains("child_of"))
    );
    // no `sayla_link` rule: no order fields asked (an Odoo without sale_stock still reads)
    let orders = |calls: &[(String, serde_json::Value)], code: &str, f: &str| {
        calls.iter().any(|(m, b)| {
            m == "stock.picking/search_read"
                && b["domain"].to_string().contains(code)
                && b["fields"].to_string().contains(f)
        })
    };
    assert!(!orders(&calls, "", "sale_id") && !orders(&calls, "", "purchase_id"));
    // a `sayla_link` rule each way: outgoing reads `sale_id`, incoming `purchase_id`
    let (oc, odoo) = fake_odoo::start().await;
    let w = Want {
        sayla_out: true,
        sayla_in: true,
        ..Want::new(vec!["9".into()], vec!["9".into()], d(AS_OF))
    };
    read::fetch(&Source::Odoo(oc), "1", &w)
        .await
        .unwrap()
        .unwrap();
    let calls = odoo.lock().unwrap().calls.clone();
    assert!(
        orders(&calls, "outgoing", "\"sale_id\"") && orders(&calls, "incoming", "\"purchase_id\""),
        "{calls:?}"
    );
    assert!(!orders(&calls, "outgoing", "purchase_id") && !orders(&calls, "incoming", "sale_id"));
    assert!(ef::calls(&e).iter().all(|s| s.method == "GET"));
    // and the run itself writes only Sayla rows (no ERP call at all)
    let (_, st) = t.go(vec![], vec![]).await;
    assert_eq!(st, "succeeded");
}
