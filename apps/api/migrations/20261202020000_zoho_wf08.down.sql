-- Fails while a plan is blocked `multi_location`.
ALTER TABLE dispatch_plans
    DROP CONSTRAINT dispatch_plans_blocked_reasons_check,
    ADD CONSTRAINT dispatch_plans_blocked_reasons_check CHECK (blocked_reasons <@ ARRAY[
        'order_not_confirmed', 'no_open_delivery', 'several_deliveries', 'multi_step_route',
        'picked_lines']);
