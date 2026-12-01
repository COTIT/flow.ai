//! `PurchaseOrderSink` for Zoho Inventory (ZW7, contracts §12.11): create one PO with
//! `purchaseorder_number` = the execution's correlation id (`ignore_auto_number_generation=true`),
//! read it back, find it again by a capped list scan (no number filter is documented, facts §6a).
//! Body fields from ZI/purchaseorders "Create" (line price is `purchase_rate`; no currency
//! argument: Zoho takes the vendor's). Duplicate-number behaviour and the 201 body are Z-L14/Z-L20.

use std::str::FromStr;

use rust_decimal::Decimal;
use serde_json::{Value, json};

use super::{Client, PER_PAGE, RUN_CALL_CAP, errors, num};
use crate::{
    integrations::capability::{
        CreateOutcome, ErrorClass, NewPo, NewPoLine, ProviderError, PurchaseOrderSink, TargetPo,
    },
    outbound::Failure,
};

fn number(d: Decimal) -> Result<Value, ProviderError> {
    serde_json::Number::from_str(&d.to_string())
        .map(Value::Number)
        .map_err(|_| errors::unreadable("decimal"))
}

/// POST body. `subsidiary_id` is not sent: it must be this organization (checked by the caller).
pub fn payload(po: &NewPo) -> Result<Value, ProviderError> {
    let mut items = Vec::with_capacity(po.lines.len());
    for l in &po.lines {
        let mut line = json!({
            "item_id": l.item_id,
            "quantity": number(l.quantity)?,
            "purchase_rate": number(l.rate)?,
        });
        if let Some(u) = &l.unit_id {
            line["unit"] = json!(u);
        }
        items.push(line);
    }
    let mut body = json!({
        "purchaseorder_number": po.external_id,
        "vendor_id": po.vendor_id,
        "line_items": items,
    });
    if let Some(loc) = &po.location_id {
        body["location_id"] = json!(loc);
    }
    Ok(body)
}

/// Exact decimal from a JSON number token (arbitrary_precision) or a decimal string.
fn dec(v: &Value) -> Option<Decimal> {
    let text = match v {
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        _ => return None,
    };
    Decimal::from_str(&text)
        .or_else(|_| Decimal::from_scientific(&text))
        .ok()
}

/// Normalise a GET `purchase_order` for WF-01 verify. `subsidiary_id` = the organization.
pub fn normalise(org: &str, v: &Value) -> Result<TargetPo, ProviderError> {
    let id =
        num::id(&v["purchaseorder_id"]).ok_or_else(|| errors::unreadable("purchaseorder_id"))?;
    let need = |f: &str| num::id(&v[f]).ok_or_else(|| errors::unreadable(f));
    let items = v["line_items"]
        .as_array()
        .ok_or_else(|| errors::unreadable("line_items"))?;
    let mut lines = Vec::with_capacity(items.len());
    for l in items {
        lines.push(NewPoLine {
            item_id: num::id(&l["item_id"]).ok_or_else(|| errors::unreadable("item_id"))?,
            unit_id: l["unit"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
            quantity: dec(&l["quantity"]).ok_or_else(|| errors::unreadable("quantity"))?,
            // `purchase_rate` per the attribute table; `rate` as the create reply may name it.
            rate: dec(&l["purchase_rate"])
                .or_else(|| dec(&l["rate"]))
                .ok_or_else(|| errors::unreadable("purchase_rate"))?,
            date: None,
        });
    }
    Ok(TargetPo {
        id,
        external_id: v["purchaseorder_number"].as_str().map(str::to_owned),
        vendor_id: need("vendor_id")?,
        subsidiary_id: org.to_owned(),
        currency_id: need("currency_id")?,
        lines,
        untaxed: dec(&v["sub_total"]),
        tax: dec(&v["tax_total"]),
    })
}

impl Client {
    /// One POST of `body`; a 401 before Zoho handled it refreshes and resends once.
    async fn post_create(&self, path: &str, body: &Value) -> CreateOutcome {
        let url = self.url(path, &[("ignore_auto_number_generation", "true")]);
        let mut retried = false;
        loop {
            let token = match self.token().await {
                Ok(t) => t,
                Err(e) => return CreateOutcome::Rejected(e),
            };
            let req = self
                .outbound
                .request(reqwest::Method::POST, &url)
                .timeout(self.timeout)
                .header(
                    "Authorization",
                    format!("Zoho-oauthtoken {}", token.expose()),
                )
                .header("Content-Type", "application/json")
                .body(body.to_string());
            let res = match self.outbound.execute(req).await {
                Ok(r) => r,
                // Never connected: nothing reached Zoho.
                Err(Failure::Http(e)) if e.is_connect() => {
                    return CreateOutcome::Rejected(errors::transport(Failure::Http(e)));
                }
                Err(Failure::Refused(e)) => {
                    return CreateOutcome::Rejected(errors::transport(Failure::Refused(e)));
                }
                Err(f) => {
                    let mut e = errors::transport(f);
                    e.class = ErrorClass::Ambiguous;
                    return CreateOutcome::Ambiguous(e);
                }
            };
            let status = res.status().as_u16();
            let reply: Value = match res.bytes().await {
                Ok(b) => serde_json::from_slice(&b).unwrap_or_default(),
                Err(_) => Value::Null,
            };
            if status == 401 && !retried {
                self.forget_token();
                retried = true;
                continue;
            }
            return match status {
                200 | 201 if reply["code"].as_i64() == Some(0) => {
                    match num::id(&reply["purchase_order"]["purchaseorder_id"]) {
                        Some(id) => CreateOutcome::Created { id, location: None },
                        None => CreateOutcome::Ambiguous(errors::err(
                            ErrorClass::Ambiguous,
                            "Zoho answered without a readable purchase order id.",
                            None,
                            Some(status),
                        )),
                    }
                }
                // Not committed by the documented meaning of 4xx (400 bad request, 429 limits).
                400..=499 => CreateOutcome::Rejected(errors::from_reply(status, &reply)),
                // 5xx, 2xx with code != 0 or no body: may have committed.
                s => {
                    let mut e = errors::from_reply(s, &reply);
                    e.class = ErrorClass::Ambiguous;
                    CreateOutcome::Ambiguous(e)
                }
            };
        }
    }
}

impl PurchaseOrderSink for Client {
    /// PARTIAL (Z-L14): scans `GET /purchaseorders` for `purchaseorder_number == eid`, at most
    /// `RUN_CALL_CAP` pages. A miss after the whole list is None; a capped scan proves nothing.
    async fn find_by_external_id(&self, eid: &str) -> Result<Option<TargetPo>, ProviderError> {
        let p = self
            .pages(
                "/purchaseorders",
                "purchaseorders",
                &[],
                PER_PAGE,
                RUN_CALL_CAP,
            )
            .await?;
        let hits: Vec<String> = p
            .rows
            .iter()
            .filter(|r| r["purchaseorder_number"].as_str() == Some(eid))
            .filter_map(|r| num::id(&r["purchaseorder_id"]))
            .collect();
        match hits.as_slice() {
            [] if p.partial.is_some() => Err(errors::err(
                ErrorClass::Unknown,
                "Zoho has more purchase orders than one check reads, so absence is not proven.",
                None,
                None,
            )),
            [] => Ok(None),
            [one] => self.read(one).await.map(Some),
            many => Err(errors::err(
                ErrorClass::Conflict,
                format!("{} Zoho purchase orders share number {eid}.", many.len()),
                None,
                None,
            )),
        }
    }

    /// One create, never retried here except the 401 refresh (at-most-once belongs to the
    /// caller). A company mapped to another organization is refused before any call.
    async fn create(&self, po: &NewPo) -> CreateOutcome {
        if po.subsidiary_id != self.organization_id {
            return CreateOutcome::Rejected(errors::err(
                ErrorClass::Validation,
                "The company is mapped to another Zoho organization than this connection's.",
                None,
                None,
            ));
        }
        match payload(po) {
            Ok(body) => self.post_create("/purchaseorders", &body).await,
            Err(e) => CreateOutcome::Rejected(e),
        }
    }

    async fn read(&self, id: &str) -> Result<TargetPo, ProviderError> {
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
            return Err(errors::err(
                ErrorClass::Validation,
                "A Zoho purchase order id is digits only.",
                None,
                None,
            ));
        }
        let v = self.get_json(&format!("/purchaseorders/{id}"), &[]).await?;
        normalise(&self.organization_id, &v["purchase_order"])
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use rust_decimal::Decimal;
    use serde_json::{Value, json};

    use super::super::fake::{self, Create};
    use crate::integrations::capability::{
        CreateOutcome, ErrorClass, NewPo, NewPoLine, PurchaseOrderSink,
    };

    const EID: &str = "vz-0123456789abcdef0123456789abcdef";

    fn po(org: &str) -> NewPo {
        NewPo {
            external_id: EID.into(),
            vendor_id: "4815000000044080".into(),
            subsidiary_id: org.into(),
            currency_id: "982000000000190".into(),
            location_id: Some("460000000038080".into()),
            lines: vec![NewPoLine {
                item_id: "4815000000044100".into(),
                unit_id: Some("qty".into()),
                quantity: "2.50000000".parse().unwrap(),
                rate: "150.00000000".parse().unwrap(),
                date: None,
            }],
        }
    }

    fn posts(z: &fake::Shared) -> Vec<fake::Seen> {
        fake::api_calls(z)
            .into_iter()
            .filter(|s| s.method == "POST")
            .collect()
    }

    #[tokio::test]
    async fn zoho_po_create_sends_number_vendor_location_and_exact_lines() {
        let (base, z) = fake::start().await;
        let c = fake::client(&base);
        let CreateOutcome::Created { id, location } = c.create(&po(fake::ORG)).await else {
            panic!("not created")
        };
        assert_eq!((id.as_str(), location), ("4815000000044973", None));
        let p = posts(&z);
        assert_eq!(p.len(), 1);
        assert!(p[0].query.contains("ignore_auto_number_generation=true"));
        assert!(
            p[0].query
                .contains(&format!("organization_id={}", fake::ORG))
        );
        let body: Value = serde_json::from_str(&p[0].body).unwrap();
        assert_eq!(body["purchaseorder_number"], EID);
        assert_eq!(body["vendor_id"], "4815000000044080");
        assert_eq!(body["location_id"], "460000000038080");
        assert_eq!(body["line_items"][0]["item_id"], "4815000000044100");
        assert_eq!(body["line_items"][0]["unit"], "qty");
        // exact number tokens, never f64
        assert!(
            p[0].body.contains(r#""quantity":2.50000000"#),
            "{}",
            p[0].body
        );
        assert!(p[0].body.contains(r#""purchase_rate":150.00000000"#));
        assert!(
            body.get("currency_id").is_none(),
            "Zoho takes the vendor's currency"
        );
    }

    #[tokio::test]
    async fn zoho_po_read_back_normalises_for_verify() {
        let (base, z) = fake::start().await;
        z.lock().unwrap().po_currency = Some("1".into());
        let c = fake::client(&base);
        let CreateOutcome::Created { id, .. } = c.create(&po(fake::ORG)).await else {
            panic!()
        };
        let got = c.read(&id).await.unwrap();
        assert_eq!(got.external_id.as_deref(), Some(EID));
        assert_eq!(got.vendor_id, "4815000000044080");
        assert_eq!(
            got.subsidiary_id,
            fake::ORG,
            "subsidiary = the organization"
        );
        assert_eq!(got.currency_id, "1");
        assert_eq!(got.lines[0].rate, "150".parse::<Decimal>().unwrap());
        assert_eq!(got.lines[0].quantity, "2.5".parse::<Decimal>().unwrap());
        assert_eq!(got.untaxed, Some("375".parse().unwrap()));
        assert_eq!(got.tax, Some(Decimal::ZERO));
        assert_eq!(
            c.read("12a").await.err().map(|e| e.class),
            Some(ErrorClass::Validation)
        );
    }

    #[tokio::test]
    async fn zoho_po_create_for_another_organization_sends_nothing() {
        let (base, z) = fake::start().await;
        let out = fake::client(&base).create(&po("999")).await;
        assert!(matches!(out, CreateOutcome::Rejected(e) if e.class == ErrorClass::Validation));
        assert!(fake::api_calls(&z).is_empty());
    }

    #[tokio::test]
    async fn zoho_po_create_4xx_is_rejected_5xx_and_timeout_ambiguous() {
        let (base, z) = fake::start().await;
        let c = fake::client(&base).with_timeout(Duration::from_millis(500));
        z.lock().unwrap().creates.extend([
            Create::Refuse(
                400,
                json!({"code": 1001, "message": "Vendor does not exist."}),
            ),
            Create::Refuse(429, json!({"code": 44, "message": "too many"})),
            Create::StoreThen(500),
            Create::StoreThenHang(Duration::from_secs(2)),
        ]);
        match c.create(&po(fake::ORG)).await {
            CreateOutcome::Rejected(e) => {
                assert_eq!(
                    (e.class, e.code.as_deref()),
                    (ErrorClass::Validation, Some("1001"))
                )
            }
            _ => panic!("400"),
        }
        assert!(matches!(c.create(&po(fake::ORG)).await,
            CreateOutcome::Rejected(e) if e.class == ErrorClass::Transient));
        assert!(matches!(c.create(&po(fake::ORG)).await,
            CreateOutcome::Ambiguous(e) if e.class == ErrorClass::Ambiguous));
        assert!(matches!(c.create(&po(fake::ORG)).await,
            CreateOutcome::Ambiguous(e) if e.class == ErrorClass::Ambiguous));
        assert_eq!(
            z.lock().unwrap().created,
            2,
            "both ambiguous creates committed"
        );
    }

    #[tokio::test]
    async fn zoho_po_create_401_refreshes_and_resends_once() {
        let (base, z) = fake::start().await;
        let c = fake::client(&base);
        assert!(c.read("1").await.is_err(), "warms the token");
        z.lock()
            .unwrap()
            .api_replies
            .push_back((401, json!({"message": "Unauthorized (Invalid AuthToken)"})));
        assert!(matches!(
            c.create(&po(fake::ORG)).await,
            CreateOutcome::Created { .. }
        ));
        assert_eq!(posts(&z).len(), 2);
        assert_eq!(z.lock().unwrap().created, 1);
    }

    #[tokio::test]
    async fn zoho_po_find_by_number_scans_the_list() {
        let (base, z) = fake::start().await;
        let c = fake::client(&base);
        z.lock()
            .unwrap()
            .lists
            .insert("purchaseorders".into(), vec![]);
        assert!(c.find_by_external_id(EID).await.unwrap().is_none());
        let CreateOutcome::Created { id, .. } = c.create(&po(fake::ORG)).await else {
            panic!()
        };
        let found = c.find_by_external_id(EID).await.unwrap().unwrap();
        assert_eq!(found.id, id);
        assert!(c.find_by_external_id("vz-other").await.unwrap().is_none());
        c.create(&po(fake::ORG)).await;
        assert_eq!(
            c.find_by_external_id(EID).await.err().map(|e| e.class),
            Some(ErrorClass::Conflict)
        );
        assert!(
            fake::api_calls(&z)
                .iter()
                .all(|s| s.method == "GET" || s.path == "/inventory/v1/purchaseorders"),
            "the only write is the create"
        );
    }
}
