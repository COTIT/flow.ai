-- Fails while Zoho report runs or sales-order line records exist; deletes nothing.
ALTER TABLE ext_records
    DROP CONSTRAINT ext_records_kind_check,
    ADD CONSTRAINT ext_records_kind_check CHECK (kind IN ('purchase_order', 'purchase_order_line',
        'receipt', 'receipt_line', 'bill', 'bill_line', 'product_policy', 'stock_quant',
        'stock_location', 'stock_move_line', 'inventory_location', 'delivery', 'sales_order',
        'invoice', 'fulfillment', 'orderpoint', 'supplier_price'));
ALTER TABLE report_runs
    DROP CONSTRAINT report_runs_template_key_check,
    ADD CONSTRAINT report_runs_template_key_check
        CHECK (template_key IN ('fulfilled_without_invoice', 'rfq_vs_po'));
ALTER TABLE report_definitions
    DROP CONSTRAINT report_definitions_template_key_check,
    ADD CONSTRAINT report_definitions_template_key_check
        CHECK (template_key IN ('fulfilled_without_invoice', 'rfq_vs_po'));
