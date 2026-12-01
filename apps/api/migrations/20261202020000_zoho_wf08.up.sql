-- Zoho Inventory ZW9 (contracts §12.14): a dispatch plan whose open lines sit at more than one
-- Zoho location is blocked `multi_location` (D-Z18).
ALTER TABLE dispatch_plans
    DROP CONSTRAINT dispatch_plans_blocked_reasons_check,
    ADD CONSTRAINT dispatch_plans_blocked_reasons_check CHECK (blocked_reasons <@ ARRAY[
        'order_not_confirmed', 'no_open_delivery', 'several_deliveries', 'multi_step_route',
        'picked_lines', 'multi_location']);
