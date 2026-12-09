//! EasyPost adapter: rates (a Shipment), buy, label files, void (refund), shipment and tracker
//! fetch, tracking webhooks. JSON calls with the workspace key as Basic auth username; one
//! shared client, key passed per call. Webhook HMAC ported from the official SDKs
//! (`validate_webhook`) plus the v2 scheme (timestamp + method + path + body) when sent.

use std::time::Duration;

use axum::http::{HeaderMap, header::CONTENT_TYPE};
use chrono::{DateTime, Utc};
use hmac::{Hmac, KeyInit, Mac};
use reqwest::Method;
use serde_json::{Value, json};
use sha2::Sha256;

use super::{
    Address, ApiKey, Error, Label, LabelFormat, NewShipment, Quoted, Rate, ShipmentState, Tracker,
    TrackerStatus, TrackingDetail, VoidStatus, Webhook, WebhookEvent,
};
use crate::outbound::Outbound;

/// EasyPost's API origin.
pub const API_URL: &str = "https://api.easypost.com";
const TIMEOUT: Duration = Duration::from_secs(20);
/// Most carrier accounts one rating request may name (EasyPost limit).
pub const MAX_CARRIER_ACCOUNTS: usize = 60;
/// v2 signature age limit. EasyPost's default is 60 s; 300 s absorbs clock drift, and a replay
/// only re-queues a tracker fetch (inbox is unique, drain re-fetches).
const PAST_SECS: i64 = 300;
/// v2 signature may be at most this far ahead (EasyPost's clock-skew allowance).
const FUTURE_SECS: i64 = 30;
const SIG_PREFIX: &str = "hmac-sha256-hex=";

/// The EasyPost provider; clones share one client.
#[derive(Clone)]
pub struct EasyPost {
    api_url: String,
    http: Outbound,
    timeout: Duration,
}

impl std::fmt::Debug for EasyPost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("EasyPost")
    }
}

impl EasyPost {
    /// A client for `api_url` (EasyPost's, or a loopback fake checked by `Config`, which the
    /// outbound guard then trusts).
    pub fn new(api_url: &str) -> Result<Self, String> {
        let api_url = api_url.trim_end_matches('/').to_owned();
        let trusted: Vec<String> = Some(api_url.as_str())
            .filter(|u| *u != API_URL)
            .and_then(crate::outbound::host_of)
            .into_iter()
            .collect();
        Ok(Self {
            http: Outbound::new(&trusted)?,
            api_url,
            timeout: TIMEOUT,
        })
    }

    /// Per-call timeout (default 20 s); tests shorten it.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// One API call; EasyPost's JSON answer, or the error mapped to retry or not.
    async fn call(
        &self,
        method: Method,
        path: &str,
        key: &ApiKey,
        body: Option<Value>,
    ) -> Result<Value, Error> {
        let mut req = self
            .http
            .request(method, &format!("{}/v2{path}", self.api_url))
            .basic_auth(&key.0, None::<&str>)
            .timeout(self.timeout);
        if let Some(body) = body {
            req = req
                .header(CONTENT_TYPE, "application/json")
                .body(body.to_string());
        }
        let res = self.http.send(req).await.map_err(unavailable)?;
        let status = res.status();
        let retry_after = retry_after(res.headers());
        let bytes = res
            .bytes()
            .await
            .map_err(|e| unavailable(format!("read: {}", e.without_url())))?;
        let body: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        match status.as_u16() {
            200..=299 => Ok(body),
            404 => Err(Error::NotFound),
            409 | 429 | 500.. => Err(Error::Unavailable {
                message: format!("easypost answered {status}"),
                retry_after,
            }),
            _ => {
                let msg = body["error"]["message"].as_str().unwrap_or("refused");
                Err(Error::Refused(msg.chars().take(200).collect()))
            }
        }
    }

    pub(super) async fn rates(&self, key: &ApiKey, s: &NewShipment<'_>) -> Result<Quoted, Error> {
        if s.carrier_accounts.len() > MAX_CARRIER_ACCOUNTS {
            return Err(Error::Refused(format!(
                "At most {MAX_CARRIER_ACCOUNTS} carrier accounts per rate request."
            )));
        }
        let mut to = address(s.to);
        to["verify"] = json!(true);
        let mut shipment = json!({
            "to_address": to,
            "from_address": address(s.from),
            "parcel": {
                "weight": s.parcel.weight_oz,
                "length": s.parcel.length_in,
                "width": s.parcel.width_in,
                "height": s.parcel.height_in,
            },
            "reference": s.reference,
        });
        if !s.carrier_accounts.is_empty() {
            shipment["carrier_accounts"] = json!(s.carrier_accounts);
        }
        if let Some(c) = s.customs {
            let items: Vec<Value> = c
                .items
                .iter()
                .map(|i| {
                    json!({
                        "description": i.description, "quantity": i.quantity,
                        "value": i.value, "currency": i.currency, "weight": i.weight_oz,
                        "hs_tariff_number": i.hs_tariff_number,
                        "origin_country": i.origin_country,
                    })
                })
                .collect();
            // shortcut: NOEEI 30.37(a) holds for US exports under $2,500 per HS line; an
            // export over that needs an AES ITN before the first such label.
            shipment["customs_info"] = json!({
                "customs_signer": c.signer, "customs_certify": true,
                "contents_type": "merchandise", "restriction_type": "none",
                "non_delivery_option": "return", "eel_pfc": "NOEEI 30.37(a)",
                "customs_items": items,
            });
            // Duties paid by the customer at the door.
            shipment["options"] = json!({ "incoterm": "DAP" });
        }
        let v = self
            .call(
                Method::POST,
                "/shipments",
                key,
                Some(json!({ "shipment": shipment })),
            )
            .await?;
        quoted(&v).ok_or_else(unexpected)
    }

    pub(super) async fn buy(
        &self,
        key: &ApiKey,
        shipment_id: &str,
        rate_id: &str,
    ) -> Result<Label, Error> {
        id_ok(shipment_id)?;
        let body = json!({ "rate": { "id": rate_id } });
        match self
            .call(
                Method::POST,
                &format!("/shipments/{shipment_id}/buy"),
                key,
                Some(body),
            )
            .await
        {
            Ok(v) => label(&v).ok_or_else(unexpected),
            // EasyPost has no idempotency key: a repeated buy is refused because postage
            // exists. Same rate bought already = the earlier purchase, returned again.
            Err(Error::Refused(msg)) => {
                let v = self.get(&format!("/shipments/{shipment_id}"), key).await?;
                match label(&v) {
                    Some(l) if v["selected_rate"]["id"] == rate_id => Ok(l),
                    _ => Err(Error::Refused(msg)),
                }
            }
            Err(e) => Err(e),
        }
    }

    async fn get(&self, path: &str, key: &ApiKey) -> Result<Value, Error> {
        self.call(Method::GET, path, key, None).await
    }

    pub(super) async fn shipment(
        &self,
        key: &ApiKey,
        shipment_id: &str,
    ) -> Result<ShipmentState, Error> {
        id_ok(shipment_id)?;
        let v = self.get(&format!("/shipments/{shipment_id}"), key).await?;
        Ok(ShipmentState {
            shipment_id: v["id"].as_str().ok_or_else(unexpected)?.to_owned(),
            label: label(&v),
        })
    }

    pub(super) async fn label_file(
        &self,
        key: &ApiKey,
        shipment_id: &str,
        format: LabelFormat,
    ) -> Result<Vec<u8>, Error> {
        id_ok(shipment_id)?;
        let field = match format {
            LabelFormat::Pdf => "label_pdf_url",
            LabelFormat::Zpl => "label_zpl_url",
        };
        let mut v = self.get(&format!("/shipments/{shipment_id}"), key).await?;
        if v["postage_label"][field].as_str().is_none() {
            // Converted on request from the PNG label; later fetches carry the URL.
            let path = format!(
                "/shipments/{shipment_id}/label?file_format={}",
                format.as_str()
            );
            v = self.get(&path, key).await?;
        }
        let url = v["postage_label"][field]
            .as_str()
            .ok_or(Error::NotFound)?
            .to_owned();
        // A public file host: the API key stays off this request.
        let req = self.http.request(Method::GET, &url).timeout(self.timeout);
        let res = self.http.send(req).await.map_err(unavailable)?;
        if !res.status().is_success() {
            return Err(unavailable(format!("label file answered {}", res.status())));
        }
        let bytes = res
            .bytes()
            .await
            .map_err(|e| unavailable(format!("read: {}", e.without_url())))?;
        Ok(bytes.to_vec())
    }

    pub(super) async fn void(&self, key: &ApiKey, shipment_id: &str) -> Result<VoidStatus, Error> {
        id_ok(shipment_id)?;
        let v = self
            .call(
                Method::POST,
                &format!("/shipments/{shipment_id}/refund"),
                key,
                None,
            )
            .await?;
        match v["refund_status"].as_str() {
            Some("submitted") => Ok(VoidStatus::Submitted),
            Some("refunded") => Ok(VoidStatus::Refunded),
            Some("rejected") => Ok(VoidStatus::Rejected),
            _ => Err(unexpected()),
        }
    }

    pub(super) async fn tracker(&self, key: &ApiKey, tracker_id: &str) -> Result<Tracker, Error> {
        id_ok(tracker_id)?;
        let v = self.get(&format!("/trackers/{tracker_id}"), key).await?;
        tracker(&v).ok_or_else(unexpected)
    }

    pub(super) async fn webhooks(&self, key: &ApiKey) -> Result<Vec<Webhook>, Error> {
        let v = self.get("/webhooks", key).await?;
        // Documented as an unpaginated list; wrapper key unconfirmed, a bare array tolerated.
        let list = v["webhooks"].as_array().or(v.as_array());
        list.ok_or_else(unexpected)?
            .iter()
            .map(|w| webhook(w).ok_or_else(unexpected))
            .collect()
    }

    pub(super) async fn create_webhook(
        &self,
        key: &ApiKey,
        url: &str,
        secret: &str,
    ) -> Result<Webhook, Error> {
        let body = json!({ "webhook": { "url": url, "webhook_secret": secret } });
        let v = self
            .call(Method::POST, "/webhooks", key, Some(body))
            .await?;
        webhook(&v).ok_or_else(unexpected)
    }

    pub(super) async fn enable_webhook(&self, key: &ApiKey, id: &str) -> Result<Webhook, Error> {
        id_ok(id)?;
        // PATCH re-enables a disabled webhook (SDK sends the wrapped, empty params).
        let body = json!({ "webhook": {} });
        let v = self
            .call(Method::PATCH, &format!("/webhooks/{id}"), key, Some(body))
            .await?;
        webhook(&v).ok_or_else(unexpected)
    }
}

/// Verify a webhook call with the workspace secret and read its ids. v2 headers
/// (`x-hmac-signature-v2`, `x-timestamp`, `x-path`) win when all are sent; else v1
/// `x-hmac-signature`. None = bad signature or not a tracker event.
pub fn webhook_event(secret: &str, headers: &HeaderMap, body: &[u8]) -> Option<WebhookEvent> {
    if !verify(secret, headers, body, Utc::now().timestamp()) {
        tracing::warn!("easypost webhook: missing, wrong or stale signature; ignored");
        return None;
    }
    let v: Value = serde_json::from_slice(body).ok()?;
    if v["result"]["object"] != "Tracker" {
        return None;
    }
    let (event_id, tracker_id) = (v["id"].as_str()?, v["result"]["id"].as_str()?);
    (id_ok(event_id).is_ok() && id_ok(tracker_id).is_ok()).then(|| WebhookEvent {
        event_id: event_id.to_owned(),
        tracker_id: tracker_id.to_owned(),
    })
}

/// True when the headers sign `body` with `secret` (v2 fresh at `now`, or v1).
pub fn verify(secret: &str, headers: &HeaderMap, body: &[u8], now: i64) -> bool {
    let h = |name: &str| headers.get(name).and_then(|v| v.to_str().ok());
    if secret.is_empty() {
        return false;
    }
    if let (Some(sig), Some(ts), Some(path)) =
        (h("x-hmac-signature-v2"), h("x-timestamp"), h("x-path"))
    {
        let Ok(at) = DateTime::parse_from_rfc2822(ts) else {
            return false;
        };
        let age = now - at.timestamp();
        if !(-FUTURE_SECS..=PAST_SECS).contains(&age) {
            return false;
        }
        // Webhook calls are POSTs.
        return check(
            sig,
            mac(secret, &[ts.as_bytes(), b"POST", path.as_bytes(), body]),
        );
    }
    h("x-hmac-signature").is_some_and(|sig| check(sig, mac(secret, &[body])))
}

/// `x-hmac-signature` for `body` (fakes and tests sign with it).
pub fn sign_v1(secret: &str, body: &[u8]) -> String {
    hex_sig(mac(secret, &[body]))
}

/// `x-hmac-signature-v2` for a POST to `path` at `timestamp` (RFC 2822).
pub fn sign_v2(secret: &str, timestamp: &str, path: &str, body: &[u8]) -> String {
    hex_sig(mac(
        secret,
        &[timestamp.as_bytes(), b"POST", path.as_bytes(), body],
    ))
}

fn hex_sig(m: Option<Hmac<Sha256>>) -> String {
    let hex = m.map(|m| hex::encode(m.finalize().into_bytes()));
    format!("{SIG_PREFIX}{}", hex.unwrap_or_default())
}

/// HMAC-SHA256 over the parts, keyed by the secret's UTF-8 bytes.
// shortcut: SDKs NFKD-normalize the secret first; Sayla generates ASCII secrets, where NFKD
// changes nothing. Add `unicode-normalization` if a user-typed secret is ever accepted.
fn mac(secret: &str, parts: &[&[u8]]) -> Option<Hmac<Sha256>> {
    let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(secret.as_bytes()).ok()?;
    for p in parts {
        mac.update(p);
    }
    Some(mac)
}

/// Constant-time compare of `hmac-sha256-hex=<hex>` (prefix and hex any case).
fn check(sent: &str, mac: Option<Hmac<Sha256>>) -> bool {
    let sent = sent.trim();
    let Some((prefix, hex)) = sent.split_at_checked(SIG_PREFIX.len()) else {
        return false;
    };
    let (true, Ok(raw), Some(mac)) = (
        prefix.eq_ignore_ascii_case(SIG_PREFIX),
        hex::decode(hex),
        mac,
    ) else {
        return false;
    };
    mac.verify_slice(&raw).is_ok()
}

/// `Retry-After` in seconds; the HTTP-date form is left to the caller's backoff.
fn retry_after(h: &reqwest::header::HeaderMap) -> Option<u64> {
    h.get(reqwest::header::RETRY_AFTER)?
        .to_str()
        .ok()?
        .trim()
        .parse()
        .ok()
}

/// EasyPost ids: letters, digits, `_`, at most 255 (safe in a URL path). Others are unknown.
fn id_ok(id: &str) -> Result<(), Error> {
    let ok =
        (1..=255).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    ok.then_some(()).ok_or(Error::NotFound)
}

fn address(a: &Address) -> Value {
    json!({
        "name": a.name, "company": a.company, "street1": a.street1, "street2": a.street2,
        "city": a.city, "state": a.state, "zip": a.zip, "country": a.country,
        "phone": a.phone, "email": a.email,
    })
}

fn quoted(v: &Value) -> Option<Quoted> {
    let rates = v["rates"]
        .as_array()?
        .iter()
        .map(|r| {
            let days = r["delivery_days"]
                .as_i64()
                .or(r["est_delivery_days"].as_i64());
            Some(Rate {
                id: r["id"].as_str()?.to_owned(),
                carrier: r["carrier"].as_str()?.to_owned(),
                service: r["service"].as_str()?.to_owned(),
                amount: r["rate"].as_str()?.to_owned(),
                currency: r["currency"].as_str()?.to_ascii_uppercase(),
                delivery_days: days.and_then(|d| i32::try_from(d).ok()),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let delivery = &v["to_address"]["verifications"]["delivery"];
    let address_ok = delivery["success"].as_bool() == Some(true);
    let mut address_messages: Vec<String> = delivery["errors"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| e["message"].as_str().map(str::to_owned))
        .collect();
    if !address_ok && address_messages.is_empty() {
        address_messages.push("The address could not be checked.".into());
    }
    Some(Quoted {
        shipment_id: v["id"].as_str()?.to_owned(),
        rates,
        address_ok,
        address_messages,
    })
}

/// The bought label of a shipment; None when no postage exists.
fn label(v: &Value) -> Option<Label> {
    v["postage_label"].as_object()?;
    let r = &v["selected_rate"];
    Some(Label {
        shipment_id: v["id"].as_str()?.to_owned(),
        tracker_id: v["tracker"]["id"].as_str().map(str::to_owned),
        tracking_code: v["tracking_code"].as_str()?.to_owned(),
        carrier: r["carrier"].as_str()?.to_owned(),
        service: r["service"].as_str()?.to_owned(),
        amount: r["rate"].as_str()?.to_owned(),
        currency: r["currency"].as_str()?.to_ascii_uppercase(),
        public_url: v["tracker"]["public_url"].as_str().map(str::to_owned),
    })
}

fn time(v: &Value) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(v.as_str()?)
        .ok()
        .map(|t| t.with_timezone(&Utc))
}

fn text(v: &Value) -> Option<String> {
    v.as_str().map(str::to_owned)
}

fn tracker(v: &Value) -> Option<Tracker> {
    let details = v["tracking_details"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|d| {
            Some(TrackingDetail {
                occurred_at: time(&d["datetime"])?,
                status: d["status"].as_str()?.to_owned(),
                status_detail: text(&d["status_detail"]),
                message: d["message"].as_str().unwrap_or_default().to_owned(),
                city: text(&d["tracking_location"]["city"]),
                country: text(&d["tracking_location"]["country"]),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Tracker {
        id: v["id"].as_str()?.to_owned(),
        tracking_code: v["tracking_code"].as_str()?.to_owned(),
        status: TrackerStatus::parse(v["status"].as_str()?),
        status_detail: text(&v["status_detail"]),
        updated_at: time(&v["updated_at"])?,
        public_url: text(&v["public_url"]),
        details,
    })
}

fn webhook(v: &Value) -> Option<Webhook> {
    Some(Webhook {
        id: v["id"].as_str()?.to_owned(),
        url: v["url"].as_str()?.to_owned(),
        disabled_at: time(&v["disabled_at"]),
    })
}

fn unavailable(message: String) -> Error {
    Error::Unavailable {
        message,
        retry_after: None,
    }
}

fn unexpected() -> Error {
    unavailable("unexpected EasyPost answer".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "whsec_easypost_test";
    const BODY: &[u8] = br#"{"id":"evt_1","result":{"object":"Tracker","id":"trk_1"}}"#;
    const TS: &str = "Tue, 19 Aug 2025 20:37:09 -0000";
    const PATH: &str = "/v1/shipping/webhooks/easypost/ws";

    fn at(ts: &str) -> i64 {
        DateTime::parse_from_rfc2822(ts).unwrap().timestamp()
    }

    fn headers(pairs: &[(&'static str, &str)]) -> HeaderMap {
        let mut h = HeaderMap::new();
        for (k, v) in pairs {
            h.insert(*k, v.parse().unwrap());
        }
        h
    }

    #[test]
    fn v1_signs_the_raw_body_with_the_sdks_prefix() {
        // Python SDK: "hmac-sha256-hex=" + hmac(secret, body, sha256).hexdigest()
        let sig = sign_v1(SECRET, BODY);
        let mut m = <Hmac<Sha256> as KeyInit>::new_from_slice(SECRET.as_bytes()).unwrap();
        m.update(BODY);
        let want = format!("hmac-sha256-hex={}", hex::encode(m.finalize().into_bytes()));
        assert_eq!(sig, want);
        let now = at(TS);
        assert!(verify(
            SECRET,
            &headers(&[("x-hmac-signature", &sig)]),
            BODY,
            now
        ));
        // Prefix and hex compare without case.
        let upper = sig.to_ascii_uppercase();
        assert!(verify(
            SECRET,
            &headers(&[("x-hmac-signature", &upper)]),
            BODY,
            now
        ));
        for bad in [
            sign_v1("other", BODY),
            sign_v1(SECRET, b"{}"),
            sig.trim_start_matches(SIG_PREFIX).to_owned(),
            format!("{SIG_PREFIX}zz"),
            SIG_PREFIX.to_owned(),
            String::new(),
        ] {
            let h = headers(&[("x-hmac-signature", &bad)]);
            assert!(!verify(SECRET, &h, BODY, now), "{bad}");
        }
        assert!(!verify(SECRET, &HeaderMap::new(), BODY, now), "no header");
        assert!(!verify(
            "",
            &headers(&[("x-hmac-signature", &sign_v1("", BODY))]),
            BODY,
            now
        ));
    }

    #[test]
    fn v2_signs_timestamp_method_path_and_body_and_must_be_fresh() {
        let sig = sign_v2(SECRET, TS, PATH, BODY);
        let mut m = <Hmac<Sha256> as KeyInit>::new_from_slice(SECRET.as_bytes()).unwrap();
        m.update(format!("{TS}POST{PATH}").as_bytes());
        m.update(BODY);
        assert_eq!(
            sig,
            format!("{SIG_PREFIX}{}", hex::encode(m.finalize().into_bytes()))
        );
        let v2 = |sig: &str, ts: &str, path: &str| {
            headers(&[
                ("x-hmac-signature-v2", sig),
                ("x-timestamp", ts),
                ("x-path", path),
            ])
        };
        let now = at(TS);
        assert!(verify(SECRET, &v2(&sig, TS, PATH), BODY, now));
        assert!(verify(SECRET, &v2(&sig, TS, PATH), BODY, now + PAST_SECS));
        assert!(verify(SECRET, &v2(&sig, TS, PATH), BODY, now - FUTURE_SECS));
        assert!(
            !verify(SECRET, &v2(&sig, TS, PATH), BODY, now + PAST_SECS + 1),
            "stale"
        );
        assert!(
            !verify(SECRET, &v2(&sig, TS, PATH), BODY, now - FUTURE_SECS - 1),
            "future"
        );
        assert!(
            !verify(SECRET, &v2(&sig, TS, "/other"), BODY, now),
            "path changed"
        );
        let later = "Tue, 19 Aug 2025 20:37:10 -0000";
        assert!(
            !verify(SECRET, &v2(&sig, later, PATH), BODY, now),
            "time changed"
        );
        assert!(
            !verify(SECRET, &v2(&sig, TS, PATH), b"{}", now),
            "body changed"
        );
        assert!(
            !verify(SECRET, &v2(&sig, "yesterday", PATH), BODY, now),
            "bad time"
        );
        assert!(
            !verify("other", &v2(&sig, TS, PATH), BODY, now),
            "wrong secret"
        );
        // Timezone offsets read: same instant written in +0200.
        let plus = "Tue, 19 Aug 2025 22:37:09 +0200";
        let sig_plus = sign_v2(SECRET, plus, PATH, BODY);
        assert!(verify(SECRET, &v2(&sig_plus, plus, PATH), BODY, now));
    }

    #[test]
    fn a_bad_v2_signature_does_not_fall_back_to_v1() {
        let now = at(TS);
        let h = headers(&[
            ("x-hmac-signature-v2", "hmac-sha256-hex=00"),
            ("x-timestamp", TS),
            ("x-path", PATH),
            ("x-hmac-signature", &sign_v1(SECRET, BODY)),
        ]);
        assert!(!verify(SECRET, &h, BODY, now));
        // Only part of v2 sent: v1 decides.
        let h = headers(&[
            ("x-timestamp", TS),
            ("x-hmac-signature", &sign_v1(SECRET, BODY)),
        ]);
        assert!(verify(SECRET, &h, BODY, now));
    }

    #[test]
    fn retry_after_reads_seconds_only() {
        let h = |v: &str| {
            let mut h = reqwest::header::HeaderMap::new();
            h.insert(reqwest::header::RETRY_AFTER, v.parse().unwrap());
            retry_after(&h)
        };
        assert_eq!(h("7"), Some(7));
        assert_eq!(h(" 30 "), Some(30));
        assert_eq!(h("Wed, 21 Oct 2026 07:28:00 GMT"), None);
        assert_eq!(h("-1"), None);
        assert_eq!(retry_after(&reqwest::header::HeaderMap::new()), None);
    }

    #[test]
    fn ids_outside_easyposts_alphabet_are_unknown() {
        assert!(id_ok("shp_0a1B").is_ok());
        for bad in ["", "shp/1", "../x", "a b", "trk_1?x=1"] {
            assert_eq!(id_ok(bad), Err(Error::NotFound), "{bad:?}");
        }
        assert!(id_ok(&"a".repeat(256)).is_err());
    }

    #[test]
    fn a_shipment_without_postage_has_no_label() {
        assert!(label(&json!({ "id": "shp_1", "postage_label": null })).is_none());
        let q = quoted(&json!({ "id": "shp_1", "rates": [], "to_address": {} })).unwrap();
        assert!(!q.address_ok, "unchecked address is not ok");
        assert_eq!(q.address_messages.len(), 1);
    }
}
