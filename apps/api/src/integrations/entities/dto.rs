//! Entity and counterparty bodies (contracts §16.11 JSON).

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::http::json::{Rules, Validate};

/// One registered entity.
#[derive(Serialize, ToSchema)]
pub struct Entity {
    pub id: Uuid,
    pub connection_id: Uuid,
    /// `odoo`, `netsuite`, `erpnext`, `zoho_inventory` or `office`.
    pub provider: String,
    /// Odoo company id, NetSuite subsidiary id, ERPNext company name, Zoho organization id or `office`.
    pub scope_ref: String,
    pub legal_name: String,
    pub functional_currency_ref: String,
    /// `active` or `paused`.
    pub status: String,
}

#[derive(Deserialize, ToSchema)]
pub struct EntityInput {
    #[schema(value_type = Uuid)]
    connection_id: Option<String>,
    #[schema(max_length = 140)]
    scope_ref: Option<String>,
    #[schema(max_length = 200)]
    legal_name: Option<String>,
    #[schema(max_length = 64)]
    functional_currency_ref: Option<String>,
    /// `active` (default) or `paused`.
    status: Option<String>,
}

/// Full replace of the registry by `(connection_id, scope_ref)`; absent entities are removed.
#[derive(Deserialize, ToSchema)]
pub struct EntitiesInput {
    entities: Option<Vec<EntityInput>>,
}

/// One valid entity row.
pub struct NewEntity {
    pub connection_id: Uuid,
    pub scope_ref: String,
    pub legal_name: String,
    pub functional_currency_ref: String,
    pub status: String,
}

impl Validate for EntitiesInput {
    type Valid = Vec<NewEntity>;

    fn validate(self, r: &mut Rules) -> Option<Vec<NewEntity>> {
        let Some(list) = self.entities else {
            r.missing("entities");
            return None;
        };
        r.check("entities", list.len() <= 200, "At most 200 entities.");
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for (i, e) in list.into_iter().enumerate() {
            let f = |k: &str| format!("entities.{i}.{k}");
            let conn = r
                .required(&f("connection_id"), e.connection_id)
                .and_then(|c| match Uuid::parse_str(&c) {
                    Ok(u) => Some(u),
                    Err(_) => {
                        r.add(&f("connection_id"), "The connection must be a valid id.");
                        None
                    }
                });
            let scope = r.text(&f("scope_ref"), e.scope_ref, 140);
            let name = r.text(&f("legal_name"), e.legal_name, 200);
            let cur = r.text(&f("functional_currency_ref"), e.functional_currency_ref, 64);
            let status = e.status.unwrap_or_else(|| "active".into());
            r.check(
                &f("status"),
                matches!(status.as_str(), "active" | "paused"),
                "The status must be active or paused.",
            );
            if let Some(c) = conn {
                r.check(
                    &f("scope_ref"),
                    seen.insert((c, scope.clone())),
                    "This entity is listed twice.",
                );
                out.push(NewEntity {
                    connection_id: c,
                    scope_ref: scope,
                    legal_name: name,
                    functional_currency_ref: cur,
                    status,
                });
            }
        }
        Some(out)
    }
}

/// How the counterparty appears in this entity's books.
#[derive(Serialize, ToSchema)]
pub struct Counterparty {
    pub id: Uuid,
    pub counterparty_entity_id: Uuid,
    pub partner_ext_id: String,
    #[schema(required = true)]
    pub receivable_account_ref: Option<String>,
    #[schema(required = true)]
    pub payable_account_ref: Option<String>,
}

#[derive(Deserialize, ToSchema)]
pub struct CounterpartyInput {
    #[schema(value_type = Uuid)]
    counterparty_entity_id: Option<String>,
    #[schema(max_length = 100)]
    partner_ext_id: Option<String>,
    #[schema(max_length = 100)]
    receivable_account_ref: Option<String>,
    #[schema(max_length = 100)]
    payable_account_ref: Option<String>,
}

/// Full replace of one entity's counterparties.
#[derive(Deserialize, ToSchema)]
pub struct CounterpartiesInput {
    counterparties: Option<Vec<CounterpartyInput>>,
}

/// One valid counterparty row.
pub struct NewCounterparty {
    pub counterparty_entity_id: Uuid,
    pub partner_ext_id: String,
    pub receivable_account_ref: Option<String>,
    pub payable_account_ref: Option<String>,
}

impl Validate for CounterpartiesInput {
    type Valid = Vec<NewCounterparty>;

    fn validate(self, r: &mut Rules) -> Option<Vec<NewCounterparty>> {
        let Some(list) = self.counterparties else {
            r.missing("counterparties");
            return None;
        };
        r.check(
            "counterparties",
            list.len() <= 200,
            "At most 200 counterparties.",
        );
        let (mut ents, mut partners) = (HashSet::new(), HashSet::new());
        let mut out = Vec::new();
        for (i, c) in list.into_iter().enumerate() {
            let f = |k: &str| format!("counterparties.{i}.{k}");
            let id = r
                .required(&f("counterparty_entity_id"), c.counterparty_entity_id)
                .and_then(|s| Uuid::parse_str(&s).ok());
            let partner = r.text(&f("partner_ext_id"), c.partner_ext_id, 100);
            let rec = r.opt_text(&f("receivable_account_ref"), c.receivable_account_ref, 100);
            let pay = r.opt_text(&f("payable_account_ref"), c.payable_account_ref, 100);
            r.check(
                &f("partner_ext_id"),
                partner.is_empty() || partners.insert(partner.clone()),
                "This partner is listed twice.",
            );
            match id {
                Some(e) => {
                    r.check(
                        &f("counterparty_entity_id"),
                        ents.insert(e),
                        "This entity is listed twice.",
                    );
                    out.push(NewCounterparty {
                        counterparty_entity_id: e,
                        partner_ext_id: partner,
                        receivable_account_ref: rec,
                        payable_account_ref: pay,
                    });
                }
                None => r.add(
                    &f("counterparty_entity_id"),
                    "The counterparty must be an entity of this group.",
                ),
            }
        }
        Some(out)
    }
}
