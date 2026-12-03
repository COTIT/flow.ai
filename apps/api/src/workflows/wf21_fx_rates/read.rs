//! WF-21 reads (read-only: `search_read` / GET only, A-Q7, facts G10): one entity's rates dated the
//! run's date, one `currency_rate` record each. `item_ref` = `<from>/<to>` meaning "1 from = amount
//! to" in the orientation the ERP documents; `amount` = the rate as read (exact text); `doc_date`.
//! Normalising to the asked pair is SQL. Raw keeps the orientation fields only.
//! Orientation per G10: Odoo `rate` = units of the currency per 1 company currency; NetSuite
//! `exchangeRate` = base units per 1 transaction currency; ERPNext 1 `from_currency` =
//! `exchange_rate` `to_currency`; Zoho `exchange_rate` = base units per 1 foreign unit (from the
//! payments wording only: documented contract only, UNVERIFIED).

use chrono::{Datelike, NaiveDate};
use rust_decimal::Decimal;
use serde_json::{Value, json};

use crate::{
    integrations::{
        capability::{ErrorClass, ProviderError},
        fetch::{self, encode},
        providers::{
            erpnext,
            netsuite::{self, RECORD_PATH},
            odoo, zoho,
        },
        snapshot::NewRecord,
    },
    workflows::{
        wf05_report::{
            Limits,
            read::{
                RECORD_CAP, currency_names, dec, id_text, iso, m2o, ns_date, odoo_rows, text,
                unreadable,
            },
        },
        wf11_customer_view::{fetch::Fetched, read::blank},
    },
};

/// One rate record: "1 `from` = `rate` `to`" on `date`; `None` for a code with `/`, the same
/// code twice, or a rate that is not positive.
pub fn rate(
    ext_id: String,
    from: &str,
    to: &str,
    rate: Decimal,
    date: NaiveDate,
    raw: Value,
) -> Option<NewRecord> {
    let ok = |c: &str| !c.is_empty() && c.len() <= 64 && !c.contains('/');
    if !ok(from) || !ok(to) || from == to || rate <= Decimal::ZERO {
        return None;
    }
    let mut r = blank("currency_rate", ext_id);
    r.item_ref = Some(format!("{from}/{to}"));
    r.amount = Some(rate);
    r.doc_date = Some(date);
    r.raw = raw;
    Some(r)
}

// ---------- Odoo 19 (`res.currency.rate`) ----------

/// Odoo `res.currency.rate` rows of one company (with its currency's ISO name) → records; a
/// company row wins over a shared (`company_id = false`) row of the same currency.
pub fn odoo_rates(
    rows: &[Value],
    company_ccy: &str,
    names: &[(String, String)],
    date: NaiveDate,
) -> Vec<NewRecord> {
    let own = |r: &Value| m2o(&r["company_id"]).is_some();
    rows.iter()
        .filter(|r| {
            own(r)
                || !rows
                    .iter()
                    .any(|o| own(o) && m2o(&o["currency_id"]) == m2o(&r["currency_id"]))
        })
        .filter_map(|r| {
            let id = r["id"].as_i64()?;
            let ccy = iso(names, r)?;
            rate(
                id.to_string(),
                company_ccy,
                &ccy,
                dec(&r["rate"])?,
                date,
                json!({ "company_id": m2o(&r["company_id"]), "orientation": "1 company currency = rate currency" }),
            )
        })
        .collect()
}

/// Rates dated `date` of company `scope` (own and shared rows), with the company's currency.
// shortcut: assumes the company currency is the "rate 1" currency (Odoo default) and `scope` is a
// main company (rates live on main companies only, G10); W2-L1 checks `company_rate` live.
pub async fn odoo(
    c: &odoo::Client,
    scope: &str,
    date: NaiveDate,
    lim: &Limits,
) -> Result<Fetched, ProviderError> {
    let co: i64 = scope.parse().map_err(|_| unreadable("company id"))?;
    let mut t = Default::default();
    let company = odoo_rows(
        c,
        "res.company",
        json!([["id", "=", co]]),
        &["currency_id"],
        lim,
        &mut t,
    )
    .await?;
    let company = company.first().ok_or_else(|| unreadable("company"))?;
    let rows = odoo_rows(
        c,
        "res.currency.rate",
        json!([
            ["name", "=", date.to_string()],
            ["company_id", "in", [co, false]]
        ]),
        &["name", "rate", "currency_id", "company_id"],
        lim,
        &mut t,
    )
    .await?;
    let ids = std::iter::once(company)
        .chain(&rows)
        .filter_map(|r| r["currency_id"].get(0).and_then(Value::as_i64))
        .collect();
    let names = currency_names(c, ids, lim, &mut t).await?;
    let ccy = iso(&names, company).ok_or_else(|| unreadable("company currency"))?;
    Ok(Fetched {
        records: odoo_rates(&rows, &ccy, &names, date),
        tally: t,
    }
    .done())
}

// ---------- ERPNext (`Currency Exchange`, not company-scoped) ----------

/// ERPNext `Currency Exchange` row → record; only rows for both buying and selling count.
// shortcut: side-specific rows (buying or selling only) are left out; add a side choice when a
// customer keeps separate buying and selling rates.
pub fn erpnext_rate(row: &Value, date: NaiveDate) -> Option<NewRecord> {
    let both = row["for_buying"].as_i64() != Some(0) && row["for_selling"].as_i64() != Some(0);
    if !both {
        return None;
    }
    rate(
        text(&row["name"])?,
        &text(&row["from_currency"])?,
        &text(&row["to_currency"])?,
        dec(&row["exchange_rate"])?,
        date,
        json!({ "orientation": "1 from_currency = exchange_rate to_currency" }),
    )
}

/// Currency Exchange rows dated `date`.
pub async fn erpnext(
    c: &erpnext::Client,
    date: NaiveDate,
    lim: &Limits,
) -> Result<Fetched, ProviderError> {
    let mut f = Fetched::default();
    let p = c
        .pages(
            "Currency Exchange",
            &json!([
                "name",
                "date",
                "from_currency",
                "to_currency",
                "exchange_rate",
                "for_buying",
                "for_selling"
            ]),
            &json!([["date", "=", date.to_string()]]),
            "name asc",
            lim.ceiling,
        )
        .await?;
    f.take(&p);
    f.records
        .extend(p.rows.iter().filter_map(|r| erpnext_rate(r, date)));
    Ok(f.done())
}

// ---------- Zoho Inventory (`GET /settings/currencies`, current rate only) ----------

/// Zoho currency rows → records of foreign currencies whose `effective_date` is `date`.
pub fn zoho_rates(rows: &[Value], date: NaiveDate) -> Vec<NewRecord> {
    let Some(base) = rows
        .iter()
        .find(|r| r["is_base_currency"].as_bool() == Some(true))
        .and_then(|r| text(&r["currency_code"]))
    else {
        return vec![];
    };
    rows.iter()
        .filter(|r| r["is_base_currency"].as_bool() != Some(true))
        .filter(|r| ns_date(&r["effective_date"]) == Some(date))
        .filter_map(|r| {
            rate(
                id_text(&r["currency_id"])?,
                &text(&r["currency_code"])?,
                &base,
                dec(&r["exchange_rate"])?,
                date,
                json!({ "orientation": "documented contract only: 1 currency = exchange_rate base" }),
            )
        })
        .collect()
}

/// The organisation's currencies with their current rate.
pub async fn zoho(
    c: &zoho::Client,
    date: NaiveDate,
    max_calls: usize,
) -> Result<Fetched, ProviderError> {
    let mut f = Fetched::default();
    let p = c
        .pages(
            "/settings/currencies",
            "currencies",
            &[],
            zoho::PER_PAGE,
            max_calls,
        )
        .await?;
    f.take(&p);
    f.records = zoho_rates(&p.rows, date);
    Ok(f.done())
}

// ---------- NetSuite (`currencyRate`; read UNVERIFIED until W2-L2) ----------

/// NetSuite `currencyRate` body → record ("1 transaction currency = exchangeRate base").
// shortcut: currency codes are the currencies' `refName` as read; W2-L2 checks they are ISO codes.
pub fn netsuite_rate(b: &Value, date: NaiveDate) -> Option<NewRecord> {
    let on = ns_date(&b["effectiveDate"])?;
    if on != date {
        return None;
    }
    rate(
        id_text(&b["id"])?,
        &text(&b["transactionCurrency"]["refName"])?,
        &text(&b["baseCurrency"]["refName"])?,
        dec(&b["exchangeRate"])?,
        date,
        json!({ "orientation": "1 transactionCurrency = exchangeRate baseCurrency" }),
    )
}

/// Currency rates effective on `date`, each read whole.
pub async fn netsuite(
    c: &netsuite::Client,
    date: NaiveDate,
    lim: &Limits,
) -> Result<Fetched, ProviderError> {
    let mut f = Fetched::default();
    let q = format!(
        "effectiveDate ON \"{}/{}/{}\"",
        date.month(),
        date.day(),
        date.year()
    );
    let list = fetch::netsuite_pages_capped(c, "currencyRate", &q, lim.page, lim.ceiling).await?;
    f.take(&list);
    for item in &list.rows {
        if f.tally.pages >= RECORD_CAP {
            f.tally.partial = f.tally.partial.or(Some(fetch::Partial::PageLimit));
            break;
        }
        let id = id_text(&item["id"]).ok_or_else(|| unreadable("record id"))?;
        f.tally.pages += 1;
        let url = format!("{RECORD_PATH}/currencyRate/{}", encode(&id));
        let b = match c.get_json(&url).await {
            Ok(b) => b,
            Err(e) if e.class == ErrorClass::NotFound => continue,
            Err(e) => return Err(e),
        };
        f.records.extend(netsuite_rate(&b, date));
    }
    Ok(f.done())
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use super::*;

    fn d() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 11, 30).unwrap()
    }

    #[test]
    fn rate_keeps_the_text_and_refuses_bad_rows() {
        let r = rate(
            "1".into(),
            "KES",
            "USD",
            Decimal::from_str("0.0077").unwrap(),
            d(),
            json!({}),
        )
        .unwrap();
        assert_eq!(r.kind, "currency_rate");
        assert_eq!(r.item_ref.as_deref(), Some("KES/USD"));
        assert_eq!(r.amount.unwrap().to_string(), "0.0077");
        assert_eq!(r.doc_date, Some(d()));
        let one = Decimal::ONE;
        assert!(rate("1".into(), "KES", "KES", one, d(), json!({})).is_none());
        assert!(rate("1".into(), "A/B", "KES", one, d(), json!({})).is_none());
        assert!(rate("1".into(), "USD", "KES", Decimal::ZERO, d(), json!({})).is_none());
    }

    #[test]
    fn provider_rows_map_with_their_orientation() {
        let names = vec![("1".into(), "KES".into()), ("2".into(), "USD".into())];
        let odoo = odoo_rates(
            &[
                json!({"id": 5, "rate": 0.008, "currency_id": [2, "USD"], "company_id": false}),
                json!({"id": 6, "rate": 0.0077, "currency_id": [2, "USD"], "company_id": [1, "Retail"]}),
            ],
            "KES",
            &names,
            d(),
        );
        assert_eq!(odoo.len(), 1, "the company row wins");
        assert_eq!(odoo[0].ext_id, "6");
        assert_eq!(odoo[0].item_ref.as_deref(), Some("KES/USD"));
        let e = erpnext_rate(
            &json!({"name": "2026-11-30-USD-KES", "from_currency": "USD", "to_currency": "KES",
                    "exchange_rate": 129.87, "for_buying": 1, "for_selling": 1}),
            d(),
        )
        .unwrap();
        assert_eq!(e.item_ref.as_deref(), Some("USD/KES"));
        assert_eq!(e.amount.unwrap().to_string(), "129.87");
        assert!(
            erpnext_rate(
                &json!({"name": "x", "from_currency": "USD", "to_currency": "KES",
                        "exchange_rate": 1, "for_buying": 0, "for_selling": 1}),
                d()
            )
            .is_none()
        );
        let z = zoho_rates(
            &[
                json!({"currency_id": "1", "currency_code": "KES", "is_base_currency": true}),
                json!({"currency_id": "2", "currency_code": "USD", "is_base_currency": false,
                       "exchange_rate": 129.5, "effective_date": "2026-11-30"}),
                json!({"currency_id": "3", "currency_code": "EUR", "is_base_currency": false,
                       "exchange_rate": 140, "effective_date": "2026-11-01"}),
            ],
            d(),
        );
        assert_eq!(z.len(), 1, "only the rate effective on the date");
        assert_eq!(z[0].item_ref.as_deref(), Some("USD/KES"));
        let n = netsuite_rate(
            &json!({"id": "41", "effectiveDate": "2026-11-30", "exchangeRate": 1.02,
                    "baseCurrency": {"id": "1", "refName": "CAD"},
                    "transactionCurrency": {"id": "2", "refName": "USD"}}),
            d(),
        )
        .unwrap();
        assert_eq!(n.item_ref.as_deref(), Some("USD/CAD"));
        assert_eq!(n.amount.unwrap().to_string(), "1.02");
    }
}
