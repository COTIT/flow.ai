//! WF-18 call-back body (contracts §16.11 `review_cases_callbacks_create`). Bank values never
//! appear here (Y7); the number used always comes from the previous master data.

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use super::repo::NewCallback;
use crate::http::json::{Rules, Validate};

/// Call-back outcomes (§16.7).
pub const OUTCOMES: [&str; 3] = ["confirmed", "refused", "no_answer"];

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "A call to the vendor on the number from the previous master data (never the number in the change request)."
)]
pub struct CallbackInput {
    /// When the call took place (RFC 3339); not in the future.
    #[schema(value_type = String, format = DateTime)]
    pub called_at: Option<String>,
    /// Who answered at the vendor.
    #[schema(value_type = String, max_length = 200)]
    pub contact_name: Option<String>,
    #[schema(value_type = String, example = "confirmed")]
    pub outcome: Option<String>,
    #[schema(max_length = 2000)]
    pub note: Option<String>,
}

impl Validate for CallbackInput {
    type Valid = NewCallback;

    fn validate(self, r: &mut Rules) -> Option<NewCallback> {
        let at = r.required("called_at", self.called_at);
        let called_at = at.as_deref().and_then(|s| {
            let t = DateTime::parse_from_rfc3339(s).ok().map(|t| t.to_utc());
            r.check(
                "called_at",
                t.is_some(),
                "The called at must be a date and time.",
            );
            t
        });
        if let Some(t) = called_at {
            // a few minutes of clock skew between phone and server
            r.check(
                "called_at",
                t <= Utc::now() + Duration::minutes(5),
                "The call cannot be in the future.",
            );
        }
        let contact_name = r.text("contact_name", self.contact_name, 200);
        let outcome = r.required("outcome", self.outcome).unwrap_or_default();
        if !outcome.is_empty() {
            r.check(
                "outcome",
                OUTCOMES.contains(&outcome.as_str()),
                "The outcome must be confirmed, refused or no_answer.",
            );
        }
        let note = r.opt_text("note", self.note, 2000);
        Some(NewCallback {
            called_at: called_at.unwrap_or_default(),
            contact_name,
            outcome,
            note,
        })
    }
}

#[derive(Serialize, ToSchema)]
#[schema(description = "The recorded call-back.")]
pub struct CallbackCreated {
    pub callback_id: Uuid,
}
