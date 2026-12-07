//! WF-10 NetSuite read: SuiteQL over item fulfillment (`ItemShip`) and item receipt (`ItemRcpt`)
//! lines (facts R2-N1, R2-N7). Type codes, `quantity` sign, `memo` and the item-line filter are
//! UNVERIFIED until live gate W2-L4; intercompany transfer orders are not read yet. `createdfrom`
//! (the SO / PO the transaction was created from; facts R2-N8 column, UNVERIFIED) feeds
//! `sayla_link`.

use chrono::NaiveDate;

/// The query for one direction: shipped (`out`) or received lines of `subsidiary` with
/// `partners`, dated `from..=to`. Every id is digits, checked by the caller.
pub fn transit_query(
    out: bool,
    subsidiary: &str,
    partners: &[String],
    from: NaiveDate,
    to: NaiveDate,
) -> String {
    format!(
        "SELECT t.id AS txn, t.tranid, t.trandate, t.entity, t.memo, \
         t.createdfrom AS created_from, tl.id AS line, tl.item, \
         BUILTIN.DF(tl.item) AS item_name, ABS(tl.quantity) AS qty \
         FROM transaction t \
         JOIN transactionLine tl ON tl.transaction = t.id \
         WHERE t.type = '{}' AND tl.subsidiary = {subsidiary} AND t.entity IN ({}) \
         AND tl.mainline = 'F' AND tl.item IS NOT NULL \
         AND t.trandate BETWEEN TO_DATE('{from}', 'YYYY-MM-DD') AND TO_DATE('{to}', 'YYYY-MM-DD') \
         ORDER BY t.id, tl.id",
        if out { "ItemShip" } else { "ItemRcpt" },
        partners.join(", ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transit_query_names_only_checked_values() {
        let d = |s| NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap();
        let q = transit_query(
            true,
            "3",
            &["77".into(), "78".into()],
            d("2026-06-03"),
            d("2026-11-30"),
        );
        assert!(q.contains("t.type = 'ItemShip' AND tl.subsidiary = 3 AND t.entity IN (77, 78)"));
        assert!(q.contains("TO_DATE('2026-11-30', 'YYYY-MM-DD')"));
        // the order the fulfillment / receipt was created from (WF-16 link ids)
        assert!(q.contains("t.createdfrom AS created_from"));
        let back = transit_query(false, "3", &["9".into()], d("2026-06-03"), d("2026-11-30"));
        assert!(back.contains("'ItemRcpt'"));
    }
}
