//! WF-11 scan against the database: Office customers read in-process, then SQL suggestions.

use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use super::{read_partners, sources::Source};
use crate::{integrations::parties::scan, workflows::testkit::kit};

async fn conn_entity(
    pool: &PgPool,
    ws: Uuid,
    user: Uuid,
    provider: &str,
    scope: &str,
) -> (Uuid, Uuid) {
    sqlx::query_as(
        "WITH c AS (INSERT INTO integration_connections (workspace_id, provider, label, config, status, created_by)
                    VALUES ($1, $2, $2, '{}', 'active', $4) RETURNING id)
         INSERT INTO group_entities (workspace_id, connection_id, scope_ref, legal_name,
             functional_currency_ref, created_by)
         SELECT $1, c.id, $3, $2 || ' co', 'KES', $4 FROM c RETURNING connection_id, id",
    )
    .bind(ws)
    .bind(provider)
    .bind(scope)
    .bind(user)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test]
async fn wf11_scan_reads_office_relations(pool: PgPool) {
    let k = kit(&pool, "w11").await;
    let (odoo, _) = conn_entity(&pool, k.ws, k.requester, "odoo", "1").await;
    let run: Uuid = sqlx::query_scalar(
        "INSERT INTO ext_read_runs (workspace_id, connection_id, purpose, status, finished_at)
         VALUES ($1, $2, 'wf11_customer_view', 'succeeded', now()) RETURNING id",
    )
    .bind(k.ws)
    .bind(odoo)
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ext_records (workspace_id, connection_id, read_run_id, kind, ext_id, fetched_at, raw)
         VALUES ($1, $2, $3, 'partner', '7', now(), $4)",
    )
    .bind(k.ws)
    .bind(odoo)
    .bind(run)
    .bind(json!({"name": "Duka Bora Ltd", "tax_id": "P051234567X", "email": null}))
    .execute(&pool)
    .await
    .unwrap();
    let (office, _) = conn_entity(&pool, k.ws, k.requester, "office", "office").await;
    let ty: Uuid = sqlx::query_scalar(
        "INSERT INTO custom_types (workspace_id, name, domain) VALUES ($1, 'Customer', 'relation')
         RETURNING id",
    )
    .bind(k.ws)
    .fetch_one(&pool)
    .await
    .unwrap();
    for (name, vat, lead) in [
        ("Duka Bora Retail", "p051 234-567x", false),
        ("Lead Co", "P051234567X", true),
    ] {
        sqlx::query(
            "INSERT INTO relations (workspace_id, relation_type_id, type, company_name, vat_number, is_lead)
             VALUES ($1, $2, 'business', $3, $4, $5)",
        )
        .bind(k.ws)
        .bind(ty)
        .bind(name)
        .bind(vat)
        .bind(lead)
        .execute(&pool)
        .await
        .unwrap();
    }
    read_partners(&pool, k.ws, office, Ok(&Source::Office(pool.clone())))
        .await
        .unwrap();
    let (status, rows): (String, i32) = sqlx::query_as(
        "SELECT status, rows FROM ext_read_runs WHERE workspace_id = $1 AND connection_id = $2",
    )
    .bind(k.ws)
    .bind(office)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        (status.as_str(), rows),
        ("succeeded", 1),
        "leads are not customers"
    );
    let mut c = pool.acquire().await.unwrap();
    assert_eq!(scan::suggest_customers(&mut c, k.ws).await.unwrap(), 2);
    let keys: Vec<(String, String)> =
        sqlx::query_as("SELECT status, match_key FROM group_party_links WHERE workspace_id = $1")
            .bind(k.ws)
            .fetch_all(&pool)
            .await
            .unwrap();
    assert!(
        keys.iter()
            .all(|(s, key)| s == "suggested" && key == "P051234567X"),
        "{keys:?}"
    );
}

/// A run over an Office entity (read in-process) and an unreachable ERP: one source succeeds with
/// its data age, the other fails with `read_failed`; the run is `partial`.
#[sqlx::test]
async fn wf11_run_reads_each_entity_and_labels_failures(pool: PgPool) {
    use super::{repo, run::read_source};
    use crate::integrations::{
        capability::{ErrorClass, ProviderError},
        group_runs,
    };
    let k = kit(&pool, "w11r").await;
    let (odoo, eo) = conn_entity(&pool, k.ws, k.requester, "odoo", "1").await;
    let (office, ef) = conn_entity(&pool, k.ws, k.requester, "office", "office").await;
    let party: Uuid = sqlx::query_scalar(
        "INSERT INTO group_parties (workspace_id, kind, label) VALUES ($1, 'customer', 'D') RETURNING id",
    )
    .bind(k.ws)
    .fetch_one(&pool)
    .await
    .unwrap();
    for (e, ext) in [(eo, "7"), (ef, "00000000-0000-0000-0000-000000000001")] {
        sqlx::query(
            "INSERT INTO group_party_links (workspace_id, party_id, kind, entity_id, ext_id, match_basis,
                 status, decided_by, decided_at)
             VALUES ($1, $2, 'customer', $3, $4, 'manual', 'confirmed', $5, now())",
        )
        .bind(k.ws)
        .bind(party)
        .bind(e)
        .bind(ext)
        .bind(k.requester)
        .execute(&pool)
        .await
        .unwrap();
    }
    let params = json!({"party_id": party, "date_from": "2026-11-01", "date_to": "2026-11-30"});
    let (run, _) = group_runs::start(&pool, k.ws, "wf11_customer_view", None, &params, None)
        .await
        .unwrap();
    for t in repo::targets(&pool, k.ws, party).await.unwrap() {
        group_runs::add_source(&pool, k.ws, run, t.entity_id, t.skipped.as_deref())
            .await
            .unwrap();
    }
    let r = repo::run(&pool, k.ws, run).await.unwrap().unwrap();
    let down = ProviderError {
        class: ErrorClass::Transient,
        detail: "down".into(),
        code: None,
        http_status: None,
    };
    for p in repo::pending(&pool, k.ws, run, party).await.unwrap() {
        let office_erp = Source::Office(pool.clone());
        let erp = if p.connection_id == office {
            Ok(&office_erp)
        } else {
            Err(&down)
        };
        assert!(p.connection_id == office || p.connection_id == odoo);
        read_source(&pool, k.ws, &r, &p, erp).await.unwrap();
    }
    assert_eq!(
        group_runs::finish(&pool, k.ws, run).await.unwrap(),
        "partial"
    );
    let src = group_runs::sources(&pool, k.ws, run).await.unwrap();
    let by = |e: Uuid| src.iter().find(|s| s.entity_id == e).unwrap();
    assert_eq!(
        (by(ef).status.as_str(), by(ef).as_of.is_some()),
        ("succeeded", true)
    );
    assert_eq!(
        (by(eo).status.as_str(), by(eo).reason.as_deref()),
        ("failed", Some("read_failed"))
    );
}
