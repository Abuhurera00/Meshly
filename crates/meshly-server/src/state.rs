use std::collections::{HashMap, HashSet};
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::Mutex;

use meshly_core::{ids, now_ms, Paths, Store};
use meshly_protocol::{Display, ServerEvent};
use tokio::sync::{broadcast, Notify};

/// Pairing codes live this long.
pub const PAIR_CODE_TTL_MS: i64 = 10 * 60 * 1000;
/// Wrong pairing attempts allowed per address per minute.
pub const PAIR_FAILURES_PER_MINUTE: u32 = 10;

pub struct AppState {
    pub store: Store,
    admin_hash: String,
    pub events: broadcast::Sender<ServerEvent>,
    /// Woken whenever a new action is recorded (long-poll waiters).
    pub action_notify: Notify,
    pub shutdown: Notify,
    pair_codes: Mutex<HashMap<String, i64>>,
    pair_failures: Mutex<HashMap<IpAddr, (i64, u32)>>,
    online: Mutex<HashMap<String, usize>>,
    pub urls: Vec<String>,
    pub network: String,
    /// Where files, config and logs live. `None` in some tests.
    pub paths: Option<Paths>,
    pub https: bool,
    waking: Mutex<HashSet<String>>,
}

impl AppState {
    pub fn new(store: Store, admin_token: &str, urls: Vec<String>, network: String) -> Self {
        let (events, _) = broadcast::channel(256);
        AppState {
            store,
            admin_hash: ids::hash_token(admin_token),
            events,
            action_notify: Notify::new(),
            shutdown: Notify::new(),
            pair_codes: Mutex::new(HashMap::new()),
            pair_failures: Mutex::new(HashMap::new()),
            online: Mutex::new(HashMap::new()),
            urls,
            network,
            paths: None,
            https: false,
            waking: Mutex::new(HashSet::new()),
        }
    }

    pub fn with_paths(mut self, paths: Paths) -> Self {
        self.paths = Some(paths);
        self
    }

    pub fn with_https(mut self, https: bool) -> Self {
        self.https = https;
        self
    }

    pub fn files_dir(&self) -> PathBuf {
        match &self.paths {
            Some(p) => p.files_dir(),
            None => std::env::temp_dir().join("meshly-files"),
        }
    }

    pub fn autowake_enabled(&self) -> bool {
        self.paths
            .as_ref()
            .and_then(|p| p.load_config().ok())
            .map(|c| c.autowake.enabled)
            .unwrap_or(false)
    }

    /// Mark a session as being woken. False if a wake is already running.
    pub fn begin_wake(&self, session: &str) -> bool {
        self.waking.lock().unwrap().insert(session.to_string())
    }

    pub fn end_wake(&self, session: &str) {
        self.waking.lock().unwrap().remove(session);
    }

    pub fn primary_url(&self) -> String {
        self.urls
            .first()
            .cloned()
            .unwrap_or_else(|| format!("http://localhost:{}", meshly_protocol::DEFAULT_PORT))
    }

    pub fn is_admin_token(&self, token: &str) -> bool {
        ids::constant_time_eq(&ids::hash_token(token), &self.admin_hash)
    }

    pub fn emit(&self, event: ServerEvent) {
        // No receivers simply means no display is connected.
        let _ = self.events.send(event);
    }

    // -------------------------------------------------------------- pairing

    pub fn new_pair_code(&self) -> (String, i64) {
        let mut codes = self.pair_codes.lock().unwrap();
        let now = now_ms();
        codes.retain(|_, exp| *exp > now);
        let code = loop {
            let c = ids::new_pair_code();
            if !codes.contains_key(&c) {
                break c;
            }
        };
        let exp = now + PAIR_CODE_TTL_MS;
        codes.insert(code.clone(), exp);
        (code, exp)
    }

    /// True when the address has exceeded the failure budget.
    pub fn pair_rate_limited(&self, ip: IpAddr) -> bool {
        let failures = self.pair_failures.lock().unwrap();
        match failures.get(&ip) {
            Some((start, n)) => now_ms() - start < 60_000 && *n >= PAIR_FAILURES_PER_MINUTE,
            None => false,
        }
    }

    /// Consume a code. Records a failure for `ip` on mismatch.
    pub fn redeem_pair_code(&self, code: &str, ip: IpAddr) -> bool {
        let now = now_ms();
        let ok = {
            let mut codes = self.pair_codes.lock().unwrap();
            match codes.remove(code) {
                Some(exp) => exp > now,
                None => false,
            }
        };
        if !ok {
            let mut failures = self.pair_failures.lock().unwrap();
            let entry = failures.entry(ip).or_insert((now, 0));
            if now - entry.0 >= 60_000 {
                *entry = (now, 0);
            }
            entry.1 += 1;
        }
        ok
    }

    // ------------------------------------------------------------- presence

    pub fn display_connected(&self, id: &str) {
        *self
            .online
            .lock()
            .unwrap()
            .entry(id.to_string())
            .or_insert(0) += 1;
    }

    pub fn display_disconnected(&self, id: &str) {
        let mut online = self.online.lock().unwrap();
        if let Some(n) = online.get_mut(id) {
            *n = n.saturating_sub(1);
            if *n == 0 {
                online.remove(id);
            }
        }
    }

    pub fn with_presence(&self, mut d: Display) -> Display {
        d.online = self.online.lock().unwrap().contains_key(&d.id);
        d
    }
}
