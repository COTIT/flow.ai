//! WF-12 NetSuite read: SuiteQL over one subsidiary's posted accounting lines (facts R5 G2,
//! PARTIAL). Join path Transaction > Transaction Line > Transaction Accounting Line as Oracle
//! states; `debit`, `credit`, `posting`, `subsidiary` are UNVERIFIED until live gate W2-L2.
//! Amounts are the subsidiary's base currency; Sayla sums them in SQL.

/// The query for one subsidiary up to `until`. Both values are digits / an ISO date, checked by
/// the caller; nothing else is interpolated.
pub fn tb_query(subsidiary: &str, until: &str) -> String {
    format!(
        "SELECT tal.transaction AS txn, tal.transactionline AS line, tal.account, tal.debit, tal.credit \
         FROM transaction t \
         JOIN transactionLine tl ON tl.transaction = t.id \
         JOIN TransactionAccountingLine tal ON tal.transaction = tl.transaction AND tal.transactionline = tl.id \
         WHERE tl.subsidiary = {subsidiary} AND tal.posting = 'T' \
         AND t.trandate <= TO_DATE('{until}', 'YYYY-MM-DD') \
         ORDER BY t.id, tl.id"
    )
}
