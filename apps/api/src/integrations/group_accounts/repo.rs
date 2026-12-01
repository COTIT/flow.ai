//! SQL for Y5 (`group_accounts`, `group_account_maps`). Every query filters `workspace_id`.

use sqlx::{PgConnection, PgExecutor};
use uuid::Uuid;

use super::dto::{AccountMap, GroupAccount, NewGroupAccount};

/// The group chart, by code.
pub async fn list(db: impl PgExecutor<'_>, ws: Uuid) -> Result<Vec<GroupAccount>, sqlx::Error> {
    sqlx::query_as!(
        GroupAccount,
        "SELECT id, code, name, class, active FROM group_accounts WHERE workspace_id = $1 ORDER BY code",
        ws,
    )
    .fetch_all(db)
    .await
}

/// Full replace by code: delete absent accounts (FK error when one is mapped or in a pack),
/// upsert the rest.
pub async fn replace(
    tx: &mut PgConnection,
    ws: Uuid,
    rows: &[NewGroupAccount],
) -> Result<(), sqlx::Error> {
    let codes: Vec<String> = rows.iter().map(|r| r.code.clone()).collect();
    let names: Vec<String> = rows.iter().map(|r| r.name.clone()).collect();
    let classes: Vec<String> = rows.iter().map(|r| r.class.clone()).collect();
    let active: Vec<bool> = rows.iter().map(|r| r.active).collect();
    sqlx::query!(
        "DELETE FROM group_accounts WHERE workspace_id = $1 AND NOT (code = ANY ($2))",
        ws,
        &codes,
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "INSERT INTO group_accounts (workspace_id, code, name, class, active)
         SELECT $1, * FROM unnest($2::text[], $3::text[], $4::text[], $5::bool[])
         ON CONFLICT (workspace_id, code) DO UPDATE
             SET name = EXCLUDED.name, class = EXCLUDED.class, active = EXCLUDED.active,
                 updated_at = now()
           WHERE (group_accounts.name, group_accounts.class, group_accounts.active)
                 IS DISTINCT FROM (EXCLUDED.name, EXCLUDED.class, EXCLUDED.active)",
        ws,
        &codes,
        &names,
        &classes,
        &active,
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

/// Ids of `ws` group accounts among `ids`.
pub async fn known(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    ids: &[Uuid],
) -> Result<Vec<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        "SELECT id FROM group_accounts WHERE workspace_id = $1 AND id = ANY ($2)",
        ws,
        ids,
    )
    .fetch_all(db)
    .await
}

/// One entity's account map, by account.
pub async fn maps(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    entity: Uuid,
) -> Result<Vec<AccountMap>, sqlx::Error> {
    sqlx::query_as!(
        AccountMap,
        "SELECT account_ext_id, group_account_id FROM group_account_maps
         WHERE workspace_id = $1 AND entity_id = $2 ORDER BY account_ext_id",
        ws,
        entity,
    )
    .fetch_all(db)
    .await
}

/// Full replace of one entity's account map.
pub async fn replace_maps(
    tx: &mut PgConnection,
    ws: Uuid,
    entity: Uuid,
    rows: &[AccountMap],
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "DELETE FROM group_account_maps WHERE workspace_id = $1 AND entity_id = $2",
        ws,
        entity,
    )
    .execute(&mut *tx)
    .await?;
    let exts: Vec<String> = rows.iter().map(|r| r.account_ext_id.clone()).collect();
    let ids: Vec<Uuid> = rows.iter().map(|r| r.group_account_id).collect();
    sqlx::query!(
        "INSERT INTO group_account_maps (workspace_id, entity_id, account_ext_id, group_account_id)
         SELECT $1, $2, k.e, k.g FROM unnest($3::text[], $4::uuid[]) AS k(e, g)",
        ws,
        entity,
        &exts,
        &ids,
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}
