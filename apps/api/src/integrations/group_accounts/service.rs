//! Y5 rules: full replace of the chart (a mapped or packed account → 409 `entity_in_use`), and
//! of one entity's map (every group account belongs to this workspace).

use uuid::Uuid;

use super::{
    dto::{AccountMap, GroupAccount, NewGroupAccount},
    repo,
};
use crate::{
    AppState,
    error::AppError,
    http::json::Rules,
    integrations::entities::{repo as entities, service::in_use},
};

/// GET the group chart.
pub async fn list(state: &AppState, ws: Uuid) -> Result<Vec<GroupAccount>, AppError> {
    Ok(repo::list(&state.db, ws).await?)
}

/// POST the group chart: full replace by code.
pub async fn replace(
    state: &AppState,
    ws: Uuid,
    rows: Vec<NewGroupAccount>,
) -> Result<(), AppError> {
    let mut tx = state.db.begin().await?;
    match repo::replace(&mut tx, ws, &rows).await {
        Err(sqlx::Error::Database(e)) if e.is_foreign_key_violation() => return Err(in_use()),
        r => r?,
    }
    tx.commit().await?;
    Ok(())
}

/// GET one entity's map; 404 for an unknown, malformed or foreign entity.
pub async fn maps(state: &AppState, ws: Uuid, entity: &str) -> Result<Vec<AccountMap>, AppError> {
    let entity = owned(state, ws, entity).await?;
    Ok(repo::maps(&state.db, ws, entity).await?)
}

/// POST one entity's map: full replace; each group account is one of this workspace.
pub async fn replace_maps(
    state: &AppState,
    ws: Uuid,
    entity: &str,
    rows: Vec<AccountMap>,
) -> Result<(), AppError> {
    let entity = owned(state, ws, entity).await?;
    let ids: Vec<Uuid> = rows.iter().map(|r| r.group_account_id).collect();
    let known = repo::known(&state.db, ws, &ids).await?;
    let mut r = Rules::default();
    for (i, row) in rows.iter().enumerate() {
        r.check(
            &format!("maps.{i}.group_account_id"),
            known.contains(&row.group_account_id),
            "The selected group account is invalid.",
        );
    }
    r.into_result()?;
    let mut tx = state.db.begin().await?;
    repo::replace_maps(&mut tx, ws, entity, &rows).await?;
    tx.commit().await?;
    Ok(())
}

async fn owned(state: &AppState, ws: Uuid, entity: &str) -> Result<Uuid, AppError> {
    let id = Uuid::parse_str(entity).map_err(|_| AppError::NotFound)?;
    if entities::exists(&state.db, ws, id).await? {
        Ok(id)
    } else {
        Err(AppError::NotFound)
    }
}
