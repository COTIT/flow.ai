DELETE FROM stock_check_lines WHERE result = 'qty_unknown';
ALTER TABLE stock_check_lines
    DROP CONSTRAINT stock_check_lines_result_check,
    ADD CONSTRAINT stock_check_lines_result_check CHECK (result IN ('equal', 'within_threshold',
        'discrepancy', 'stale', 'unit_unmapped', 'not_expected_equal'));
