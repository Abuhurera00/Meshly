//! Agent hooks: deliver pending page actions straight into an agent's
//! conversation.
//!
//! Claude Code runs `meshly hook claude-code` on `SessionStart`,
//! `UserPromptSubmit`, `PostToolUse` and `Stop`. The hook reads the event
//! JSON on stdin, takes any pending actions and returns them as context. On
//! `Stop` it blocks the stop so the agent handles new actions right away.
//! Every failure is silent: a hook must never break the agent.

use std::collections::HashMap;
use std::io::Read;
use std::time::Duration;

use anyhow::Result;
use meshly_protocol::{Action, ActionKind, ClaimRequest, PageSummary, Wake};
use serde_json::{json, Value};

use crate::client::{enc, Client};

pub fn run(agent: &str) -> Result<()> {
    match agent {
        "claude-code" | "claude" => {
            let _ = claude_code();
            Ok(())
        }
        other => anyhow::bail!("unknown hook agent {other:?}; supported: claude-code"),
    }
}

fn claude_code() -> Result<()> {
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input)?;
    let event: Value = serde_json::from_str(&input).unwrap_or(Value::Null);
    let name = event
        .get("hook_event_name")
        .and_then(Value::as_str)
        .unwrap_or("PostToolUse")
        .to_string();
    let session = event.get("session_id").and_then(Value::as_str);

    // Never start the runtime from a hook, and never hang the agent.
    let client = Client::connect_with_timeout(false, Duration::from_secs(3))?;

    // Pages this session just created become its own, so their actions come
    // back here and auto-wake can resume this session later.
    if name == "PostToolUse" {
        if let Some(session) = session {
            claim_created_pages(&client, &event, session);
        }
    }
    let mut q = String::from("/api/actions?take=true&limit=50");
    if let Some(s) = session {
        q.push_str(&format!("&owner={}", enc(s)));
    }
    let actions: Vec<Action> = client.get(&q)?;
    if actions.is_empty() {
        return Ok(());
    }
    let text = describe_actions(&client, &actions);

    let out = if name == "Stop" || name == "SubagentStop" {
        json!({ "decision": "block", "reason": text })
    } else {
        json!({
            "hookSpecificOutput": {
                "hookEventName": name,
                "additionalContext": text,
            }
        })
    };
    println!("{out}");
    Ok(())
}

fn claim_created_pages(client: &Client, event: &Value, session: &str) {
    let tool = event.get("tool_name").and_then(Value::as_str).unwrap_or("");
    let is_meshly_tool = tool.contains("meshly_create_page") || tool.contains("meshly_update_page");
    let is_meshly_shell = tool == "Bash"
        && event
            .pointer("/tool_input/command")
            .and_then(Value::as_str)
            .map(|c| c.contains("meshly create") || c.contains("meshly demo"))
            .unwrap_or(false);
    if !is_meshly_tool && !is_meshly_shell {
        return;
    }
    let response = event
        .get("tool_response")
        .map(|v| v.to_string())
        .unwrap_or_default();
    let cwd = event.get("cwd").and_then(Value::as_str);
    for id in page_ids(&response) {
        let body = ClaimRequest {
            owner: session.to_string(),
            wake: Some(Wake {
                agent: "claude-code".into(),
                session: session.to_string(),
                cwd: cwd.map(str::to_string),
            }),
        };
        let _: Result<Value> = client.post(&format!("/api/pages/{}/claim", enc(&id)), &body);
    }
}

/// Find page ids (`pg_` + 10 id characters) in arbitrary text.
pub fn page_ids(text: &str) -> Vec<String> {
    const ALPHABET: &str = "0123456789abcdefghjkmnpqrstvwxyz";
    let bytes = text.as_bytes();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while let Some(pos) = text[i..].find("pg_") {
        let start = i + pos;
        let body = &text[start + 3..];
        let candidate: String = body.chars().take(10).collect();
        let boundary_ok = start == 0 || !bytes[start - 1].is_ascii_alphanumeric();
        let after_ok = body
            .as_bytes()
            .get(10)
            .map(|b| !b.is_ascii_alphanumeric())
            .unwrap_or(true);
        if boundary_ok
            && after_ok
            && candidate.len() == 10
            && candidate.chars().all(|c| ALPHABET.contains(c))
        {
            let id = format!("pg_{candidate}");
            if !out.contains(&id) {
                out.push(id);
            }
        }
        i = start + 3;
    }
    out
}

/// Human- and model-readable summary of actions.
pub fn describe_actions(client: &Client, actions: &[Action]) -> String {
    let titles: HashMap<String, String> = client
        .get::<Vec<PageSummary>>("/api/pages")
        .map(|pages| pages.into_iter().map(|p| (p.id, p.title)).collect())
        .unwrap_or_default();

    let mut s = format!(
        "[Meshly] The person acted on {} page{}:\n",
        if actions.len() == 1 { "a" } else { "your" },
        if actions.len() == 1 { "" } else { "s" }
    );
    for a in actions {
        let title = titles.get(&a.page_id).map(String::as_str).unwrap_or("?");
        match a.kind {
            ActionKind::Message => {
                let text = a.payload.get("text").and_then(Value::as_str).unwrap_or("");
                s.push_str(&format!(
                    "- typed on page {} \"{}\": {}\n",
                    a.page_id,
                    title,
                    serde_json::to_string(text).unwrap_or_default()
                ));
            }
            ActionKind::Event => {
                let payload = if a.payload.is_null() {
                    String::new()
                } else {
                    format!(" with {}", a.payload)
                };
                s.push_str(&format!(
                    "- \"{}\" on page {} \"{}\"{}\n",
                    a.name, a.page_id, title, payload
                ));
            }
        }
    }
    s.push_str(
        "Respond by updating the page (meshly update <id> --patch '<json>' or the meshly_update_page tool) \
and/or `meshly say <id> \"<text>\"`.",
    );
    s
}

#[cfg(test)]
mod tests {
    use super::page_ids;

    #[test]
    fn finds_page_ids() {
        let t = r#"{"id": "pg_8k2m4q9xa1", "url": "http://x/#/p/pg_8k2m4q9xa1"} pg_short xpg_aaaaaaaaaa pg_bbbbbbbbbbb"#;
        assert_eq!(page_ids(t), vec!["pg_8k2m4q9xa1".to_string()]);
    }
}
