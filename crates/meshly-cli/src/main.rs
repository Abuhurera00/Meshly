//! `meshly` — give any AI agent a live, interactive interface on your screens.

mod client;
mod hook;
mod integrate;
mod mcp;

use std::io::Read;
use std::path::PathBuf;

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use meshly_core::{AutoWake, Network, Paths, Tls};
use meshly_protocol::*;
use serde_json::{json, Value};

use client::{enc, Client};

pub const SKILL: &str = include_str!("../../../skills/meshly/SKILL.md");
pub const DEMO_HTML: &str = include_str!("../assets/demo.html");

#[derive(Parser)]
#[command(
    name = "meshly",
    version,
    about = "Give any AI agent a live, interactive interface on your screens.",
    long_about = "Meshly lets an AI agent put a live, interactive page on a screen you own. \
Whatever you do on that page goes back to the agent.\n\n\
Most commands talk to the local runtime and start it in the background when needed."
)]
struct Cli {
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Run the runtime in the foreground.
    Serve {
        /// Port to listen on (saved for next time).
        #[arg(long)]
        port: Option<u16>,
        /// Who can reach this runtime: local, lan, tailscale or an IP address (saved).
        #[arg(long)]
        network: Option<String>,
    },
    /// Stop the background runtime.
    Stop,
    /// Show runtime status as JSON.
    Status,
    /// Pair a new screen: prints a link, a QR code and a one-time code.
    Pair {
        /// Do not open the link in this machine's browser.
        #[arg(long)]
        no_open: bool,
    },
    /// Open the display UI in this machine's browser (pairing it if needed).
    Open,
    /// Choose who can reach the runtime: local | lan | tailscale | <ip>. Restarts it.
    Network { mode: String },
    /// Create a page. HTML comes from --html, --file, or stdin.
    Create {
        #[arg(long, short)]
        title: String,
        #[arg(long, conflicts_with = "file")]
        html: Option<String>,
        /// Path to an HTML file, or `-` for stdin.
        #[arg(long, short)]
        file: Option<PathBuf>,
        /// Initial state as JSON.
        #[arg(long)]
        state: Option<String>,
        /// Show on screens: `all`, or a display name or id.
        #[arg(long)]
        show: Option<String>,
        /// Agent session that owns the page (env: MESHLY_OWNER).
        #[arg(long, env = "MESHLY_OWNER")]
        owner: Option<String>,
    },
    /// Update a page's title, HTML or state.
    Update {
        id: String,
        #[arg(long, short)]
        title: Option<String>,
        #[arg(long, conflicts_with = "file")]
        html: Option<String>,
        #[arg(long, short)]
        file: Option<PathBuf>,
        /// Replace the state with this JSON.
        #[arg(long, conflicts_with = "patch")]
        state: Option<String>,
        /// Merge this JSON into the state (RFC 7386). Pushed live, no reload.
        #[arg(long)]
        patch: Option<String>,
        #[arg(long)]
        show: Option<String>,
    },
    /// Print a page as JSON.
    Get { id: String },
    /// List pages.
    List,
    /// Delete a page.
    Delete { id: String },
    /// Say a line on a page (shown in the page bar).
    Say { id: String, text: Vec<String> },
    /// Bring a page to the front of screens.
    Show {
        id: String,
        /// Display name or id. Default: every screen.
        #[arg(long)]
        on: Option<String>,
    },
    /// Show a notification on screens.
    Notify {
        text: Vec<String>,
        #[arg(long)]
        page: Option<String>,
        #[arg(long)]
        on: Option<String>,
    },
    /// Wait for the person to act, then print and acknowledge the actions.
    Wait {
        /// Only this page.
        #[arg(long)]
        page: Option<String>,
        /// Seconds to wait (max 300).
        #[arg(long, default_value_t = 120)]
        timeout: u64,
        /// Do not acknowledge; leave the actions pending.
        #[arg(long)]
        peek: bool,
        /// Print readable text instead of JSON.
        #[arg(long)]
        text: bool,
    },
    /// List actions (pending by default) without waiting.
    Actions {
        #[arg(long)]
        page: Option<String>,
        /// Include acknowledged actions.
        #[arg(long)]
        all: bool,
        /// Only actions after this cursor (`seq`).
        #[arg(long)]
        after: Option<i64>,
    },
    /// Acknowledge actions by id.
    Ack { ids: Vec<String> },
    /// List paired screens.
    Displays,
    /// Unpair a screen.
    Unpair { id: String },
    /// Create a demo page showing what pages can do.
    Demo,
    /// Print the agent skill (how an agent should use Meshly).
    Skill,
    /// Run the MCP server on stdio.
    Mcp,
    /// Serve HTTPS too: `on` (Tailscale certificate, or --cert/--key) or `off`.
    /// Phones need HTTPS for camera, microphone and some sensors.
    Https {
        /// on | off
        mode: String,
        /// PEM certificate (e.g. from mkcert). Default: obtain one with `tailscale cert`.
        #[arg(long, requires = "key")]
        cert: Option<PathBuf>,
        /// PEM private key.
        #[arg(long, requires = "cert")]
        key: Option<PathBuf>,
        /// Host name the certificate is for.
        #[arg(long)]
        host: Option<String>,
        /// HTTPS port (default: HTTP port + 1).
        #[arg(long)]
        port: Option<u16>,
    },
    /// Resume a closed agent session when the person acts on its page: on | off | status.
    Autowake {
        /// on | off | status
        mode: String,
        /// Seconds to wait for a live agent first.
        #[arg(long)]
        delay: Option<u64>,
        /// Claude Code permission mode for resumed runs (default, acceptEdits, bypassPermissions, plan).
        #[arg(long)]
        permission_mode: Option<String>,
    },
    /// Add a file (image, CSS, data...) to a page; prints its URL for use in the HTML.
    Asset { page: String, file: PathBuf },
    /// List files (uploads from screens and assets).
    Files {
        #[arg(long)]
        page: Option<String>,
    },
    /// Save an uploaded file to disk.
    Save {
        /// File id (`fl_...`) from an action payload or `meshly files`.
        id: String,
        /// Destination path or directory (default: current directory).
        path: Option<PathBuf>,
    },
    /// Agent hook entry points (used by add-ons, not by people).
    Hook {
        /// Agent: claude-code
        agent: String,
    },
    /// Print setup steps for an agent: claude-code, codex, opencode, cursor, gemini, generic.
    Integrate { agent: String },
}

fn main() {
    let cli = Cli::parse();
    if let Err(e) = run(cli) {
        eprintln!("meshly: {e:#}");
        std::process::exit(1);
    }
}

fn print_json(v: &impl serde::Serialize) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(v)?);
    Ok(())
}

fn read_html(html: Option<String>, file: Option<PathBuf>) -> Result<Option<String>> {
    if let Some(h) = html {
        return Ok(Some(h));
    }
    match file {
        Some(p) if p.as_os_str() == "-" => {
            let mut s = String::new();
            std::io::stdin().read_to_string(&mut s)?;
            Ok(Some(s))
        }
        Some(p) => Ok(Some(
            std::fs::read_to_string(&p).with_context(|| format!("reading {}", p.display()))?,
        )),
        None => Ok(None),
    }
}

fn parse_json(label: &str, s: Option<String>) -> Result<Option<Value>> {
    s.map(|s| serde_json::from_str(&s).with_context(|| format!("--{label} is not valid JSON")))
        .transpose()
}

fn run(cli: Cli) -> Result<()> {
    match cli.command {
        Cmd::Serve { port, network } => serve(port, network),
        Cmd::Stop => {
            match Client::connect(false) {
                Ok(c) => {
                    let _: Value = c.post("/api/shutdown", &json!({}))?;
                    println!("Meshly runtime stopped.");
                }
                Err(_) => println!("Meshly runtime is not running."),
            }
            Ok(())
        }
        Cmd::Status => {
            let c = Client::connect(true)?;
            print_json(&c.get::<Status>("/api/status")?)
        }
        Cmd::Pair { no_open } => pair(!no_open),
        Cmd::Open => pair(true),
        Cmd::Network { mode } => set_network(&mode),
        Cmd::Create {
            title,
            html,
            file,
            state,
            show,
            owner,
        } => {
            let c = Client::connect(true)?;
            let html = read_html(html, file)?.unwrap_or_default();
            let page: Page = c.post(
                "/api/pages",
                &CreatePage {
                    title,
                    html,
                    state: parse_json("state", state)?,
                    owner,
                    show,
                },
            )?;
            print_json(
                &json!({ "id": page.id, "version": page.version, "url": format!("{}/#/p/{}", c.base(), page.id) }),
            )
        }
        Cmd::Update {
            id,
            title,
            html,
            file,
            state,
            patch,
            show,
        } => {
            let c = Client::connect(true)?;
            let page: Page = c.patch(
                &format!("/api/pages/{}", enc(&id)),
                &UpdatePage {
                    title,
                    html: read_html(html, file)?,
                    state: parse_json("state", state)?,
                    patch: parse_json("patch", patch)?,
                    show,
                },
            )?;
            print_json(&json!({ "id": page.id, "version": page.version, "state": page.state }))
        }
        Cmd::Get { id } => {
            let c = Client::connect(true)?;
            print_json(&c.get::<Page>(&format!("/api/pages/{}", enc(&id)))?)
        }
        Cmd::List => {
            let c = Client::connect(true)?;
            print_json(&c.get::<Vec<PageSummary>>("/api/pages")?)
        }
        Cmd::Delete { id } => {
            let c = Client::connect(true)?;
            print_json(&c.delete::<Value>(&format!("/api/pages/{}", enc(&id)))?)
        }
        Cmd::Say { id, text } => {
            let c = Client::connect(true)?;
            let say: Say = c.post(
                &format!("/api/pages/{}/says", enc(&id)),
                &SayRequest {
                    text: text.join(" "),
                },
            )?;
            print_json(&say)
        }
        Cmd::Show { id, on } => {
            let c = Client::connect(true)?;
            print_json(&c.post::<Value>(
                &format!("/api/pages/{}/show", enc(&id)),
                &ShowRequest { on },
            )?)
        }
        Cmd::Notify { text, page, on } => {
            let c = Client::connect(true)?;
            print_json(&c.post::<Value>(
                "/api/notify",
                &NotifyRequest {
                    text: text.join(" "),
                    page_id: page,
                    on,
                },
            )?)
        }
        Cmd::Wait {
            page,
            timeout,
            peek,
            text,
        } => {
            let c = Client::connect(true)?;
            let mut q = format!("/api/actions?wait={}&take={}", timeout.min(300), !peek);
            if let Some(p) = page {
                q.push_str(&format!("&page={}", enc(&p)));
            }
            let actions: Vec<Action> = c.get(&q)?;
            if text {
                if actions.is_empty() {
                    println!("No actions within {timeout}s.");
                } else {
                    println!("{}", hook::describe_actions(&c, &actions));
                }
                Ok(())
            } else {
                print_json(&actions)
            }
        }
        Cmd::Actions { page, all, after } => {
            let c = Client::connect(true)?;
            let mut q = format!("/api/actions?pending={}", !all);
            if let Some(p) = page {
                q.push_str(&format!("&page={}", enc(&p)));
            }
            if let Some(a) = after {
                q.push_str(&format!("&after={a}"));
            }
            print_json(&c.get::<Vec<Action>>(&q)?)
        }
        Cmd::Ack { ids } => {
            let c = Client::connect(true)?;
            print_json(&c.post::<AckResponse>("/api/actions/ack", &AckRequest { ids })?)
        }
        Cmd::Displays => {
            let c = Client::connect(true)?;
            print_json(&c.get::<Vec<Display>>("/api/displays")?)
        }
        Cmd::Unpair { id } => {
            let c = Client::connect(true)?;
            print_json(&c.delete::<Value>(&format!("/api/displays/{}", enc(&id)))?)
        }
        Cmd::Demo => {
            let c = Client::connect(true)?;
            let page: Page = c.post(
                "/api/pages",
                &CreatePage {
                    title: "Welcome to Meshly".into(),
                    html: DEMO_HTML.into(),
                    state: Some(json!({ "count": 0, "status": "Waiting for you", "items": ["Pair a screen", "Tap a button", "Watch the agent answer"] })),
                    owner: None,
                    show: Some("all".into()),
                },
            )?;
            println!(
                "Demo page {} created and shown on every paired screen.",
                page.id
            );
            println!("Try: meshly wait --text      (then press buttons on the page)");
            println!("     meshly update {} --patch '{{\"count\": 42}}'", page.id);
            Ok(())
        }
        Cmd::Skill => {
            print!("{SKILL}");
            Ok(())
        }
        Cmd::Mcp => mcp::run(),
        Cmd::Hook { agent } => hook::run(&agent),
        Cmd::Https {
            mode,
            cert,
            key,
            host,
            port,
        } => set_https(&mode, cert, key, host, port),
        Cmd::Autowake {
            mode,
            delay,
            permission_mode,
        } => set_autowake(&mode, delay, permission_mode),
        Cmd::Asset { page, file } => {
            let c = Client::connect(true)?;
            let bytes =
                std::fs::read(&file).with_context(|| format!("reading {}", file.display()))?;
            let name = file
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("file")
                .to_string();
            let meta: FileMeta = c.upload(
                &format!("/api/pages/{}/files?name={}", enc(&page), enc(&name)),
                &bytes,
            )?;
            print_json(&meta)
        }
        Cmd::Files { page } => {
            let c = Client::connect(true)?;
            let q = match page {
                Some(p) => format!("/api/files?page={}", enc(&p)),
                None => "/api/files".into(),
            };
            print_json(&c.get::<Vec<FileMeta>>(&q)?)
        }
        Cmd::Save { id, path } => {
            let c = Client::connect(true)?;
            let saved = save_file(&c, &id, path)?;
            print_json(&json!({ "saved": saved }))
        }
        Cmd::Integrate { agent } => integrate::print(&agent),
    }
}

fn serve(port: Option<u16>, network: Option<String>) -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_env("MESHLY_LOG")
                .unwrap_or_else(|_| "info".into()),
        )
        .with_target(false)
        .init();
    let paths = Paths::resolve()?;
    let mut config = paths.load_config()?;
    let mut changed = false;
    if let Some(p) = port {
        config.port = p;
        changed = true;
    }
    if let Some(n) = network {
        config.network = Network::parse(&n);
        changed = true;
    }
    if changed {
        paths.save_config(&config)?;
    }
    if matches!(config.network, Network::Lan) {
        tracing::warn!("network is `lan`: anyone on this network can reach the pairing screen (pages still need a paired token)");
    }
    let rt = tokio::runtime::Runtime::new()?;
    let https_port = config.https_port();
    rt.block_on(meshly_server::run(meshly_server::ServeOptions {
        paths,
        port: config.port,
        network: config.network,
        tls: config.tls,
        https_port,
    }))
}

fn set_network(mode: &str) -> Result<()> {
    let network = Network::parse(mode);
    if let Network::Custom(addr) = &network {
        if addr.parse::<std::net::IpAddr>().is_err() {
            bail!("network must be local, lan, tailscale or an IP address");
        }
    }
    if network == Network::Tailscale {
        meshly_server::net::tailscale_ip()
            .context("could not get this machine's Tailscale address (`tailscale ip -4`)")?;
    }
    let paths = Paths::resolve()?;
    let mut config = paths.load_config()?;
    config.network = network;
    paths.save_config(&config)?;
    if let Ok(c) = Client::connect(false) {
        let _: Value = c.post("/api/shutdown", &json!({}))?;
        std::thread::sleep(std::time::Duration::from_millis(600));
    }
    let c = Client::connect(true)?;
    let status: Status = c.get("/api/status")?;
    println!(
        "Network set to {}. Screens can reach Meshly at:",
        status.network
    );
    for u in status.urls {
        println!("  {u}");
    }
    Ok(())
}

fn pair(open_browser: bool) -> Result<()> {
    let c = Client::connect(true)?;
    let code: PairCode = c.post("/api/pair/code", &json!({}))?;
    let status: Status = c.get("/api/status")?;

    println!("Pair a screen with Meshly\n");
    println!("  Link: {}", code.url);
    println!("  Code: {}  (works once, for 10 minutes)\n", code.code);
    if let Ok(qr) = qrcode::QrCode::new(code.url.as_bytes()) {
        let art = qr
            .render::<qrcode::render::unicode::Dense1x2>()
            .quiet_zone(true)
            .build();
        println!("{art}\n");
    }
    if status.network == "local" {
        println!("Only this machine can reach Meshly right now.");
        println!("To pair a phone or tablet: `meshly network lan` or `meshly network tailscale`.");
    } else {
        println!("Scan the QR code, or open the link, from the screen you want to pair.");
    }
    if open_browser {
        // The local browser pairs against localhost.
        let local = format!("http://localhost:{}/#pair={}", port_of(c.base()), code.code);
        open_url(&local);
    }
    Ok(())
}

fn port_of(base: &str) -> u16 {
    base.rsplit(':')
        .next()
        .and_then(|p| p.trim_end_matches('/').parse().ok())
        .unwrap_or(DEFAULT_PORT)
}

fn open_url(url: &str) {
    #[cfg(windows)]
    let r = std::process::Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", url])
        .spawn();
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let r = std::process::Command::new("xdg-open").arg(url).spawn();
    if r.is_err() {
        eprintln!("Could not open a browser; open {url} yourself.");
    }
}

/// Download a file into `path` (a directory or file name). Returns the path.
pub fn save_file(c: &Client, id: &str, path: Option<PathBuf>) -> Result<String> {
    let meta: FileMeta = c.get(&format!("/api/files/{}", enc(id)))?;
    let bytes = c.download(&meta.url)?;
    let target = match path {
        Some(p) if p.is_dir() => p.join(&meta.name),
        Some(p) => p,
        None => PathBuf::from(&meta.name),
    };
    std::fs::write(&target, bytes).with_context(|| format!("writing {}", target.display()))?;
    Ok(target.display().to_string())
}

fn restart_runtime() -> Result<Status> {
    if let Ok(c) = Client::connect(false) {
        let _: Value = c.post("/api/shutdown", &json!({}))?;
        std::thread::sleep(std::time::Duration::from_millis(800));
    }
    let c = Client::connect(true)?;
    c.get("/api/status")
}

fn set_https(
    mode: &str,
    cert: Option<PathBuf>,
    key: Option<PathBuf>,
    host: Option<String>,
    port: Option<u16>,
) -> Result<()> {
    let paths = Paths::resolve()?;
    let mut config = paths.load_config()?;
    match mode {
        "off" => config.tls = None,
        "on" => {
            config.tls = Some(match (cert, key) {
                (Some(cert), Some(key)) => {
                    for f in [&cert, &key] {
                        if !f.is_file() {
                            bail!("{} does not exist", f.display());
                        }
                    }
                    Tls {
                        cert: std::fs::canonicalize(cert)?,
                        key: std::fs::canonicalize(key)?,
                        host,
                        source: "custom".into(),
                        port,
                    }
                }
                _ => {
                    let host = match host {
                        Some(h) => h,
                        None => meshly_server::net::tailscale_host().context(
                            "could not find this machine's Tailscale name; is Tailscale running with MagicDNS? \
Or pass --cert and --key (for example from mkcert)",
                        )?,
                    };
                    let dir = paths.tls_dir();
                    let cert = dir.join("tailscale.crt");
                    let key = dir.join("tailscale.key");
                    meshly_server::net::tailscale_cert(&host, &cert, &key).context(
                        "`tailscale cert` failed; enable MagicDNS and HTTPS Certificates in the Tailscale admin console",
                    )?;
                    config.network = Network::Tailscale;
                    Tls {
                        cert,
                        key,
                        host: Some(host),
                        source: "tailscale".into(),
                        port,
                    }
                }
            })
        }
        other => bail!("expected `on` or `off`, got {other:?}"),
    }
    paths.save_config(&config)?;
    let status = restart_runtime()?;
    println!(
        "HTTPS is {}. Screens can reach Meshly at:",
        if status.https { "on" } else { "off" }
    );
    for u in status.urls {
        println!("  {u}");
    }
    Ok(())
}

const PERMISSION_MODES: &[&str] = &[
    "default",
    "acceptEdits",
    "bypassPermissions",
    "plan",
    "auto",
    "dontAsk",
];

fn set_autowake(mode: &str, delay: Option<u64>, permission_mode: Option<String>) -> Result<()> {
    let paths = Paths::resolve()?;
    let mut config = paths.load_config()?;
    let mut w: AutoWake = config.autowake.clone();
    match mode {
        "on" => w.enabled = true,
        "off" => w.enabled = false,
        "status" => {}
        other => bail!("expected on, off or status, got {other:?}"),
    }
    if let Some(d) = delay {
        w.delay_secs = d.min(3600);
    }
    if let Some(m) = permission_mode {
        if !PERMISSION_MODES.contains(&m.as_str()) {
            bail!("unknown permission mode {m:?}");
        }
        w.permission_mode = Some(m);
    }
    config.autowake = w.clone();
    paths.save_config(&config)?;
    println!(
        "Auto-wake is {} (delay {}s, permission mode {}).",
        if w.enabled { "on" } else { "off" },
        w.delay_secs,
        w.permission_mode.as_deref().unwrap_or("default")
    );
    if w.enabled {
        println!(
            "When you act on a page owned by a closed Claude Code session, Meshly runs \
`claude --resume <session> -p` in that session's folder. Runs are logged to {}.",
            paths.wake_log().display()
        );
    }
    Ok(())
}
