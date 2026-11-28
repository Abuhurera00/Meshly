# Architecture

## Principles

1. **The runtime works without any agent and without any network provider.**
   Pages stay viewable when no agent is running; LAN works without internet;
   Tailscale is optional.
2. **Agents are the user's.** Meshly ships no model and no API keys. It offers
   integrations (MCP, CLI, hooks, SDK, HTTP) and never edits an agent's config
   on its own.
3. **One binary, one file.** `meshly` contains the runtime, CLI, MCP server,
   hooks and the display UI. State is one SQLite database in `~/.meshly`.
4. **Pages are untrusted.** Agent-written HTML is isolated from the display's
   credentials.

## Components

```
                         ┌───────────────────────────── meshly (one process per machine) ─┐
 agent ── MCP stdio ──▶  │ meshly mcp ─┐                                                   │
 agent ── shell ──────▶  │ meshly CLI ─┼─ HTTP + admin token ─▶ axum API ──▶ Store (SQLite)│
 Claude Code hooks ───▶  │ meshly hook ┘                         │   ▲                     │
 SDK / curl ──────────────────────────── HTTP ────────────────▶  │   │ Notify (long-poll)  │
                         │                                       ▼   │                     │
                         │                              broadcast hub (ServerEvent)        │
                         └───────────────────────────────────────┬───────────────────────--┘
                                                                 │ WebSocket + display token
                                     ┌───────────────────────────▼──────────────────────────┐
                                     │ display shell (React, embedded)                       │
                                     │  └─ <iframe sandbox srcdoc> agent page + bridge       │
                                     └───────────────────────────────────────────────────────┘
```

| Crate / package | Role |
| --- | --- |
| `meshly-protocol` | Wire types, merge-patch. No I/O. |
| `meshly-core` | `Store` (pages, actions, displays, says), ids/tokens, `Paths`, `Config`, `Network`. |
| `meshly-server` | axum router, auth extractors, WebSocket hub, pairing, networking modes, embedded assets. |
| `meshly-cli` | `meshly` binary: clap CLI, background autostart, MCP server, hooks, integrations. |
| `@meshly/protocol` | TS types. |
| `@meshly/bridge` | Classic script injected into every page. |
| `@meshly/sdk` | TS client. |
| `@meshly/web` | Display UI (React, Vite, Tailwind, shadcn/ui). |

## Data model

- **Page** `{ id, title, html, state, version, owner }`. `version` bumps on
  every change. `owner` optionally ties a page to an agent session so hooks
  deliver its actions to the right conversation.
- **Action** `{ id, seq, page_id, kind: event|message, name, payload, display_id, delivered_at }`.
  `seq` is a global cursor. `delivered_at` is set when an agent takes it.
- **Display** `{ id, name, token_hash, last_seen }`; online presence is in memory.
- **Say** `{ id, page_id, text }`: agent lines shown in the page bar.

## Delivery of actions

1. Display posts the action; the runtime stores it, wakes long-pollers
   (`tokio::sync::Notify`) and broadcasts `action_recorded`.
2. Consumers, in practice:
   - **Claude Code plugin**: hooks on `SessionStart`, `UserPromptSubmit`,
     `PostToolUse` and `Stop` take pending actions (`take=true&owner=<session>`)
     and inject them as context. On `Stop` the hook blocks the stop so the
     agent reacts immediately.
   - **MCP**: `meshly_wait_for_actions` long-polls with `take=true`.
   - **CLI**: `meshly wait` long-polls; `meshly actions` lists.
3. `take` acknowledges atomically per action, so concurrent consumers never
   both receive the same action. At-least-once overall.

## Networking

`Network` = `local` (127.0.0.1, default) · `lan` (0.0.0.0) · `tailscale`
(127.0.0.1 + the `tailscale ip -4` address) · custom IP. Stored in
`~/.meshly/config.json`; `meshly network <mode>` restarts the runtime.
A managed relay is a future, optional service — the runtime must never depend
on it.

## Display rendering

The shell builds the frame document as
`<script>window.__MESHLY_INIT__={page,display,state}</script><script>bridge</script>` + agent HTML
and sets it as `srcdoc` on an iframe sandboxed with
`allow-scripts allow-forms allow-modals allow-popups allow-downloads` and no
`allow-same-origin`. The frame therefore has an opaque origin: no cookies,
storage or parent DOM. The shell only accepts messages whose `source` is that
frame's window and forwards them to the API with its own token.

State-only changes are delivered with `postMessage` and re-rendered in place by
the bridge, keeping scroll position and focus. HTML/title changes rebuild
`srcdoc`.

## Decisions

- **Rust core, TypeScript UI.** Small static binary with no runtime download;
  React for the display UI with mature tooling.
- **SQLite via `rusqlite` (bundled).** Zero setup; WAL mode.
- **Hand-rolled MCP over stdio.** The protocol surface we need is small
  (initialize, tools/list, tools/call); avoiding an SDK keeps the binary lean.
- **MCP is not universal.** That is why CLI, HTTP and hooks are first-class too.
- **Tauri desktop shell later.** The display UI is a normal web app so it runs
  in any browser today; Tauri will wrap the same UI and runtime.
