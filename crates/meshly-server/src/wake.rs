//! Auto-wake: resume a closed agent session when the person acts on one of
//! its pages and no live agent picks the action up.
//!
//! Opt-in (`meshly autowake on`). After `delay_secs`, if actions on pages owned
//! by the session are still pending, the runtime takes them and runs
//! `claude --resume <session> -p` in the session's directory with the actions
//! as the prompt (on stdin, never through a shell). One wake per session at a
//! time; actions that arrive meanwhile are handled by a follow-up run.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use meshly_core::{ActionFilter, AutoWake};
use meshly_protocol::{Action, ActionKind, ServerEvent, Wake};
use serde_json::Value;
use tokio::io::AsyncWriteExt;

use crate::state::AppState;

/// Called after an action is recorded.
pub fn on_action(st: &Arc<AppState>, action: &Action) {
    let Some(paths) = st.paths.clone() else {
        return;
    };
    let Ok(page) = st.store.get_page(&action.page_id) else {
        return;
    };
    let Some(wake) = page.wake else {
        return;
    };
    let config = paths.load_config().map(|c| c.autowake).unwrap_or_default();
    if !config.enabled || wake.agent != "claude-code" || !valid_session(&wake.session) {
        return;
    }
    let st = st.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(config.delay_secs)).await;
        if !st.begin_wake(&wake.session) {
            return; // a run for this session is in progress; it re-checks when done
        }
        for _ in 0..5 {
            let actions = take_owned(&st, &wake.session);
            if actions.is_empty() {
                break;
            }
            st.emit(ServerEvent::Notify {
                text: "Waking your agent to handle this…".into(),
                page_id: Some(actions[0].page_id.clone()),
                display_id: None,
            });
            if let Err(e) = run_claude(&st, &wake, &config, &actions).await {
                tracing::warn!("auto-wake for session {} failed: {e}", wake.session);
                break;
            }
        }
        st.end_wake(&wake.session);
    });
}

/// Session ids are passed as arguments; accept only plain identifiers.
fn valid_session(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Take pending actions on pages owned by `session` (not unowned pages).
fn take_owned(st: &AppState, session: &str) -> Vec<Action> {
    let filter = ActionFilter {
        owner: Some(session.to_string()),
        pending_only: true,
        limit: Some(50),
        ..Default::default()
    };
    let candidates: Vec<Action> = st
        .store
        .list_actions(&filter)
        .unwrap_or_default()
        .into_iter()
        .filter(|a| {
            st.store
                .get_page(&a.page_id)
                .map(|p| p.owner.as_deref() == Some(session))
                .unwrap_or(false)
        })
        .collect();
    let ids: Vec<String> = candidates.iter().map(|a| a.id.clone()).collect();
    let taken = st.store.ack_actions(&ids).unwrap_or_default();
    if !taken.is_empty() {
        st.emit(ServerEvent::ActionsDelivered { ids: taken.clone() });
    }
    candidates
        .into_iter()
        .filter(|a| taken.contains(&a.id))
        .collect()
}

pub fn prompt(actions: &[Action], titles: &dyn Fn(&str) -> String) -> String {
    let mut s = String::from(
        "[Meshly] While this session was closed, the person acted on a Meshly page you created:\n",
    );
    for a in actions {
        let title = titles(&a.page_id);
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
        "Handle these now: update the page (meshly_update_page or `meshly update`) and/or say something \
on it (meshly_say or `meshly say`) so the person sees you responded. Keep it brief.",
    );
    s
}

async fn run_claude(
    st: &AppState,
    wake: &Wake,
    config: &AutoWake,
    actions: &[Action],
) -> std::io::Result<()> {
    let text = prompt(actions, &|id| {
        st.store.get_page(id).map(|p| p.title).unwrap_or_default()
    });
    let bin = find_claude().ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::NotFound, "`claude` is not on PATH")
    })?;

    let mut args: Vec<String> = vec![
        "--resume".into(),
        wake.session.clone(),
        "-p".into(),
        "--output-format".into(),
        "text".into(),
        "--allowedTools".into(),
        "mcp__meshly".into(),
        "mcp__plugin_meshly_meshly".into(),
        "Bash(meshly:*)".into(),
    ];
    if let Some(mode) = config.permission_mode.as_deref() {
        if [
            "default",
            "acceptEdits",
            "bypassPermissions",
            "plan",
            "auto",
            "dontAsk",
        ]
        .contains(&mode)
        {
            args.push("--permission-mode".into());
            args.push(mode.into());
        }
    }

    let mut cmd = command_for(&bin);
    cmd.args(&args)
        .stdin(Stdio::piped())
        .env("MESHLY_WOKEN", "1")
        .kill_on_drop(true);
    if let Some(cwd) = wake.cwd.as_deref().filter(|c| Path::new(c).is_dir()) {
        cmd.current_dir(cwd);
    }
    let log = st.paths.as_ref().map(|p| p.wake_log());
    match log.as_ref().and_then(|p| {
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(p)
            .ok()
    }) {
        Some(f) => {
            let f2 = f.try_clone()?;
            cmd.stdout(f).stderr(f2);
        }
        None => {
            cmd.stdout(Stdio::null()).stderr(Stdio::null());
        }
    }
    hide_window(&mut cmd);

    tracing::info!(
        "auto-wake: resuming session {} ({} actions)",
        wake.session,
        actions.len()
    );
    let mut child = cmd.spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(text.as_bytes()).await?;
        drop(stdin);
    }
    let status = tokio::time::timeout(Duration::from_secs(15 * 60), child.wait()).await;
    match status {
        Ok(Ok(s)) if s.success() => Ok(()),
        Ok(Ok(s)) => Err(std::io::Error::other(format!("claude exited with {s}"))),
        Ok(Err(e)) => Err(e),
        Err(_) => {
            let _ = child.kill().await;
            Err(std::io::Error::other("claude timed out after 15 minutes"))
        }
    }
}

/// `MESHLY_CLAUDE_BIN`, else `claude` on PATH.
fn find_claude() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("MESHLY_CLAUDE_BIN").filter(|p| !p.is_empty()) {
        return Some(PathBuf::from(p));
    }
    let names: &[&str] = if cfg!(windows) {
        &["claude.exe", "claude.cmd", "claude.bat"]
    } else {
        &["claude"]
    };
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        for n in names {
            let candidate = dir.join(n);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn command_for(bin: &Path) -> tokio::process::Command {
    let ext = bin
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    if cfg!(windows) && matches!(ext.as_deref(), Some("cmd") | Some("bat")) {
        // Batch files need cmd.exe. Only fixed, validated arguments follow;
        // the prompt goes through stdin.
        let mut c = tokio::process::Command::new("cmd");
        c.arg("/D").arg("/C").arg(bin);
        c
    } else {
        tokio::process::Command::new(bin)
    }
}

#[cfg(windows)]
fn hide_window(cmd: &mut tokio::process::Command) {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn hide_window(_: &mut tokio::process::Command) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_validation() {
        assert!(valid_session("3f2a1b-77_x"));
        assert!(!valid_session("a b"));
        assert!(!valid_session("a&calc"));
        assert!(!valid_session(""));
    }
}
