//! Sayla Office native provider, N2 (contracts §15.5): WF-01 Sink writes one draft PO per
//! correlation id as the approver; Source reads draft POs as purchase requests by text cursor.

use crate::{
    common::{member_with, signup},
    purchasing::world,
};

use rust_decimal::Decimal;
use sqlx::PgPool;
use uuid::Uuid;
use verzo_360_api::{
    integrations::{
        capability::{
            CreateOutcome, Cursor, ErrorClass, NewPo, NewPoLine, PurchaseOrderSink,
            PurchaseRequestSource, SourceState,
        },
        providers::office::{
            Client,
            wf01::{BASE_UNIT, Sink},
        },
    },
    permission_port::Actor,
};

fn dec(s: &str) -> Decimal {
    s.parse().unwrap()
}

async fn owner(pool: &PgPool, ws: Uuid) -> Uuid {
    sqlx::query_scalar("SELECT created_by_user_id FROM workspaces WHERE id = $1")
        .bind(ws)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn user(pool: &PgPool, email: &str) -> Uuid {
    sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(email)
        .fetch_one(pool)
        .await
        .unwrap()
}

fn actor(user_id: Uuid) -> Option<Actor> {
    Some(Actor {
        user_id,
        execution_id: None,
    })
}

fn po(ext: &str, ws: Uuid, supplier: &str, currency: &str, product: &str) -> NewPo {
    NewPo {
        external_id: ext.into(),
        vendor_id: supplier.into(),
        subsidiary_id: ws.to_string(),
        currency_id: currency.into(),
        location_id: None,
        lines: vec![NewPoLine {
            item_id: product.into(),
            unit_id: Some(BASE_UNIT.into()),
            quantity: dec("2.5"),
            rate: dec("1.23456"),
            date: None,
        }],
    }
}

async fn orders(pool: &PgPool, ws: Uuid) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM purchase_orders WHERE workspace_id = $1")
        .bind(ws)
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test]
async fn sink_creates_one_draft_per_external_ref_and_reads_it_back(pool: PgPool) {
    let w = world(pool.clone()).await;
    let ws: Uuid = w.api.ws.parse().unwrap();
    let sink = Sink {
        client: Client::new(pool.clone(), ws),
        actor: actor(owner(&pool, ws).await),
    };
    let order = po("wf01-corr-1", ws, &w.supplier, &w.eur, &w.wax);

    assert!(
        sink.find_by_external_id("wf01-corr-1")
            .await
            .unwrap()
            .is_none()
    );
    let CreateOutcome::Created { id, location } = sink.create(&order).await else {
        panic!("not created");
    };
    assert_eq!(location, None);

    let found = sink
        .find_by_external_id("wf01-corr-1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(found.id, id);
    assert_eq!(found.external_id.as_deref(), Some("wf01-corr-1"));
    assert_eq!(
        (found.vendor_id.as_str(), found.currency_id.as_str()),
        (w.supplier.as_str(), w.eur.as_str())
    );
    assert_eq!(found.subsidiary_id, ws.to_string());
    assert_eq!(found.lines.len(), 1);
    assert_eq!(found.lines[0].item_id, w.wax);
    assert_eq!(found.lines[0].unit_id.as_deref(), Some(BASE_UNIT));
    assert_eq!(
        (found.lines[0].quantity, found.lines[0].rate),
        (dec("2.5"), dec("1.23456"))
    );
    // 2.5 × 1.23456 = 3.0864 → 309 cents, summed and scaled in SQL.
    assert_eq!(found.untaxed, Some(dec("3.09")));
    assert_eq!(found.tax, None);
    assert_eq!(sink.read(&id).await.unwrap().id, id);

    let CreateOutcome::Conflict(e) = sink.create(&order).await else {
        panic!("second create must conflict");
    };
    assert_eq!(e.class, ErrorClass::Conflict);
    assert_eq!(orders(&pool, ws).await, 1, "the conflict rolled back");
    let state: String = sqlx::query_scalar("SELECT state FROM purchase_orders WHERE id = $1::uuid")
        .bind(&id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(state, "draft");
}

#[sqlx::test]
async fn sink_refuses_without_the_approver_grant_and_writes_nothing(pool: PgPool) {
    let w = world(pool.clone()).await;
    let ws: Uuid = w.api.ws.parse().unwrap();
    member_with(
        &w.api.app,
        &pool,
        &w.api.ws,
        "carl@example.com",
        &["purchaseorder.get"],
    )
    .await;
    let carl = user(&pool, "carl@example.com").await;
    let order = po("wf01-corr-2", ws, &w.supplier, &w.eur, &w.wax);
    let client = Client::new(pool.clone(), ws);

    for who in [None, actor(carl)] {
        let sink = Sink {
            client: client.clone(),
            actor: who,
        };
        let CreateOutcome::Rejected(e) = sink.create(&order).await else {
            panic!("must be refused");
        };
        assert_eq!(e.class, ErrorClass::Permission, "{e:?}");
    }

    let sink = Sink {
        client: client.clone(),
        actor: actor(owner(&pool, ws).await),
    };
    let mut elsewhere = po("wf01-corr-3", ws, &w.supplier, &w.eur, &w.wax);
    elsewhere.subsidiary_id = Uuid::now_v7().to_string();
    let CreateOutcome::Rejected(e) = sink.create(&elsewhere).await else {
        panic!("foreign company must be refused");
    };
    assert_eq!(e.class, ErrorClass::Validation);

    let bad = po(
        "wf01-corr-4",
        ws,
        &Uuid::now_v7().to_string(),
        &w.eur,
        &w.wax,
    );
    let CreateOutcome::Rejected(e) = sink.create(&bad).await else {
        panic!("unknown supplier must be refused");
    };
    assert_eq!(e.class, ErrorClass::Validation);
    assert!(e.detail.contains("supplier"), "{}", e.detail);
    assert_eq!(orders(&pool, ws).await, 0);
}

#[sqlx::test]
async fn sink_and_source_never_see_another_workspace(pool: PgPool) {
    let w = world(pool.clone()).await;
    let ws: Uuid = w.api.ws.parse().unwrap();
    let mine = Sink {
        client: Client::new(pool.clone(), ws),
        actor: actor(owner(&pool, ws).await),
    };
    let CreateOutcome::Created { id, .. } = mine
        .create(&po("wf01-corr-5", ws, &w.supplier, &w.eur, &w.wax))
        .await
    else {
        panic!("not created");
    };
    let (_, other) = signup(&w.api.app, "zed@example.com", "zedco").await;
    let other: Uuid = other.parse().unwrap();
    let theirs = Sink {
        client: Client::new(pool.clone(), other),
        actor: actor(owner(&pool, other).await),
    };
    assert!(
        theirs
            .find_by_external_id("wf01-corr-5")
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(
        theirs.read(&id).await.err().map(|e| e.class),
        Some(ErrorClass::NotFound)
    );
    let source = Client::new(pool.clone(), other);
    let (found, gone) = source.read(std::slice::from_ref(&id)).await.unwrap();
    assert!(found.is_empty());
    assert_eq!(gone, [id]);
    assert!(
        source
            .list_eligible_ids(&ws.to_string(), "", 10)
            .await
            .unwrap()
            .is_empty(),
        "another workspace's company id lists nothing"
    );
}

#[sqlx::test]
async fn source_lists_drafts_by_text_cursor_and_reads_them_as_requests(pool: PgPool) {
    let w = world(pool.clone()).await;
    let ws: Uuid = w.api.ws.parse().unwrap();
    let sink = Sink {
        client: Client::new(pool.clone(), ws),
        actor: actor(owner(&pool, ws).await),
    };
    let mut ids = vec![];
    for ext in ["a", "b"] {
        let CreateOutcome::Created { id, .. } =
            sink.create(&po(ext, ws, &w.supplier, &w.eur, &w.wax)).await
        else {
            panic!("not created");
        };
        ids.push(id);
    }
    let source = Client::new(pool.clone(), ws);
    let company = [ws.to_string()];

    let mut cursor = Cursor {
        ts: chrono::DateTime::UNIX_EPOCH,
        id: String::new(),
    };
    let mut seen = vec![];
    loop {
        let page = source.list_changed(&company, &cursor, 1).await.unwrap();
        seen.extend(page.items.iter().map(|i| i.id.clone()));
        match page.next {
            Some(next) => cursor = next,
            None => break,
        }
    }
    assert_eq!(seen, ids, "one page per draft, oldest first, no repeats");

    let all = source.list_eligible_ids(&company[0], "", 10).await.unwrap();
    assert_eq!(all, ids, "uuidv7 text order is creation order");
    let rest = source
        .list_eligible_ids(&company[0], &ids[0], 10)
        .await
        .unwrap();
    assert_eq!(rest, ids[1..]);

    let (found, gone) = source.read(&ids).await.unwrap();
    assert!(gone.is_empty());
    let r = &found[0];
    assert!(matches!(r.state, SourceState::Draft));
    assert_eq!(r.company_id, ws.to_string());
    assert_eq!(r.vendor_id, w.supplier);
    assert_eq!(r.lines[0].uom_id, BASE_UNIT);
    assert_eq!(r.lines[0].subtotal, dec("3.09"));
    assert_eq!(
        (r.amount_untaxed, r.amount_total),
        (dec("3.09"), dec("3.09"))
    );

    let controls = source
        .read_controls(&[ws.to_string(), "other".into()])
        .await
        .unwrap();
    assert_eq!(controls.len(), 1);
    assert!(controls[0].two_step && controls[0].threshold_zero);

    sqlx::query("UPDATE purchase_orders SET state = 'cancelled', cancelled_at = now(), cancelled_by = created_by, cancel_reason = 'test' WHERE id = $1::uuid")
        .bind(&ids[0])
        .execute(&pool)
        .await
        .unwrap();
    let (found, _) = source.read(&ids[..1]).await.unwrap();
    assert!(matches!(found[0].state, SourceState::Cancelled));
    assert_eq!(
        source.list_eligible_ids(&company[0], "", 10).await.unwrap(),
        ids[1..],
        "only drafts are requests"
    );
}
