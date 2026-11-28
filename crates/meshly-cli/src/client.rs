//! Blocking HTTP client for the local runtime, used by the CLI, the MCP
//! server and agent hooks.

use std::process::{Command, Stdio};
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use meshly_core::Paths;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;

pub struct Client {
    base: String,
    token: String,
    agent: ureq::Agent,
}

impl Client {
    /// Connect to the runtime on this machine. With `autostart`, start it in
    /// the background when it is not running.
    pub fn connect(autostart: bool) -> Result<Client> {
        Self::connect_with_timeout(autostart, Duration::from_secs(330))
    }

    pub fn connect_with_timeout(autostart: bool, timeout: Duration) -> Result<Client> {
        let paths = Paths::resolve()?;
        let config = paths.load_config()?;
        let base = std::env::var("MESHLY_URL")
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("http://127.0.0.1:{}", config.port))
            .trim_end_matches('/')
            .to_string();
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(2))
            .timeout(timeout)
            .build();

        let healthy = |agent: &ureq::Agent| agent.get(&format!("{base}/api/health")).call().is_ok();
        if !healthy(&agent) {
            if !autostart || std::env::var("MESHLY_URL").is_ok() {
                bail!("the Meshly runtime is not running at {base}; start it with `meshly serve`");
            }
            spawn_background(&paths)?;
            let mut ok = false;
            for _ in 0..60 {
                std::thread::sleep(Duration::from_millis(100));
                if healthy(&agent) {
                    ok = true;
                    break;
                }
            }
            if !ok {
                bail!(
                    "started the Meshly runtime but it did not answer; see {}",
                    paths.log().display()
                );
            }
        }

        let token = match std::env::var("MESHLY_TOKEN").ok().filter(|s| !s.is_empty()) {
            Some(t) => t,
            None => paths
                .read_admin_token()?
                .ok_or_else(|| anyhow!("no admin token at {}", paths.admin_token().display()))?,
        };
        Ok(Client { base, token, agent })
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.base, path)
    }

    fn handle<T: DeserializeOwned>(res: Result<ureq::Response, ureq::Error>) -> Result<T> {
        match res {
            Ok(r) => Ok(r.into_json()?),
            Err(ureq::Error::Status(code, r)) => {
                let body: Value = r.into_json().unwrap_or(Value::Null);
                let msg = body
                    .get("error")
                    .and_then(Value::as_str)
                    .unwrap_or("request failed");
                bail!("{msg} (HTTP {code})")
            }
            Err(e) => Err(anyhow!(e).context("talking to the Meshly runtime")),
        }
    }

    fn auth(&self, req: ureq::Request) -> ureq::Request {
        req.set("Authorization", &format!("Bearer {}", self.token))
    }

    pub fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        Self::handle(self.auth(self.agent.get(&self.url(path))).call())
    }

    pub fn post<T: DeserializeOwned>(&self, path: &str, body: &impl Serialize) -> Result<T> {
        Self::handle(self.auth(self.agent.post(&self.url(path))).send_json(body))
    }

    pub fn patch<T: DeserializeOwned>(&self, path: &str, body: &impl Serialize) -> Result<T> {
        Self::handle(
            self.auth(self.agent.request("PATCH", &self.url(path)))
                .send_json(body),
        )
    }

    pub fn delete<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        Self::handle(self.auth(self.agent.delete(&self.url(path))).call())
    }

    /// Upload raw bytes (multipart-free; name and type travel in the query).
    pub fn upload<T: DeserializeOwned>(&self, path: &str, bytes: &[u8]) -> Result<T> {
        Self::handle(
            self.auth(self.agent.post(&self.url(path)))
                .set("Content-Type", "application/octet-stream")
                .send_bytes(bytes),
        )
    }

    /// Download raw bytes from a path on the runtime.
    pub fn download(&self, path: &str) -> Result<Vec<u8>> {
        match self.auth(self.agent.get(&self.url(path))).call() {
            Ok(r) => {
                let mut buf = Vec::new();
                std::io::Read::read_to_end(&mut r.into_reader(), &mut buf)?;
                Ok(buf)
            }
            Err(ureq::Error::Status(code, _)) => bail!("download failed (HTTP {code})"),
            Err(e) => Err(anyhow!(e).context("talking to the Meshly runtime")),
        }
    }
}

/// Encode a query-string value.
pub fn enc(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Start `meshly serve` detached from this process.
fn spawn_background(paths: &Paths) -> Result<()> {
    paths.ensure()?;
    let exe = std::env::current_exe().context("locating the meshly executable")?;
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(paths.log())?;
    let mut cmd = Command::new(exe);
    cmd.arg("serve")
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Our own stdio may be pipes owned by whoever called us (an agent's
        // shell tool, a script). Windows children inherit every inheritable
        // handle, which would keep those pipes open for the life of the
        // runtime and hang the caller. Make ours non-inheritable first.
        no_inherit_stdio();
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    cmd.spawn().context("starting the Meshly runtime")?;
    Ok(())
}

#[cfg(windows)]
fn no_inherit_stdio() {
    use std::ffi::c_void;
    extern "system" {
        fn GetStdHandle(n: u32) -> *mut c_void;
        fn SetHandleInformation(h: *mut c_void, mask: u32, flags: u32) -> i32;
    }
    const HANDLE_FLAG_INHERIT: u32 = 1;
    for n in [-10i32, -11, -12] {
        // SAFETY: plain Win32 calls on this process's own standard handles.
        unsafe {
            let h = GetStdHandle(n as u32);
            if !h.is_null() && h as isize != -1 {
                SetHandleInformation(h, HANDLE_FLAG_INHERIT, 0);
            }
        }
    }
}
