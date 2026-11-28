# Meshly protocol (v1)

The runtime listens on `http://127.0.0.1:4750` by default. All bodies are JSON.
Types are defined in [`crates/meshly-protocol`](../crates/meshly-protocol/src/lib.rs)
and mirrored in [`packages/protocol`](../packages/protocol/src/index.ts).

## Authentication

`Authorization: Bearer <token>` (or `?token=` on the WebSocket URL).

| Token | Held by | Can |
| --- | --- | --- |
| Admin (`mshadm_…`) | `~/.meshly/admin.token`; the CLI, MCP server, SDK | everything |
| Display (`mshdsp_…`) | a paired screen | read pages and says, post actions/messages, open the WebSocket |

## Endpoints

| Method | Path | Who | Purpose |
| --- | --- | --- | --- |
| GET | `/api/health` | anyone | liveness: `{ ok, name, version, protocol }` |
| GET | `/api/status` | admin | `Status` |
| POST | `/api/shutdown` | admin | stop the runtime |
| POST | `/api/pair/code` | any | → `PairCode { code, expires_at, url }` (paired screens may invite others) |
| POST | `/api/pair` | anyone | `{ code, name }` → `{ token, display }` |
| GET | `/api/me` | any | who am I |
| GET | `/api/pages` | any | `PageSummary[]`, newest first |
| POST | `/api/pages` | admin | `CreatePage` → `Page` |
| GET | `/api/pages/{id}` | any | `Page` |
| PATCH | `/api/pages/{id}` | admin | `UpdatePage` → `Page` |
| DELETE | `/api/pages/{id}` | admin | delete page, its actions and says |
| GET | `/api/pages/{id}/says` | any | last 50 `Say` |
| POST | `/api/pages/{id}/says` | admin | `{ text }` → `Say` |
| POST | `/api/pages/{id}/show` | admin | `{ on? }` bring to front |
| POST | `/api/pages/{id}/actions` | any | `{ name, payload }` → `Action` |
| POST | `/api/pages/{id}/messages` | any | `{ text }` → `Action` (kind `message`) |
| POST | `/api/pages/{id}/claim` | admin | `{ owner, wake? }` → `{ claimed }`; first session wins |
| POST | `/api/pages/{id}/files?name=&mime=` | any | raw bytes (≤ 32 MiB) → `FileMeta` (`upload` from a display, `asset` from admin) |
| GET | `/api/files?page=` | admin | `FileMeta[]` |
| GET/DELETE | `/api/files/{id}` | admin | file metadata / delete |
| GET | `/f/{id}` | anyone with the id | file bytes; served with `Content-Security-Policy: sandbox` |
| GET | `/api/actions` | admin | list / long-poll actions (below) |
| POST | `/api/actions/ack` | admin | `{ ids }` → `{ acknowledged }` |
| GET | `/api/displays` | admin | `Display[]` with `online` |
| DELETE | `/api/displays/{id}` | admin | unpair |
| POST | `/api/notify` | admin | `{ text, page_id?, on? }` |
| GET | `/api/ws` | display/admin | WebSocket of `ServerEvent` |

### `GET /api/actions`

| Query | Default | Meaning |
| --- | --- | --- |
| `pending` | `true` | only actions not yet acknowledged |
| `after` | `0` | only `seq > after` (cursor) |
| `page` | | only this page |
| `owner` | | only pages owned by this session or by nobody |
| `wait` | `0` | long-poll up to N seconds (max 300) when nothing matches |
| `take` | `false` | acknowledge returned actions atomically |
| `limit` | `100` | max 1000 |

`take=true` is safe with several consumers: each action is returned to exactly
one `take` caller. Delivery overall is at-least-once (a consumer can crash after
taking); `id` is stable for de-duplication.

### Targets (`show`, `on`)

`"all"` (or empty) means every display; otherwise a display id or a display
name (case-insensitive). An unknown target is a 404.

### State updates

`PATCH { state }` replaces the state; `PATCH { patch }` applies an
[RFC 7386](https://www.rfc-editor.org/rfc/rfc7386) merge patch (`null` deletes a
key). If only state changed, displays receive `page_state` and update the page
in place; if HTML or title changed they receive `page_upserted` and reload it.

## WebSocket events

`{"type": ...}` objects, server → display:

| type | fields |
| --- | --- |
| `hello` | `display` |
| `page_upserted` | `page` |
| `page_state` | `id`, `state`, `version` |
| `page_deleted` | `id` |
| `say` | `say` |
| `show` | `page_id`, `display_id` (null = all) |
| `notify` | `text`, `page_id`, `display_id` |
| `action_recorded` | `action` |
| `actions_delivered` | `ids` |
| `resync` | — the client fell behind; refetch |

Displays may send any text frame as a keep-alive.

## Frame ↔ shell messages

Inside a display, the page frame and the shell talk with `postMessage`
(`{ __meshly: 1, type, ... }`):

- frame → shell: `ready`, `action { ref, name, payload }`, `message { ref, text }`
- shell → frame: `state { state, version }`, `ack { ref, id }`, `error { ref, error }`

## Auto-wake

A page may carry `wake: { agent: "claude-code", session, cwd }` (set through
`claim`, which the Claude Code hook calls after the agent creates a page). With
`autowake.enabled` in `config.json`, an action on such a page that is still
pending after `delay_secs` is taken by the runtime and handed to
`claude --resume <session> -p` (prompt on stdin, cwd = `cwd`). One run per
session at a time; output goes to `~/.meshly/wake.log`.

## Limits

| | |
| --- | --- |
| Page HTML | 2 MiB |
| File upload | 32 MiB |
| Action payload | 256 KiB |
| Action name | 1–120 chars |
| Typed message | 4000 chars |
| Say | 1000 chars |
| Pairing code | 6 digits, 10 min, single use, 10 failures/min/address |
