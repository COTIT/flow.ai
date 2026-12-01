//! WF-11 row mapping (contracts §16.3, facts R5 G5): customer masters → `partner` records whose
//! raw keeps only name, tax id, email, roles; a party's documents → `sales_order` / `delivery` /
//! `invoice` records. Pure: no HTTP, no SQL. Key normalisation happens in SQL (scan).

use serde_json::{Value, json};

use crate::{
    integrations::{capability::ProviderError, snapshot::NewRecord},
    workflows::wf05_report::read::{dec, id_text, m2o, ns_date, odoo_ts, text, unreadable},
};

pub(crate) fn blank(kind: &'static str, ext_id: String) -> NewRecord {
    NewRecord {
        kind,
        ext_id,
        parent_ext_id: None,
        item_ref: None,
        uom_ref: None,
        location_ref: None,
        currency_ref: None,
        qty: None,
        amount: None,
        doc_date: None,
        event_at: None,
        state: None,
        source_modified_at: None,
        raw: Value::Null,
    }
}

/// `partner` record; raw is the G5 allow-list only (no address, phone, bank).
fn partner(
    ext_id: String,
    name: Option<String>,
    tax: Option<String>,
    email: Option<String>,
) -> NewRecord {
    let mut r = blank("partner", ext_id);
    r.raw = json!({ "name": name, "tax_id": tax, "email": email, "roles": ["customer"] });
    r
}

/// Odoo `res.partner` row (`name`, `vat`, `email`, `write_date`). `vat = "/"` means "no tax id".
pub fn odoo_partner(row: &Value) -> Result<NewRecord, ProviderError> {
    let id = row["id"].as_i64().ok_or_else(|| unreadable("partner id"))?;
    let vat = text(&row["vat"]).filter(|v| v.trim() != "/");
    let mut r = partner(id.to_string(), text(&row["name"]), vat, text(&row["email"]));
    r.source_modified_at = odoo_ts(&row["write_date"]);
    Ok(r)
}

/// NetSuite `customer` body. Tax id: `vatRegNumber`, else `defaultTaxReg` (G5 meaning
/// UNVERIFIED until W2-L11).
pub fn netsuite_partner(body: &Value) -> Result<NewRecord, ProviderError> {
    let id = id_text(&body["id"]).ok_or_else(|| unreadable("customer id"))?;
    let name = text(&body["companyName"]).or_else(|| text(&body["entityId"]));
    let tax = text(&body["vatRegNumber"]).or_else(|| text(&body["defaultTaxReg"]));
    let mut r = partner(id, name, tax, text(&body["email"]));
    r.source_modified_at = body["lastModifiedDate"]
        .as_str()
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
        .map(|t| t.with_timezone(&chrono::Utc));
    Ok(r)
}

/// Zoho `GET /contacts` list row; vendors give `None` (the list has no `contact_type` filter).
/// Tax id: edition fields `vat_reg_no`, `gst_no`, `tax_reg_no` (G5 PARTIAL, gate open).
pub fn zoho_partner(row: &Value) -> Result<Option<NewRecord>, ProviderError> {
    if text(&row["contact_type"]).as_deref() != Some("customer") {
        return Ok(None);
    }
    let id = id_text(&row["contact_id"]).ok_or_else(|| unreadable("contact_id"))?;
    let tax = ["vat_reg_no", "gst_no", "tax_reg_no"]
        .iter()
        .find_map(|f| text(&row[*f]));
    let name = text(&row["company_name"]).or_else(|| text(&row["contact_name"]));
    Ok(Some(partner(id, name, tax, text(&row["email"]))))
}

/// ERPNext `Customer` list row (`name`, `customer_name`, `tax_id`, `email_id`, `modified`).
pub fn erpnext_partner(row: &Value) -> Result<NewRecord, ProviderError> {
    let id = text(&row["name"]).ok_or_else(|| unreadable("customer name"))?;
    let mut r = partner(
        id,
        text(&row["customer_name"]),
        text(&row["tax_id"]),
        text(&row["email_id"]),
    );
    r.source_modified_at = row["modified"].as_str().and_then(|s| {
        chrono::NaiveDateTime::parse_from_str(s.get(..19)?, "%Y-%m-%d %H:%M:%S")
            .ok()
            .map(|t| t.and_utc())
    });
    Ok(r)
}

/// Odoo document (`sale.order`, done outgoing `stock.picking`, posted `account.move`). Amount is
/// `amount_total` as read; the customer id is `parent_ext_id`.
pub fn odoo_doc(
    kind: &'static str,
    row: &Value,
    currency: Option<String>,
) -> Result<NewRecord, ProviderError> {
    let id = row["id"].as_i64().ok_or_else(|| unreadable(kind))?;
    let mut r = blank(kind, id.to_string());
    r.parent_ext_id = m2o(&row["partner_id"]);
    r.currency_ref = currency;
    r.amount = dec(&row["amount_total"]);
    let date = match kind {
        "sales_order" => &row["date_order"],
        "delivery" => &row["date_done"],
        _ => &row["invoice_date"],
    };
    r.doc_date = date.as_str().and_then(|s| ns_date(&json!(s)));
    r.state = text(&row["state"]);
    r.source_modified_at = odoo_ts(&row["write_date"]);
    r.raw = json!({ "name": row["name"] });
    Ok(r)
}

/// NetSuite transaction body (`salesOrder`, `itemFulfillment`, `invoice`).
pub fn netsuite_doc(kind: &'static str, body: &Value) -> Result<NewRecord, ProviderError> {
    let id = id_text(&body["id"]).ok_or_else(|| unreadable(kind))?;
    let mut r = blank(kind, id);
    r.parent_ext_id = body["entity"].get("id").and_then(id_text);
    r.currency_ref = body["currency"]
        .get("refName")
        .and_then(text)
        .or_else(|| body["currency"].get("id").and_then(id_text));
    r.amount = dec(&body["total"]);
    r.doc_date = ns_date(&body["tranDate"]);
    r.state = body["status"].get("refName").and_then(text);
    r.raw = json!({ "name": body["tranId"] });
    Ok(r)
}

/// Zoho list row (`salesorders`, `packages`, `invoices`). Packages carry no total.
pub fn zoho_doc(kind: &'static str, row: &Value) -> Result<NewRecord, ProviderError> {
    let (id_f, name_f) = match kind {
        "sales_order" => ("salesorder_id", "salesorder_number"),
        "delivery" => ("package_id", "package_number"),
        _ => ("invoice_id", "invoice_number"),
    };
    let id = id_text(&row[id_f]).ok_or_else(|| unreadable(id_f))?;
    let mut r = blank(kind, id);
    r.parent_ext_id = id_text(&row["customer_id"]);
    r.currency_ref = text(&row["currency_code"]);
    r.amount = dec(&row["total"]);
    r.doc_date = row["date"].as_str().and_then(|s| ns_date(&json!(s)));
    r.state = text(&row["status"]);
    r.raw = json!({ "name": row[name_f] });
    Ok(r)
}

/// ERPNext list row (`Sales Order`, `Delivery Note`, `Sales Invoice`).
pub fn erpnext_doc(kind: &'static str, row: &Value) -> Result<NewRecord, ProviderError> {
    let id = text(&row["name"]).ok_or_else(|| unreadable(kind))?;
    let mut r = blank(kind, id.clone());
    r.parent_ext_id = text(&row["customer"]);
    r.currency_ref = text(&row["currency"]);
    r.amount = dec(&row["grand_total"]);
    let date = if kind == "sales_order" {
        &row["transaction_date"]
    } else {
        &row["posting_date"]
    };
    r.doc_date = date.as_str().and_then(|s| ns_date(&json!(s)));
    r.state = text(&row["status"]);
    r.raw = json!({ "name": id });
    Ok(r)
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use rust_decimal::Decimal;

    use super::*;

    fn keys(r: &NewRecord) -> Vec<String> {
        r.raw.as_object().unwrap().keys().cloned().collect()
    }

    #[test]
    fn wf11_odoo_partner_keeps_allow_list_and_drops_slash_vat() {
        let row = json!({"id": 7, "name": "Duka Bora Ltd", "vat": "P051234567X",
            "email": "ap@dukabora.co.ke", "street": "Moi Ave", "phone": "+254",
            "write_date": "2026-11-30 08:00:00"});
        let r = odoo_partner(&row).unwrap();
        assert_eq!((r.kind, r.ext_id.as_str()), ("partner", "7"));
        assert_eq!(r.raw["tax_id"], "P051234567X");
        assert_eq!(keys(&r), ["email", "name", "roles", "tax_id"]);
        assert!(r.source_modified_at.is_some());
        let none = odoo_partner(&json!({"id": 8, "name": "X", "vat": "/"})).unwrap();
        assert!(none.raw["tax_id"].is_null());
    }

    #[test]
    fn wf11_netsuite_partner_vat_then_default_tax_reg() {
        let b = json!({"id": "1042", "companyName": "Duka Bora", "email": "a@b.c",
            "defaultTaxReg": "P051", "lastModifiedDate": "2026-11-30T08:00:00Z"});
        let r = netsuite_partner(&b).unwrap();
        assert_eq!(r.raw["tax_id"], "P051");
        let b2 = json!({"id": "1", "entityId": "C1", "vatRegNumber": "V1", "defaultTaxReg": "P"});
        let r2 = netsuite_partner(&b2).unwrap();
        assert_eq!(
            (r2.raw["tax_id"].as_str(), r2.raw["name"].as_str()),
            (Some("V1"), Some("C1"))
        );
    }

    #[test]
    fn wf11_zoho_partner_skips_vendors_reads_edition_tax() {
        let v = json!({"contact_id": "1", "contact_type": "vendor", "contact_name": "V"});
        assert!(zoho_partner(&v).unwrap().is_none());
        let c = json!({"contact_id": "460000000026049", "contact_type": "customer",
            "contact_name": "Bora", "company_name": "Duka Bora", "gst_no": "22AAAAA0000A1Z5",
            "email": "x@y.z", "phone": "1"});
        let r = zoho_partner(&c).unwrap().unwrap();
        assert_eq!(r.raw["tax_id"], "22AAAAA0000A1Z5");
        assert_eq!(r.raw["name"], "Duka Bora");
        assert_eq!(keys(&r).len(), 4);
    }

    #[test]
    fn wf11_erpnext_partner_and_doc() {
        let r = erpnext_partner(&json!({"name": "CUST-0001", "customer_name": "Duka Bora",
            "tax_id": "P051", "email_id": "a@b.c", "modified": "2026-11-30 08:00:00.123456"}))
        .unwrap();
        assert_eq!(r.ext_id, "CUST-0001");
        assert!(r.source_modified_at.is_some());
        let d = erpnext_doc(
            "invoice",
            &json!({"name": "ACC-SINV-1", "customer": "CUST-0001",
            "currency": "KES", "grand_total": "1160.50", "posting_date": "2026-11-03",
            "status": "Unpaid"}),
        )
        .unwrap();
        assert_eq!(d.parent_ext_id.as_deref(), Some("CUST-0001"));
        assert_eq!(d.amount, Some(Decimal::from_str("1160.50").unwrap()));
        assert_eq!(d.doc_date.unwrap().to_string(), "2026-11-03");
    }

    #[test]
    fn wf11_odoo_netsuite_zoho_docs_cite_customer_and_amount() {
        let o = odoo_doc(
            "invoice",
            &json!({"id": 5, "name": "INV/2026/0005",
            "partner_id": [7, "Duka Bora"], "amount_total": 1160.5, "invoice_date": "2026-11-03",
            "state": "posted"}),
            Some("KES".into()),
        )
        .unwrap();
        assert_eq!(
            (o.parent_ext_id.as_deref(), o.raw["name"].as_str()),
            (Some("7"), Some("INV/2026/0005"))
        );
        let s = odoo_doc(
            "sales_order",
            &json!({"id": 3, "partner_id": [7, "D"],
            "date_order": "2026-11-02 10:00:00", "amount_total": 10}),
            None,
        )
        .unwrap();
        assert_eq!(s.doc_date.unwrap().to_string(), "2026-11-02");
        let n = netsuite_doc(
            "sales_order",
            &json!({"id": "88", "tranId": "SO88",
            "entity": {"id": "1042"}, "currency": {"id": "1", "refName": "KES"},
            "total": 99.95, "tranDate": "2026-11-04", "status": {"refName": "Billed"}}),
        )
        .unwrap();
        assert_eq!(
            (n.currency_ref.as_deref(), n.state.as_deref()),
            (Some("KES"), Some("Billed"))
        );
        let z = zoho_doc(
            "delivery",
            &json!({"package_id": "9", "package_number": "PKG-9",
            "customer_id": "460000000026049", "date": "2026-11-05", "status": "delivered"}),
        )
        .unwrap();
        assert_eq!((z.ext_id.as_str(), z.amount), ("9", None));
    }
}
