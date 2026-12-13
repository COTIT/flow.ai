-- Current exposures are snapshots. Trends use equal, half-open local date windows.
-- Aggregate before joining, retaining one drill-down reference per group.
WITH sales AS (
 SELECT id, relation_id, currency_id, accounting_date, net
 FROM sales_recognitions WHERE workspace_id=$1 AND accounting_date >= $2 AND accounting_date < $4
), discounts AS (
 SELECT l.id, l.discount_percentage, s.accounting_date
 FROM sales s JOIN sales_recognition_lines l ON l.workspace_id=$1 AND l.recognition_id=s.id
), prices AS (
 SELECT o.supplier_id, l.product_id, o.currency_id, o.purchase_date >= $3 AS recent,
        sum(l.extension)/sum(l.base_quantity) AS price
 FROM purchase_orders o JOIN purchase_order_lines l ON l.workspace_id=$1 AND l.purchase_order_id=o.id
 WHERE o.workspace_id=$1 AND o.state='confirmed' AND o.purchase_date >= $2 AND o.purchase_date < $4
 GROUP BY 1,2,3,4
), customers AS (
 SELECT relation_id,currency_id,sum(net) AS revenue, sum(sum(net)) OVER (PARTITION BY currency_id) AS total
 FROM sales WHERE accounting_date >= $3 GROUP BY 1,2
), margins AS (
 -- Only complete, single-recognition sales in book currency with matching issued quantities.
 SELECT l.product_id, s.currency_id, sum(l.net) - a.issued_value AS margin
 FROM sales_recognitions s JOIN sales_recognition_lines l ON l.workspace_id=$1 AND l.recognition_id=s.id
 JOIN accounting_settings b ON b.workspace_id=$1 AND b.functional_currency_id=s.currency_id
 JOIN inventory_cost_allocations a ON a.workspace_id=$1 AND a.product_id=l.product_id
 AND a.source_kind=CASE WHEN s.source_kind='invoice' THEN 'invoice' ELSE 'order' END
 AND a.source_id=CASE WHEN s.source_kind='invoice' THEN s.invoice_id ELSE s.order_id END
 WHERE s.workspace_id=$1 AND s.accounting_date >= $3 AND s.accounting_date < $4
 AND a.returned_quantity=0 AND NOT EXISTS (SELECT FROM inventory_cost_allocations x
 WHERE x.workspace_id=$1 AND x.source_kind=a.source_kind AND x.source_id=a.source_id
 AND x.product_id=a.product_id AND x.id<>a.id)
 AND NOT EXISTS (SELECT FROM sales_returns r WHERE r.workspace_id=$1 AND r.recognition_id=s.id AND r.state='posted')
 GROUP BY l.product_id,s.currency_id,s.id,a.id HAVING sum(l.quantity)=a.issued_quantity
), signals(kind, currency_id, amount, baseline, records, ref_id) AS (
 SELECT 'overdue',i.currency_id,sum(i.total-i.paid_total),NULL::numeric,count(*),
 (array_agg(i.id ORDER BY i.total-i.paid_total DESC,i.id))[1]
 FROM invoices i WHERE i.workspace_id=$1 AND i.deleted_at IS NULL AND NOT i.is_credit
 AND i.status IN ('pending','partially_paid') AND i.due_date<$5 AND i.total>i.paid_total GROUP BY 2
 UNION ALL
 SELECT 'payables',currency_id,sum(residual),NULL,count(*),(array_agg(id ORDER BY due_date,id))[1]
 FROM accounting_open_items WHERE workspace_id=$1 AND classification='payable' AND residual>0 AND due_date<$4+7 GROUP BY 2
 UNION ALL
 SELECT 'exceptions',NULL,NULL,NULL,count(*),min(id::text)::uuid FROM accounting_exceptions
 WHERE workspace_id=$1 AND state='pending' HAVING count(*)>0
 UNION ALL
 SELECT 'stock',NULL,NULL,NULL,count(*),min(s.product_id::text)::uuid FROM stocks s
 JOIN warehouses w ON w.id=s.warehouse_id AND w.workspace_id=$1 AND w.is_store AND w.deleted_at IS NULL
 JOIN products p ON p.id=s.product_id AND p.workspace_id=$1 AND p.deleted_at IS NULL
 WHERE s.workspace_id=$1 AND s.deleted_at IS NULL AND s.stock_lvl<0 HAVING count(*)>0
 UNION ALL
 SELECT 'idle',b.functional_currency_id,sum(p.value),NULL,count(*),(array_agg(p.product_id ORDER BY p.value DESC,p.id))[1]
 FROM inventory_cost_pools p JOIN accounting_settings b ON b.workspace_id=$1
 WHERE p.workspace_id=$1 AND p.quantity>0 AND p.last_accounting_date<$3 AND b.functional_currency_id IS NOT NULL GROUP BY 2
 UNION ALL
 SELECT 'margin',currency_id,-sum(margin),NULL,count(*),(array_agg(product_id ORDER BY margin,product_id))[1]
 FROM margins WHERE margin<0 GROUP BY 2
 UNION ALL
 SELECT 'supplier',n.currency_id,NULL,NULL,count(*),(array_agg(n.product_id ORDER BY n.price-o.price DESC,n.product_id))[1]
 FROM prices n JOIN prices o USING (supplier_id,product_id,currency_id) WHERE n.recent AND NOT o.recent AND n.price>o.price GROUP BY 2
 UNION ALL
 SELECT 'concentration',currency_id,revenue,total,1,relation_id FROM customers WHERE revenue*2>total AND relation_id IS NOT NULL
 UNION ALL
 SELECT 'discount',NULL,NULL,NULL,count(*),min(id::text)::uuid FROM discounts
 WHERE accounting_date >= $3 AND discount_percentage >= 20 HAVING count(*)>0
 UNION ALL
 SELECT 'returns',s.currency_id,sum(r.net) FILTER(WHERE r.accounting_date >= $3),
 sum(r.net) FILTER(WHERE r.accounting_date < $3),count(*) FILTER(WHERE r.accounting_date >= $3),
 min(r.id::text) FILTER(WHERE r.accounting_date >= $3)::uuid
 FROM sales_returns r JOIN sales_recognitions s ON s.workspace_id=$1 AND s.id=r.recognition_id
 WHERE r.workspace_id=$1 AND r.state='posted' AND r.accounting_date >= $2 AND r.accounting_date < $4 GROUP BY 2
 HAVING sum(r.net) FILTER(WHERE r.accounting_date >= $3)>coalesce(sum(r.net) FILTER(WHERE r.accounting_date < $3),0)
)
SELECT kind, upper(c.asset_type),round(amount/10::numeric^c.decimals,c.decimals::int)::text,
 round(baseline/10::numeric^c.decimals,c.decimals::int)::text,records,ref_id
FROM signals LEFT JOIN currencies c ON c.workspace_id=$1 AND c.id=signals.currency_id
WHERE kind=ANY($6) ORDER BY kind,currency_id
