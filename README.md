<div align="center">

<img src="apps/web/public/favicon.svg" width="72" height="72" alt="Meshly logo">

# Meshly

**Agents. Interfaces. Everywhere.**

Give any AI agent a live, interactive interface on the screens you own.
Your agent writes the page, Meshly shows it on your laptop, phone or tablet,
and every tap, form and message goes back to the agent.

[Quick start](#quick-start) · [How it works](#how-it-works) · [Agents](#connect-your-agent) · [Writing pages](skills/meshly/SKILL.md) · [Protocol](docs/protocol.md) · [Architecture](docs/architecture.md)

</div>

---

```
 ┌──────────────┐  MCP / CLI / SDK   ┌───────────────────┐   WebSocket    ┌──────────────┐
 │  Your agent  │ ─────────────────▶ │  meshly runtime   │ ─────────────▶ │  Your screens │
 │ Claude Code, │                    │  (one Rust binary │                │  laptop, phone│
 │ Codex, Cursor│ ◀───────────────── │   on your machine)│ ◀───────────── │  tablet, TV   │
 └──────────────┘  clicks & messages └───────────────────┘   taps, forms  └──────────────┘
```

Meshly does not ship an AI model and never needs an API key. You bring your own
agent; Meshly is the interactive layer between it and you.

## Why Meshly

- **Bring any agent.** Native MCP server for every MCP client, a CLI for every
  agent that can run a shell command, a TypeScript SDK and a plain HTTP API.
- **Live, not static.** Agents patch page state and every screen updates
  instantly, without reloading or losing what you typed.
- **No-JS interactivity.** `data-action`, `data-bind`, `data-each` and
  `data-show` make an interactive page out of plain HTML.
- **Clicks reach the agent on their own.** The Claude Code plugin delivers taps
  straight into the running conversation; everyone else long-polls with
  `meshly wait` or `meshly_wait_for_actions`.
- **Auto-wake.** Closed the Claude Code session? With `meshly autowake on`, a
  tap resumes it (`claude --resume`) in the right folder with your actions.
- **Files both ways.** Photos and files uploaded on a phone reach the agent;
  agents add images and assets to pages.
- **Local-first and private.** One binary, one SQLite file, no account, no
  cloud. Loopback-only by default; opt in to your LAN or Tailscale.
- **Safe by design.** Pages run in sandboxed, opaque-origin frames. Displays
  pair with one-time codes and hold revocable tokens; only the machine owner
  holds the admin token.
- **Truly open source.** MIT OR Apache-2.0. Use it at work, embed it, fork it.

## Quick start

### 1. Install

macOS / Linux:

```sh
curl -fsSL https://github.com/Abuhurera00/meshly/releases/latest/download/install.sh | sh
```

Windows (PowerShell):

```powershell
irm https://github.com/Abuhurera00/meshly/releases/latest/download/install.ps1 | iex
```

The installers verify the SHA-256 checksum of the download. Prefer a window and
a tray icon? Build the desktop app in [`apps/desktop`](apps/desktop).

Or build from source (Rust 1.80+, Node.js 20+, pnpm 9+):

```sh
git clone https://github.com/Abuhurera00/meshly
cd meshly
pnpm install
pnpm build                               # display UI + TypeScript packages
cargo install --path crates/meshly-cli   # installs the `meshly` binary (UI embedded)
```

### 2. Pair a screen

```sh
meshly pair
```

This starts the runtime in the background, opens the display UI in your
browser, and prints a link, a QR code and a one-time code. To use a phone or
tablet, let it reach your computer first:

```sh
meshly network lan        # same Wi-Fi / LAN
meshly network tailscale  # anywhere, over your tailnet
meshly pair               # then scan the QR code from the phone
```

Any paired screen can add more screens with **Add a screen** (QR code + code).

Phones need HTTPS for the camera, microphone and some sensors:

```sh
meshly https on                                   # Let's Encrypt cert through Tailscale
meshly https on --cert cert.pem --key key.pem     # your own cert (e.g. mkcert) for LAN
```

### 3. Try it

```sh
meshly demo          # shows a demo page on every paired screen
meshly wait --text   # press a button on the page; it appears here
```

### 4. Connect your agent

```sh
meshly integrate claude-code   # or: codex, opencode, cursor, gemini, generic
```

## Connect your agent

| Agent | How | Clicks arrive |
| --- | --- | --- |
| Claude Code | Plugin: `claude plugin marketplace add Abuhurera00/meshly` then `claude plugin install meshly@meshly` | Live, inside the conversation (hooks) |
| Codex | `[mcp_servers.meshly]` in `~/.codex/config.toml` | `meshly_wait_for_actions` |
| Cursor, Gemini CLI, OpenCode, any MCP client | `meshly mcp` as a stdio MCP server | `meshly_wait_for_actions` |
| Anything with a shell | `meshly skill` into the agent's instructions | `meshly wait` |
| Your own code | [`@meshly/sdk`](packages/sdk) or the [HTTP API](docs/protocol.md) | `for await (const a of meshly.actions())` |

## How it works

1. The agent creates a **page**: a self-contained HTML document plus a JSON
   **state**.
2. The runtime stores it and pushes it to every paired **display** over
   WebSocket. The display renders it in a sandboxed frame and injects the
   Meshly bridge.
3. When you tap something, the bridge sends an **action** to the runtime,
   which records it and wakes any waiting agent.
4. The agent answers by patching the state (live), replacing the HTML, or
   saying something in the page bar.

```html
<h1 data-bind="status">Waiting…</h1>
<button data-action="approve" data-payload='{"plan":"B"}'>Approve plan B</button>
<ul data-each="steps"><template><li data-bind="."></li></template></ul>
```

```sh
meshly create -t "Release plan" -f plan.html --state '{"status":"Review","steps":["Build","Tag"]}' --show all
meshly wait                                  # => [{"name":"approve","payload":{"plan":"B"}, ...}]
meshly update pg_xxx --patch '{"status":"Approved ✓"}'
```

The full authoring guide for agents is [`skills/meshly/SKILL.md`](skills/meshly/SKILL.md)
(`meshly skill` prints it).

## CLI

```
meshly serve [--port N] [--network local|lan|tailscale|<ip>]   run in foreground
meshly pair | open | status | stop | network <mode>
meshly create -t TITLE (-f FILE | --html HTML) [--state JSON] [--show all|NAME]
meshly update ID [-t TITLE] [-f FILE] [--state JSON | --patch JSON] [--show ...]
meshly get ID | list | delete ID | show ID [--on NAME]
meshly say ID TEXT | notify TEXT [--page ID] [--on NAME]
meshly wait [--page ID] [--timeout S] [--peek] [--text]
meshly actions [--page ID] [--all] [--after SEQ] | ack ID...
meshly displays | unpair ID
meshly asset PAGE FILE | files [--page ID] | save FILE_ID [PATH]
meshly https on [--cert C --key K] | off
meshly autowake on [--delay S] [--permission-mode M] | off | status
meshly demo | skill | mcp | integrate AGENT | hook claude-code
```

Environment: `MESHLY_HOME` (default `~/.meshly`), `MESHLY_URL`, `MESHLY_TOKEN`,
`MESHLY_OWNER`, `MESHLY_LOG`.

## Repository layout

```
crates/
  meshly-protocol/   wire types shared by everything (Rust)
  meshly-core/       SQLite store, ids/tokens, config and paths
  meshly-server/     axum HTTP API, WebSocket hub, embedded display UI
  meshly-cli/        the `meshly` binary: CLI, MCP server, agent hooks
packages/
  protocol/          TypeScript mirror of the wire types
  sdk/               @meshly/sdk — TypeScript client
  bridge/            runtime injected into every page (data-action, data-bind…)
apps/
  web/               display UI (React + Vite + shadcn/ui)
  desktop/           desktop app (Tauri 2): runtime + window + tray
  site/              landing page (static, deployed to Netlify)
scripts/             install.sh / install.ps1
skills/meshly/       the agent skill (SKILL.md)
integrations/
  claude-code/       Claude Code plugin (MCP + skill + hooks)
docs/                architecture, protocol, research notes
```

## Development

```sh
pnpm install
pnpm build                    # build TS packages and the display UI
cargo test --workspace        # Rust tests
cargo run -p meshly-cli -- serve        # runtime on :4750
pnpm dev:web                  # display UI with hot reload on :5173 (proxies /api)
```

The Rust build embeds `apps/web/dist`. If it is missing, a placeholder page is
embedded so the Rust workspace always builds on its own.

## Security

- Default network mode is **local**: nothing outside this machine can connect.
- Pairing codes are 6 digits, single use, valid 10 minutes, rate limited
  (10 wrong codes per minute per address).
- Tokens are 256-bit random values stored only as SHA-256 hashes.
- Page HTML runs in an `iframe` sandbox **without** `allow-same-origin`, so it
  cannot read the display token, cookies or storage, nor call the API directly.
- Displays can read pages and post actions; only the admin token (in
  `~/.meshly/admin.token`, readable by you) can create pages or read actions.
- Meshly is not built to be exposed to the public internet. Use Tailscale for
  remote access.

Report vulnerabilities privately; see [SECURITY.md](SECURITY.md).

## Roadmap

- [x] Desktop app (Tauri) with tray icon
- [x] Auto-wake: resume a closed Claude Code session when you tap a page
- [x] HTTPS (Tailscale certificates or your own) for camera/microphone on phones
- [x] File uploads from screens and page assets from agents
- [x] Install scripts and release builds with checksums
- [ ] Optional end-to-end-encrypted relay for remote access without Tailscale
- [ ] Live-delivery add-ons for Codex and OpenCode (MCP polling works today)
- [ ] Auto-wake for Codex sessions
- [ ] Signed release binaries and desktop installers

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option. Unless you explicitly state otherwise, any contribution
intentionally submitted for inclusion in Meshly by you, as defined in the
Apache-2.0 license, shall be dual licensed as above, without any additional
terms or conditions.
