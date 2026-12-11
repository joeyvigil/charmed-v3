use std::{
    collections::HashMap,
    convert::Infallible,
    net::{IpAddr, SocketAddr},
    sync::Mutex,
    time::{Duration, Instant},
};

use axum::{
    extract::{ConnectInfo, FromRequestParts},
    http::request::Parts,
};

use crate::{
    App,
    error::{Error, Result},
};

/// Counts tries per key in fixed windows. Kept in memory: there is one server, and a restart may forget them.
#[derive(Default)]
pub struct Limits(Mutex<HashMap<String, (u32, Instant)>>);

impl Limits {
    /// The privacy policy promises IP addresses are forgotten within a day. The longest window is a day.
    pub fn forget_expired(&self) {
        let now = Instant::now();
        self.0.lock().unwrap().retain(|_, (_, until)| *until > now);
    }

    pub fn check(&self, key: String, max: u32, window: Duration) -> Result<()> {
        let now = Instant::now();
        let mut map = self.0.lock().unwrap();
        if map.len() > 50_000 {
            map.retain(|_, (_, until)| *until > now);
        }
        let entry = map.entry(key).or_insert((0, now + window));
        if entry.1 <= now {
            *entry = (0, now + window);
        }
        entry.0 += 1;
        if entry.0 > max {
            Err(Error::TooMany)
        } else {
            Ok(())
        }
    }
}

/// The visitor's address. Anyone can send X-Forwarded-For, so only the part our own proxy added counts: the last.
pub struct ClientIp(pub IpAddr);

impl FromRequestParts<App> for ClientIp {
    type Rejection = Infallible;

    async fn from_request_parts(
        parts: &mut Parts,
        app: &App,
    ) -> std::result::Result<Self, Infallible> {
        let forwarded = app
            .config
            .trust_proxy
            .then(|| parts.headers.get_all("x-forwarded-for").iter().next_back())
            .flatten()
            .and_then(|v| v.to_str().ok()?.rsplit(',').next()?.trim().parse().ok());
        let direct = parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map(|c| c.0.ip());
        Ok(ClientIp(
            forwarded.or(direct).unwrap_or(IpAddr::from([0, 0, 0, 0])),
        ))
    }
}

impl std::fmt::Display for ClientIp {
    /// One home usually has a whole IPv6 /64, so that counts as one visitor.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.0.to_canonical() {
            IpAddr::V4(ip) => write!(f, "{ip}"),
            IpAddr::V6(ip) => write!(f, "{:x?}", &ip.segments()[..4]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forgets_what_has_expired() {
        let limits = Limits::default();
        limits.check("short".into(), 5, Duration::ZERO).unwrap();
        limits
            .check("long".into(), 5, Duration::from_secs(60))
            .unwrap();
        limits.forget_expired();
        let kept: Vec<String> = limits.0.lock().unwrap().keys().cloned().collect();
        assert_eq!(kept, vec!["long".to_string()]);
    }
}
