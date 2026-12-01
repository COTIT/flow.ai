//! Y1 rules: `scope_ref` per provider (contracts §16.4), full replace, `entity_in_use`.

use axum::http::StatusCode;
use serde_json::Value;
use uuid::Uuid;

use crate::{
    AppState,
    error::AppError,
    http::json::Rules,
    integrations::entities::{
        dto::{Counterparty, Entity, NewCounterparty, NewEntity},
        repo,
    },
};

/// 409 `entity_in_use` (entities, group accounts).
pub fn in_use() -> AppError {
    AppError::Reason {
        status: StatusCode::CONFLICT,
        code: "entity_in_use",
        message: "This entity or account has history and cannot be removed. Pause it instead."
            .into(),
    }
}

/// Why `scope` is not a valid scope of a `provider` connection with `config`, if it is not.
pub fn scope_error(provider: &str, config: &Value, scope: &str) -> Option<&'static str> {
    let digits = !scope.is_empty() && scope.bytes().all(|b| b.is_ascii_digit());
    let same = |key: &str| config.get(key).and_then(Value::as_str) == Some(scope);
    match provider {
        "odoo" if !digits => Some("The Odoo company id must be digits."),
        "netsuite" if !digits => Some("The NetSuite subsidiary id must be digits."),
        "erpnext" if !same("company") => {
            Some("The ERPNext company must equal the connection's company.")
        }
        "zoho_inventory" if !same("organization_id") => {
            Some("The Zoho organization must equal the connection's organization.")
        }
        "office" if scope != "office" => Some("The Sayla Office scope must be office."),
        _ => None,
    }
}

/// GET entities.
pub async fn list(state: &AppState, ws: Uuid) -> Result<Vec<Entity>, AppError> {
    Ok(repo::list(&state.db, ws).await?)
}

/// POST entities: full replace by `(connection_id, scope_ref)`.
pub async fn replace(
    state: &AppState,
    ws: Uuid,
    user: Uuid,
    rows: Vec<NewEntity>,
) -> Result<(), AppError> {
    let ids: Vec<Uuid> = rows.iter().map(|r| r.connection_id).collect();
    let conns = repo::connections(&state.db, ws, &ids).await?;
    let mut r = Rules::default();
    for (i, row) in rows.iter().enumerate() {
        match conns.iter().find(|(id, ..)| *id == row.connection_id) {
            None => r.add(
                &format!("entities.{i}.connection_id"),
                "The selected connection is invalid.",
            ),
            Some((_, provider, config)) => {
                if let Some(msg) = scope_error(provider, config, &row.scope_ref) {
                    r.add(&format!("entities.{i}.scope_ref"), msg);
                }
            }
        }
    }
    r.into_result()?;
    let mut tx = state.db.begin().await?;
    match repo::replace(&mut tx, ws, user, &rows).await {
        Err(sqlx::Error::Database(e)) if e.is_foreign_key_violation() => return Err(in_use()),
        r => r?,
    }
    tx.commit().await?;
    Ok(())
}

/// GET counterparties of one entity; 404 for an unknown, malformed or foreign id.
pub async fn counterparties(
    state: &AppState,
    ws: Uuid,
    entity: &str,
) -> Result<Vec<Counterparty>, AppError> {
    let entity = owned(state, ws, entity).await?;
    Ok(repo::counterparties(&state.db, ws, entity).await?)
}

/// POST counterparties: full replace; each counterparty is another entity of the group.
pub async fn replace_counterparties(
    state: &AppState,
    ws: Uuid,
    user: Uuid,
    entity: &str,
    rows: Vec<NewCounterparty>,
) -> Result<(), AppError> {
    let entity = owned(state, ws, entity).await?;
    let ids: Vec<Uuid> = rows.iter().map(|r| r.counterparty_entity_id).collect();
    let known = repo::known(&state.db, ws, &ids).await?;
    let mut r = Rules::default();
    for (i, row) in rows.iter().enumerate() {
        r.check(
            &format!("counterparties.{i}.counterparty_entity_id"),
            row.counterparty_entity_id != entity && known.contains(&row.counterparty_entity_id),
            "The counterparty must be another entity of this group.",
        );
    }
    r.into_result()?;
    let mut tx = state.db.begin().await?;
    repo::replace_counterparties(&mut tx, ws, entity, user, &rows).await?;
    tx.commit().await?;
    Ok(())
}

async fn owned(state: &AppState, ws: Uuid, entity: &str) -> Result<Uuid, AppError> {
    let id = Uuid::parse_str(entity).map_err(|_| AppError::NotFound)?;
    if repo::exists(&state.db, ws, id).await? {
        Ok(id)
    } else {
        Err(AppError::NotFound)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::scope_error;

    #[test]
    fn scope_rules_per_provider() {
        let none = json!({});
        assert!(scope_error("odoo", &none, "3").is_none());
        assert!(scope_error("odoo", &none, "HQ").is_some());
        assert!(scope_error("netsuite", &none, "12").is_none());
        assert!(scope_error("netsuite", &none, "1a").is_some());
        let ern = json!({"company": "Ruaha Ltd"});
        assert!(scope_error("erpnext", &ern, "Ruaha Ltd").is_none());
        assert!(scope_error("erpnext", &ern, "Other").is_some());
        let zoho = json!({"organization_id": "600"});
        assert!(scope_error("zoho_inventory", &zoho, "600").is_none());
        assert!(scope_error("zoho_inventory", &zoho, "601").is_some());
        assert!(scope_error("office", &none, "office").is_none());
        assert!(scope_error("office", &none, "1").is_some());
    }
}
