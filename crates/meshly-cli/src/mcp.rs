//! Model Context Protocol server over stdio (newline-delimited JSON-RPC 2.0).
//!
//! Gives any MCP-capable agent the same powers as the CLI. The MCP layer is a
//! thin adapter over the runtime's HTTP API.

use std::io::{BufRead, Write};

use anyhow::Result;
use meshly_protocol::*;
use serde_json::{json, Value};

use crate::client::{enc, Client};

const SERVER_INSTRUCTIONS: &str = "Meshly shows live, interactive HTML pages on the user's own screens \
(desktop, phone, tablet) and returns what they do to you. Create a page with meshly_create_page, \
update its state live with meshly_update_page (patch), and collect clicks, form submissions and typed \
messages with meshly_wait_for_actions. Call meshly_guide once for the full authoring guide.";

pub fn run() -> Result<()> {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    let mut client: Option<Client> = None;

    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let msg: Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(e) => {
                write(
                    &mut stdout,
                    &error(Value::Null, -32700, &format!("parse error: {e}")),
                )?;
                continue;
            }
        };
        let Some(id) = msg.get("id").cloned() else {
            continue; // notification
        };
        let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
        let params = msg.get("params").cloned().unwrap_or(Value::Null);

        let reply = match method {
            "initialize" => {
                let version = params
                    .get("protocolVersion")
                    .and_then(Value::as_str)
                    .unwrap_or("2025-06-18");
                ok(
                    id,
                    json!({
                        "protocolVersion": version,
                        "capabilities": { "tools": { "listChanged": false } },
                        "serverInfo": { "name": "meshly", "version": env!("CARGO_PKG_VERSION") },
                        "instructions": SERVER_INSTRUCTIONS,
                    }),
                )
            }
            "ping" => ok(id, json!({})),
            "tools/list" => ok(id, json!({ "tools": tools() })),
            "tools/call" => {
                let name = params.get("name").and_then(Value::as_str).unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or(json!({}));
                let result = call_tool(&mut client, name, &args);
                match result {
                    Ok(v) => ok(id, tool_text(&v, false)),
                    Err(e) => ok(id, tool_text(&Value::String(format!("{e:#}")), true)),
                }
            }
            "resources/list" => ok(id, json!({ "resources": [] })),
            "prompts/list" => ok(id, json!({ "prompts": [] })),
            _ => error(id, -32601, &format!("method not found: {method}")),
        };
        write(&mut stdout, &reply)?;
    }
    Ok(())
}

fn write(out: &mut impl Write, v: &Value) -> Result<()> {
    writeln!(out, "{v}")?;
    out.flush()?;
    Ok(())
}

fn ok(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn error(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn tool_text(v: &Value, is_error: bool) -> Value {
    let text = match v {
        Value::String(s) => s.clone(),
        other => serde_json::to_string_pretty(other).unwrap_or_default(),
    };
    json!({ "content": [{ "type": "text", "text": text }], "isError": is_error })
}

fn schema(props: Value, required: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": required, "additionalProperties": false })
}

fn tools() -> Value {
    json!([
        {
            "name": "meshly_guide",
            "description": "Return the full guide for authoring Meshly pages (bridge API, data-action, data-bind, patterns). Read once before your first page.",
            "inputSchema": schema(json!({}), &[]),
        },
        {
            "name": "meshly_create_page",
            "description": "Create an interactive page and optionally show it on the user's screens. `html` is a complete, self-contained HTML document. Inside it, `meshly.send(name, payload)`, elements with data-action=\"name\", and forms with data-action send events back to you; data-bind=\"path\" shows state values.",
            "inputSchema": schema(json!({
                "title": { "type": "string", "description": "Short title shown in the page bar." },
                "html": { "type": "string", "description": "Complete HTML document." },
                "state": { "type": "object", "description": "Initial state, available as meshly.state." },
                "show": { "type": "string", "description": "\"all\" or a display name/id to bring the page to the front." },
                "owner": { "type": "string", "description": "Optional agent session id that owns the page." }
            }), &["title", "html"]),
        },
        {
            "name": "meshly_update_page",
            "description": "Update a page. Use `patch` (JSON merge patch) for live state changes without reloading; `html` reloads the page.",
            "inputSchema": schema(json!({
                "id": { "type": "string" },
                "title": { "type": "string" },
                "html": { "type": "string" },
                "state": { "type": "object", "description": "Replace the whole state." },
                "patch": { "type": "object", "description": "Merge into the state; null removes a key." },
                "show": { "type": "string" }
            }), &["id"]),
        },
        {
            "name": "meshly_get_page",
            "description": "Get a page including its HTML and current state.",
            "inputSchema": schema(json!({ "id": { "type": "string" } }), &["id"]),
        },
        {
            "name": "meshly_list_pages",
            "description": "List pages (without HTML).",
            "inputSchema": schema(json!({}), &[]),
        },
        {
            "name": "meshly_delete_page",
            "description": "Delete a page.",
            "inputSchema": schema(json!({ "id": { "type": "string" } }), &["id"]),
        },
        {
            "name": "meshly_say",
            "description": "Say a short line to the person in the page bar (max 1000 chars).",
            "inputSchema": schema(json!({ "id": { "type": "string" }, "text": { "type": "string" } }), &["id", "text"]),
        },
        {
            "name": "meshly_show_page",
            "description": "Bring a page to the front on every screen or on one display.",
            "inputSchema": schema(json!({ "id": { "type": "string" }, "on": { "type": "string" } }), &["id"]),
        },
        {
            "name": "meshly_wait_for_actions",
            "description": "Wait for the person to act on pages (clicks, form submissions, typed messages). Returns and acknowledges the actions, or an empty list on timeout.",
            "inputSchema": schema(json!({
                "page_id": { "type": "string", "description": "Only this page." },
                "timeout_seconds": { "type": "integer", "minimum": 0, "maximum": 300, "description": "Default 60." }
            }), &[]),
        },
        {
            "name": "meshly_list_displays",
            "description": "List paired screens and whether they are online.",
            "inputSchema": schema(json!({}), &[]),
        },
        {
            "name": "meshly_notify",
            "description": "Show a notification on screens.",
            "inputSchema": schema(json!({
                "text": { "type": "string" }, "page_id": { "type": "string" }, "on": { "type": "string" }
            }), &["text"]),
        },
        {
            "name": "meshly_add_asset",
            "description": "Upload a local file (image, stylesheet, data) for use in a page. Returns `url` (e.g. /f/fl_...) to reference from the page HTML, e.g. <img src=\"/f/fl_...\">.",
            "inputSchema": schema(json!({
                "page_id": { "type": "string" },
                "path": { "type": "string", "description": "Absolute path of the local file." }
            }), &["page_id", "path"]),
        },
        {
            "name": "meshly_list_files",
            "description": "List files uploaded from screens (origin \"upload\") and page assets.",
            "inputSchema": schema(json!({ "page_id": { "type": "string" } }), &[]),
        },
        {
            "name": "meshly_save_file",
            "description": "Save a file the person uploaded (id from an action payload, e.g. payload.photo.id) to a local path.",
            "inputSchema": schema(json!({
                "file_id": { "type": "string" },
                "path": { "type": "string", "description": "Destination file or directory." }
            }), &["file_id", "path"]),
        },
        {
            "name": "meshly_pair_display",
            "description": "Create a one-time pairing link and code so the person can add a new screen.",
            "inputSchema": schema(json!({}), &[]),
        }
    ])
}

fn s(args: &Value, key: &str) -> Option<String> {
    args.get(key).and_then(Value::as_str).map(str::to_string)
}

fn req(args: &Value, key: &str) -> Result<String> {
    s(args, key).ok_or_else(|| anyhow::anyhow!("missing required argument `{key}`"))
}

fn call_tool(client: &mut Option<Client>, name: &str, args: &Value) -> Result<Value> {
    if name == "meshly_guide" {
        return Ok(Value::String(crate::SKILL.to_string()));
    }
    if client.is_none() {
        *client = Some(Client::connect(true)?);
    }
    let c = client.as_ref().expect("client");

    Ok(match name {
        "meshly_create_page" => {
            let page: Page = c.post(
                "/api/pages",
                &CreatePage {
                    title: req(args, "title")?,
                    html: req(args, "html")?,
                    state: args.get("state").cloned(),
                    owner: s(args, "owner"),
                    show: s(args, "show"),
                },
            )?;
            json!({ "id": page.id, "version": page.version, "url": format!("{}/#/p/{}", c.base(), page.id) })
        }
        "meshly_update_page" => {
            let id = req(args, "id")?;
            let page: Page = c.patch(
                &format!("/api/pages/{}", enc(&id)),
                &UpdatePage {
                    title: s(args, "title"),
                    html: s(args, "html"),
                    state: args.get("state").cloned(),
                    patch: args.get("patch").cloned(),
                    show: s(args, "show"),
                },
            )?;
            json!({ "id": page.id, "version": page.version, "state": page.state })
        }
        "meshly_get_page" => {
            serde_json::to_value(c.get::<Page>(&format!("/api/pages/{}", enc(&req(args, "id")?)))?)?
        }
        "meshly_list_pages" => serde_json::to_value(c.get::<Vec<PageSummary>>("/api/pages")?)?,
        "meshly_delete_page" => {
            c.delete::<Value>(&format!("/api/pages/{}", enc(&req(args, "id")?)))?
        }
        "meshly_say" => serde_json::to_value(c.post::<Say>(
            &format!("/api/pages/{}/says", enc(&req(args, "id")?)),
            &SayRequest {
                text: req(args, "text")?,
            },
        )?)?,
        "meshly_show_page" => c.post::<Value>(
            &format!("/api/pages/{}/show", enc(&req(args, "id")?)),
            &ShowRequest { on: s(args, "on") },
        )?,
        "meshly_wait_for_actions" => {
            let timeout = args
                .get("timeout_seconds")
                .and_then(Value::as_u64)
                .unwrap_or(60)
                .min(300);
            let mut q = format!("/api/actions?take=true&wait={timeout}");
            if let Some(p) = s(args, "page_id") {
                q.push_str(&format!("&page={}", enc(&p)));
            }
            let actions: Vec<Action> = c.get(&q)?;
            if actions.is_empty() {
                json!({ "actions": [], "note": format!("No actions within {timeout}s.") })
            } else {
                json!({ "actions": actions, "summary": crate::hook::describe_actions(c, &actions) })
            }
        }
        "meshly_list_displays" => serde_json::to_value(c.get::<Vec<Display>>("/api/displays")?)?,
        "meshly_notify" => c.post::<Value>(
            "/api/notify",
            &NotifyRequest {
                text: req(args, "text")?,
                page_id: s(args, "page_id"),
                on: s(args, "on"),
            },
        )?,
        "meshly_add_asset" => {
            let page = req(args, "page_id")?;
            let path = std::path::PathBuf::from(req(args, "path")?);
            let bytes = std::fs::read(&path)
                .map_err(|e| anyhow::anyhow!("reading {}: {e}", path.display()))?;
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("file")
                .to_string();
            serde_json::to_value(c.upload::<FileMeta>(
                &format!("/api/pages/{}/files?name={}", enc(&page), enc(&name)),
                &bytes,
            )?)?
        }
        "meshly_list_files" => {
            let q = match s(args, "page_id") {
                Some(p) => format!("/api/files?page={}", enc(&p)),
                None => "/api/files".into(),
            };
            serde_json::to_value(c.get::<Vec<FileMeta>>(&q)?)?
        }
        "meshly_save_file" => {
            let saved = crate::save_file(
                c,
                &req(args, "file_id")?,
                Some(std::path::PathBuf::from(req(args, "path")?)),
            )?;
            json!({ "saved": saved })
        }
        "meshly_pair_display" => {
            serde_json::to_value(c.post::<PairCode>("/api/pair/code", &json!({}))?)?
        }
        other => anyhow::bail!("unknown tool {other:?}"),
    })
}
