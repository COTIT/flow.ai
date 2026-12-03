//! WF-18 rows of the fake provider (`INTEGRATIONS_PROVIDERS=fake`: debug builds, e2e stack): WF-14's
//! fixed vendors and bank records without bills, except Odoo vendor 43 "Kilimo Tools", whose bank
//! record 53 now holds a new IBAN ending 4471 (WF-14's fake still reads it ending 6819). So a WF-14
//! run followed by a WF-18 run shows one change; ERPNext "SUP-0002" still holds 6819.

use crate::{integrations::masking::BankNumber, workflows::wf14_vendor_dedupe::read::Got};

/// The changed IBAN of Odoo bank record 53 (fake data, not a real account).
const NEW_IBAN: &str = "GB33 BUKB 2020 1555 5544 71";

/// The fake provider's vendors and bank records as WF-18 reads them.
pub fn read(provider: &str) -> Got {
    let mut got = crate::workflows::wf14_vendor_dedupe::fake_rows::read(provider);
    got.f.records.retain(|r| r.kind != "bill");
    if provider == "odoo" {
        for b in got.banks.iter_mut().filter(|b| b.bank_ext_id == "53") {
            if let Some(n) = BankNumber::new(NEW_IBAN) {
                b.number = n;
            }
        }
    }
    got
}

#[cfg(test)]
mod tests {
    #[test]
    fn odoo_kilimo_changed_erpnext_kept() {
        let o = super::read("odoo");
        assert!(o.f.records.iter().all(|r| r.kind != "bill"));
        let k = o.banks.iter().find(|b| b.bank_ext_id == "53").unwrap();
        assert_eq!(k.number.last4(), "4471");
        let e = super::read("erpnext");
        let k = e
            .banks
            .iter()
            .find(|b| b.bank_ext_id == "KILIMO-BARC")
            .unwrap();
        assert_eq!(k.number.last4(), "6819");
    }
}
