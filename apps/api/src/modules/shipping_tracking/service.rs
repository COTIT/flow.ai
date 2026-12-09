//! Tracking that never goes stale: webhook intake (verify, inbox, coalesced drain), the drain
//! (re-fetch, monotonic guard, scans, cadence, `shipment.delivered`), the adaptive sweep, the
//! webhook health check, Refresh now. Every provider call goes through `shipping::limits`.

use axum::http::HeaderMap;
use serde_json::json;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::{
    AppState, CredentialKey,
    error::AppError,
    jobs::{
        kinds::{Ctx, SHIPPING_INBOX},
        repo::{self as jobs, Claimed, NewJob},
        runner::Step,
    },
    modules::{
        auth::token,
        settings::repo as settings,
        shipments::{dto::ShipmentResource, service as shipments},
        shipping_tracking::repo::{self, API_KEY_PATH, SECRET_PATH},
        webhooks::events,
    },
    shipping::{ApiKey, Error, Provider, Tracker, TrackerStatus, limits},
};

/// `shipment.delivered` outbound event (A2 owns the `webhooks::events` constant).
const SHIPMENT_DELIVERED: &str = "shipment.delivered";
/// Tries per inbox row while the provider is down; then it is given up (the sweep re-queues).
const GIVE_UP: i16 = 5;
/// Trackers per drain chunk.
const DRAIN_CHUNK: usize = 20;
/// Trackers queued per sweep run.
const SWEEP_LIMIT: i64 = 200;
/// Refresh now at most once a minute per label.
const REFRESH_GAP_SECS: i64 = 60;

/// `status_detail` words that mean the parcel needs a person (EasyPost's list).
pub const EXCEPTION_DETAILS: [&str; 10] = [
    "delayed",
    "delivery_exception",
    "transit_exception",
    "weather_delay",
    "lost",
    "damaged",
    "held",
    "missorted",
    "refused",
    "return",
];

/// Statuses that need a person whatever the detail.
pub const EXCEPTION_STATUSES: [&str; 3] = ["return_to_sender", "failure", "error"];

/// The tracker needs a person: exception status or detail.
fn is_exception(status: TrackerStatus, detail: Option<&str>) -> bool {
    EXCEPTION_STATUSES.contains(&status.as_str())
        || detail.is_some_and(|d| EXCEPTION_DETAILS.contains(&d))
}

/// Seconds to the next check after a fetch moved `prev` to `now`; None = stop polling.
/// Terminal: one confirming fetch an hour later, then stop.
pub fn next_check(prev: TrackerStatus, now: TrackerStatus, detail: Option<&str>) -> Option<i64> {
    const H: i64 = 3600;
    if now.is_terminal() {
        return (!prev.is_terminal()).then_some(H);
    }
    if is_exception(now, detail) {
        return Some(2 * H);
    }
    Some(match now {
        TrackerStatus::OutForDelivery => H,
        TrackerStatus::InTransit | TrackerStatus::AvailableForPickup => 4 * H,
        _ => 12 * H,
    })
}

/// Open a sealed workspace credential; None when absent or no key configured.
async fn credential(
    db: &PgPool,
    key: Option<&CredentialKey>,
    ws: Uuid,
    path: &str,
) -> Result<Option<String>, AppError> {
    let (Some(key), Some((_, sealed))) = (key, settings::credential(db, ws, path).await?) else {
        return Ok(None);
    };
    Ok(Some(key.open(ws, path, &sealed)?.expose().to_owned()))
}

async fn api_key(
    db: &PgPool,
    key: Option<&CredentialKey>,
    ws: Uuid,
) -> Result<Option<ApiKey>, AppError> {
    Ok(credential(db, key, ws, API_KEY_PATH).await?.map(ApiKey))
}

/// Queue the workspace's drain (one live job per workspace).
async fn enqueue(conn: &mut PgConnection, ws: Uuid) -> Result<(), sqlx::Error> {
    let job = NewJob {
        workspace_id: Some(ws),
        concurrency_key: Some(format!("{SHIPPING_INBOX}:{ws}")),
        ..NewJob::new(SHIPPING_INBOX)
    };
    jobs::enqueue_coalesced(conn, &job).await.map(|_| ())
}

/// `POST /v1/shipping/webhooks/{provider}/{workspace}`: verify with the workspace secret,
/// record the event ids, queue the drain. Anything unverifiable is dropped silently, so the
/// answer never tells which workspaces, secrets or trackers exist.
pub async fn receive(
    state: &AppState,
    provider: &str,
    workspace: &str,
    headers: &HeaderMap,
    body: &[u8],
) -> Result<(), AppError> {
    let (Some(p), Ok(ws)) = (state.shipping.as_ref(), Uuid::parse_str(workspace)) else {
        return Ok(());
    };
    if p.name() != provider {
        return Ok(());
    }
    let Some(secret) = credential(&state.db, state.credentials.as_deref(), ws, SECRET_PATH).await?
    else {
        return Ok(());
    };
    let path = format!("/v1/shipping/webhooks/{provider}/{ws}");
    let Some(event) = p.webhook_event(&secret, headers, &path, body) else {
        tracing::info!(%ws, "shipping webhook failed verification; ignored");
        return Ok(());
    };
    let mut tx = state.db.begin().await?;
    repo::touch_webhook(&mut *tx, ws).await?;
    if repo::label_for_tracker(&mut *tx, ws, provider, &event.tracker_id)
        .await?
        .is_some()
    {
        repo::insert_event(&mut *tx, ws, provider, &event.event_id, &event.tracker_id).await?;
        enqueue(&mut tx, ws).await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Store what the provider says now about one tracker: scans appended, status only when not
/// older than stored (monotonic guard), next check per cadence, `shipment.delivered` on the
/// first delivered fetch. False when the workspace holds no label for it.
async fn apply(db: &PgPool, ws: Uuid, provider: &str, t: &Tracker) -> Result<bool, AppError> {
    let mut tx = db.begin().await?;
    let Some(label) = repo::lock_label(&mut tx, ws, provider, &t.id).await? else {
        return Ok(false);
    };
    repo::append_details(&mut tx, ws, label.id, t).await?;
    let prev = TrackerStatus::parse(&label.tracker_status);
    if label
        .provider_updated_at
        .is_some_and(|at| at > t.updated_at)
    {
        repo::touch_checked(&mut tx, ws, label.id, next_check(prev, prev, None)).await?;
    } else {
        let detail = t.status_detail.as_deref();
        let next = next_check(prev, t.status, detail);
        repo::set_status(&mut tx, ws, label.id, t.status, detail, t.updated_at, next).await?;
        if t.status == TrackerStatus::Delivered && prev != TrackerStatus::Delivered {
            let payload = json!({
                "shipment_id": label.shipment_id,
                "order_id": label.order_id,
                "label_id": label.id,
                "carrier": label.carrier,
                "tracking_code": label.tracking_code,
                "delivered_at": t.updated_at,
            });
            events::emit(&mut tx, ws, SHIPMENT_DELIVERED, payload).await?;
        }
    }
    tx.commit().await?;
    Ok(true)
}

/// Job `shipping_inbox` (one per workspace): re-fetch each queued tracker, oldest first. One
/// fetch answers every row of that tracker received before it.
pub async fn drain(ctx: &Ctx, job: &Claimed) -> Result<Step, AppError> {
    let (Some(p), Some(ws)) = (ctx.shipping.as_ref(), job.workspace_id) else {
        return Ok(Step::Done);
    };
    let key = api_key(&ctx.db, ctx.credentials.as_deref(), ws).await?;
    for _ in 0..DRAIN_CHUNK {
        let mut tx = ctx.db.begin().await?;
        let Some(row) = repo::claim(&mut tx, ws, p.name()).await? else {
            return Ok(Step::Done);
        };
        tx.commit().await?;
        let reason = match &key {
            None => Some("not connected"),
            Some(key) => match fetch(p, ws, key, &row.tracker_id).await {
                Ok(t) => (!apply(&ctx.db, ws, p.name(), &t).await?).then_some("unknown tracker"),
                Err(Error::NotFound) => Some("unknown tracker"),
                Err(Error::Refused(_)) => Some("refused"),
                Err(Error::Unavailable { .. }) if row.attempts >= GIVE_UP => Some("gave up"),
                // Left pending: the sweep re-drives it once the provider is back.
                Err(Error::Unavailable { .. }) => return Ok(Step::Done),
            },
        };
        repo::close(
            &ctx.db,
            ws,
            p.name(),
            &row.tracker_id,
            row.picked_at,
            reason,
        )
        .await?;
    }
    Ok(Step::More)
}

/// One tracker GET under the workspace's budget.
async fn fetch(p: &Provider, ws: Uuid, key: &ApiKey, id: &str) -> Result<Tracker, Error> {
    limits::get(ws, || p.tracker(key, id)).await
}

/// Job `shipping_sweep` (every 15 min): queue trackers due by cadence or left unchecked 6 h
/// while their webhook was silent, and re-drive drains with pending rows.
pub async fn sweep(ctx: &Ctx) -> Result<Step, AppError> {
    let Some(p) = ctx.shipping.as_ref() else {
        return Ok(Step::Done);
    };
    let due = repo::due(&ctx.db, p.name(), SWEEP_LIMIT).await?;
    let mut tx = ctx.db.begin().await?;
    for (ws, tracker) in &due {
        repo::insert_sweep(&mut *tx, *ws, p.name(), tracker).await?;
    }
    for ws in repo::pending_workspaces(&mut *tx, p.name()).await? {
        enqueue(&mut tx, ws).await?;
    }
    tx.commit().await?;
    Ok(Step::Done)
}

/// Job `shipping_webhook_health` (hourly; per workspace when a key is saved): register our
/// webhook if missing, re-enable it if the provider disabled it. One workspace failing
/// doesn't stop the rest.
pub async fn health(ctx: &Ctx, job: &Claimed) -> Result<Step, AppError> {
    let (Some(p), Some(state)) = (ctx.shipping.as_ref(), ctx.invoice_state.as_ref()) else {
        return Ok(Step::Done);
    };
    for ws in repo::connected(&ctx.db, job.workspace_id).await? {
        if let Err(e) = ensure_webhook(state, p, ws).await {
            tracing::warn!(%ws, error = %e, "shipping webhook health check failed");
        }
    }
    Ok(Step::Done)
}

/// Make sure `ws`'s tracking webhook exists and is enabled.
pub async fn ensure_webhook(state: &AppState, p: &Provider, ws: Uuid) -> Result<(), AppError> {
    let creds = state.credentials.as_deref();
    let (Some(cred_key), Some(key)) = (creds, api_key(&state.db, creds, ws).await?) else {
        return Ok(());
    };
    let unavailable = |e: Error| AppError::Internal(e.to_string());
    repo::ensure_account(&state.db, ws, p.name()).await?;
    let url = format!(
        "{}/v1/shipping/webhooks/{}/{ws}",
        state.api_public_url,
        p.name()
    );
    let hooks = limits::get(ws, || p.webhooks(&key))
        .await
        .map_err(unavailable)?;
    let ours = hooks.into_iter().find(|h| h.url == url);
    let secret_stored = settings::credential(&state.db, ws, SECRET_PATH)
        .await?
        .is_some();
    let (hook, disabled_at) = match ours {
        Some(h) if secret_stored => match h.disabled_at {
            Some(at) => {
                limits::acquire(ws).await;
                let h = p.enable_webhook(&key, &h.id).await.map_err(unavailable)?;
                tracing::warn!(%ws, "shipping webhook was disabled; re-enabled");
                (h, Some(at))
            }
            None => (h, None),
        },
        // shortcut: a hook of ours without a stored secret is left alone and a second one
        // registered; add delete_webhook to the provider if that ever happens in practice.
        _ => {
            let (secret, _) = token::generate()?;
            let sealed = cred_key.seal(ws, SECRET_PATH, secret.expose())?;
            repo::put_system_credential(&state.db, ws, SECRET_PATH, cred_key.id(), &sealed).await?;
            limits::acquire(ws).await;
            let h = p
                .create_webhook(&key, &url, secret.expose())
                .await
                .map_err(unavailable)?;
            (h, None)
        }
    };
    repo::set_health(&state.db, ws, &hook.id, &hook.url, disabled_at).await?;
    Ok(())
}

/// Refresh now: one re-fetch of the shipment's tracker, then the shipment as stored. 404 with
/// no live tracked label; 429 within a minute of the last check; 503 provider down.
pub async fn refresh(
    state: &AppState,
    ws: Uuid,
    order: Uuid,
    shipment: Uuid,
) -> Result<ShipmentResource, AppError> {
    const DOWN: &str = "The carrier isn't answering. Try again in a few minutes.";
    let p = state.shipping.as_ref().ok_or(AppError::Unavailable(DOWN))?;
    let (provider, tracker, since) = repo::refresh_target(&state.db, ws, order, shipment)
        .await?
        .ok_or(AppError::NotFound)?;
    if provider != p.name() {
        return Err(AppError::Unavailable(DOWN));
    }
    if let Some(s) = since.filter(|s| *s < REFRESH_GAP_SECS) {
        return Err(AppError::Locked((REFRESH_GAP_SECS - s.max(0)) as u64));
    }
    let key = api_key(&state.db, state.credentials.as_deref(), ws)
        .await?
        .ok_or(AppError::Unavailable(DOWN))?;
    match fetch(p, ws, &key, &tracker).await {
        Ok(t) => {
            apply(&state.db, ws, &provider, &t).await?;
        }
        Err(Error::Unavailable { .. } | Error::Refused(_)) => {
            return Err(AppError::Unavailable(DOWN));
        }
        Err(Error::NotFound) => return Err(AppError::NotFound),
    }
    let mut conn = state.db.acquire().await?;
    shipments::get(&mut conn, ws, order, shipment).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use TrackerStatus::*;

    const H: i64 = 3600;

    #[test]
    fn cadence_follows_the_status_and_stops_after_one_terminal_confirm() {
        assert_eq!(next_check(InTransit, OutForDelivery, None), Some(H));
        assert_eq!(next_check(PreTransit, InTransit, None), Some(4 * H));
        assert_eq!(next_check(Unknown, PreTransit, None), Some(12 * H));
        assert_eq!(next_check(Unknown, Unknown, None), Some(12 * H));
        assert_eq!(
            next_check(InTransit, InTransit, Some("delayed")),
            Some(2 * H)
        );
        assert_eq!(next_check(InTransit, Error, None), Some(2 * H));
        assert_eq!(
            next_check(InTransit, InTransit, Some("arrived_at_facility")),
            Some(4 * H)
        );
        for end in [Delivered, ReturnToSender, Failure, Cancelled] {
            assert_eq!(
                next_check(OutForDelivery, end, None),
                Some(H),
                "{end:?} confirm"
            );
            assert_eq!(next_check(end, end, None), None, "{end:?} stop");
        }
    }
}
