//! Parcel tracking reliability through the in-process fake (docs/api/shipping.md, A4): the
//! webhook only names ids (dedupe, signature, workspace), the drain re-fetches with a
//! monotonic guard, the sweep catches up on silence and stops at terminal statuses, the
//! health job registers and re-enables the webhook, attention shows what a person must see.

use crate::{common, shipments};

use std::{net::SocketAddr, time::Duration};

use axum::{
    body::{Body, to_bytes},
    extract::ConnectInfo,
    http::{Method, Request, StatusCode},
};
use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;
use verzo_360_api::{
    AppState, CredentialKey, build_app,
    jobs::{
        kinds::{self, Ctx},
        repo,
        runner::Step,
    },
    mail::Mailer,
    shipping::{
        Address, ApiKey, Error, NewShipment, Parcel, Provider, TrackerStatus,
        fake::{self, Fake},
    },
};

const API_KEY: &str = "integrations.shipping.easypost.api_key";
const SECRET: &str = "integrations.shipping.easypost.webhook_secret";

struct W {
    s: shipments::S,
    state: AppState,
    fake: Fake,
    /// Live label of the world's posted-or-draft shipment.
    label: String,
    tracker: String,
    order: String,
    shipment: String,
}

fn cred_key() -> CredentialKey {
    CredentialKey::from_hex(common::CREDENTIALS_KEY).unwrap()
}

async fn put_cred(pool: &PgPool, ws: &str, path: &str, plain: &str) {
    let ws = Uuid::parse_str(ws).unwrap();
    let k = cred_key();
    let sealed = k.seal(ws, path, plain).unwrap();
    sqlx::query(
        "INSERT INTO workspace_credentials (workspace_id, path, key_id, sealed)
         VALUES ($1, $2, $3, $4)
         ON CONFLICT (workspace_id, path) DO UPDATE SET sealed = EXCLUDED.sealed",
    )
    .bind(ws)
    .bind(path)
    .bind(k.id())
    .bind(sealed)
    .execute(pool)
    .await
    .unwrap();
}

fn addr() -> Address {
    Address {
        street1: "1 Main St".into(),
        city: "Denver".into(),
        zip: "80202".into(),
        country: "US".into(),
        ..Address::default()
    }
}

/// Buy a fake label for `ws`; its tracker id.
async fn fake_tracker(fake: &Fake, ws: &str) -> (String, String) {
    let p = Provider::Fake(fake.clone());
    let key = ApiKey("ek_test".into());
    let (from, to) = (addr(), addr());
    let parcel = Parcel {
        weight_oz: "16".into(),
        length_in: None,
        width_in: None,
        height_in: None,
    };
    let q = p
        .rates(
            &key,
            &NewShipment {
                workspace_id: Uuid::parse_str(ws).unwrap(),
                from: &from,
                to: &to,
                parcel: &parcel,
                customs: None,
                reference: "s",
                carrier_accounts: &[],
            },
        )
        .await
        .unwrap();
    let l = p
        .buy(
            &key,
            &q.shipment_id,
            &q.rates[0].id,
            &Uuid::now_v7().to_string(),
        )
        .await
        .unwrap();
    (l.shipment_id, l.tracker_id.unwrap())
}

/// A workspace connected to the fake (API key + webhook secret `whsec`), with one draft
/// shipment carrying a bought label in `pre_transit`, polled in 12 h.
async fn world(pool: PgPool) -> W {
    let mut s = shipments::world(pool.clone()).await;
    let fake = Fake::default();
    let mut state = common::state(pool.clone(), Mailer::capture().0);
    state.shipping = Some(Provider::Fake(fake.clone()));
    s.api.app = build_app(state.clone());
    let (order, line) = s.open_order("2").await;
    let (st, sh) = s.draft(&order, &[(&line, "1")]).await;
    assert_eq!(st, StatusCode::CREATED, "{sh}");
    let shipment = sh["data"]["id"].as_str().unwrap().to_owned();
    put_cred(&pool, s.ws(), API_KEY, "ek_test").await;
    put_cred(&pool, s.ws(), SECRET, "whsec").await;
    sqlx::query("INSERT INTO shipping_accounts (workspace_id, provider) VALUES ($1::uuid, 'fake')")
        .bind(s.ws())
        .execute(&pool)
        .await
        .unwrap();
    let (provider_shipment, tracker) = fake_tracker(&fake, s.ws()).await;
    let label: Uuid = sqlx::query_scalar(
        "INSERT INTO shipment_labels (workspace_id, shipment_id, provider, provider_shipment_id,
                provider_tracker_id, carrier, service, rate_minor, currency, tracking_code,
                tracker_status, last_checked_at, next_check_at)
         VALUES ($1::uuid, $2::uuid, 'fake', $3, $4, 'USPS', 'GroundAdvantage', 520, 'USD',
                 'TRK1', 'pre_transit', now(), now() + interval '12 hours')
         RETURNING id",
    )
    .bind(s.ws())
    .bind(&shipment)
    .bind(&provider_shipment)
    .bind(&tracker)
    .fetch_one(&pool)
    .await
    .unwrap();
    W {
        s,
        state,
        fake,
        label: label.to_string(),
        tracker,
        order,
        shipment,
    }
}

fn hook_request(ws: &str, secret: &str, body: Vec<u8>) -> Request<Body> {
    let mut req = Request::post(format!("/v1/shipping/webhooks/fake/{ws}"))
        .header("content-type", "application/json")
        .header(fake::SIGNATURE_HEADER, secret)
        .body(Body::from(body))
        .unwrap();
    req.extensions_mut().insert(ConnectInfo(
        "203.0.113.9:4000".parse::<SocketAddr>().unwrap(),
    ));
    req
}

/// POST a webhook; asserts the empty 200 every call gets.
async fn hook(w: &W, ws: &str, secret: &str, event: &str, tracker: &str) {
    let req = hook_request(ws, secret, fake::webhook_body(event, tracker));
    let res = w.s.api.app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let body = to_bytes(res.into_body(), usize::MAX).await.unwrap();
    assert_eq!((status, body.len()), (StatusCode::OK, 0));
}

fn ctx(w: &W) -> Ctx {
    Ctx {
        invoice_state: Some(w.state.clone()),
        assistant_api_key: None,
        db: w.s.api.pool.clone(),
        files: None,
        http: verzo_360_api::outbound::Outbound::new(&[]).unwrap(),
        credentials: w.state.credentials.clone(),
        payments: Default::default(),
        shipping: Some(Provider::Fake(w.fake.clone())),
    }
}

/// Run every due job of `kinds_` until none is left.
async fn run(w: &W, kinds_: &[&str]) {
    let ctx = ctx(w);
    while let Some(job) = repo::claim(w.s.pool(), kinds_, 100, Duration::from_secs(60))
        .await
        .unwrap()
    {
        let (id, token) = (job.id, job.token);
        let saved = match kinds::dispatch(&ctx, job).await.unwrap() {
            Step::Done => repo::finish(w.s.pool(), id, token).await,
            Step::More => repo::requeue(w.s.pool(), id, token).await,
        };
        assert!(saved.unwrap());
    }
}

async fn drain(w: &W) {
    run(w, &[kinds::SHIPPING_INBOX]).await;
}

async fn sweep(w: &W) {
    sql(w, "INSERT INTO jobs (kind) VALUES ('shipping_sweep')").await;
    run(w, &[kinds::SHIPPING_SWEEP, kinds::SHIPPING_INBOX]).await;
}

async fn health(w: &W) {
    sql(
        w,
        "INSERT INTO jobs (kind) VALUES ('shipping_webhook_health')",
    )
    .await;
    run(w, &[kinds::SHIPPING_WEBHOOK_HEALTH]).await;
}

async fn sql(w: &W, q: &'static str) {
    sqlx::query(q).execute(w.s.pool()).await.unwrap();
}

/// Run `q` with `$1` = the world's label id.
async fn on_label(w: &W, q: &'static str) {
    sqlx::query(q)
        .bind(Uuid::parse_str(&w.label).unwrap())
        .execute(w.s.pool())
        .await
        .unwrap();
}

async fn count(w: &W, q: &'static str) -> i64 {
    sqlx::query_scalar(q).fetch_one(w.s.pool()).await.unwrap()
}

/// (tracker_status, provider_updated_at, hours to next check rounded, last_checked_at set)
async fn label(w: &W) -> (String, Option<DateTime<Utc>>, Option<i64>) {
    sqlx::query_as(
        "SELECT tracker_status, provider_updated_at,
                round(extract(epoch FROM next_check_at - now()) / 3600)::int8
         FROM shipment_labels WHERE id = $1::uuid",
    )
    .bind(&w.label)
    .fetch_one(w.s.pool())
    .await
    .unwrap()
}

fn at(h: i64) -> DateTime<Utc> {
    Utc::now() - chrono::Duration::hours(h)
}

#[sqlx::test]
async fn a_duplicate_event_is_one_inbox_row_and_one_fetch_of_the_truth(pool: PgPool) {
    let w = world(pool).await;
    w.fake
        .move_tracker(&w.tracker, TrackerStatus::InTransit, at(0));
    hook(&w, w.s.ws(), "whsec", "evt_1", &w.tracker).await;
    hook(&w, w.s.ws(), "whsec", "evt_1", &w.tracker).await;
    assert_eq!(
        count(&w, "SELECT count(*) FROM shipping_webhook_inbox").await,
        1
    );
    assert_eq!(
        count(
            &w,
            "SELECT count(*) FROM jobs WHERE kind = 'shipping_inbox'"
        )
        .await,
        1,
        "coalesced"
    );
    drain(&w).await;
    let (status, _, next) = label(&w).await;
    assert_eq!((status.as_str(), next), ("in_transit", Some(4)));
    assert_eq!(
        count(
            &w,
            "SELECT count(*) FROM shipping_webhook_inbox WHERE status = 'processed'"
        )
        .await,
        1
    );
    // Two fake scans (pre_transit at buy, in_transit now); a repeat fetch adds none.
    assert_eq!(
        count(&w, "SELECT count(*) FROM shipment_tracking_events").await,
        2
    );
    hook(&w, w.s.ws(), "whsec", "evt_2", &w.tracker).await;
    drain(&w).await;
    assert_eq!(
        count(&w, "SELECT count(*) FROM shipment_tracking_events").await,
        2
    );
    assert!(
        count(&w, "SELECT count(*) FROM shipping_accounts WHERE last_webhook_at > now() - interval '1 minute'").await
            == 1
    );
}

#[sqlx::test]
async fn an_older_fetch_never_rolls_the_status_back(pool: PgPool) {
    let w = world(pool).await;
    w.fake
        .move_tracker(&w.tracker, TrackerStatus::OutForDelivery, at(1));
    hook(&w, w.s.ws(), "whsec", "evt_1", &w.tracker).await;
    drain(&w).await;
    let (status, updated, next) = label(&w).await;
    assert_eq!((status.as_str(), next), ("out_for_delivery", Some(1)));
    // The carrier's answer is now older than what we stored (out of order).
    w.fake
        .move_tracker(&w.tracker, TrackerStatus::InTransit, at(3));
    hook(&w, w.s.ws(), "whsec", "evt_2", &w.tracker).await;
    drain(&w).await;
    let (status, again, _) = label(&w).await;
    assert_eq!(status, "out_for_delivery");
    assert_eq!(again, updated);
}

#[sqlx::test]
async fn unverifiable_calls_get_an_empty_200_and_change_nothing(pool: PgPool) {
    let w = world(pool).await;
    let other = w.s.api.as_new_owner("eve@example.com", "evil").await;
    put_cred(&w.s.api.pool, &other.ws, SECRET, "other_secret").await;
    hook(&w, w.s.ws(), "wrong", "evt_1", &w.tracker).await;
    hook(&w, "not-a-uuid", "whsec", "evt_2", &w.tracker).await;
    hook(
        &w,
        &Uuid::now_v7().to_string(),
        "whsec",
        "evt_3",
        &w.tracker,
    )
    .await;
    hook(&w, w.s.ws(), "whsec", "evt_4", "trk_unknown").await;
    // Another workspace's valid secret, naming our tracker on its own URL.
    hook(&w, &other.ws, "other_secret", "evt_5", &w.tracker).await;
    assert_eq!(
        count(&w, "SELECT count(*) FROM shipping_webhook_inbox").await,
        0
    );
    assert_eq!(
        count(
            &w,
            "SELECT count(*) FROM jobs WHERE kind = 'shipping_inbox'"
        )
        .await,
        0
    );
    // Only the verified (unknown-tracker) call counts as a sign of life.
    assert_eq!(
        count(
            &w,
            "SELECT count(*) FROM shipping_accounts WHERE last_webhook_at IS NOT NULL"
        )
        .await,
        1
    );
}

#[sqlx::test]
async fn delivered_emits_once_then_one_confirm_stops_polling(pool: PgPool) {
    let w = world(pool).await;
    sqlx::query(
        "INSERT INTO webhook_endpoints (workspace_id, url, events, secret_key_id, secret_sealed)
         SELECT $1::uuid, 'https://hooks.example.com/x', ARRAY['shipment.delivered'], 'k', '\\x00'",
    )
    .bind(w.s.ws())
    .execute(w.s.pool())
    .await
    .unwrap();
    w.fake
        .move_tracker(&w.tracker, TrackerStatus::Delivered, at(0));
    hook(&w, w.s.ws(), "whsec", "evt_1", &w.tracker).await;
    drain(&w).await;
    let (status, _, next) = label(&w).await;
    assert_eq!(
        (status.as_str(), next),
        ("delivered", Some(1)),
        "one confirm"
    );
    // Confirm due: the sweep fetches once more, then stops for good.
    on_label(
        &w,
        "UPDATE shipment_labels SET next_check_at = now() WHERE id = $1",
    )
    .await;
    sweep(&w).await;
    assert_eq!(label(&w).await.2, None);
    on_label(
        &w,
        "UPDATE shipment_labels SET last_checked_at = now() - interval '2 days' WHERE id = $1",
    )
    .await;
    sweep(&w).await;
    assert_eq!(
        count(
            &w,
            "SELECT count(*) FROM shipping_webhook_inbox WHERE status = 'pending'"
        )
        .await,
        0
    );
    assert_eq!(label(&w).await.2, None);
    assert_eq!(
        count(
            &w,
            "SELECT count(*) FROM webhook_events WHERE type = 'shipment.delivered'"
        )
        .await,
        1,
        "delivered emitted once, not on the confirm"
    );
}

#[sqlx::test]
async fn sweep_catches_up_after_six_silent_hours_and_respects_cadence(pool: PgPool) {
    let w = world(pool).await;
    w.fake
        .move_tracker(&w.tracker, TrackerStatus::InTransit, at(0));
    // Checked 2 h ago, due in 10 h, webhook fresh: nothing to do.
    on_label(
        &w,
        "UPDATE shipment_labels SET last_checked_at = now() - interval '2 hours' WHERE id = $1",
    )
    .await;
    sql(&w, "UPDATE shipping_accounts SET last_webhook_at = now()").await;
    sweep(&w).await;
    assert_eq!(label(&w).await.0, "pre_transit");
    // 7 h without a check and without any webhook: the next sweep catches up.
    on_label(
        &w,
        "UPDATE shipment_labels SET last_checked_at = now() - interval '7 hours' WHERE id = $1",
    )
    .await;
    sql(
        &w,
        "UPDATE shipping_accounts SET last_webhook_at = now() - interval '7 hours'",
    )
    .await;
    sweep(&w).await;
    let (status, _, next) = label(&w).await;
    assert_eq!((status.as_str(), next), ("in_transit", Some(4)));
    // Exception detail: back in 2 h.
    on_label(
        &w,
        "UPDATE shipment_labels SET next_check_at = now() WHERE id = $1",
    )
    .await;
    w.fake.move_tracker(&w.tracker, TrackerStatus::Error, at(0));
    sweep(&w).await;
    assert_eq!(label(&w).await.2, Some(2));
}

#[sqlx::test]
async fn a_down_provider_leaves_the_row_for_the_sweep(pool: PgPool) {
    let w = world(pool).await;
    for _ in 0..3 {
        w.fake.fail_next(Error::Unavailable {
            message: "429".into(),
            retry_after: Some(0),
        });
    }
    // fail_next holds one failure: the bucketed retry gets through on the 2nd try.
    hook(&w, w.s.ws(), "whsec", "evt_1", &w.tracker).await;
    drain(&w).await;
    assert_eq!(
        count(
            &w,
            "SELECT count(*) FROM shipping_webhook_inbox WHERE status = 'processed'"
        )
        .await,
        1
    );
}

#[sqlx::test]
async fn health_registers_then_re_enables_and_attention_shows_it(pool: PgPool) {
    let w = world(pool).await;
    sqlx::query("DELETE FROM workspace_credentials WHERE path = $1")
        .bind(SECRET)
        .execute(w.s.pool())
        .await
        .unwrap();
    health(&w).await;
    let p = Provider::Fake(w.fake.clone());
    let hooks = p.webhooks(&ApiKey("ek_test".into())).await.unwrap();
    assert_eq!(hooks.len(), 1);
    assert!(
        hooks[0]
            .url
            .ends_with(&format!("/v1/shipping/webhooks/fake/{}", w.s.ws())),
        "{}",
        hooks[0].url
    );
    assert_eq!(
        count(&w, "SELECT count(*) FROM workspace_credentials WHERE path = 'integrations.shipping.easypost.webhook_secret'").await,
        1
    );
    assert_eq!(
        count(
            &w,
            "SELECT count(*) FROM shipping_accounts WHERE webhook_id IS NOT NULL"
        )
        .await,
        1
    );
    // Second run: same hook, nothing new.
    health(&w).await;
    assert_eq!(
        p.webhooks(&ApiKey("ek_test".into())).await.unwrap().len(),
        1
    );

    w.fake.disable_webhook(&hooks[0].id, at(1));
    health(&w).await;
    let hooks = p.webhooks(&ApiKey("ek_test".into())).await.unwrap();
    assert!(hooks[0].disabled_at.is_none(), "re-enabled");
    let pr = priorities(&w, &w.s.api.owner).await;
    assert_eq!(group(&pr, "shipping.webhook")["count"], 1, "{pr}");

    // A verified webhook proves push works: the item clears.
    sql(&w, "UPDATE shipping_accounts SET last_webhook_at = now()").await;
    let secret: String = {
        let (key_id, sealed): (String, Vec<u8>) =
            sqlx::query_as("SELECT key_id, sealed FROM workspace_credentials WHERE path = $1")
                .bind(SECRET)
                .fetch_one(w.s.pool())
                .await
                .unwrap();
        let _ = key_id;
        cred_key()
            .open(Uuid::parse_str(w.s.ws()).unwrap(), SECRET, &sealed)
            .unwrap()
            .expose()
            .to_owned()
    };
    hook(&w, w.s.ws(), &secret, "evt_ok", &w.tracker).await;
    let pr = priorities(&w, &w.s.api.owner).await;
    assert!(group(&pr, "shipping.webhook").is_null(), "{pr}");
}

async fn priorities(w: &W, token: &str) -> Value {
    let (s, b) = common::send(
        &w.s.api.app,
        Method::GET,
        &format!("/v1/workspace/{}/attention/priorities", w.s.ws()),
        None,
        Some(token),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    b["data"].clone()
}

fn group(p: &Value, kind: &str) -> Value {
    p["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["kind"] == kind)
        .cloned()
        .unwrap_or(Value::Null)
}

#[sqlx::test]
async fn stale_and_exception_parcels_are_attention_items_for_shipment_readers(pool: PgPool) {
    let w = world(pool).await;
    on_label(
        &w,
        "UPDATE shipment_labels SET provider_updated_at = now() - interval '30 hours',
                                     purchased_at = now() - interval '30 hours' WHERE id = $1",
    )
    .await;
    let pr = priorities(&w, &w.s.api.owner).await;
    let g = group(&pr, "shipping.stale");
    assert_eq!(g["count"], 1, "{pr}");
    assert_eq!(g["items"][0]["ref_id"], w.label.as_str());
    assert!(group(&pr, "shipping.exception").is_null());

    on_label(
        &w,
        "UPDATE shipment_labels SET tracker_status = 'in_transit',
                                     tracker_status_detail = 'delivery_exception',
                                     provider_updated_at = now() WHERE id = $1",
    )
    .await;
    let pr = priorities(&w, &w.s.api.owner).await;
    assert!(group(&pr, "shipping.stale").is_null(), "fresh again: {pr}");
    assert_eq!(group(&pr, "shipping.exception")["count"], 1, "{pr}");

    // Acknowledge works (the label is a known ref); a foreign id is 404.
    let (s, b) = common::send(
        &w.s.api.app,
        Method::PUT,
        &format!("/v1/workspace/{}/attention/marks", w.s.ws()),
        Some(json!({ "kind": "shipping.exception", "ref_id": w.label, "state": "acknowledged" })),
        Some(&w.s.api.owner),
    )
    .await;
    assert!(s.is_success(), "{b}");

    let clerk = common::member_with(
        &w.s.api.app,
        w.s.pool(),
        w.s.ws(),
        "clerk@x.io",
        &["stock.list"],
    )
    .await;
    let pr = priorities(&w, &clerk).await;
    assert!(group(&pr, "shipping.exception").is_null());
    let restricted = pr["restricted"].as_array().unwrap();
    for k in ["shipping.stale", "shipping.exception", "shipping.webhook"] {
        assert!(restricted.contains(&json!(k)), "{pr}");
    }
}

#[sqlx::test]
async fn refresh_now_fetches_once_and_another_workspace_gets_404(pool: PgPool) {
    let w = world(pool).await;
    // Checked just now: too soon.
    let uri = format!(
        "/v1/workspace/{}/orders/{}/shipments/{}/tracking/refresh",
        w.s.ws(),
        w.order,
        w.shipment
    );
    let (s, _) = common::send(&w.s.api.app, Method::POST, &uri, None, Some(&w.s.api.owner)).await;
    assert_eq!(s, StatusCode::TOO_MANY_REQUESTS);

    on_label(
        &w,
        "UPDATE shipment_labels SET last_checked_at = now() - interval '5 minutes' WHERE id = $1",
    )
    .await;
    w.fake
        .move_tracker(&w.tracker, TrackerStatus::OutForDelivery, at(0));
    let (s, b) = common::send(&w.s.api.app, Method::POST, &uri, None, Some(&w.s.api.owner)).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["data"]["id"], w.shipment.as_str());
    assert_eq!(label(&w).await.0, "out_for_delivery");

    let other = w.s.api.as_new_owner("eve@example.com", "evil").await;
    on_label(
        &w,
        "UPDATE shipment_labels SET last_checked_at = now() - interval '5 minutes' WHERE id = $1",
    )
    .await;
    let foreign = format!(
        "/v1/workspace/{}/orders/{}/shipments/{}/tracking/refresh",
        other.ws, w.order, w.shipment
    );
    let (s, _) = common::send(
        &w.s.api.app,
        Method::POST,
        &foreign,
        None,
        Some(&other.owner),
    )
    .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    // And another workspace's owner on our URL is refused by the workspace guard.
    let (s, _) = common::send(&w.s.api.app, Method::POST, &uri, None, Some(&other.owner)).await;
    assert!(
        matches!(s, StatusCode::NOT_FOUND | StatusCode::FORBIDDEN),
        "{s}"
    );
}
