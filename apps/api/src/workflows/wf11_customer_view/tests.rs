//! WF-11 scan against the database: Office customers read in-process, then SQL suggestions.

use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use super::{read_partners, sources::Erp};
use crate::{integrations::parties::scan, workflows::testkit::kit};

async fn conn_entity(
    pool: &PgPool,
    ws: Uuid,
    user: Uuid,
    provider: &str,
    scope: &str,
) -> (Uuid, Uuid) {
    sqlx::query_as(
        "WITH c AS (INSERT INTO integration_connections (workspace_id, provider, label, config, created_by)
                    VALUES ($1, $2, $2, '{}', $4) RETURNING id)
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
    read_partners(&pool, k.ws, office, Ok(&Erp::Office(pool.clone())))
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
