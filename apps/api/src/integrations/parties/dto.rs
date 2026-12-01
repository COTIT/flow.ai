//! Y2 party bodies (contracts §16.11 `Party`).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::http::json::{Rules, Validate};

/// Party kinds (§16.5).
pub const KINDS: &[&str] = &["customer", "vendor", "item", "person"];

#[derive(Serialize, ToSchema, Clone, Debug)]
#[schema(description = "The person who confirmed or rejected the link.")]
pub struct DecidedBy {
    pub user_id: Uuid,
    pub name: String,
}

/// One ERP record of a party in one entity.
#[derive(Serialize, ToSchema, Clone, Debug)]
pub struct PartyLink {
    pub id: Uuid,
    pub entity_id: Uuid,
    pub entity_label: String,
    pub ext_id: String,
    #[schema(example = "tax_id")]
    pub match_basis: String,
    #[schema(example = "suggested")]
    pub status: String,
    #[schema(required = true)]
    pub decided_by: Option<DecidedBy>,
    #[schema(required = true)]
    pub decided_at: Option<DateTime<Utc>>,
}

/// One group customer, vendor, item or person across entities.
#[derive(Serialize, ToSchema, Clone, Debug)]
pub struct Party {
    pub id: Uuid,
    #[schema(example = "customer")]
    pub kind: String,
    pub label: String,
    pub links: Vec<PartyLink>,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PartyQuery {
    /// `customer`, `vendor`, `item` or `person`.
    pub kind: Option<String>,
    /// Matches the label, the party id or a linked record id.
    pub q: Option<String>,
    /// Only parties with a link in this status.
    pub status: Option<String>,
    #[param(value_type = Option<i64>)]
    pub page: Option<String>,
    #[param(value_type = Option<i64>)]
    pub page_size: Option<String>,
}

#[derive(Deserialize, ToSchema)]
pub struct LinkInput {
    #[schema(value_type = String, format = Uuid)]
    pub entity_id: Option<String>,
    #[schema(value_type = String, max_length = 100)]
    pub ext_id: Option<String>,
}

/// Valid link input.
#[derive(Clone, Debug)]
pub struct NewLink {
    pub entity_id: Uuid,
    pub ext_id: String,
}

fn link(r: &mut Rules, at: &str, l: LinkInput) -> NewLink {
    let field = format!("{at}entity_id");
    let raw = r.required(&field, l.entity_id);
    let entity_id = crate::http::list::id(r, &field, raw.as_deref());
    NewLink {
        entity_id: entity_id.unwrap_or_default(),
        ext_id: r.text(&format!("{at}ext_id"), l.ext_id, 100),
    }
}

impl Validate for LinkInput {
    type Valid = NewLink;

    fn validate(self, r: &mut Rules) -> Option<NewLink> {
        Some(link(r, "", self))
    }
}

#[derive(Deserialize, ToSchema)]
#[schema(description = "Manual party; its links are confirmed at once (`match_basis` manual).")]
pub struct PartyInput {
    #[schema(value_type = String, example = "customer")]
    pub kind: Option<String>,
    #[schema(value_type = String, max_length = 200)]
    pub label: Option<String>,
    #[schema(value_type = Vec<LinkInput>)]
    pub links: Option<Vec<LinkInput>>,
}

/// Valid party input.
pub struct NewParty {
    pub kind: String,
    pub label: String,
    pub links: Vec<NewLink>,
}

fn kind(r: &mut Rules, v: Option<String>) -> String {
    let k = r.required("kind", v).unwrap_or_default();
    if !k.is_empty() {
        r.check(
            "kind",
            KINDS.contains(&k.as_str()),
            "The selected kind is invalid.",
        );
    }
    k
}

impl Validate for PartyInput {
    type Valid = NewParty;

    fn validate(self, r: &mut Rules) -> Option<NewParty> {
        let kind = kind(r, self.kind);
        let label = r.text("label", self.label, 200);
        let links = self
            .links
            .unwrap_or_default()
            .into_iter()
            .enumerate()
            .map(|(i, l)| link(r, &format!("links.{i}."), l))
            .collect();
        Some(NewParty { kind, label, links })
    }
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "`ext_id` repeats the link's record id (voice confirmation); `reason` is required to reject."
)]
pub struct DecideInput {
    #[schema(value_type = String, example = "confirm")]
    pub decision: Option<String>,
    #[schema(value_type = String, max_length = 100)]
    pub ext_id: Option<String>,
    #[schema(max_length = 2000)]
    pub reason: Option<String>,
}

/// Valid decide body.
pub struct Decide {
    pub confirm: bool,
    pub ext_id: String,
    pub reason: Option<String>,
}

impl Validate for DecideInput {
    type Valid = Decide;

    fn validate(self, r: &mut Rules) -> Option<Decide> {
        let d = r.required("decision", self.decision).unwrap_or_default();
        if !d.is_empty() {
            r.check(
                "decision",
                matches!(d.as_str(), "confirm" | "reject"),
                "The decision must be confirm or reject.",
            );
        }
        let ext_id = r.text("ext_id", self.ext_id, 100);
        let reason = r.opt_text("reason", self.reason, 2000);
        if d == "reject" && reason.is_none() {
            r.missing("reason");
        }
        Some(Decide {
            confirm: d == "confirm",
            ext_id,
            reason,
        })
    }
}

#[derive(Deserialize, ToSchema)]
pub struct ScanInput {
    #[schema(value_type = String, example = "customer")]
    pub kind: Option<String>,
}

impl Validate for ScanInput {
    type Valid = String;

    fn validate(self, r: &mut Rules) -> Option<String> {
        let k = kind(r, self.kind);
        // shortcut: customer (V1b) and vendor (V2c) arms exist; V3b/V3d add item, person.
        if KINDS.contains(&k.as_str()) && !matches!(k.as_str(), "customer" | "vendor") {
            r.add("kind", "Only customers and vendors can be scanned for now.");
        }
        Some(k)
    }
}

#[derive(Serialize, ToSchema)]
pub struct PartyCreated {
    pub party_id: Uuid,
}

#[derive(Serialize, ToSchema)]
pub struct LinkCreated {
    pub link_id: Uuid,
}
