//! EasyPost adapter against a local fake EasyPost (an axum server on loopback): Basic auth with
//! the workspace key, rates with address check, buy (and the re-buy that finds the postage
//! already there), label download, void, shipment and tracker fetch, webhooks create / list /
//! re-enable, and EasyPost's error codes mapped to retry or not (`Retry-After` carried).

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{
    Json, Router,
    body::Bytes,
    extract::{Path, Query, State},
    http::{HeaderMap, HeaderValue, StatusCode, header::RETRY_AFTER},
    response::{IntoResponse, Response},
    routing::{get, patch, post},
};
use base64::Engine;
use serde_json::{Value, json};
use uuid::Uuid;
use verzo_360_api::shipping::{
    Address, ApiKey, Customs, CustomsItem, Error, LabelFormat, NewShipment, Parcel, Provider,
    TrackerStatus, VoidStatus,
    easypost::{EasyPost, sign_v1},
};

const KEY: &str = "EZTK_workspace_key";

/// One request the fake saw: (method, path, body).
type Seen = (String, String, Value);

#[derive(Default)]
struct FakeState {
    seen: Vec<Seen>,
    /// Next answer replaces the route's: (status, Retry-After, body).
    next: Option<(u16, Option<&'static str>, Value)>,
    /// Shipment id → bought.
    bought: HashMap<String, bool>,
    disabled: bool,
}

#[derive(Clone, Default)]
struct Fake {
    state: Arc<Mutex<FakeState>>,
    url: Arc<Mutex<String>>,
}

impl Fake {
    fn s(&self) -> std::sync::MutexGuard<'_, FakeState> {
        self.state.lock().unwrap()
    }
    fn seen(&self) -> Vec<Seen> {
        self.s().seen.clone()
    }
    fn next(&self, status: u16, retry_after: Option<&'static str>, body: Value) {
        self.s().next = Some((status, retry_after, body));
    }
    /// Records the call; Some = a refusal (bad key) or a scripted answer to send instead.
    fn gate(&self, method: &str, path: String, h: &HeaderMap, body: &[u8]) -> Option<Response> {
        let body = serde_json::from_slice(body).unwrap_or(Value::Null);
        let mut s = self.s();
        s.seen.push((method.into(), path, body));
        let want = format!(
            "Basic {}",
            base64::engine::general_purpose::STANDARD.encode(format!("{KEY}:"))
        );
        if h.get("authorization").and_then(|v| v.to_str().ok()) != Some(want.as_str()) {
            let err =
                json!({ "error": { "code": "APIKEY.INACTIVE", "message": "Invalid API key." } });
            return Some((StatusCode::UNAUTHORIZED, Json(err)).into_response());
        }
        let (status, retry, body) = s.next.take()?;
        let mut res = (StatusCode::from_u16(status).unwrap(), Json(body)).into_response();
        if let Some(r) = retry {
            res.headers_mut()
                .insert(RETRY_AFTER, HeaderValue::from_static(r));
        }
        Some(res)
    }
    fn shipment(&self, id: &str) -> Value {
        let bought = self.s().bought.get(id).copied().unwrap_or(false);
        let base = self.url.lock().unwrap().clone();
        let rate = |rid: &str, carrier: &str, service: &str, amount: &str, days: Value| {
            json!({ "id": rid, "object": "Rate", "carrier": carrier, "service": service,
                    "rate": amount, "currency": "USD", "delivery_days": days,
                    "est_delivery_days": 6, "shipment_id": id })
        };
        let mut v = json!({
            "id": id, "object": "Shipment",
            "to_address": { "id": "adr_1", "verifications": { "delivery": {
                "success": true, "errors": [], "details": {} } } },
            "rates": [
                rate("rate_ground", "USPS", "GroundAdvantage", "5.20", json!(5)),
                rate("rate_express", "UPS", "NextDayAir", "31.75", Value::Null),
            ],
            "selected_rate": null, "postage_label": null, "tracker": null, "tracking_code": null,
        });
        if bought {
            v["selected_rate"] = rate("rate_ground", "USPS", "GroundAdvantage", "5.20", json!(5));
            v["tracking_code"] = json!("9400100000000000000001");
            v["postage_label"] = json!({ "label_url": format!("{base}/files/label.png"),
                                         "label_pdf_url": null, "label_zpl_url": null });
            v["tracker"] = json!({ "id": "trk_1", "public_url": "https://track.easypost.com/x" });
        }
        v
    }
}

type Answer = Response;

async fn create_shipment(State(f): State<Fake>, h: HeaderMap, body: Bytes) -> Answer {
    if let Some(r) = f.gate("POST", "/v2/shipments".into(), &h, &body) {
        return r;
    }
    f.s().bought.insert("shp_1".into(), false);
    (StatusCode::CREATED, Json(f.shipment("shp_1"))).into_response()
}

async fn get_shipment(State(f): State<Fake>, Path(id): Path<String>, h: HeaderMap) -> Answer {
    if let Some(r) = f.gate("GET", format!("/v2/shipments/{id}"), &h, &[]) {
        return r;
    }
    if !f.s().bought.contains_key(&id) {
        let err = json!({ "error": { "code": "NOT_FOUND", "message": "not found" } });
        return (StatusCode::NOT_FOUND, Json(err)).into_response();
    }
    Json(f.shipment(&id)).into_response()
}

async fn buy(State(f): State<Fake>, Path(id): Path<String>, h: HeaderMap, body: Bytes) -> Answer {
    if let Some(r) = f.gate("POST", format!("/v2/shipments/{id}/buy"), &h, &body) {
        return r;
    }
    if f.s().bought.insert(id.clone(), true) == Some(true) {
        let err = json!({ "error": { "code": "SHIPMENT.POSTAGE.EXISTS",
                                     "message": "Postage already exists for this shipment." } });
        return (StatusCode::UNPROCESSABLE_ENTITY, Json(err)).into_response();
    }
    Json(f.shipment(&id)).into_response()
}

async fn label(
    State(f): State<Fake>,
    Path(id): Path<String>,
    Query(q): Query<HashMap<String, String>>,
    h: HeaderMap,
) -> Answer {
    let fmt = q.get("file_format").cloned().unwrap_or_default();
    if let Some(r) = f.gate("GET", format!("/v2/shipments/{id}/label?{fmt}"), &h, &[]) {
        return r;
    }
    let mut v = f.shipment(&id);
    let base = f.url.lock().unwrap().clone();
    let field = format!("label_{}_url", fmt.to_ascii_lowercase());
    v["postage_label"][field] = json!(format!("{base}/files/label.{}", fmt.to_ascii_lowercase()));
    Json(v).into_response()
}

async fn file(Path(name): Path<String>, h: HeaderMap) -> Answer {
    // Label files live on a public file host: no API key goes there.
    assert!(
        h.get("authorization").is_none(),
        "key sent to the file host"
    );
    format!("file:{name}").into_response()
}

async fn refund(State(f): State<Fake>, Path(id): Path<String>, h: HeaderMap) -> Answer {
    if let Some(r) = f.gate("POST", format!("/v2/shipments/{id}/refund"), &h, &[]) {
        return r;
    }
    let mut v = f.shipment(&id);
    v["refund_status"] = json!("submitted");
    Json(v).into_response()
}

async fn tracker(State(f): State<Fake>, Path(id): Path<String>, h: HeaderMap) -> Answer {
    if let Some(r) = f.gate("GET", format!("/v2/trackers/{id}"), &h, &[]) {
        return r;
    }
    Json(json!({
        "id": id, "object": "Tracker", "tracking_code": "9400100000000000000001",
        "status": "in_transit", "status_detail": "arrived_at_facility",
        "updated_at": "2026-12-09T10:00:00Z", "public_url": "https://track.easypost.com/x",
        "tracking_details": [
            { "datetime": "2026-12-08T09:00:00Z", "status": "pre_transit",
              "status_detail": "label_created", "message": "Label created",
              "tracking_location": { "city": null, "country": null } },
            { "datetime": "2026-12-09T10:00:00Z", "status": "in_transit",
              "status_detail": "arrived_at_facility", "message": "Arrived at facility",
              "tracking_location": { "city": "DENVER", "country": "US" } },
        ],
    }))
    .into_response()
}

fn hook(f: &Fake) -> Value {
    let disabled = if f.s().disabled {
        json!("2026-12-09T08:00:00Z")
    } else {
        Value::Null
    };
    json!({ "id": "hook_1", "object": "Webhook", "mode": "test",
            "url": "https://sayla.example/v1/shipping/webhooks/easypost/ws", "disabled_at": disabled })
}

async fn webhooks(State(f): State<Fake>, h: HeaderMap) -> Answer {
    if let Some(r) = f.gate("GET", "/v2/webhooks".into(), &h, &[]) {
        return r;
    }
    Json(json!({ "webhooks": [hook(&f)] })).into_response()
}

async fn create_webhook(State(f): State<Fake>, h: HeaderMap, body: Bytes) -> Answer {
    if let Some(r) = f.gate("POST", "/v2/webhooks".into(), &h, &body) {
        return r;
    }
    (StatusCode::CREATED, Json(hook(&f))).into_response()
}

async fn enable_webhook(
    State(f): State<Fake>,
    Path(id): Path<String>,
    h: HeaderMap,
    body: Bytes,
) -> Answer {
    if let Some(r) = f.gate("PATCH", format!("/v2/webhooks/{id}"), &h, &body) {
        return r;
    }
    f.s().disabled = false;
    Json(hook(&f)).into_response()
}

/// The fake on a loopback port, and the adapter pointed at it.
async fn start() -> (Fake, Provider) {
    let fake = Fake::default();
    let app = Router::new()
        .route("/v2/shipments", post(create_shipment))
        .route("/v2/shipments/{id}", get(get_shipment))
        .route("/v2/shipments/{id}/buy", post(buy))
        .route("/v2/shipments/{id}/label", get(label))
        .route("/v2/shipments/{id}/refund", post(refund))
        .route("/v2/trackers/{id}", get(tracker))
        .route("/v2/webhooks", get(webhooks).post(create_webhook))
        .route("/v2/webhooks/{id}", patch(enable_webhook))
        .route("/files/{name}", get(file))
        .with_state(fake.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    *fake.url.lock().unwrap() = url.clone();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let ep = EasyPost::new(&url)
        .unwrap()
        .with_timeout(Duration::from_millis(500));
    (fake, Provider::EasyPost(ep))
}

fn key() -> ApiKey {
    ApiKey(KEY.into())
}

fn addr(country: &str) -> Address {
    Address {
        name: Some("Ada".into()),
        street1: "1 Main St".into(),
        city: "Denver".into(),
        state: Some("CO".into()),
        zip: "80202".into(),
        country: country.into(),
        ..Address::default()
    }
}

async fn quote(
    p: &Provider,
    accounts: &[String],
) -> Result<verzo_360_api::shipping::Quoted, Error> {
    let (from, to) = (addr("US"), addr("DE"));
    let parcel = Parcel {
        weight_oz: "35.3".into(),
        length_in: Some("10".into()),
        width_in: Some("8".into()),
        height_in: Some("4".into()),
    };
    let customs = Customs {
        signer: "Ada Lovelace".into(),
        items: vec![CustomsItem {
            description: "Honey".into(),
            quantity: 2,
            value: "25.00".into(),
            currency: "USD".into(),
            weight_oz: "32.0".into(),
            hs_tariff_number: "040900".into(),
            origin_country: "US".into(),
        }],
    };
    p.rates(
        &key(),
        &NewShipment {
            workspace_id: Uuid::nil(),
            from: &from,
            to: &to,
            parcel: &parcel,
            customs: Some(&customs),
            reference: "shipment-uuid",
            carrier_accounts: accounts,
        },
    )
    .await
}

#[tokio::test]
async fn rates_send_ounces_customs_and_accounts_and_read_the_address_check() {
    let (fake, p) = start().await;
    assert_eq!(p.name(), "easypost");
    let q = quote(&p, &["ca_1".into()]).await.unwrap();
    assert_eq!(q.shipment_id, "shp_1");
    assert!(q.address_ok, "{:?}", q.address_messages);
    assert_eq!(q.rates.len(), 2);
    let ground = &q.rates[0];
    assert_eq!(
        (
            ground.id.as_str(),
            ground.carrier.as_str(),
            ground.amount.as_str(),
            ground.currency.as_str(),
            ground.delivery_days
        ),
        ("rate_ground", "USPS", "5.20", "USD", Some(5))
    );
    // No delivery_days: est_delivery_days stands in.
    assert_eq!(q.rates[1].delivery_days, Some(6));
    let (method, path, body) = fake.seen().remove(0);
    assert_eq!((method.as_str(), path.as_str()), ("POST", "/v2/shipments"));
    let s = &body["shipment"];
    assert_eq!(s["parcel"]["weight"], "35.3");
    assert_eq!(s["parcel"]["length"], "10");
    assert_eq!(s["to_address"]["country"], "DE");
    assert_eq!(s["to_address"]["verify"], json!(true));
    assert_eq!(s["from_address"]["state"], "CO");
    assert_eq!(s["reference"], "shipment-uuid");
    assert_eq!(s["carrier_accounts"], json!(["ca_1"]));
    let c = &s["customs_info"];
    assert_eq!(c["customs_signer"], "Ada Lovelace");
    assert_eq!(c["eel_pfc"], "NOEEI 30.37(a)");
    assert_eq!(c["customs_items"][0]["hs_tariff_number"], "040900");
    assert_eq!(c["customs_items"][0]["value"], "25.00");
    assert_eq!(c["customs_items"][0]["weight"], "32.0");
    // EU orders ship DAP: duties paid at the door.
    assert_eq!(s["options"]["incoterm"], "DAP");
}

#[tokio::test]
async fn a_failed_delivery_check_is_reported_not_hidden() {
    let (fake, p) = start().await;
    let mut v = fake.shipment("shp_1");
    v["to_address"]["verifications"]["delivery"] = json!({ "success": false,
        "errors": [{ "code": "E.ADDRESS.NOT_FOUND", "message": "Address not found" }] });
    fake.next(201, None, v);
    let q = quote(&p, &[]).await.unwrap();
    assert!(!q.address_ok);
    assert_eq!(q.address_messages, vec!["Address not found".to_owned()]);
    // Empty list: the account's carriers, so the field is left out.
    assert!(
        fake.seen()[0].2["shipment"]
            .get("carrier_accounts")
            .is_none()
    );
}

#[tokio::test]
async fn more_than_sixty_carrier_accounts_are_refused_before_any_call() {
    let (fake, p) = start().await;
    let many: Vec<String> = (0..61).map(|i| format!("ca_{i}")).collect();
    assert!(matches!(quote(&p, &many).await, Err(Error::Refused(_))));
    assert!(fake.seen().is_empty());
}

#[tokio::test]
async fn buy_then_buy_again_returns_the_same_label_without_new_postage() {
    let (fake, p) = start().await;
    quote(&p, &[]).await.unwrap();
    let label = p
        .buy(&key(), "shp_1", "rate_ground", "idem-1")
        .await
        .unwrap();
    assert_eq!(label.tracking_code, "9400100000000000000001");
    assert_eq!(label.tracker_id.as_deref(), Some("trk_1"));
    assert_eq!(
        (label.carrier.as_str(), label.amount.as_str()),
        ("USPS", "5.20")
    );
    assert_eq!(
        label.public_url.as_deref(),
        Some("https://track.easypost.com/x")
    );
    let buy = &fake.seen()[1];
    assert_eq!(buy.1, "/v2/shipments/shp_1/buy");
    assert_eq!(buy.2, json!({ "rate": { "id": "rate_ground" } }));
    // A retried buy: EasyPost refuses, the adapter finds the postage it already bought.
    let again = p
        .buy(&key(), "shp_1", "rate_ground", "idem-1")
        .await
        .unwrap();
    assert_eq!(again, label);
    // Another rate on a bought shipment stays refused.
    let other = p.buy(&key(), "shp_1", "rate_express", "idem-2").await;
    assert!(matches!(other, Err(Error::Refused(m)) if m.contains("Postage already exists")));
    let state = p.shipment(&key(), "shp_1").await.unwrap();
    assert_eq!(state.label, Some(label));
}

#[tokio::test]
async fn label_files_convert_then_download_without_the_key() {
    let (fake, p) = start().await;
    quote(&p, &[]).await.unwrap();
    p.buy(&key(), "shp_1", "rate_ground", "k").await.unwrap();
    let pdf = p
        .label_file(&key(), "shp_1", LabelFormat::Pdf)
        .await
        .unwrap();
    assert_eq!(pdf, b"file:label.pdf");
    let zpl = p
        .label_file(&key(), "shp_1", LabelFormat::Zpl)
        .await
        .unwrap();
    assert_eq!(zpl, b"file:label.zpl");
    assert!(
        fake.seen()
            .iter()
            .any(|s| s.1 == "/v2/shipments/shp_1/label?ZPL")
    );
}

#[tokio::test]
async fn void_tracker_and_webhooks_map_easyposts_answers() {
    let (fake, p) = start().await;
    quote(&p, &[]).await.unwrap();
    p.buy(&key(), "shp_1", "rate_ground", "k").await.unwrap();
    assert_eq!(
        p.void(&key(), "shp_1").await.unwrap(),
        VoidStatus::Submitted
    );

    let t = p.tracker(&key(), "trk_1").await.unwrap();
    assert_eq!(t.status, TrackerStatus::InTransit);
    assert_eq!(t.status_detail.as_deref(), Some("arrived_at_facility"));
    assert_eq!(t.updated_at.to_rfc3339(), "2026-12-09T10:00:00+00:00");
    assert_eq!(t.details.len(), 2);
    assert_eq!(t.details[1].city.as_deref(), Some("DENVER"));
    assert_eq!(t.details[0].city, None);

    let w = p
        .create_webhook(&key(), "https://sayla.example/hook", "s3cret")
        .await
        .unwrap();
    assert_eq!(w.id, "hook_1");
    let sent = fake.seen().last().unwrap().2.clone();
    assert_eq!(
        sent,
        json!({ "webhook": { "url": "https://sayla.example/hook", "webhook_secret": "s3cret" } })
    );
    fake.s().disabled = true;
    let list = p.webhooks(&key()).await.unwrap();
    assert!(list[0].disabled_at.is_some());
    let w = p.enable_webhook(&key(), "hook_1").await.unwrap();
    assert!(w.disabled_at.is_none());
    let (m, path, _) = fake.seen().last().unwrap().clone();
    assert_eq!(
        (m.as_str(), path.as_str()),
        ("PATCH", "/v2/webhooks/hook_1")
    );
}

#[tokio::test]
async fn errors_map_to_retry_or_not() {
    let (fake, p) = start().await;
    let err = json!({ "error": { "code": "X", "message": "nope" } });
    fake.next(429, Some("7"), err.clone());
    assert_eq!(
        p.tracker(&key(), "trk_1").await.unwrap_err(),
        Error::Unavailable {
            message: "easypost answered 429 Too Many Requests".into(),
            retry_after: Some(7)
        }
    );
    // HTTP-date Retry-After is not read: the caller's backoff decides.
    fake.next(503, Some("Wed, 21 Oct 2026 07:28:00 GMT"), err.clone());
    assert!(matches!(
        p.tracker(&key(), "trk_1").await,
        Err(Error::Unavailable {
            retry_after: None,
            ..
        })
    ));
    fake.next(500, None, err.clone());
    assert!(matches!(
        p.webhooks(&key()).await,
        Err(Error::Unavailable { .. })
    ));
    fake.next(422, None, err.clone());
    assert_eq!(
        p.tracker(&key(), "trk_1").await.unwrap_err(),
        Error::Refused("nope".into())
    );
    fake.next(404, None, err);
    assert_eq!(
        p.tracker(&key(), "trk_1").await.unwrap_err(),
        Error::NotFound
    );
    // Wrong key: refused, and the key never shows in the message.
    let wrong = p
        .tracker(&ApiKey("EZTK_other".into()), "trk_1")
        .await
        .unwrap_err();
    assert_eq!(wrong, Error::Refused("Invalid API key.".into()));
    // Ids that would escape the path never leave the process.
    assert_eq!(
        p.tracker(&key(), "../webhooks").await.unwrap_err(),
        Error::NotFound
    );
    let before = fake.seen().len();
    assert_eq!(
        p.void(&key(), "shp_1/x").await.unwrap_err(),
        Error::NotFound
    );
    assert_eq!(fake.seen().len(), before);
}

#[tokio::test]
async fn a_dead_endpoint_is_unavailable() {
    let ep = EasyPost::new("http://127.0.0.1:9")
        .unwrap()
        .with_timeout(Duration::from_millis(300));
    let p = Provider::EasyPost(ep);
    assert!(matches!(
        p.tracker(&key(), "trk_1").await,
        Err(Error::Unavailable { .. })
    ));
}

#[tokio::test]
async fn webhook_events_need_the_workspace_signature() {
    let (_fake, p) = start().await;
    let body = br#"{"object":"Event","id":"evt_1","description":"tracker.updated","result":{"object":"Tracker","id":"trk_1"}}"#;
    let mut h = HeaderMap::new();
    h.insert("x-hmac-signature", sign_v1("s3cret", body).parse().unwrap());
    let ev = p.webhook_event("s3cret", &h, "/v1/x", body).unwrap();
    assert_eq!(
        (ev.event_id.as_str(), ev.tracker_id.as_str()),
        ("evt_1", "trk_1")
    );
    assert!(p.webhook_event("other", &h, "/v1/x", body).is_none());
    let not_tracker =
        br#"{"object":"Event","id":"evt_2","result":{"object":"Refund","id":"rfnd_1"}}"#;
    let mut h2 = HeaderMap::new();
    h2.insert(
        "x-hmac-signature",
        sign_v1("s3cret", not_tracker).parse().unwrap(),
    );
    assert!(
        p.webhook_event("s3cret", &h2, "/v1/x", not_tracker)
            .is_none()
    );
}
