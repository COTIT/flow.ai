//! The fixed event list and `emit`, the outbox write. Next on the list (not emitted yet):
//! `harvest.reported`.

use serde_json::Value;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::{
    jobs::{
        kinds::WEBHOOK_FANOUT,
        repo::{self as jobs, NewJob},
    },
    modules::webhooks::repo,
};

/// Stock level of a product changed somewhere (`stock::repo::record`; a stock row is only
/// deleted at level 0, so deletes send nothing).
pub const STOCK_CHANGED: &str = "stock.changed";
/// A product or one of its variants was created, changed or deleted.
pub const PRODUCT_CHANGED: &str = "product.changed";
/// A lot (batch) was created.
pub const LOT_CREATED: &str = "lot.created";
/// A lot's status changed (quarantine, released, recalled), by hand or because a lot it was
/// packed from changed.
pub const LOT_STATUS_CHANGED: &str = "lot.status_changed";
/// A lot this workspace received over a supply link changed status at the sender (the sender's
/// lot, never the receiver's).
pub const SUPPLY_SOURCE_STATUS_CHANGED: &str = "supply.source_status_changed";
/// A lot's passport was published (first time or a new version).
pub const PASSPORT_PUBLISHED: &str = "passport.published";

/// An order was created (office draft or web checkout). Ids, number, status and totals only:
/// never customer details.
pub const ORDER_CREATED: &str = "order.created";

/// Farmers of a supply lot were credited for a sale, or debited for a return (farm workspace).
pub const SALE_ATTRIBUTED: &str = "sale.attributed";

/// An approved kg correction re-split a supply batch's credits (farm workspace).
pub const SUPPLY_CORRECTED: &str = "supply.corrected";

/// A carrier label was bought for a shipment (the shipment is posted with it). Ids, carrier,
/// service and tracking code only: never the address.
pub const SHIPMENT_LABEL_PURCHASED: &str = "shipment.label_purchased";

/// A shipment's tracker reached `delivered` (emitted by the tracking drain).
pub const SHIPMENT_DELIVERED: &str = "shipment.delivered";

/// Events an endpoint may subscribe to.
pub const EVENTS: &[&str] = &[
    LOT_CREATED,
    LOT_STATUS_CHANGED,
    ORDER_CREATED,
    PASSPORT_PUBLISHED,
    PRODUCT_CHANGED,
    SALE_ATTRIBUTED,
    SHIPMENT_DELIVERED,
    SHIPMENT_LABEL_PURCHASED,
    STOCK_CHANGED,
    SUPPLY_CORRECTED,
    SUPPLY_SOURCE_STATUS_CHANGED,
];

/// Outbox write, in the caller's transaction: the event row when an active endpoint of the
/// workspace subscribes to `kind` (else one index probe and nothing), plus one fan-out job per
/// transaction. A rollback takes both with it.
pub async fn emit(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    kind: &'static str,
    payload: Value,
) -> Result<(), sqlx::Error> {
    let xid = repo::insert_event_if_subscribed(conn, workspace_id, kind, payload).await?;
    let Some(xid) = xid else {
        return Ok(());
    };
    // Dedupe per transaction (not per workspace): a fan-out already running may have read
    // past this uncommitted event, so a later transaction must queue its own.
    let job = NewJob {
        workspace_id: Some(workspace_id),
        dedupe_key: Some(format!("webhook_fanout:{xid}")),
        concurrency_key: Some(format!("webhook_fanout:{workspace_id}")),
        ..NewJob::new(WEBHOOK_FANOUT)
    };
    jobs::enqueue(conn, &job).await.map(|_| ())
}

/// `product.changed` for one product write (`action`: created, updated or deleted).
pub async fn product_changed(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    product_id: Uuid,
    action: &'static str,
) -> Result<(), sqlx::Error> {
    let payload = serde_json::json!({ "product_id": product_id, "action": action });
    emit(conn, workspace_id, PRODUCT_CHANGED, payload).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use sqlx::PgPool;

    async fn workspace_with_endpoint(pool: &PgPool, events: &str) -> Uuid {
        sqlx::query_scalar(
            "WITH u AS (INSERT INTO users (email, first_name, last_name, password_hash)
                        VALUES ('o@x.io', 'O', 'W', 'h') RETURNING id),
                  w AS (INSERT INTO workspaces (name, created_by_user_id)
                        SELECT 'acme', id FROM u RETURNING id),
                  e AS (INSERT INTO webhook_endpoints (workspace_id, url, events, secret_sealed,
                                                       secret_key_id)
                        SELECT id, 'https://a.io/h', $1::text[], '\\x00', 'k' FROM w)
             SELECT id FROM w",
        )
        .bind(events)
        .fetch_one(pool)
        .await
        .unwrap()
    }

    async fn count(pool: &PgPool, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql).fetch_one(pool).await.unwrap()
    }

    #[sqlx::test]
    async fn rollback_leaves_no_event_and_no_job(pool: PgPool) {
        let ws = workspace_with_endpoint(&pool, "{stock.changed}").await;
        let mut tx = pool.begin().await.unwrap();

        emit(&mut tx, ws, STOCK_CHANGED, json!({})).await.unwrap();
        tx.rollback().await.unwrap();

        assert_eq!(count(&pool, "SELECT count(*) FROM webhook_events").await, 0);
        assert_eq!(count(&pool, "SELECT count(*) FROM jobs").await, 0);
    }

    #[sqlx::test]
    async fn one_transaction_is_n_events_and_one_job_two_are_two_jobs(pool: PgPool) {
        let ws = workspace_with_endpoint(&pool, "{stock.changed}").await;
        let mut tx = pool.begin().await.unwrap();
        for _ in 0..3 {
            emit(&mut tx, ws, STOCK_CHANGED, json!({})).await.unwrap();
        }
        tx.commit().await.unwrap();
        let mut tx = pool.begin().await.unwrap();
        emit(&mut tx, ws, STOCK_CHANGED, json!({})).await.unwrap();
        tx.commit().await.unwrap();

        assert_eq!(count(&pool, "SELECT count(*) FROM webhook_events").await, 4);
        assert_eq!(
            count(
                &pool,
                "SELECT count(*) FROM jobs WHERE kind = 'webhook_fanout'"
            )
            .await,
            2
        );
    }
}
