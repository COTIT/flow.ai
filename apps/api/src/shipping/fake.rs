//! In-process shipping provider: no HTTP, state in memory, scriptable from tests (fail the
//! next call, move a tracker, disable a webhook, count buys per idempotency key). Selected only
//! by `SHIPPING_PROVIDER=fake` in debug builds; clones share one state. Stands in for the
//! EasyPost sandbox until a test key exists. Rates are fixed so tests can assert the pick.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard},
};

use axum::http::HeaderMap;
use chrono::{DateTime, Utc};
use uuid::Uuid;

use super::{
    ApiKey, Customs, Error, Label, LabelFormat, NewShipment, Parcel, Quoted, Rate, ShipmentState,
    Tracker, TrackerStatus, TrackingDetail, VoidStatus, Webhook, WebhookEvent,
};

/// Header the fake's webhook calls carry: the workspace secret itself (debug builds only).
pub const SIGNATURE_HEADER: &str = "x-fake-signature";

/// API key the fake refuses, to script a bad-credentials answer.
pub const BAD_KEY: &str = "fake_bad_key";

/// (carrier, service, amount, delivery days) offered inside one country.
const DOMESTIC: &[(&str, &str, &str, i32)] = &[
    ("USPS", "GroundAdvantage", "5.20", 5),
    ("UPS", "Ground", "7.80", 4),
    ("USPS", "Priority", "9.40", 2),
    ("FedEx", "FEDEX_2_DAY", "14.10", 2),
];

/// Offered across a border (needs customs).
const INTERNATIONAL: &[(&str, &str, &str, i32)] = &[
    ("USPS", "FirstClassPackageInternationalService", "18.50", 10),
    ("DHLExpress", "ExpressWorldwideNonDoc", "42.00", 3),
    ("USPS", "PriorityMailInternational", "48.20", 7),
];

#[derive(Default)]
struct State {
    /// Provider shipment id → (workspace, rates, bought label).
    shipments: HashMap<String, (Uuid, Vec<Rate>, Option<Label>)>,
    trackers: HashMap<String, Tracker>,
    /// Idempotency key → shipment id already bought.
    by_key: HashMap<String, String>,
    /// Buy calls per idempotency key (retries included).
    buys: HashMap<String, u32>,
    /// Buy calls that reached the "provider" (postage charged).
    charged: u32,
    voided: Vec<String>,
    webhooks: Vec<Webhook>,
    fail_next: Option<Error>,
    /// A buy that charges postage but answers `Unavailable` (lost reply).
    lose_next_buy_reply: bool,
    /// Destination check fails with this message.
    address_problem: Option<String>,
    /// Parcel and customs of the last rate request.
    last_rated: Option<(Parcel, Option<Customs>)>,
}

/// The fake provider; clones share state.
#[derive(Clone, Default)]
pub struct Fake(Arc<Mutex<State>>);

impl std::fmt::Debug for Fake {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Fake")
    }
}

impl Fake {
    fn state(&self) -> MutexGuard<'_, State> {
        // A test that panicked while holding the lock must not hide later results.
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn begin(&self, key: &ApiKey) -> Result<MutexGuard<'_, State>, Error> {
        let mut s = self.state();
        if let Some(err) = s.fail_next.take() {
            return Err(err);
        }
        if key.0 == BAD_KEY {
            return Err(Error::Refused("Invalid API key.".into()));
        }
        Ok(s)
    }

    /// Fail the next call with `err`.
    pub fn fail_next(&self, err: Error) {
        self.state().fail_next = Some(err);
    }

    /// The next buy charges postage, then answers `Unavailable` (timeout after success).
    pub fn lose_next_buy_reply(&self) {
        self.state().lose_next_buy_reply = true;
    }

    /// Destination verification fails with `message` (None = passes).
    pub fn set_address_problem(&self, message: Option<&str>) {
        self.state().address_problem = message.map(str::to_owned);
    }

    /// Parcel and customs the last rate request sent.
    pub fn last_rated(&self) -> Option<(Parcel, Option<Customs>)> {
        self.state().last_rated.clone()
    }

    /// Buy calls sent with this idempotency key.
    pub fn buys(&self, idempotency_key: &str) -> u32 {
        self.state().buys.get(idempotency_key).copied().unwrap_or(0)
    }

    /// Labels charged in total.
    pub fn charged(&self) -> u32 {
        self.state().charged
    }

    /// Shipment ids voided so far.
    pub fn voided(&self) -> Vec<String> {
        self.state().voided.clone()
    }

    /// Move a tracker: new status, one more scan, `updated_at` = `at`.
    pub fn move_tracker(&self, tracker_id: &str, status: TrackerStatus, at: DateTime<Utc>) {
        let mut s = self.state();
        if let Some(t) = s.trackers.get_mut(tracker_id) {
            t.status = status;
            t.updated_at = at;
            t.details.push(TrackingDetail {
                occurred_at: at,
                status: status.as_str().into(),
                status_detail: None,
                message: format!("Fake scan: {}", status.as_str()),
                city: Some("Denver".into()),
                country: Some("US".into()),
            });
        }
    }

    /// Mark a webhook disabled by the provider.
    pub fn disable_webhook(&self, id: &str, at: DateTime<Utc>) {
        if let Some(w) = self.state().webhooks.iter_mut().find(|w| w.id == id) {
            w.disabled_at = Some(at);
        }
    }

    pub(super) fn rates(&self, key: &ApiKey, p: &NewShipment<'_>) -> Result<Quoted, Error> {
        let mut s = self.begin(key)?;
        s.last_rated = Some((p.parcel.clone(), p.customs.cloned()));
        let abroad = p.from.country != p.to.country;
        if abroad && p.customs.is_none() {
            return Err(Error::Refused("Customs info is required abroad.".into()));
        }
        let id = format!("shp_fake_{}", Uuid::now_v7().simple());
        let table = if abroad { INTERNATIONAL } else { DOMESTIC };
        let rates: Vec<Rate> = table
            .iter()
            .map(|(carrier, service, amount, days)| Rate {
                id: format!("rate_fake_{}", Uuid::now_v7().simple()),
                carrier: (*carrier).into(),
                service: (*service).into(),
                amount: (*amount).into(),
                currency: "USD".into(),
                delivery_days: Some(*days),
            })
            .collect();
        s.shipments
            .insert(id.clone(), (p.workspace_id, rates.clone(), None));
        let problem = s.address_problem.clone();
        Ok(Quoted {
            shipment_id: id,
            rates,
            address_ok: problem.is_none(),
            address_messages: problem.into_iter().collect(),
        })
    }

    pub(super) fn buy(
        &self,
        key: &ApiKey,
        shipment_id: &str,
        rate_id: &str,
        idempotency_key: &str,
    ) -> Result<Label, Error> {
        let mut s = self.state();
        *s.buys.entry(idempotency_key.to_owned()).or_default() += 1;
        drop(s);
        let mut s = self.begin(key)?;
        if let Some(done) = s.by_key.get(idempotency_key).cloned()
            && let Some(label) = s.shipments.get(&done).and_then(|x| x.2.clone())
        {
            return Ok(label);
        }
        let (_, rates, bought) = s.shipments.get(shipment_id).ok_or(Error::NotFound)?;
        if bought.is_some() {
            return Err(Error::Refused(
                "Postage already exists for this shipment.".into(),
            ));
        }
        let rate = rates
            .iter()
            .find(|r| r.id == rate_id)
            .cloned()
            .ok_or_else(|| Error::Refused("Unknown rate.".into()))?;
        let tracker_id = format!("trk_fake_{}", Uuid::now_v7().simple());
        let code = format!("FAKE{}", &Uuid::now_v7().simple().to_string()[..12]).to_uppercase();
        let public_url = format!("https://track.example.test/{code}");
        let label = Label {
            shipment_id: shipment_id.to_owned(),
            tracker_id: Some(tracker_id.clone()),
            tracking_code: code.clone(),
            carrier: rate.carrier,
            service: rate.service,
            amount: rate.amount,
            currency: rate.currency,
            public_url: Some(public_url.clone()),
        };
        let now = Utc::now();
        s.trackers.insert(
            tracker_id.clone(),
            Tracker {
                id: tracker_id,
                tracking_code: code,
                status: TrackerStatus::PreTransit,
                status_detail: Some("label_created".into()),
                updated_at: now,
                public_url: Some(public_url),
                details: vec![TrackingDetail {
                    occurred_at: now,
                    status: "pre_transit".into(),
                    status_detail: Some("label_created".into()),
                    message: "Label created".into(),
                    city: None,
                    country: None,
                }],
            },
        );
        if let Some(x) = s.shipments.get_mut(shipment_id) {
            x.2 = Some(label.clone());
        }
        s.by_key
            .insert(idempotency_key.to_owned(), shipment_id.to_owned());
        s.charged += 1;
        if std::mem::take(&mut s.lose_next_buy_reply) {
            return Err(Error::Unavailable {
                message: "timeout".into(),
                retry_after: None,
            });
        }
        Ok(label)
    }

    pub(super) fn shipment(&self, key: &ApiKey, shipment_id: &str) -> Result<ShipmentState, Error> {
        let s = self.begin(key)?;
        let (_, _, label) = s.shipments.get(shipment_id).ok_or(Error::NotFound)?;
        Ok(ShipmentState {
            shipment_id: shipment_id.to_owned(),
            label: label.clone(),
        })
    }

    pub(super) fn label_file(
        &self,
        key: &ApiKey,
        shipment_id: &str,
        format: LabelFormat,
    ) -> Result<Vec<u8>, Error> {
        let s = self.begin(key)?;
        let label = s
            .shipments
            .get(shipment_id)
            .and_then(|x| x.2.clone())
            .ok_or(Error::NotFound)?;
        Ok(match format {
            LabelFormat::Pdf => {
                format!("%PDF-1.4\n% fake label {}\n%%EOF\n", label.tracking_code).into_bytes()
            }
            LabelFormat::Zpl => format!("^XA^FO50,50^FD{}^FS^XZ", label.tracking_code).into_bytes(),
        })
    }

    pub(super) fn void(&self, key: &ApiKey, shipment_id: &str) -> Result<VoidStatus, Error> {
        let mut s = self.begin(key)?;
        let bought = s
            .shipments
            .get(shipment_id)
            .ok_or(Error::NotFound)?
            .2
            .is_some();
        if !bought {
            return Err(Error::Refused("No postage to refund.".into()));
        }
        s.voided.push(shipment_id.to_owned());
        Ok(VoidStatus::Submitted)
    }

    pub(super) fn tracker(&self, key: &ApiKey, tracker_id: &str) -> Result<Tracker, Error> {
        let s = self.begin(key)?;
        s.trackers.get(tracker_id).cloned().ok_or(Error::NotFound)
    }

    pub(super) fn webhooks(&self, key: &ApiKey) -> Result<Vec<Webhook>, Error> {
        Ok(self.begin(key)?.webhooks.clone())
    }

    pub(super) fn create_webhook(
        &self,
        key: &ApiKey,
        url: &str,
        _secret: &str,
    ) -> Result<Webhook, Error> {
        let mut s = self.begin(key)?;
        let w = Webhook {
            id: format!("hook_fake_{}", Uuid::now_v7().simple()),
            url: url.to_owned(),
            disabled_at: None,
        };
        s.webhooks.push(w.clone());
        Ok(w)
    }

    pub(super) fn enable_webhook(&self, key: &ApiKey, id: &str) -> Result<Webhook, Error> {
        let mut s = self.begin(key)?;
        let w = s
            .webhooks
            .iter_mut()
            .find(|w| w.id == id)
            .ok_or(Error::NotFound)?;
        w.disabled_at = None;
        Ok(w.clone())
    }
}

/// Body of a fake tracker webhook call, EasyPost's event shape.
pub fn webhook_body(event_id: &str, tracker_id: &str) -> Vec<u8> {
    serde_json::json!({
        "object": "Event",
        "id": event_id,
        "description": "tracker.updated",
        "result": { "object": "Tracker", "id": tracker_id },
    })
    .to_string()
    .into_bytes()
}

/// Verified when [`SIGNATURE_HEADER`] equals the secret; reads event and tracker ids.
pub(super) fn webhook_event(
    secret: &str,
    headers: &HeaderMap,
    _path: &str,
    body: &[u8],
) -> Option<WebhookEvent> {
    let sent = headers.get(SIGNATURE_HEADER)?.to_str().ok()?;
    if secret.is_empty() || sent != secret {
        return None;
    }
    let v: serde_json::Value = serde_json::from_slice(body).ok()?;
    if v["result"]["object"] != "Tracker" {
        return None;
    }
    Some(WebhookEvent {
        event_id: v["id"].as_str()?.to_owned(),
        tracker_id: v["result"]["id"].as_str()?.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shipping::{Address, Customs, CustomsItem, Parcel, Provider};

    fn addr(country: &str) -> Address {
        Address {
            street1: "1 Main St".into(),
            city: "Denver".into(),
            zip: "80202".into(),
            country: country.into(),
            ..Address::default()
        }
    }

    #[tokio::test]
    async fn quote_buy_track_and_no_double_postage() {
        let fake = Fake::default();
        let p = Provider::Fake(fake.clone());
        let key = ApiKey("k".into());
        let (from, to) = (addr("US"), addr("US"));
        let parcel = Parcel {
            weight_oz: "16.0".into(),
            length_in: None,
            width_in: None,
            height_in: None,
        };
        let ship = NewShipment {
            workspace_id: Uuid::now_v7(),
            from: &from,
            to: &to,
            parcel: &parcel,
            customs: None,
            reference: "s1",
            carrier_accounts: &[],
        };
        let q = p.rates(&key, &ship).await.unwrap();
        assert!(q.address_ok);
        assert_eq!(q.rates[0].amount, "5.20");

        fake.lose_next_buy_reply();
        let lost = p.buy(&key, &q.shipment_id, &q.rates[0].id, "idem-1").await;
        assert!(matches!(lost, Err(Error::Unavailable { .. })));
        let state = p.shipment(&key, &q.shipment_id).await.unwrap();
        let label = state.label.expect("postage exists after lost reply");
        assert_eq!(fake.charged(), 1);
        // Same key returns the same label, no new charge.
        let again = p.buy(&key, &q.shipment_id, &q.rates[0].id, "idem-1").await;
        assert_eq!(again.unwrap(), label);
        assert_eq!((fake.charged(), fake.buys("idem-1")), (1, 2));

        let tid = label.tracker_id.unwrap();
        let t = p.tracker(&key, &tid).await.unwrap();
        assert_eq!(t.status, TrackerStatus::PreTransit);
        fake.move_tracker(&tid, TrackerStatus::Delivered, Utc::now());
        let t = p.tracker(&key, &tid).await.unwrap();
        assert!(t.status.is_terminal());
        assert_eq!(t.details.len(), 2);
    }

    #[tokio::test]
    async fn abroad_needs_customs_and_bad_key_is_refused() {
        let p = Provider::Fake(Fake::default());
        let (from, to) = (addr("US"), addr("DE"));
        let parcel = Parcel {
            weight_oz: "8".into(),
            length_in: None,
            width_in: None,
            height_in: None,
        };
        let mut ship = NewShipment {
            workspace_id: Uuid::now_v7(),
            from: &from,
            to: &to,
            parcel: &parcel,
            customs: None,
            reference: "s",
            carrier_accounts: &[],
        };
        let key = ApiKey("k".into());
        assert!(matches!(p.rates(&key, &ship).await, Err(Error::Refused(_))));
        let customs = Customs {
            signer: "AFM".into(),
            items: vec![CustomsItem {
                description: "Coffee".into(),
                quantity: 1,
                value: "12.00".into(),
                currency: "USD".into(),
                weight_oz: "8".into(),
                hs_tariff_number: "090111".into(),
                origin_country: "TZ".into(),
            }],
        };
        ship.customs = Some(&customs);
        assert_eq!(p.rates(&key, &ship).await.unwrap().rates.len(), 3);
        let bad = ApiKey(BAD_KEY.into());
        assert!(matches!(p.rates(&bad, &ship).await, Err(Error::Refused(_))));
    }

    #[test]
    fn webhook_needs_the_secret() {
        let p = Provider::Fake(Fake::default());
        let body = webhook_body("evt_1", "trk_1");
        let mut h = HeaderMap::new();
        assert!(p.webhook_event("s3cret", &h, "/", &body).is_none());
        h.insert(SIGNATURE_HEADER, "wrong".parse().unwrap());
        assert!(p.webhook_event("s3cret", &h, "/", &body).is_none());
        h.insert(SIGNATURE_HEADER, "s3cret".parse().unwrap());
        assert_eq!(
            p.webhook_event("s3cret", &h, "/", &body),
            Some(WebhookEvent {
                event_id: "evt_1".into(),
                tracker_id: "trk_1".into()
            })
        );
    }
}
