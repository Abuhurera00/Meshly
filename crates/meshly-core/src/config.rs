//! On-disk locations and runtime configuration.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::ids;

/// Which interfaces the runtime listens on.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "mode", content = "address")]
pub enum Network {
    /// Loopback only (default). Nothing leaves this machine.
    #[default]
    Local,
    /// Every interface; reachable from the local network.
    Lan,
    /// The machine's Tailscale address only.
    Tailscale,
    /// A specific address chosen by the user.
    Custom(String),
}

impl Network {
    pub fn parse(s: &str) -> Self {
        match s {
            "local" | "localhost" | "loopback" => Network::Local,
            "lan" | "on" => Network::Lan,
            "tailscale" | "tailnet" => Network::Tailscale,
            other => Network::Custom(other.to_string()),
        }
    }

    pub fn label(&self) -> String {
        match self {
            Network::Local => "local".into(),
            Network::Lan => "lan".into(),
            Network::Tailscale => "tailscale".into(),
            Network::Custom(a) => format!("custom:{a}"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default)]
    pub network: Network,
    /// HTTPS listener settings. `None` = HTTP only.
    #[serde(default)]
    pub tls: Option<Tls>,
    #[serde(default)]
    pub autowake: AutoWake,
}

fn default_port() -> u16 {
    meshly_protocol::DEFAULT_PORT
}

impl Default for Config {
    fn default() -> Self {
        Config {
            port: default_port(),
            network: Network::Local,
            tls: None,
            autowake: AutoWake::default(),
        }
    }
}

impl Config {
    /// HTTPS port: the configured one, or `port + 1`.
    pub fn https_port(&self) -> u16 {
        self.tls
            .as_ref()
            .and_then(|t| t.port)
            .unwrap_or(self.port.saturating_add(1))
    }
}

/// Certificate for the HTTPS listener.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Tls {
    pub cert: PathBuf,
    pub key: PathBuf,
    /// Host name the certificate is for (used to build URLs).
    #[serde(default)]
    pub host: Option<String>,
    /// `"tailscale"` (renewed with `tailscale cert`) or `"custom"`.
    #[serde(default = "default_tls_source")]
    pub source: String,
    #[serde(default)]
    pub port: Option<u16>,
}

fn default_tls_source() -> String {
    "custom".into()
}

/// Resume a closed agent session when the person acts on its page.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AutoWake {
    #[serde(default)]
    pub enabled: bool,
    /// Seconds to wait for a live agent to pick the action up first.
    #[serde(default = "default_wake_delay")]
    pub delay_secs: u64,
    /// Claude Code `--permission-mode` for resumed sessions
    /// (`default`, `acceptEdits`, `bypassPermissions`, `plan`).
    #[serde(default)]
    pub permission_mode: Option<String>,
}

fn default_wake_delay() -> u64 {
    20
}

impl Default for AutoWake {
    fn default() -> Self {
        AutoWake {
            enabled: false,
            delay_secs: default_wake_delay(),
            permission_mode: None,
        }
    }
}

/// Filesystem layout under the Meshly home directory (`~/.meshly` by default,
/// overridable with `MESHLY_HOME`).
#[derive(Debug, Clone)]
pub struct Paths {
    pub home: PathBuf,
}

impl Paths {
    pub fn resolve() -> Result<Self> {
        let home = match std::env::var_os("MESHLY_HOME") {
            Some(h) if !h.is_empty() => PathBuf::from(h),
            _ => dirs::home_dir()
                .context("could not find the home directory; set MESHLY_HOME")?
                .join(".meshly"),
        };
        Ok(Paths { home })
    }

    pub fn at(home: impl Into<PathBuf>) -> Self {
        Paths { home: home.into() }
    }

    pub fn ensure(&self) -> Result<()> {
        fs::create_dir_all(&self.home).with_context(|| format!("creating {}", self.home.display()))
    }

    pub fn db(&self) -> PathBuf {
        self.home.join("meshly.db")
    }
    pub fn config(&self) -> PathBuf {
        self.home.join("config.json")
    }
    pub fn admin_token(&self) -> PathBuf {
        self.home.join("admin.token")
    }
    pub fn log(&self) -> PathBuf {
        self.home.join("server.log")
    }
    pub fn wake_log(&self) -> PathBuf {
        self.home.join("wake.log")
    }
    pub fn files_dir(&self) -> PathBuf {
        self.home.join("files")
    }
    pub fn tls_dir(&self) -> PathBuf {
        self.home.join("tls")
    }

    pub fn load_config(&self) -> Result<Config> {
        let path = self.config();
        if !path.exists() {
            return Ok(Config::default());
        }
        let raw = fs::read_to_string(&path)?;
        serde_json::from_str(&raw).with_context(|| format!("parsing {}", path.display()))
    }

    pub fn save_config(&self, config: &Config) -> Result<()> {
        self.ensure()?;
        fs::write(self.config(), serde_json::to_string_pretty(config)?)?;
        Ok(())
    }

    /// Read the admin token, creating one on first use. The admin token is
    /// what the CLI, MCP server and SDKs on this machine use to talk to the
    /// runtime. It never leaves the machine.
    pub fn admin_token_or_create(&self) -> Result<String> {
        if let Some(t) = self.read_admin_token()? {
            return Ok(t);
        }
        self.ensure()?;
        let token = ids::new_token("mshadm");
        write_private(&self.admin_token(), &token)?;
        Ok(token)
    }

    pub fn read_admin_token(&self) -> Result<Option<String>> {
        let path = self.admin_token();
        if !path.exists() {
            return Ok(None);
        }
        let t = fs::read_to_string(&path)?.trim().to_string();
        Ok(if t.is_empty() { None } else { Some(t) })
    }
}

fn write_private(path: &Path, contents: &str) -> Result<()> {
    fs::write(path, contents)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}
