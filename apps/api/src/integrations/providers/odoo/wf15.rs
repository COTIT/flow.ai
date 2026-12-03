//! WF-15 Odoo item calls (facts R5 G7, VERIFIED from code; create rights UNVERIFIED, W2-L10):
//! `product.template` `search_read` by `default_code`, `create` with `name`, `default_code`, `type`
//! `consu` and optional `uom_id` / `categ_id` / `taxes_id`, `read` back. The item id Sayla keeps
//! is the template's `product_variant_id` (the `product.product` WF-01 lines use). No price (D-W14).

use serde_json::{Value, json};

use super::Client;
use crate::{
    integrations::capability::{CreateOutcome, ErrorClass, ProviderError},
    workflows::{
        wf06_replenish::read::odoo_rejected,
        wf15_item_onboard::erp::{Item, NewItem, ambiguous_code},
    },
};

const MODEL: &str = "product.template";
const FIELDS: [&str; 4] = ["id", "default_code", "product_variant_id", "uom_id"];

fn unreadable() -> ProviderError {
    ProviderError {
        class: ErrorClass::Unknown,
        detail: "Odoo sent an item that could not be read.".into(),
        code: None,
        http_status: Some(200),
    }
}

/// `[id, "label"]` many2one → id text.
fn m2o(v: &Value) -> Option<String> {
    v.get(0)?.as_i64().map(|i| i.to_string())
}

fn item(v: &Value) -> Result<Item, ProviderError> {
    Ok(Item {
        id: m2o(&v["product_variant_id"]).ok_or_else(unreadable)?,
        code: v["default_code"]
            .as_str()
            .ok_or_else(unreadable)?
            .to_owned(),
        uom: m2o(&v["uom_id"]),
    })
}

fn int(s: &Option<String>) -> Option<i64> {
    s.as_deref().and_then(|v| v.parse().ok())
}

/// `vals_list` for one create.
pub fn payload(i: &NewItem) -> Value {
    let mut vals = json!({"name": i.name, "default_code": i.code, "type": "consu"});
    if let Some(u) = int(&i.uom) {
        vals["uom_id"] = json!(u);
    }
    if let Some(c) = int(&i.category) {
        vals["categ_id"] = json!(c);
    }
    if let Some(t) = int(&i.tax) {
        vals["taxes_id"] = json!([[6, 0, [t]]]);
    }
    json!({"vals_list": [vals]})
}

impl Client {
    /// Templates whose `default_code` is `code` (not unique in Odoo, G7: two is a conflict).
    pub async fn wf15_find(&self, code: &str) -> Result<Option<Item>, ProviderError> {
        let rows = self
            .call(
                MODEL,
                "search_read",
                json!({"domain": [["default_code", "=", code]], "fields": FIELDS, "limit": 2}),
            )
            .await?;
        match rows.as_array().map(Vec::as_slice) {
            Some([]) => Ok(None),
            Some([one]) => item(one).map(Some),
            Some(_) => Err(ambiguous_code("Odoo", code)),
            None => Err(unreadable()),
        }
    }

    /// One `create`. An Odoo exception body means nothing was committed (JSON-2 transaction).
    pub async fn wf15_create(&self, i: &NewItem) -> CreateOutcome {
        match self.call(MODEL, "create", payload(i)).await {
            Ok(v) => match v.get(0).and_then(Value::as_i64) {
                Some(id) => CreateOutcome::Created {
                    id: id.to_string(),
                    location: None,
                },
                None => CreateOutcome::Ambiguous(unreadable()),
            },
            Err(e) if odoo_rejected(&e) => CreateOutcome::Rejected(e),
            Err(mut e) => {
                e.class = ErrorClass::Ambiguous;
                CreateOutcome::Ambiguous(e)
            }
        }
    }

    /// Read template `id` back.
    pub async fn wf15_read(&self, id: &str) -> Result<Item, ProviderError> {
        let id: i64 = id.parse().map_err(|_| unreadable())?;
        let rows = self
            .call(MODEL, "read", json!({"ids": [id], "fields": FIELDS}))
            .await?;
        rows.get(0).map_or_else(|| Err(unreadable()), item)
    }
}
