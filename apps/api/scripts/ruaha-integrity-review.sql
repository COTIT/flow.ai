-- Run with psql -v ON_ERROR_STOP=1 -v workspace_id=<uuid> using an authorized reporting role.
BEGIN READ ONLY;

-- Current self-verified records require independent review before reliance.
SELECT 'farm_persons' AS source_table, id, captured_by, verified_at
FROM farm_persons
WHERE workspace_id = :'workspace_id'::uuid AND deleted_at IS NULL
  AND verification = 'verified' AND captured_by = verified_by
UNION ALL
SELECT 'farm_households' AS source_table, id, captured_by, verified_at
FROM farm_households
WHERE workspace_id = :'workspace_id'::uuid AND deleted_at IS NULL
  AND verification = 'verified' AND captured_by = verified_by
UNION ALL
SELECT 'farms' AS source_table, id, captured_by, verified_at
FROM farms
WHERE workspace_id = :'workspace_id'::uuid AND deleted_at IS NULL
  AND verification = 'verified' AND captured_by = verified_by
UNION ALL
SELECT 'farm_plots' AS source_table, id, captured_by, verified_at
FROM farm_plots
WHERE workspace_id = :'workspace_id'::uuid AND deleted_at IS NULL
  AND verification = 'verified' AND captured_by = verified_by
UNION ALL
SELECT 'farm_crop_cycles' AS source_table, id, captured_by, verified_at
FROM farm_crop_cycles
WHERE workspace_id = :'workspace_id'::uuid AND deleted_at IS NULL
  AND verification = 'verified' AND captured_by = verified_by
UNION ALL
SELECT 'farm_harvest_reports' AS source_table, id, captured_by, verified_at
FROM farm_harvest_reports
WHERE workspace_id = :'workspace_id'::uuid AND deleted_at IS NULL
  AND verification = 'verified' AND captured_by = verified_by
ORDER BY verified_at, source_table, id;

-- A sold-out lot still has movements. Never infer a missing receipt from today's balance.
SELECT b.id, b.lot_id, b.created_at, b.kg_total
FROM farm_supply_batches b
WHERE b.workspace_id = :'workspace_id'::uuid
  AND NOT EXISTS (
    SELECT 1 FROM stocks s
    JOIN stock_movements m ON m.workspace_id = s.workspace_id AND m.stock_id = s.id
    WHERE s.workspace_id = b.workspace_id AND s.lot_id = b.lot_id
  )
ORDER BY b.created_at, b.id;

-- A paid voucher must have one matching recorded handover.
SELECT v.id, v.redeemed_at, v.redeemed_by
FROM farm_vouchers v
WHERE v.workspace_id = :'workspace_id'::uuid AND v.status = 'redeemed'
  AND (SELECT count(*) FROM farm_voucher_events e
       WHERE e.workspace_id = v.workspace_id AND e.voucher_id = v.id
         AND e.kind = 'redeemed' AND e.actor_id = v.redeemed_by) <> 1;
-- Check actors recorded by the time of payment, including superseded household versions.
SELECT v.id, v.redeemed_at, v.redeemed_by
FROM farm_vouchers v
JOIN farm_survey_responses r ON r.workspace_id = v.workspace_id AND r.id = v.response_id
WHERE v.workspace_id = :'workspace_id'::uuid AND v.status = 'redeemed'
  AND ((r.assisted_consent_at IS NOT NULL AND r.captured_by = v.redeemed_by) OR EXISTS (
      SELECT 1 FROM farm_audit_log a
      WHERE a.workspace_id = v.workspace_id AND a.table_name = 'farm_households'
        AND a.record_id = v.household_id AND a.occurred_at <= v.redeemed_at
        AND v.redeemed_by::text IN (a.after->>'captured_by', a.after->>'verified_by')
  ));
ROLLBACK;
