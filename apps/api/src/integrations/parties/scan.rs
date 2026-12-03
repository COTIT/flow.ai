//! Y2 link suggestions (contracts §16.5, D-W08): SQL key equality only, never fuzzy, never
//! confirmed here. Input = the latest finished `wf11_customer_view` read of each active entity's
//! connection. A party is created only for a key that spans two or more entities; a key that
//! already has a party reuses it, so a rejected link is never suggested again. V2c (vendor,
//! bank hash), V3b (item code) and V3d (person) add one arm each below.

use sqlx::PgConnection;
use uuid::Uuid;

/// Customer arms: normalised tax id first, then e-mail domain + normalised name for records the
/// first arm left unlinked. Returns links suggested.
pub async fn suggest_customers(db: &mut PgConnection, ws: Uuid) -> Result<u64, sqlx::Error> {
    let tax = sqlx::query!(
        r#"WITH latest AS (
               SELECT DISTINCT ON (rr.connection_id) rr.connection_id, rr.id
               FROM ext_read_runs rr
               WHERE rr.workspace_id = $1 AND rr.purpose = 'wf11_customer_view'
                 AND rr.status IN ('succeeded', 'partial') AND rr.finished_at IS NOT NULL
                 AND EXISTS (SELECT 1 FROM ext_records r WHERE r.workspace_id = $1
                             AND r.read_run_id = rr.id AND r.kind = 'partner')
               ORDER BY rr.connection_id, rr.finished_at DESC),
           keyed AS (
               SELECT e.id AS entity_id, r.ext_id, coalesce(r.raw->>'name', r.ext_id) AS name,
                      regexp_replace(upper(coalesce(r.raw->>'tax_id', '')), '[[:space:].-]', '', 'g') AS k
               FROM group_entities e
               JOIN latest l ON l.connection_id = e.connection_id
               JOIN ext_records r ON r.workspace_id = $1 AND r.read_run_id = l.id AND r.kind = 'partner'
               WHERE e.workspace_id = $1 AND e.status = 'active'),
           groups AS (
               SELECT k, left(min(name), 200) AS label FROM keyed WHERE k <> ''
               GROUP BY k HAVING count(DISTINCT entity_id) >= 2),
           existing AS (
               SELECT DISTINCT ON (l.match_key) l.match_key AS k, l.party_id
               FROM group_party_links l
               WHERE l.workspace_id = $1 AND l.kind = 'customer' AND l.match_basis = 'tax_id'
                 AND l.match_key IN (SELECT k FROM groups)
               ORDER BY l.match_key, l.created_at),
           fresh AS MATERIALIZED (
               SELECT gen_random_uuid() AS id, g.k, g.label FROM groups g
               WHERE NOT EXISTS (SELECT 1 FROM existing x WHERE x.k = g.k)),
           made AS (
               INSERT INTO group_parties (id, workspace_id, kind, label)
               SELECT id, $1, 'customer', label FROM fresh RETURNING id),
           target AS (SELECT k, party_id FROM existing UNION ALL SELECT k, id FROM fresh)
           INSERT INTO group_party_links (workspace_id, party_id, kind, entity_id, ext_id, match_basis, match_key)
           SELECT DISTINCT $1::uuid, t.party_id, 'customer', kd.entity_id, kd.ext_id, 'tax_id', kd.k
           FROM keyed kd JOIN target t ON t.k = kd.k
           WHERE NOT EXISTS (SELECT 1 FROM group_party_links c WHERE c.workspace_id = $1
                             AND c.entity_id = kd.entity_id AND c.kind = 'customer'
                             AND c.ext_id = kd.ext_id AND c.status = 'confirmed')
           ON CONFLICT DO NOTHING"#,
        ws
    )
    .execute(&mut *db)
    .await?
    .rows_affected();
    let email = sqlx::query!(
        r#"WITH latest AS (
               SELECT DISTINCT ON (rr.connection_id) rr.connection_id, rr.id
               FROM ext_read_runs rr
               WHERE rr.workspace_id = $1 AND rr.purpose = 'wf11_customer_view'
                 AND rr.status IN ('succeeded', 'partial') AND rr.finished_at IS NOT NULL
                 AND EXISTS (SELECT 1 FROM ext_records r WHERE r.workspace_id = $1
                             AND r.read_run_id = rr.id AND r.kind = 'partner')
               ORDER BY rr.connection_id, rr.finished_at DESC),
           keyed AS (
               SELECT e.id AS entity_id, r.ext_id, coalesce(r.raw->>'name', r.ext_id) AS name,
                      left(lower(split_part(coalesce(r.raw->>'email', ''), '@', 2)) || '|'
                           || regexp_replace(upper(coalesce(r.raw->>'name', '')), '[[:space:].-]', '', 'g'), 200) AS k
               FROM group_entities e
               JOIN latest l ON l.connection_id = e.connection_id
               JOIN ext_records r ON r.workspace_id = $1 AND r.read_run_id = l.id AND r.kind = 'partner'
               WHERE e.workspace_id = $1 AND e.status = 'active'
                 AND coalesce(r.raw->>'email', '') LIKE '%_@_%'
                 AND coalesce(r.raw->>'name', '') <> ''
                 -- records the tax-id arm (or a person) already linked are left alone
                 AND NOT EXISTS (SELECT 1 FROM group_party_links c WHERE c.workspace_id = $1
                                 AND c.entity_id = e.id AND c.kind = 'customer' AND c.ext_id = r.ext_id
                                 AND (c.status = 'confirmed' OR c.match_basis <> 'email'))),
           groups AS (
               SELECT k, left(min(name), 200) AS label FROM keyed
               GROUP BY k HAVING count(DISTINCT entity_id) >= 2),
           existing AS (
               SELECT DISTINCT ON (l.match_key) l.match_key AS k, l.party_id
               FROM group_party_links l
               WHERE l.workspace_id = $1 AND l.kind = 'customer' AND l.match_basis = 'email'
                 AND l.match_key IN (SELECT k FROM groups)
               ORDER BY l.match_key, l.created_at),
           fresh AS MATERIALIZED (
               SELECT gen_random_uuid() AS id, g.k, g.label FROM groups g
               WHERE NOT EXISTS (SELECT 1 FROM existing x WHERE x.k = g.k)),
           made AS (
               INSERT INTO group_parties (id, workspace_id, kind, label)
               SELECT id, $1, 'customer', label FROM fresh RETURNING id),
           target AS (SELECT k, party_id FROM existing UNION ALL SELECT k, id FROM fresh)
           INSERT INTO group_party_links (workspace_id, party_id, kind, entity_id, ext_id, match_basis, match_key)
           SELECT DISTINCT $1::uuid, t.party_id, 'customer', kd.entity_id, kd.ext_id, 'email', kd.k
           FROM keyed kd JOIN target t ON t.k = kd.k
           ON CONFLICT DO NOTHING"#,
        ws
    )
    .execute(&mut *db)
    .await?
    .rows_affected();
    Ok(tax + email)
}

/// Vendor arms (V2c): normalised tax id first, then the Y7 bank hash for records the first arm
/// left unlinked. Input = each active entity's latest finished `wf14_vendor_dedupe` read (one
/// read per entity per group run). Returns links suggested.
pub async fn suggest_vendors(db: &mut PgConnection, ws: Uuid) -> Result<u64, sqlx::Error> {
    let tax = sqlx::query!(
        r#"WITH latest AS (
               SELECT DISTINCT ON (s.entity_id) s.entity_id, s.read_run_id
               FROM group_run_sources s
               JOIN group_runs g ON g.workspace_id = s.workspace_id AND g.id = s.group_run_id
               WHERE s.workspace_id = $1 AND g.workflow_key = 'wf14_vendor_dedupe'
                 AND s.status IN ('succeeded', 'partial') AND s.read_run_id IS NOT NULL
               ORDER BY s.entity_id, s.fetched_at DESC NULLS LAST),
           keyed AS (
               SELECT e.id AS entity_id, r.ext_id, coalesce(r.raw->>'name', r.ext_id) AS name,
                      regexp_replace(upper(coalesce(r.raw->>'tax_id', '')), '[[:space:].-]', '', 'g') AS k
               FROM group_entities e
               JOIN latest l ON l.entity_id = e.id
               JOIN ext_records r ON r.workspace_id = $1 AND r.read_run_id = l.read_run_id
                    AND r.kind = 'partner'
               WHERE e.workspace_id = $1 AND e.status = 'active'),
           groups AS (
               SELECT k, left(min(name), 200) AS label FROM keyed WHERE k <> ''
               GROUP BY k HAVING count(DISTINCT entity_id) >= 2),
           existing AS (
               SELECT DISTINCT ON (l.match_key) l.match_key AS k, l.party_id
               FROM group_party_links l
               WHERE l.workspace_id = $1 AND l.kind = 'vendor' AND l.match_basis = 'tax_id'
                 AND l.match_key IN (SELECT k FROM groups)
               ORDER BY l.match_key, l.created_at),
           fresh AS MATERIALIZED (
               SELECT gen_random_uuid() AS id, g.k, g.label FROM groups g
               WHERE NOT EXISTS (SELECT 1 FROM existing x WHERE x.k = g.k)),
           made AS (
               INSERT INTO group_parties (id, workspace_id, kind, label)
               SELECT id, $1, 'vendor', label FROM fresh RETURNING id),
           target AS (SELECT k, party_id FROM existing UNION ALL SELECT k, id FROM fresh)
           INSERT INTO group_party_links (workspace_id, party_id, kind, entity_id, ext_id, match_basis, match_key)
           SELECT DISTINCT $1::uuid, t.party_id, 'vendor', kd.entity_id, kd.ext_id, 'tax_id', kd.k
           FROM keyed kd JOIN target t ON t.k = kd.k
           WHERE NOT EXISTS (SELECT 1 FROM group_party_links c WHERE c.workspace_id = $1
                             AND c.entity_id = kd.entity_id AND c.kind = 'vendor'
                             AND c.ext_id = kd.ext_id AND c.status = 'confirmed')
           ON CONFLICT DO NOTHING"#,
        ws
    )
    .execute(&mut *db)
    .await?
    .rows_affected();
    let bank = sqlx::query!(
        r#"WITH latest AS (
               SELECT DISTINCT ON (s.entity_id) s.entity_id, s.read_run_id
               FROM group_run_sources s
               JOIN group_runs g ON g.workspace_id = s.workspace_id AND g.id = s.group_run_id
               WHERE s.workspace_id = $1 AND g.workflow_key = 'wf14_vendor_dedupe'
                 AND s.status IN ('succeeded', 'partial') AND s.read_run_id IS NOT NULL
               ORDER BY s.entity_id, s.fetched_at DESC NULLS LAST),
           keyed AS (
               SELECT DISTINCT e.id AS entity_id, b.partner_ext_id AS ext_id,
                      coalesce(r.raw->>'name', b.partner_ext_id) AS name, b.number_hash AS k
               FROM group_entities e
               JOIN latest l ON l.entity_id = e.id
               JOIN vendor_bank_snapshots b ON b.workspace_id = $1 AND b.read_run_id = l.read_run_id
                    AND b.entity_id = e.id
               LEFT JOIN ext_records r ON r.workspace_id = $1 AND r.read_run_id = l.read_run_id
                    AND r.kind = 'partner' AND r.ext_id = b.partner_ext_id
               WHERE e.workspace_id = $1 AND e.status = 'active'
                 -- records the tax-id arm (or a person) already linked are left alone
                 AND NOT EXISTS (SELECT 1 FROM group_party_links c WHERE c.workspace_id = $1
                                 AND c.entity_id = e.id AND c.kind = 'vendor'
                                 AND c.ext_id = b.partner_ext_id
                                 AND (c.status = 'confirmed' OR c.match_basis <> 'bank_hash'))),
           groups AS (
               SELECT k, left(min(name), 200) AS label FROM keyed
               GROUP BY k HAVING count(DISTINCT entity_id) >= 2),
           existing AS (
               SELECT DISTINCT ON (l.match_key) l.match_key AS k, l.party_id
               FROM group_party_links l
               WHERE l.workspace_id = $1 AND l.kind = 'vendor' AND l.match_basis = 'bank_hash'
                 AND l.match_key IN (SELECT k FROM groups)
               ORDER BY l.match_key, l.created_at),
           fresh AS MATERIALIZED (
               SELECT gen_random_uuid() AS id, g.k, g.label FROM groups g
               WHERE NOT EXISTS (SELECT 1 FROM existing x WHERE x.k = g.k)),
           made AS (
               INSERT INTO group_parties (id, workspace_id, kind, label)
               SELECT id, $1, 'vendor', label FROM fresh RETURNING id),
           target AS (SELECT k, party_id FROM existing UNION ALL SELECT k, id FROM fresh)
           INSERT INTO group_party_links (workspace_id, party_id, kind, entity_id, ext_id, match_basis, match_key)
           SELECT DISTINCT $1::uuid, t.party_id, 'vendor', kd.entity_id, kd.ext_id, 'bank_hash', kd.k
           FROM keyed kd JOIN target t ON t.k = kd.k
           ON CONFLICT DO NOTHING"#,
        ws
    )
    .execute(&mut *db)
    .await?
    .rows_affected();
    Ok(tax + bank)
}

/// Person arm (V3d): e-mail domain + normalised name over each active entity's latest finished
/// `wf19_access_review` read (`user_grant` records, one key per user). Returns links suggested.
pub async fn suggest_persons(db: &mut PgConnection, ws: Uuid) -> Result<u64, sqlx::Error> {
    Ok(sqlx::query!(
        r#"WITH latest AS (
               SELECT DISTINCT ON (s.entity_id) s.entity_id, s.read_run_id
               FROM group_run_sources s
               JOIN group_runs g ON g.workspace_id = s.workspace_id AND g.id = s.group_run_id
               WHERE s.workspace_id = $1 AND g.workflow_key = 'wf19_access_review'
                 AND s.status IN ('succeeded', 'partial') AND s.read_run_id IS NOT NULL
               ORDER BY s.entity_id, s.fetched_at DESC NULLS LAST),
           keyed AS (
               SELECT DISTINCT e.id AS entity_id, r.parent_ext_id AS ext_id, r.raw->>'name' AS name,
                      left(lower(split_part(r.raw->>'email', '@', 2)) || '|'
                           || regexp_replace(upper(r.raw->>'name'), '[[:space:].-]', '', 'g'), 200) AS k
               FROM group_entities e
               JOIN latest l ON l.entity_id = e.id
               JOIN ext_records r ON r.workspace_id = $1 AND r.read_run_id = l.read_run_id
                    AND r.kind = 'user_grant'
               WHERE e.workspace_id = $1 AND e.status = 'active' AND r.parent_ext_id IS NOT NULL
                 AND coalesce(r.raw->>'email', '') LIKE '%_@_%'
                 AND coalesce(r.raw->>'name', '') <> ''
                 -- users a person already linked by hand are left alone
                 AND NOT EXISTS (SELECT 1 FROM group_party_links c WHERE c.workspace_id = $1
                                 AND c.entity_id = e.id AND c.kind = 'person' AND c.ext_id = r.parent_ext_id
                                 AND (c.status = 'confirmed' OR c.match_basis <> 'email'))),
           groups AS (
               SELECT k, left(min(name), 200) AS label FROM keyed
               GROUP BY k HAVING count(DISTINCT entity_id) >= 2),
           existing AS (
               SELECT DISTINCT ON (l.match_key) l.match_key AS k, l.party_id
               FROM group_party_links l
               WHERE l.workspace_id = $1 AND l.kind = 'person' AND l.match_basis = 'email'
                 AND l.match_key IN (SELECT k FROM groups)
               ORDER BY l.match_key, l.created_at),
           fresh AS MATERIALIZED (
               SELECT gen_random_uuid() AS id, g.k, g.label FROM groups g
               WHERE NOT EXISTS (SELECT 1 FROM existing x WHERE x.k = g.k)),
           made AS (
               INSERT INTO group_parties (id, workspace_id, kind, label)
               SELECT id, $1, 'person', label FROM fresh RETURNING id),
           target AS (SELECT k, party_id FROM existing UNION ALL SELECT k, id FROM fresh)
           INSERT INTO group_party_links (workspace_id, party_id, kind, entity_id, ext_id, match_basis, match_key)
           SELECT DISTINCT $1::uuid, t.party_id, 'person', kd.entity_id, kd.ext_id, 'email', kd.k
           FROM keyed kd JOIN target t ON t.k = kd.k
           ON CONFLICT DO NOTHING"#,
        ws
    )
    .execute(&mut *db)
    .await?
    .rows_affected())
}
