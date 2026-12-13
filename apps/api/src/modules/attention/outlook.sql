-- Scheduled flows only. Do not infer cash balances or assume overdue debts will be collected.
WITH due AS (
 SELECT currency_id,
   sum(CASE WHEN classification='receivable' AND due_date >= $2 THEN residual ELSE 0 END) AS incoming,
   sum(CASE WHEN classification='payable' THEN residual ELSE 0 END) AS outgoing
 FROM accounting_open_items WHERE $3 AND workspace_id=$1 AND residual>0 AND due_date<$2::date+7
   AND (classification='payable' OR (classification='receivable' AND due_date >= $2))
 GROUP BY currency_id
), recovered AS (
 SELECT i.currency_id,sum(p.amount) AS paid
 FROM invoice_payments p JOIN invoices i ON i.workspace_id=p.workspace_id AND i.id=p.invoice_id
 WHERE $4 AND p.workspace_id=$1 AND p.is_paid AND p.voided_at IS NULL AND NOT i.is_credit
   AND p.payment_method IN ('cash','manual','pin','provider') AND i.deleted_at IS NULL
   AND p.date >= $2::date-30 AND p.date<$2 AND p.date>(i.due_date AT TIME ZONE $6)::date
 GROUP BY i.currency_id
), volumes AS (
 SELECT currency_id,accounting_date >= $2::date-30 AS recent,sum(net) AS sales,0::numeric AS credits
 FROM sales_recognitions WHERE $5 AND workspace_id=$1 AND accounting_date >= $2::date-60 AND accounting_date<$2 GROUP BY 1,2
 UNION ALL
 SELECT s.currency_id,r.accounting_date >= $2::date-30,0::numeric,sum(r.net)
 FROM sales_returns r JOIN sales_recognitions s ON s.workspace_id=r.workspace_id AND s.id=r.recognition_id
 WHERE $5 AND r.workspace_id=$1 AND r.state='posted' AND r.accounting_date >= $2::date-60 AND r.accounting_date<$2 GROUP BY 1,2
), rates AS (
 SELECT currency_id,recent,round(100*sum(credits)/nullif(sum(sales),0),2) AS pct
 FROM volumes GROUP BY 1,2 HAVING sum(sales)>0
)
SELECT upper(c.asset_type) AS currency,
 round(d.incoming/10::numeric^c.decimals,c.decimals::int)::text AS incoming,
 round(d.outgoing/10::numeric^c.decimals,c.decimals::int)::text AS outgoing,
 round((d.incoming-d.outgoing)/10::numeric^c.decimals,c.decimals::int)::text AS expected_net,
 round(r.paid/10::numeric^c.decimals,c.decimals::int)::text AS late_payments,
 n.pct::text AS return_percent, o.pct::text AS previous_return_percent
FROM currencies c LEFT JOIN due d ON d.currency_id=c.id LEFT JOIN recovered r ON r.currency_id=c.id
LEFT JOIN rates n ON n.currency_id=c.id AND n.recent LEFT JOIN rates o ON o.currency_id=c.id AND NOT o.recent
WHERE c.workspace_id=$1 AND coalesce(d.currency_id,r.currency_id,n.currency_id,o.currency_id) IS NOT NULL
ORDER BY 1
