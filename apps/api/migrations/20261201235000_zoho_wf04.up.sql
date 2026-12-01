-- Zoho Inventory ZW5 (contracts §12.10): a WF-04 line whose Zoho stock is unknown ("" or no location row).
ALTER TABLE stock_check_lines
    DROP CONSTRAINT stock_check_lines_result_check,
    ADD CONSTRAINT stock_check_lines_result_check CHECK (result IN ('equal', 'within_threshold',
        'discrepancy', 'stale', 'unit_unmapped', 'not_expected_equal', 'qty_unknown'));
