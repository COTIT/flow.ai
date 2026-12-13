//! The socket only invalidates snapshots. All business data still goes through the guarded GET.
use crate::{AppState, http::workspace::WorkspaceAccess};
use axum::{
    Extension,
    extract::{
        FromRequestParts, State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::{HeaderValue, header::AUTHORIZATION, request::Parts},
    response::Response,
    routing::{MethodRouter, get},
};
use sqlx::{PgPool, postgres::PgListener};
use std::{sync::Arc, time::Duration};
use tokio::{
    sync::{Mutex, broadcast},
    time::{sleep, timeout},
};
use uuid::Uuid;

type Feed = Arc<Mutex<Option<broadcast::WeakSender<Uuid>>>>;

pub(super) fn route() -> MethodRouter<AppState> {
    get(upgrade).layer(Extension(Feed::default()))
}

// One PostgreSQL subscription per API instance, only while browsers are listening.
async fn subscribe(feed: Feed, db: &PgPool) -> Result<broadcast::Receiver<Uuid>, sqlx::Error> {
    let mut current = feed.lock().await;
    if let Some(sender) = current.as_ref().and_then(|weak| weak.upgrade()) {
        return Ok(sender.subscribe());
    }
    let mut listener = PgListener::connect_with(db).await?;
    listener.listen("flow_attention").await?;
    let (tx, rx) = broadcast::channel(256);
    *current = Some(tx.downgrade());
    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = tx.closed() => break,
                event = listener.try_recv() => {
                    let Ok(Some(event)) = event else {
                        tracing::warn!("Attention listener interrupted; clients will reconnect");
                        break;
                    };
                    if let Ok(ws) = Uuid::parse_str(event.payload()) {
                        let _ = tx.send(ws);
                    }
                }
            }
        }
    });
    Ok(rx)
}

async fn upgrade(
    State(state): State<AppState>,
    Extension(feed): Extension<Feed>,
    ws: WebSocketUpgrade,
    parts: Parts,
) -> Response {
    ws.max_message_size(512)
        .max_frame_size(512)
        .on_upgrade(move |socket| serve(socket, state, parts, feed))
}

async fn serve(mut socket: WebSocket, state: AppState, mut parts: Parts, feed: Feed) {
    // Browsers cannot set Authorization during upgrade. Never put credentials in URLs or logs.
    let Ok(Some(Ok(Message::Text(token)))) = timeout(Duration::from_secs(5), socket.recv()).await
    else {
        return;
    };
    let Ok(mut auth) = HeaderValue::from_str(&format!("Bearer {token}")) else {
        return;
    };
    auth.set_sensitive(true);
    parts.headers.insert(AUTHORIZATION, auth);
    let Ok(access) = WorkspaceAccess::from_request_parts(&mut parts, &state).await else {
        return;
    };
    let ws = access.workspace_id;
    drop(access);
    let Ok(mut changes) = subscribe(feed, &state.db).await else {
        return;
    };
    if socket.send(Message::Text("ready".into())).await.is_err() {
        return;
    }
    let mut heartbeat = tokio::time::interval(Duration::from_secs(20));
    heartbeat.tick().await;
    let mut waiting = false;
    loop {
        let message = tokio::select! {
            frame = socket.recv() => match frame {
                Some(Ok(Message::Pong(_))) => {waiting=false;continue},
                Some(Ok(Message::Ping(_))) => continue,
                _=>break,
            },
            _ = heartbeat.tick() => {
                if waiting {break}
                waiting=true;
                Message::Ping(Default::default())
            },
            change = changes.recv() => {
                match change {
                    Ok(id) if id != ws => continue,
                    Err(broadcast::error::RecvError::Closed) => break,
                    _ => {}
                }
                // Coalesce bursts. Lagged subscribers also fetch a complete snapshot.
                sleep(Duration::from_millis(150)).await;
                changes=changes.resubscribe();
                Message::Text("changed".into())
            }
        };
        if WorkspaceAccess::from_request_parts(&mut parts, &state)
            .await
            .is_err()
        {
            break;
        }
        if !matches!(
            timeout(Duration::from_secs(5), socket.send(message)).await,
            Ok(Ok(()))
        ) {
            break;
        }
    }
}
