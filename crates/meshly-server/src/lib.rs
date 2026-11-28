//! The Meshly local runtime.
//!
//! One process per machine. It stores pages and actions in SQLite, exposes an
//! HTTP API for agents (CLI, MCP, SDKs) and paired displays, pushes live
//! updates to displays over WebSocket, and serves the display UI.

mod api;
mod assets;
mod auth;
mod error;
mod files;
pub mod net;
mod state;
pub mod wake;
mod ws;

use std::net::SocketAddr;
use std::sync::Arc;

use anyhow::{Context, Result};
use axum::extract::DefaultBodyLimit;
use axum::Router;
use meshly_core::{Network, Paths, Store, Tls};

pub use state::AppState;

/// Options for [`run`].
#[derive(Debug, Clone)]
pub struct ServeOptions {
    pub paths: Paths,
    pub port: u16,
    pub network: Network,
    /// Also serve HTTPS on `https_port` with this certificate.
    pub tls: Option<Tls>,
    pub https_port: u16,
}

/// JSON bodies (page HTML is capped at 2 MiB; leave room for the envelope).
const JSON_BODY_LIMIT: usize = 4 * 1024 * 1024;

/// Build the HTTP router for a given state.
pub fn router(state: Arc<AppState>) -> Router {
    api::routes()
        .merge(ws::routes())
        .layer(DefaultBodyLimit::max(JSON_BODY_LIMIT))
        .merge(files::routes())
        .fallback(assets::serve)
        .with_state(state)
}

/// Run the runtime until `POST /api/shutdown` or Ctrl-C.
pub async fn run(opts: ServeOptions) -> Result<()> {
    opts.paths.ensure()?;
    let admin_token = opts.paths.admin_token_or_create()?;
    let store = Store::open(&opts.paths.db()).context("opening database")?;

    let binds = net::bind_addresses(&opts.network, opts.port)?;
    let mut urls = net::public_urls(&opts.network, &binds, opts.port);

    let tls = match &opts.tls {
        Some(tls) => Some(load_tls(tls).await?),
        None => None,
    };
    if let Some(t) = &opts.tls {
        let https = net::https_urls(t.host.as_deref(), &binds, opts.https_port);
        urls.splice(0..0, https);
    }
    let mut seen = std::collections::HashSet::new();
    urls.retain(|u| seen.insert(u.clone()));

    let state = Arc::new(
        AppState::new(store, &admin_token, urls.clone(), opts.network.label())
            .with_paths(opts.paths.clone())
            .with_https(tls.is_some()),
    );
    let app = router(state.clone());

    let mut servers = Vec::new();
    for addr in &binds {
        let listener = tokio::net::TcpListener::bind(addr)
            .await
            .with_context(|| format!("binding {addr} (is another Meshly already running?)"))?;
        tracing::info!("listening on http://{addr}");
        let app = app.clone();
        let state = state.clone();
        servers.push(tokio::spawn(async move {
            axum::serve(
                listener,
                app.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .with_graceful_shutdown(async move { state.shutdown.notified().await })
            .await
        }));
    }

    if let Some(config) = tls {
        for addr in &binds {
            let addr = SocketAddr::new(addr.ip(), opts.https_port);
            let handle = axum_server::Handle::new();
            let shutdown_handle = handle.clone();
            let state_for_shutdown = state.clone();
            tokio::spawn(async move {
                state_for_shutdown.shutdown.notified().await;
                shutdown_handle.graceful_shutdown(Some(std::time::Duration::from_secs(2)));
            });
            tracing::info!("listening on https://{addr}");
            let app = app.clone();
            let config = config.clone();
            servers.push(tokio::spawn(async move {
                axum_server::bind_rustls(addr, config)
                    .handle(handle)
                    .serve(app.into_make_service_with_connect_info::<SocketAddr>())
                    .await
            }));
        }
    }

    for url in &urls {
        tracing::info!("display UI: {url}");
    }

    let shutdown_state = state.clone();
    tokio::spawn(async move {
        let _ = tokio::signal::ctrl_c().await;
        shutdown_state.shutdown.notify_waiters();
    });

    for s in servers {
        s.await??;
    }
    tracing::info!("stopped");
    Ok(())
}

async fn load_tls(tls: &Tls) -> Result<axum_server::tls_rustls::RustlsConfig> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    if tls.source == "tailscale" {
        if let Some(host) = &tls.host {
            // Renew if needed; keep the existing certificate on failure.
            if let Err(e) = net::tailscale_cert(host, &tls.cert, &tls.key) {
                tracing::warn!("could not refresh the Tailscale certificate: {e:#}");
            }
        }
    }
    axum_server::tls_rustls::RustlsConfig::from_pem_file(&tls.cert, &tls.key)
        .await
        .with_context(|| {
            format!(
                "loading TLS certificate {} / key {}",
                tls.cert.display(),
                tls.key.display()
            )
        })
}
