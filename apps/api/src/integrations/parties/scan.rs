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
