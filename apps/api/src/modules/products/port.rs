//! Products port for in-process callers (Office provider, WF-15; contracts §15.4, §16.10). Wraps
//! this module's service/repo code; callers never use those directly.

use sqlx::{PgConnection, Postgres, Transaction};
use uuid::Uuid;

use super::{dto::Fields, service};
use crate::{
    error::AppError,
    modules::permissions::port::{Actor, PortError, require},
};

/// Permission a create needs (same as `POST /products`).
pub const CREATE: &str = "product.create";

/// One product as WF-15 sees it: id, item code (`reference`) and unit.
#[derive(Debug, Clone)]
pub struct ItemView {
    pub id: Uuid,
    pub code: Option<String>,
    pub unit: Option<String>,
}

fn port_error(e: AppError) -> PortError {
    match e {
        AppError::Validation(fields) => PortError::Invalid(fields),
        AppError::NotFound => PortError::NotFound,
        other => PortError::Db(other.to_string()),
    }
}

/// Live products of `ws` whose item code (`reference`) is `code`, exact, oldest first (at most 2:
/// a second one means the code is not unique there).
pub async fn find_by_code(
    conn: &mut PgConnection,
    ws: Uuid,
    code: &str,
) -> Result<Vec<ItemView>, PortError> {
    Ok(sqlx::query_as!(
        ItemView,
        r#"SELECT id, reference AS code, unit FROM products
           WHERE workspace_id = $1 AND deleted_at IS NULL AND reference = $2
           ORDER BY id LIMIT 2"#,
        ws,
        code,
    )
    .fetch_all(&mut *conn)
    .await?)
}

/// One product by id.
pub async fn get(conn: &mut PgConnection, ws: Uuid, id: Uuid) -> Result<ItemView, PortError> {
    sqlx::query_as!(
        ItemView,
        r#"SELECT id, reference AS code, unit FROM products
           WHERE workspace_id = $1 AND id = $2 AND deleted_at IS NULL"#,
        ws,
        id,
    )
    .fetch_optional(&mut *conn)
    .await?
    .ok_or(PortError::NotFound)
}

/// Create a stock product as `actor` on the caller's transaction: name, item code, optional unit.
/// No price is set (D-W14: the product keeps the workspace default of zero). Membership and
/// `product.create` are re-checked here.
pub async fn create_in(
    tx: &mut Transaction<'_, Postgres>,
    ws: Uuid,
    actor: &Actor,
    name: &str,
    code: &str,
    unit: Option<&str>,
) -> Result<Uuid, PortError> {
    require(tx, ws, actor, CREATE).await?;
    let f = Fields {
        name: Some(name.to_owned()),
        reference: Some(Some(code.to_owned())),
        unit: Some(unit.map(str::to_owned)),
        ..Fields::default()
    };
    let who = service::Actor {
        user_id: actor.user_id,
        flow: "system",
    };
    service::create_in(tx, ws, f, who).await.map_err(port_error)
}
