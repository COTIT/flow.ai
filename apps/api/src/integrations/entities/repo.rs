//! SQL for the Y1 registry (`group_entities`, `group_entity_counterparties`). Every query filters
//! `workspace_id`.

use serde_json::Value;
use sqlx::{PgConnection, PgExecutor};
use uuid::Uuid;

use crate::integrations::entities::dto::{Counterparty, Entity, NewCounterparty, NewEntity};

/// Every entity of the workspace with its provider, by legal name.
pub async fn list(db: impl PgExecutor<'_>, ws: Uuid) -> Result<Vec<Entity>, sqlx::Error> {
    sqlx::query_as!(
        Entity,
        "SELECT e.id, e.connection_id, c.provider, e.scope_ref, e.legal_name,
                e.functional_currency_ref, e.status
         FROM group_entities e
         JOIN integration_connections c ON c.workspace_id = e.workspace_id AND c.id = e.connection_id
         WHERE e.workspace_id = $1
         ORDER BY e.legal_name, e.id",
        ws,
    )
    .fetch_all(db)
    .await
}

/// `(id, provider, config)` of the workspace's connections among `ids`.
pub async fn connections(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    ids: &[Uuid],
) -> Result<Vec<(Uuid, String, Value)>, sqlx::Error> {
    let rows = sqlx::query!(
        "SELECT id, provider, config FROM integration_connections
         WHERE workspace_id = $1 AND id = ANY ($2)",
        ws,
        ids,
    )
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| (r.id, r.provider, r.config))
        .collect())
}

/// Full replace: delete absent entities (FK error when one has history), upsert the rest.
pub async fn replace(
    tx: &mut PgConnection,
    ws: Uuid,
    user: Uuid,
    rows: &[NewEntity],
) -> Result<(), sqlx::Error> {
    let conns: Vec<Uuid> = rows.iter().map(|r| r.connection_id).collect();
    let scopes: Vec<String> = rows.iter().map(|r| r.scope_ref.clone()).collect();
    let names: Vec<String> = rows.iter().map(|r| r.legal_name.clone()).collect();
    let curs: Vec<String> = rows
        .iter()
        .map(|r| r.functional_currency_ref.clone())
        .collect();
    let statuses: Vec<String> = rows.iter().map(|r| r.status.clone()).collect();
    sqlx::query!(
        "DELETE FROM group_entities e
         WHERE e.workspace_id = $1
           AND NOT EXISTS (SELECT 1 FROM unnest($2::uuid[], $3::text[]) AS k(conn, scope)
                           WHERE k.conn = e.connection_id AND k.scope = e.scope_ref)",
        ws,
        &conns,
        &scopes,
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "INSERT INTO group_entities (workspace_id, connection_id, scope_ref, legal_name,
             functional_currency_ref, status, created_by)
         SELECT $1, * , $7 FROM unnest($2::uuid[], $3::text[], $4::text[], $5::text[], $6::text[])
         ON CONFLICT (workspace_id, connection_id, scope_ref) DO UPDATE
             SET legal_name = EXCLUDED.legal_name,
                 functional_currency_ref = EXCLUDED.functional_currency_ref,
                 status = EXCLUDED.status, updated_at = now()
           WHERE (group_entities.legal_name, group_entities.functional_currency_ref,
                  group_entities.status)
                 IS DISTINCT FROM (EXCLUDED.legal_name, EXCLUDED.functional_currency_ref,
                  EXCLUDED.status)",
        ws,
        &conns,
        &scopes,
        &names,
        &curs,
        &statuses,
        user,
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

/// Whether `id` is an entity of `ws`.
pub async fn exists(db: impl PgExecutor<'_>, ws: Uuid, id: Uuid) -> Result<bool, sqlx::Error> {
    Ok(sqlx::query_scalar!(
        "SELECT 1 AS \"one!\" FROM group_entities WHERE workspace_id = $1 AND id = $2",
        ws,
        id,
    )
    .fetch_optional(db)
    .await?
    .is_some())
}

/// Ids of `ws` entities among `ids`.
pub async fn known(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    ids: &[Uuid],
) -> Result<Vec<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        "SELECT id FROM group_entities WHERE workspace_id = $1 AND id = ANY ($2)",
        ws,
        ids,
    )
    .fetch_all(db)
    .await
}

/// Counterparties of one entity.
pub async fn counterparties(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    entity: Uuid,
) -> Result<Vec<Counterparty>, sqlx::Error> {
    sqlx::query_as!(
        Counterparty,
        "SELECT id, counterparty_entity_id, partner_ext_id, receivable_account_ref, payable_account_ref
         FROM group_entity_counterparties
         WHERE workspace_id = $1 AND entity_id = $2
         ORDER BY partner_ext_id",
        ws,
        entity,
    )
    .fetch_all(db)
    .await
}

/// Full replace of one entity's counterparties.
pub async fn replace_counterparties(
    tx: &mut PgConnection,
    ws: Uuid,
    entity: Uuid,
    user: Uuid,
    rows: &[NewCounterparty],
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "DELETE FROM group_entity_counterparties WHERE workspace_id = $1 AND entity_id = $2",
        ws,
        entity,
    )
    .execute(&mut *tx)
    .await?;
    let ids: Vec<Uuid> = rows.iter().map(|r| r.counterparty_entity_id).collect();
    let partners: Vec<String> = rows.iter().map(|r| r.partner_ext_id.clone()).collect();
    let rec: Vec<Option<String>> = rows
        .iter()
        .map(|r| r.receivable_account_ref.clone())
        .collect();
    let pay: Vec<Option<String>> = rows.iter().map(|r| r.payable_account_ref.clone()).collect();
    sqlx::query!(
        "INSERT INTO group_entity_counterparties (workspace_id, entity_id, counterparty_entity_id,
             partner_ext_id, receivable_account_ref, payable_account_ref, created_by, updated_by)
         SELECT $1, $2, k.c, k.p, k.r, k.y, $7, $7
         FROM unnest($3::uuid[], $4::text[], $5::text[], $6::text[]) AS k(c, p, r, y)",
        ws,
        entity,
        &ids,
        &partners,
        &rec as &[Option<String>],
        &pay as &[Option<String>],
        user,
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}
