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
-- Normalized collisions. This query must also work BEFORE the unique indexes exist.
WITH names AS (
  SELECT 'village code' AS kind, id, code AS value FROM farm_villages WHERE workspace_id = :'workspace_id'::uuid
  UNION ALL SELECT 'crop code', id, code FROM farm_crops WHERE workspace_id = :'workspace_id'::uuid
  UNION ALL SELECT 'crop English', id, name_en FROM farm_crops WHERE workspace_id = :'workspace_id'::uuid
  UNION ALL SELECT 'crop Kiswahili', id, name_sw FROM farm_crops WHERE workspace_id = :'workspace_id'::uuid
  UNION ALL SELECT 'buyer', id, name FROM farm_buyers WHERE workspace_id = :'workspace_id'::uuid
)
SELECT kind, array_agg(id ORDER BY id) AS conflicting_ids FROM names
GROUP BY kind, lower(btrim(regexp_replace(value, '[[:space:]]+', ' ', 'g'))) HAVING count(*) > 1;

-- Multiple households with the same contact are review candidates, not proof of fraud.
WITH contacts AS (
  SELECT DISTINCT p.phone, m.household_id FROM farm_persons p
  JOIN farm_household_members m ON m.person_id = p.id AND m.workspace_id = p.workspace_id
  WHERE p.workspace_id = :'workspace_id'::uuid AND p.deleted_at IS NULL
    AND p.phone IS NOT NULL
)
SELECT array_agg(DISTINCT c.household_id) AS households, v.survey_id,
       count(DISTINCT v.id) AS vouchers, count(DISTINCT v.id) FILTER (WHERE v.status = 'redeemed') AS paid
FROM contacts c LEFT JOIN farm_vouchers v ON v.household_id = c.household_id AND v.workspace_id = :'workspace_id'::uuid
WHERE c.phone IN (SELECT phone FROM contacts GROUP BY phone HAVING count(*) > 1)
GROUP BY c.phone, v.survey_id;

SELECT id, village_id, effective_from, is_current FROM farm_village_capacities
WHERE workspace_id = :'workspace_id'::uuid AND (effective_from > current_date OR effective_from < DATE '2000-01-01');
SELECT id, window_end FROM farm_buyer_demands WHERE workspace_id = :'workspace_id'::uuid
  AND status = 'open' AND window_end < (now() AT TIME ZONE 'Africa/Dar_es_Salaam')::date;
SELECT id, status, closes_at FROM farm_surveys WHERE workspace_id = :'workspace_id'::uuid
  AND status IN ('draft','live') AND closes_at <= now();
SELECT q.survey_id, q.id FROM farm_survey_questions q
WHERE q.workspace_id = :'workspace_id'::uuid AND q.deleted_at IS NULL
  AND q.kind IN ('single_choice','multi_choice') AND (
    jsonb_array_length(q.options) < 2 OR EXISTS (
      SELECT 1 FROM jsonb_array_elements(q.options) AS o
      GROUP BY lower(btrim(coalesce(o->>'label_en','')))
      HAVING count(*) > 1 OR lower(btrim(coalesce(o->>'label_en',''))) = ''
    ));
SELECT plot_id, array_agg(id) FROM farm_plot_documents WHERE workspace_id = :'workspace_id'::uuid
GROUP BY plot_id, sha256 HAVING count(*) > 1;
-- TEST is a search hint only. Never delete or merge based on a label.
SELECT 'farmer' AS kind, id FROM farm_persons WHERE workspace_id = :'workspace_id'::uuid AND concat_ws(' ',given_name,family_name) ILIKE '%test%'
UNION ALL SELECT 'buyer', id FROM farm_buyers WHERE workspace_id = :'workspace_id'::uuid AND name ILIKE '%test%'
UNION ALL SELECT 'village', id FROM farm_villages WHERE workspace_id = :'workspace_id'::uuid AND name ILIKE '%test%'
UNION ALL SELECT 'crop', id FROM farm_crops WHERE workspace_id = :'workspace_id'::uuid AND name_en ILIKE '%test%'
UNION ALL SELECT 'survey', id FROM farm_surveys WHERE workspace_id = :'workspace_id'::uuid AND title_en ILIKE '%test%';
ROLLBACK;
