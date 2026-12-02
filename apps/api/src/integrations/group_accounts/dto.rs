//! Group chart and account-map bodies (contracts §16.11 `GroupAccount` / `AccountMap`).

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::http::json::{Rules, Validate};

/// Group account classes.
pub const CLASSES: [&str; 5] = ["asset", "liability", "equity", "income", "expense"];

/// One account of the group chart.
#[derive(Serialize, ToSchema)]
pub struct GroupAccount {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    /// `asset`, `liability`, `equity`, `income` or `expense`.
    pub class: String,
    pub active: bool,
}

#[derive(Deserialize, ToSchema)]
pub struct GroupAccountInput {
    #[schema(max_length = 32)]
    code: Option<String>,
    #[schema(max_length = 200)]
    name: Option<String>,
    /// `asset`, `liability`, `equity`, `income` or `expense`.
    class: Option<String>,
    /// Default true.
    active: Option<bool>,
}

/// Full replace of the group chart by `code`; absent accounts are removed.
#[derive(Deserialize, ToSchema)]
pub struct GroupAccountsInput {
    accounts: Option<Vec<GroupAccountInput>>,
}

/// One valid group account row.
pub struct NewGroupAccount {
    pub code: String,
    pub name: String,
    pub class: String,
    pub active: bool,
}

impl Validate for GroupAccountsInput {
    type Valid = Vec<NewGroupAccount>;

    fn validate(self, r: &mut Rules) -> Option<Vec<NewGroupAccount>> {
        let Some(list) = self.accounts else {
            r.missing("accounts");
            return None;
        };
        r.check("accounts", list.len() <= 2000, "At most 2000 accounts.");
        let mut seen = HashSet::new();
        let mut out = Vec::with_capacity(list.len());
        for (i, a) in list.into_iter().enumerate() {
            let f = |k: &str| format!("accounts.{i}.{k}");
            let code = r.text(&f("code"), a.code, 32);
            let name = r.text(&f("name"), a.name, 200);
            let class = a.class.unwrap_or_default();
            r.check(
                &f("class"),
                CLASSES.contains(&class.as_str()),
                "The class must be asset, liability, equity, income or expense.",
            );
            r.check(
                &f("code"),
                code.is_empty() || seen.insert(code.clone()),
                "This code is listed twice.",
            );
            out.push(NewGroupAccount {
                code,
                name,
                class,
                active: a.active.unwrap_or(true),
            });
        }
        Some(out)
    }
}

/// One entity account mapped to a group account.
#[derive(Serialize, Deserialize, ToSchema)]
pub struct AccountMap {
    /// The account id in the entity's ERP (as the close pack lists it).
    #[schema(max_length = 100)]
    pub account_ext_id: String,
    pub group_account_id: Uuid,
}

#[derive(Deserialize, ToSchema)]
pub struct AccountMapInput {
    #[schema(max_length = 100)]
    account_ext_id: Option<String>,
    #[schema(value_type = Uuid)]
    group_account_id: Option<String>,
}

/// Full replace of one entity's account map.
#[derive(Deserialize, ToSchema)]
pub struct AccountMapsInput {
    maps: Option<Vec<AccountMapInput>>,
}

impl Validate for AccountMapsInput {
    type Valid = Vec<AccountMap>;

    fn validate(self, r: &mut Rules) -> Option<Vec<AccountMap>> {
        let Some(list) = self.maps else {
            r.missing("maps");
            return None;
        };
        r.check("maps", list.len() <= 5000, "At most 5000 accounts.");
        let mut seen = HashSet::new();
        let mut out = Vec::with_capacity(list.len());
        for (i, m) in list.into_iter().enumerate() {
            let f = |k: &str| format!("maps.{i}.{k}");
            let ext = r.text(&f("account_ext_id"), m.account_ext_id, 100);
            r.check(
                &f("account_ext_id"),
                ext.is_empty() || seen.insert(ext.clone()),
                "This account is listed twice.",
            );
            match r
                .required(&f("group_account_id"), m.group_account_id)
                .map(|s| Uuid::parse_str(&s))
            {
                Some(Ok(g)) => out.push(AccountMap {
                    account_ext_id: ext,
                    group_account_id: g,
                }),
                Some(Err(_)) => r.add(
                    &f("group_account_id"),
                    "The selected group account is invalid.",
                ),
                None => {}
            }
        }
        Some(out)
    }
}
