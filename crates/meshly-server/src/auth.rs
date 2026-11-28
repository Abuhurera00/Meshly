//! Request authentication.
//!
//! Two kinds of caller exist:
//! - **Admin**: the CLI, MCP server and SDKs on this machine, holding the token
//!   stored in `~/.meshly/admin.token`.
//! - **Display**: a paired screen, holding the token it received at pairing.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;

use axum::extract::{ConnectInfo, FromRequestParts};
use axum::http::request::Parts;
use meshly_core::ids;
use meshly_protocol::Display;

use crate::error::ApiErr;
use crate::state::AppState;

#[derive(Debug, Clone)]
pub enum Principal {
    Admin,
    Display(Display),
}

impl Principal {
    pub fn require_admin(&self) -> Result<(), ApiErr> {
        match self {
            Principal::Admin => Ok(()),
            Principal::Display(_) => Err(ApiErr::forbidden()),
        }
    }

    pub fn display_id(&self) -> Option<&str> {
        match self {
            Principal::Admin => None,
            Principal::Display(d) => Some(&d.id),
        }
    }
}

fn token_from(parts: &Parts) -> Option<String> {
    if let Some(h) = parts.headers.get(axum::http::header::AUTHORIZATION) {
        if let Ok(s) = h.to_str() {
            if let Some(t) = s.strip_prefix("Bearer ") {
                return Some(t.trim().to_string());
            }
        }
    }
    // WebSocket clients in browsers cannot set headers.
    parts.uri.query().and_then(|q| {
        q.split('&').find_map(|kv| {
            kv.strip_prefix("token=")
                .map(|v| v.replace("%5F", "_").replace("%5f", "_"))
        })
    })
}

impl FromRequestParts<Arc<AppState>> for Principal {
    type Rejection = ApiErr;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<AppState>,
    ) -> Result<Self, Self::Rejection> {
        let token = token_from(parts).ok_or_else(ApiErr::unauthorized)?;
        if state.is_admin_token(&token) {
            return Ok(Principal::Admin);
        }
        match state
            .store
            .display_by_token_hash(&ids::hash_token(&token))?
        {
            Some(d) => Ok(Principal::Display(d)),
            None => Err(ApiErr::unauthorized()),
        }
    }
}

/// Admin-only extractor.
pub struct Admin;

impl FromRequestParts<Arc<AppState>> for Admin {
    type Rejection = ApiErr;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<AppState>,
    ) -> Result<Self, Self::Rejection> {
        Principal::from_request_parts(parts, state)
            .await?
            .require_admin()?;
        Ok(Admin)
    }
}

/// Remote address of the caller (unspecified when unknown, e.g. in tests).
pub struct ClientIp(pub IpAddr);

impl<S: Send + Sync> FromRequestParts<S> for ClientIp {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        Ok(ClientIp(
            parts
                .extensions
                .get::<ConnectInfo<SocketAddr>>()
                .map(|c| c.0.ip())
                .unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED)),
        ))
    }
}
