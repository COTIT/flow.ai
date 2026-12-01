-- ZW4 (contracts §12.9): WF-05 single-system Zoho template `shipped_not_invoiced` and its
-- sales-order line records.
ALTER TABLE report_definitions
    DROP CONSTRAINT report_definitions_template_key_check,
    ADD CONSTRAINT report_definitions_template_key_check
        CHECK (template_key IN ('fulfilled_without_invoice', 'rfq_vs_po', 'shipped_not_invoiced'));
ALTER TABLE report_runs
    DROP CONSTRAINT report_runs_template_key_check,
    ADD CONSTRAINT report_runs_template_key_check
        CHECK (template_key IN ('fulfilled_without_invoice', 'rfq_vs_po', 'shipped_not_invoiced'));
ALTER TABLE ext_records
    DROP CONSTRAINT ext_records_kind_check,
    ADD CONSTRAINT ext_records_kind_check CHECK (kind IN ('purchase_order', 'purchase_order_line',
        'receipt', 'receipt_line', 'bill', 'bill_line', 'product_policy', 'stock_quant',
        'stock_location', 'stock_move_line', 'inventory_location', 'delivery', 'sales_order',
        'invoice', 'fulfillment', 'orderpoint', 'supplier_price', 'sales_order_line'));
