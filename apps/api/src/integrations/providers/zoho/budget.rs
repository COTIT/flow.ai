//! Zoho daily call budget (PLAN-ZOHO §4, D-Z4): a read run may start only if today's calls (UTC
//! day, summed from `ext_read_runs.pages`, one page = one call) plus its cap fit the budget.

use sqlx::PgExecutor;
use uuid::Uuid;

use crate::integrations::capability::{ErrorClass, ProviderError};

/// Budget when the config names none.
pub const DEFAULT_DAILY: i64 = 500;

/// A read refused because today's budget is used: transient, the next day's runs go ahead.
pub fn exhausted() -> ProviderError {
    ProviderError {
        class: ErrorClass::Transient,
        detail: "The Zoho daily call budget of this connection is used up. Sayla reads again after 00:00 UTC."
            .into(),
        code: None,
        http_status: None,
    }
}

/// The connection's `daily_call_budget` (default when unset).
pub async fn daily(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    connection_id: Uuid,
) -> Result<i64, sqlx::Error> {
    Ok(sqlx::query_scalar!(
        r#"SELECT (config->>'daily_call_budget')::bigint AS "b" FROM integration_connections
           WHERE workspace_id = $1 AND id = $2"#,
        ws,
        connection_id,
    )
    .fetch_optional(db)
    .await?
    .flatten()
    .unwrap_or(DEFAULT_DAILY))
}

/// Whether `run_cap` more calls fit `daily_budget` for this connection today (UTC).
pub async fn allows(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    connection_id: Uuid,
    run_cap: i64,
    daily_budget: i64,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT coalesce(sum(pages), 0) + $3 <= $4 AS "fits!" FROM ext_read_runs
           WHERE workspace_id = $1 AND connection_id = $2
             AND started_at >= date_trunc('day', now() AT TIME ZONE 'UTC') AT TIME ZONE 'UTC'"#,
        ws,
        connection_id,
        run_cap,
        daily_budget,
    )
    .fetch_one(db)
    .await
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;

    use super::*;
    use crate::{
        integrations::snapshot::{self, End},
        workflows::testkit,
    };

    #[sqlx::test]
    async fn zoho_budget_check_sums_pages_since_utc_midnight_in_sql(pool: PgPool) {
        let k = testkit::kit(&pool, "acme").await;
        let conn: Uuid =
            sqlx::query_scalar("SELECT source_connection_id FROM integration_pairs WHERE id = $1")
                .bind(k.pair)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert!(allows(&pool, k.ws, conn, 100, 500).await.unwrap());
        for pages in [150, 200] {
            let run = snapshot::start_run(&pool, k.ws, conn, "wf02_match")
                .await
                .unwrap();
            snapshot::finish(&pool, k.ws, run, pages, 0, End::Succeeded)
                .await
                .unwrap();
        }
        // Yesterday's run does not count.
        let old = snapshot::start_run(&pool, k.ws, conn, "wf02_match")
            .await
            .unwrap();
        snapshot::finish(&pool, k.ws, old, 400, 0, End::Succeeded)
            .await
            .unwrap();
        sqlx::query("UPDATE ext_read_runs SET started_at = now() - interval '1 day' WHERE id = $1")
            .bind(old)
            .execute(&pool)
            .await
            .unwrap();
        assert!(
            allows(&pool, k.ws, conn, 150, 500).await.unwrap(),
            "350 + 150 = 500 fits"
        );
        assert!(!allows(&pool, k.ws, conn, 151, 500).await.unwrap());
        // Another workspace's runs never count.
        let other = testkit::kit(&pool, "other").await;
        assert!(allows(&pool, other.ws, conn, 500, 500).await.unwrap());
    }
}
