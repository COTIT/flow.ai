use std::time::Duration;

use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use zeroize::Zeroizing;

use crate::{AppError, integrations::fetch::encode, outbound::Outbound};

/// No Debug or serialization: carries server secrets.
pub struct FarmSms {
    key: Zeroizing<[u8; 32]>,
    sender: Sender,
}

enum Sender {
    Twilio {
        http: Outbound,
        sid: String,
        token: Zeroizing<String>,
        from: String,
    },
    #[cfg(test)]
    Capture(tokio::sync::mpsc::UnboundedSender<(String, String)>),
}

impl FarmSms {
    pub(crate) fn from_lookup(
        get: &impl Fn(&str) -> Option<String>,
    ) -> Result<Option<Self>, String> {
        let value = |key| get(key).filter(|s| !s.trim().is_empty());
        let vars = (
            value("FARM_SMS_TWILIO_SID"),
            value("FARM_SMS_TWILIO_TOKEN"),
            value("FARM_SMS_FROM"),
            value("FARM_SMS_HMAC_KEY"),
        );
        let (sid, token, from, secret) = match vars {
            (None, None, None, None) => return Ok(None),
            (Some(sid), Some(token), Some(from), Some(key)) => (sid, token, from, key),
            _ => return Err("FARM_SMS_TWILIO_SID, FARM_SMS_TWILIO_TOKEN, FARM_SMS_FROM and FARM_SMS_HMAC_KEY must be set together".into()),
        };
        if sid.len() != 34
            || !sid.starts_with("AC")
            || !sid[2..].bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err("FARM_SMS_TWILIO_SID must be an account SID".into());
        }
        if from.chars().any(char::is_control) || from.len() > 32 {
            return Err("invalid FARM_SMS_FROM".into());
        }
        let mut key = Zeroizing::new([0; 32]);
        hex::decode_to_slice(secret, &mut key[..])
            .map_err(|_| "FARM_SMS_HMAC_KEY must be 32 random bytes in hex")?;
        Ok(Some(Self {
            key,
            sender: Sender::Twilio {
                http: Outbound::new(&[])?,
                sid,
                token: Zeroizing::new(token),
                from,
            },
        }))
    }

    pub(super) fn mac(&self, parts: &[&[u8]]) -> Result<Hmac<Sha256>, AppError> {
        let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(&self.key[..])
            .map_err(|_| AppError::Internal("SMS key unavailable".into()))?;
        for part in parts {
            mac.update(&(part.len() as u64).to_be_bytes());
            mac.update(part);
        }
        Ok(mac)
    }

    pub(super) async fn send(&self, to: &str, body: &str) -> Result<(), AppError> {
        let accepted = match &self.sender {
            Sender::Twilio {
                http,
                sid,
                token,
                from,
            } => {
                let request = http
                    .request(
                        reqwest::Method::POST,
                        &format!("https://api.twilio.com/2010-04-01/Accounts/{sid}/Messages.json"),
                    )
                    .timeout(Duration::from_secs(10))
                    .basic_auth(sid, Some(token.as_str()))
                    .header("Content-Type", "application/x-www-form-urlencoded")
                    .body(format!(
                        "From={}&To={}&Body={}",
                        encode(from),
                        encode(to),
                        encode(body)
                    ));
                http.send(request)
                    .await
                    .is_ok_and(|res| res.status().is_success())
            }
            #[cfg(test)]
            Sender::Capture(tx) => tx.send((to.to_owned(), body.to_owned())).is_ok(),
        };
        // Provider responses can echo both destination and content.
        accepted
            .then_some(())
            .ok_or_else(|| AppError::Internal("SMS delivery unavailable".into()))
    }

    #[cfg(test)]
    pub(super) fn capture() -> (Self, tokio::sync::mpsc::UnboundedReceiver<(String, String)>) {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        (
            Self {
                key: Zeroizing::new([7; 32]),
                sender: Sender::Capture(tx),
            },
            rx,
        )
    }
}
