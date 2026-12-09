//! Provider-neutral carrier shipping: rate a parcel, buy a label, void it, fetch a tracker,
//! manage the tracking webhook. Callers (label flow, webhook drain, sweep, health job) only
//! see [`Provider`]. Tracker status is never trusted from a webhook body, always re-fetched.
//! Providers: the in-process fake (debug builds) and EasyPost; adding one = one `Provider`
//! variant + one file. Contract: `docs/api/shipping.md`.

pub mod easypost;
pub mod fake;
pub mod limits;

use axum::http::HeaderMap;
use chrono::{DateTime, Utc};
use uuid::Uuid;

/// A workspace's provider API key (sealed in `workspace_credentials`); never printed.
#[derive(Clone, PartialEq, Eq)]
pub struct ApiKey(pub String);

impl std::fmt::Debug for ApiKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("***")
    }
}

/// Postal address as the provider wants it. Country is ISO 3166-1 alpha-2.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Address {
    pub name: Option<String>,
    pub company: Option<String>,
    pub street1: String,
    pub street2: Option<String>,
    pub city: String,
    pub state: Option<String>,
    pub zip: String,
    pub country: String,
    pub phone: Option<String>,
    pub email: Option<String>,
}

/// One box. Weight and sizes are decimal strings computed in SQL (ounces, inches).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parcel {
    pub weight_oz: String,
    pub length_in: Option<String>,
    pub width_in: Option<String>,
    pub height_in: Option<String>,
}

/// One customs line (destinations outside the ship-from country).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CustomsItem {
    pub description: String,
    pub quantity: i64,
    /// Line value, decimal string in `currency` (SQL).
    pub value: String,
    pub currency: String,
    /// Line weight, decimal string in ounces (SQL).
    pub weight_oz: String,
    pub hs_tariff_number: String,
    /// ISO 3166-1 alpha-2.
    pub origin_country: String,
}

/// Customs form. EU orders ship DAP: the customer pays duties at the door.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Customs {
    /// Who signs the form (workspace contact).
    pub signer: String,
    pub items: Vec<CustomsItem>,
}

/// A shipment to rate.
#[derive(Clone, Debug)]
pub struct NewShipment<'a> {
    pub workspace_id: Uuid,
    pub from: &'a Address,
    pub to: &'a Address,
    pub parcel: &'a Parcel,
    pub customs: Option<&'a Customs>,
    /// Our shipment id, echoed on the provider's record.
    pub reference: &'a str,
    /// Provider carrier account ids to rate (at most 60); empty = all on the account.
    pub carrier_accounts: &'a [String],
}

/// One offered rate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rate {
    pub id: String,
    pub carrier: String,
    pub service: String,
    /// Decimal string as the provider sent it; SQL converts to minor units.
    pub amount: String,
    /// ISO 4217, upper case.
    pub currency: String,
    pub delivery_days: Option<i32>,
}

/// The provider's answer to a rate request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Quoted {
    /// Provider shipment id (rates belong to it).
    pub shipment_id: String,
    pub rates: Vec<Rate>,
    /// Destination address verified deliverable.
    pub address_ok: bool,
    /// Readable verification messages when not ok.
    pub address_messages: Vec<String>,
}

/// A bought label.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Label {
    pub shipment_id: String,
    pub tracker_id: Option<String>,
    pub tracking_code: String,
    pub carrier: String,
    pub service: String,
    pub amount: String,
    pub currency: String,
    /// Carrier tracking page for the customer.
    pub public_url: Option<String>,
}

/// Label file format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LabelFormat {
    Pdf,
    Zpl,
}

impl LabelFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pdf => "PDF",
            Self::Zpl => "ZPL",
        }
    }
}

/// Tracker status (EasyPost's words; `shipment_labels.tracker_status`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackerStatus {
    Unknown,
    PreTransit,
    InTransit,
    OutForDelivery,
    Delivered,
    AvailableForPickup,
    ReturnToSender,
    Failure,
    Cancelled,
    Error,
}

impl TrackerStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::PreTransit => "pre_transit",
            Self::InTransit => "in_transit",
            Self::OutForDelivery => "out_for_delivery",
            Self::Delivered => "delivered",
            Self::AvailableForPickup => "available_for_pickup",
            Self::ReturnToSender => "return_to_sender",
            Self::Failure => "failure",
            Self::Cancelled => "cancelled",
            Self::Error => "error",
        }
    }

    /// Provider word → status; unknown words read as `Unknown`.
    pub fn parse(word: &str) -> Self {
        match word {
            "pre_transit" => Self::PreTransit,
            "in_transit" => Self::InTransit,
            "out_for_delivery" => Self::OutForDelivery,
            "delivered" => Self::Delivered,
            "available_for_pickup" => Self::AvailableForPickup,
            "return_to_sender" => Self::ReturnToSender,
            "failure" => Self::Failure,
            "cancelled" => Self::Cancelled,
            "error" => Self::Error,
            _ => Self::Unknown,
        }
    }

    /// No later change expected: polling stops after one confirming fetch.
    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Delivered | Self::ReturnToSender | Self::Failure | Self::Cancelled
        )
    }
}

/// One carrier scan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrackingDetail {
    pub occurred_at: DateTime<Utc>,
    pub status: String,
    pub status_detail: Option<String>,
    pub message: String,
    pub city: Option<String>,
    pub country: Option<String>,
}

/// A tracker as the provider reports it now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tracker {
    pub id: String,
    pub tracking_code: String,
    pub status: TrackerStatus,
    pub status_detail: Option<String>,
    /// Provider's `updated_at`: the monotonic guard compares it.
    pub updated_at: DateTime<Utc>,
    pub public_url: Option<String>,
    pub details: Vec<TrackingDetail>,
}

/// The provider's record of one shipment: decides "Buy again" after a failed buy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShipmentState {
    pub shipment_id: String,
    /// Some = postage exists; never buy again.
    pub label: Option<Label>,
}

/// Void (refund) outcome.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VoidStatus {
    Submitted,
    Refunded,
    Rejected,
}

/// A registered tracking webhook.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Webhook {
    pub id: String,
    pub url: String,
    pub disabled_at: Option<DateTime<Utc>>,
}

/// Ids a verified webhook call names; only ids are read, the tracker is re-fetched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebhookEvent {
    pub event_id: String,
    pub tracker_id: String,
}

/// Why a provider call failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// The provider said no (bad request, bad key, no rates): retrying won't help.
    #[error("provider refused: {0}")]
    Refused(String),
    /// The provider doesn't know this id.
    #[error("unknown at the provider")]
    NotFound,
    /// Timeout, 409, 429, 5xx: retry later (GET only; never a buy).
    #[error("provider unavailable: {message}")]
    Unavailable {
        message: String,
        /// `Retry-After` seconds when the provider sent it.
        retry_after: Option<u64>,
    },
}

/// The configured provider. One variant per adapter.
#[derive(Clone, Debug)]
pub enum Provider {
    /// In-process, scriptable, debug builds only (`SHIPPING_PROVIDER=fake`).
    Fake(fake::Fake),
    /// EasyPost (`SHIPPING_PROVIDER=easypost`); key per workspace, passed per call.
    EasyPost(easypost::EasyPost),
}

impl Provider {
    /// Name stored in `shipment_labels.provider` and used in webhook URLs.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Fake(_) => "fake",
            Self::EasyPost(_) => "easypost",
        }
    }

    /// Create a provider shipment and return its rates plus the address check.
    pub async fn rates(&self, key: &ApiKey, s: &NewShipment<'_>) -> Result<Quoted, Error> {
        match self {
            Self::Fake(f) => f.rates(key, s),
            Self::EasyPost(e) => e.rates(key, s).await,
        }
    }

    /// Buy one rate. Never retried automatically: on `Unavailable` call [`Self::shipment`].
    pub async fn buy(
        &self,
        key: &ApiKey,
        shipment_id: &str,
        rate_id: &str,
        idempotency_key: &str,
    ) -> Result<Label, Error> {
        match self {
            Self::Fake(f) => f.buy(key, shipment_id, rate_id, idempotency_key),
            Self::EasyPost(e) => e.buy(key, shipment_id, rate_id).await,
        }
    }

    /// The provider's shipment now (does postage exist?).
    pub async fn shipment(&self, key: &ApiKey, shipment_id: &str) -> Result<ShipmentState, Error> {
        match self {
            Self::Fake(f) => f.shipment(key, shipment_id),
            Self::EasyPost(e) => e.shipment(key, shipment_id).await,
        }
    }

    /// Label file bytes in `format`.
    pub async fn label_file(
        &self,
        key: &ApiKey,
        shipment_id: &str,
        format: LabelFormat,
    ) -> Result<Vec<u8>, Error> {
        match self {
            Self::Fake(f) => f.label_file(key, shipment_id, format),
            Self::EasyPost(e) => e.label_file(key, shipment_id, format).await,
        }
    }

    /// Void the label (refund the postage).
    pub async fn void(&self, key: &ApiKey, shipment_id: &str) -> Result<VoidStatus, Error> {
        match self {
            Self::Fake(f) => f.void(key, shipment_id),
            Self::EasyPost(e) => e.void(key, shipment_id).await,
        }
    }

    /// The tracker now.
    pub async fn tracker(&self, key: &ApiKey, tracker_id: &str) -> Result<Tracker, Error> {
        match self {
            Self::Fake(f) => f.tracker(key, tracker_id),
            Self::EasyPost(e) => e.tracker(key, tracker_id).await,
        }
    }

    /// Webhooks registered on the account.
    pub async fn webhooks(&self, key: &ApiKey) -> Result<Vec<Webhook>, Error> {
        match self {
            Self::Fake(f) => f.webhooks(key),
            Self::EasyPost(e) => e.webhooks(key).await,
        }
    }

    /// Register a webhook signed with `secret`.
    pub async fn create_webhook(
        &self,
        key: &ApiKey,
        url: &str,
        secret: &str,
    ) -> Result<Webhook, Error> {
        match self {
            Self::Fake(f) => f.create_webhook(key, url, secret),
            Self::EasyPost(e) => e.create_webhook(key, url, secret).await,
        }
    }

    /// Re-enable a disabled webhook.
    pub async fn enable_webhook(&self, key: &ApiKey, id: &str) -> Result<Webhook, Error> {
        match self {
            Self::Fake(f) => f.enable_webhook(key, id),
            Self::EasyPost(e) => e.enable_webhook(key, id).await,
        }
    }

    /// Verify a webhook call with the workspace secret and read its ids. None = bad
    /// signature or not a tracker event.
    pub fn webhook_event(
        &self,
        secret: &str,
        headers: &HeaderMap,
        path: &str,
        body: &[u8],
    ) -> Option<WebhookEvent> {
        match self {
            Self::Fake(_) => fake::webhook_event(secret, headers, path, body),
            Self::EasyPost(_) => easypost::webhook_event(secret, headers, body),
        }
    }
}

/// `SHIPPING_PROVIDER`: unset or blank = none (shipping routes answer 503); `fake` only in
/// debug builds (`release` false); `easypost` at `easypost_url` (`EASYPOST_API_URL`, checked
/// loopback-only by `Config`) or EasyPost's own.
pub fn select(
    name: Option<&str>,
    release: bool,
    easypost_url: Option<&str>,
) -> Result<Option<Provider>, String> {
    match name.map(str::trim).filter(|n| !n.is_empty()) {
        None => Ok(None),
        Some("fake") if release => {
            Err("SHIPPING_PROVIDER=fake is refused in a release build".into())
        }
        Some("fake") => Ok(Some(Provider::Fake(fake::Fake::default()))),
        Some("easypost") => Ok(Some(Provider::EasyPost(easypost::EasyPost::new(
            easypost_url.unwrap_or(easypost::API_URL),
        )?))),
        Some(other) => Err(format!("SHIPPING_PROVIDER {other} is not a known provider")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn select_takes_fake_in_debug_only_and_refuses_unknown_names() {
        assert!(select(None, false, None).unwrap().is_none());
        assert!(select(Some(" "), true, None).unwrap().is_none());
        let fake = select(Some("fake"), false, None).unwrap().unwrap();
        assert_eq!(fake.name(), "fake");
        assert!(
            select(Some("fake"), true, None)
                .unwrap_err()
                .contains("release")
        );
        assert!(select(Some("shippo"), false, None).is_err());
        let ep = select(Some("easypost"), true, None).unwrap().unwrap();
        assert_eq!(ep.name(), "easypost");
    }

    #[test]
    fn terminal_statuses_stop_polling_and_words_round_trip() {
        for s in [
            TrackerStatus::Unknown,
            TrackerStatus::PreTransit,
            TrackerStatus::InTransit,
            TrackerStatus::OutForDelivery,
            TrackerStatus::Delivered,
            TrackerStatus::AvailableForPickup,
            TrackerStatus::ReturnToSender,
            TrackerStatus::Failure,
            TrackerStatus::Cancelled,
            TrackerStatus::Error,
        ] {
            assert_eq!(TrackerStatus::parse(s.as_str()), s);
        }
        assert!(TrackerStatus::Delivered.is_terminal());
        assert!(!TrackerStatus::OutForDelivery.is_terminal());
        assert_eq!(TrackerStatus::parse("weird"), TrackerStatus::Unknown);
    }

    #[test]
    fn api_key_never_prints() {
        assert_eq!(format!("{:?}", ApiKey("EZTK_secret".into())), "***");
    }
}
