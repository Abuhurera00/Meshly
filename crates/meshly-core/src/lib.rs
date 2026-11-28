//! Storage, identity and configuration shared by the Meshly runtime and CLI.

pub mod config;
pub mod ids;
pub mod store;

pub use config::{AutoWake, Config, Network, Paths, Tls};
pub use store::{ActionFilter, Store, StoreError};

/// Current UNIX time in milliseconds.
pub fn now_ms() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
