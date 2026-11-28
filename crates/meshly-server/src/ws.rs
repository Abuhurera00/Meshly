//! WebSocket push channel for displays.

use std::sync::Arc;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::State;
use axum::response::Response;
use axum::routing::get;
use axum::Router;
use futures_util::{SinkExt, StreamExt};
use meshly_protocol::{Display, ServerEvent};
use tokio::sync::broadcast::error::RecvError;

use crate::auth::Principal;
use crate::error::ApiErr;
use crate::state::AppState;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new().route("/api/ws", get(upgrade))
}

async fn upgrade(
    who: Principal,
    State(st): State<Arc<AppState>>,
    ws: WebSocketUpgrade,
) -> Result<Response, ApiErr> {
    let display = match who {
        Principal::Display(d) => d,
        // Admin sockets are allowed for tooling; they see every event.
        Principal::Admin => Display {
            id: "admin".into(),
            name: "admin".into(),
            created_at: 0,
            last_seen: None,
            online: true,
        },
    };
    Ok(ws.on_upgrade(move |socket| session(socket, st, display)))
}

fn relevant(event: &ServerEvent, display_id: &str) -> bool {
    match event {
        ServerEvent::Show {
            display_id: Some(t),
            ..
        }
        | ServerEvent::Notify {
            display_id: Some(t),
            ..
        } => display_id == "admin" || t == display_id,
        _ => true,
    }
}

async fn session(socket: WebSocket, st: Arc<AppState>, display: Display) {
    let is_admin = display.id == "admin";
    let id = display.id.clone();
    if !is_admin {
        st.display_connected(&id);
        let _ = st.store.touch_display(&id);
    }
    let mut rx = st.events.subscribe();
    let (mut tx, mut incoming) = socket.split();

    let hello = ServerEvent::Hello {
        display: st.with_presence(display),
    };
    if send(&mut tx, &hello).await.is_err() {
        cleanup(&st, &id, is_admin);
        return;
    }

    loop {
        tokio::select! {
            ev = rx.recv() => match ev {
                Ok(ev) => {
                    if relevant(&ev, &id) && send(&mut tx, &ev).await.is_err() {
                        break;
                    }
                }
                Err(RecvError::Lagged(n)) => {
                    tracing::warn!("display {id} lagged by {n} events; asking it to resync");
                    if tx.send(Message::Text(r#"{"type":"resync"}"#.into())).await.is_err() {
                        break;
                    }
                }
                Err(RecvError::Closed) => break,
            },
            msg = incoming.next() => match msg {
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                Some(Ok(Message::Ping(p))) => { let _ = tx.send(Message::Pong(p)).await; }
                Some(Ok(_)) => {
                    if !is_admin { let _ = st.store.touch_display(&id); }
                }
            },
            _ = st.shutdown.notified() => break,
        }
    }
    cleanup(&st, &id, is_admin);
}

fn cleanup(st: &AppState, id: &str, is_admin: bool) {
    if !is_admin {
        st.display_disconnected(id);
        let _ = st.store.touch_display(id);
    }
}

async fn send<S>(tx: &mut S, ev: &ServerEvent) -> Result<(), ()>
where
    S: SinkExt<Message> + Unpin,
{
    let text = serde_json::to_string(ev).map_err(|_| ())?;
    tx.send(Message::Text(text.into())).await.map_err(|_| ())
}
