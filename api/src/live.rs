//! Tells open pages about new messages as they happen, over a WebSocket.

use std::{collections::HashMap, sync::Mutex, time::Duration};

use axum::{
    extract::{
        State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::{HeaderMap, header},
    response::Response,
};
use axum_extra::extract::cookie::CookieJar;
use serde::Serialize;
use tokio::sync::broadcast;
use uuid::Uuid;

use crate::{
    App,
    auth::{self, Member},
    error::{Error, Result},
};

/// Everyone who has the site open, by member. A member can have it open in several places.
#[derive(Default)]
pub struct Hub(Mutex<HashMap<Uuid, broadcast::Sender<String>>>);

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Event<'a, T: Serialize> {
    /// A message to or from this member, in the conversation with `with`.
    Message { with: Uuid, message: &'a T },
    /// Something else about their conversations changed, such as a decline or a block. Reload them.
    Changed,
}

impl Hub {
    pub fn subscribe(&self, member: Uuid) -> broadcast::Receiver<String> {
        let mut map = self.0.lock().unwrap();
        map.retain(|_, sender| sender.receiver_count() > 0);
        map.entry(member)
            .or_insert_with(|| broadcast::channel(64).0)
            .subscribe()
    }

    /// Ends all their connections. Each page is first told to look again, so one that was logged out notices.
    pub fn close(&self, member: Uuid) {
        self.tell::<()>(member, &Event::Changed);
        self.0.lock().unwrap().remove(&member);
    }

    /// Whether they have Charmed open anywhere right now.
    pub fn is_open(&self, member: Uuid) -> bool {
        self.0
            .lock()
            .unwrap()
            .get(&member)
            .is_some_and(|sender| sender.receiver_count() > 0)
    }

    /// Only reaches pages that are open right now. The rest load what they missed when they open.
    pub fn tell<T: Serialize>(&self, member: Uuid, event: &Event<T>) {
        if let Some(sender) = self.0.lock().unwrap().get(&member) {
            let _ = sender.send(serde_json::to_string(event).expect("events serialize"));
        }
    }
}

pub async fn connect(
    State(app): State<App>,
    Member(me): Member,
    jar: CookieJar,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Result<Response> {
    // Browsers let any website open a WebSocket here. Only our own pages may.
    let origin = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok());
    let host = headers.get(header::HOST).and_then(|v| v.to_str().ok());
    let ours = matches!((origin, host), (Some(o), Some(h))
        if o.split_once("://").map(|(_, rest)| rest) == Some(h));
    if !ours {
        return Err(Error::NotFound);
    }
    let events = app.live.subscribe(me);
    // Their sessions may have ended just before that, too early for `close` to find this connection.
    auth::member(&app, &jar).await?;
    // The library sets aside 128 KB for each connection, sized for a few busy ones. Pages here only listen, and with
    // the default 2,000 open pages took 270 MB. 4 KB is plenty for the pongs and the close they send.
    let upgrade = upgrade
        .read_buffer_size(4096)
        .write_buffer_size(0)
        .max_message_size(4096);
    Ok(upgrade.on_upgrade(move |socket| pass_on(socket, events)))
}

async fn pass_on(mut socket: WebSocket, mut events: broadcast::Receiver<String>) {
    // Keeps proxies from closing a quiet connection, and notices a page that's gone.
    let every = Duration::from_secs(30);
    let mut ping = tokio::time::interval_at(tokio::time::Instant::now() + every, every);
    loop {
        let sent = tokio::select! {
            event = events.recv() => match event {
                Ok(text) => socket.send(Message::Text(text.into())).await,
                // Too far behind: the page reloads everything.
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    socket.send(Message::Text(r#"{"type":"changed"}"#.into())).await
                }
                Err(broadcast::error::RecvError::Closed) => break,
            },
            _ = ping.tick() => socket.send(Message::Ping(Default::default())).await,
            received = socket.recv() => match received {
                Some(Ok(_)) => Ok(()),
                _ => break,
            },
        };
        if sent.is_err() {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_who_has_charmed_open() {
        let hub = Hub::default();
        let member = Uuid::new_v4();
        assert!(!hub.is_open(member));
        let page = hub.subscribe(member);
        assert!(hub.is_open(member));
        drop(page);
        assert!(!hub.is_open(member), "closed");
    }
}
