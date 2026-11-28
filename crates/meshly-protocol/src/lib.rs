//! Wire types for the Meshly protocol.
//!
//! Every type here is serialized as JSON over HTTP or WebSocket. The
//! TypeScript mirror lives in `packages/protocol` and must stay in sync.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Protocol version. Bump on breaking wire changes.
pub const PROTOCOL_VERSION: u32 = 1;

/// Default HTTP port of the local runtime.
pub const DEFAULT_PORT: u16 = 4750;

/// Maximum size of a page HTML document, in bytes.
pub const MAX_HTML_BYTES: usize = 2 * 1024 * 1024;

/// Maximum length of a message typed by a person to an agent.
pub const MAX_MESSAGE_CHARS: usize = 4000;

/// Maximum length of a single `say` line from an agent.
pub const MAX_SAY_CHARS: usize = 1000;

/// An interactive page authored by an agent.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Page {
    pub id: String,
    pub title: String,
    /// Self-contained HTML document rendered inside a sandboxed frame.
    pub html: String,
    /// Arbitrary JSON state, pushed live to the page without a reload.
    pub state: Value,
    /// Incremented on every change.
    pub version: u64,
    /// Optional agent session that owns the page. Actions on owned pages are
    /// delivered preferentially to that session.
    pub owner: Option<String>,
    /// How to wake the owning agent when the person acts and nobody is listening.
    #[serde(default)]
    pub wake: Option<Wake>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// An agent session that can be resumed to handle actions ("auto-wake").
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Wake {
    /// Agent kind. Supported: `"claude-code"`.
    pub agent: String,
    /// Agent session id to resume.
    pub session: String,
    /// Working directory the session was started in.
    #[serde(default)]
    pub cwd: Option<String>,
}

/// Body for claiming a page for an agent session.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClaimRequest {
    pub owner: String,
    #[serde(default)]
    pub wake: Option<Wake>,
}

/// A file uploaded from a display or added by an agent as a page asset.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FileMeta {
    /// Unguessable id; also the capability that grants read access.
    pub id: String,
    pub page_id: Option<String>,
    pub name: String,
    pub mime: String,
    pub size: u64,
    /// `"upload"` (from a display) or `"asset"` (from an agent).
    pub origin: String,
    /// Path to fetch the bytes, e.g. `/f/fl_...`. Relative to the runtime URL.
    pub url: String,
    pub created_at: i64,
}

/// Maximum size of an uploaded file, in bytes.
pub const MAX_FILE_BYTES: usize = 32 * 1024 * 1024;

/// Page metadata without the HTML body.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PageSummary {
    pub id: String,
    pub title: String,
    pub version: u64,
    pub owner: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

impl From<&Page> for PageSummary {
    fn from(p: &Page) -> Self {
        PageSummary {
            id: p.id.clone(),
            title: p.title.clone(),
            version: p.version,
            owner: p.owner.clone(),
            created_at: p.created_at,
            updated_at: p.updated_at,
        }
    }
}

/// Request body for creating a page.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CreatePage {
    pub title: String,
    pub html: String,
    #[serde(default)]
    pub state: Option<Value>,
    #[serde(default)]
    pub owner: Option<String>,
    /// Display to show the page on: `"all"`, a display id, or a display name.
    #[serde(default)]
    pub show: Option<String>,
}

/// Request body for updating a page. All fields optional.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UpdatePage {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub html: Option<String>,
    /// Replace the whole state.
    #[serde(default)]
    pub state: Option<Value>,
    /// RFC 7386 JSON merge patch applied to the current state.
    #[serde(default)]
    pub patch: Option<Value>,
    #[serde(default)]
    pub show: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ActionKind {
    /// A structured event emitted by the page (button press, form submit...).
    Event,
    /// Free text typed by the person in the page bar.
    Message,
}

impl ActionKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            ActionKind::Event => "event",
            ActionKind::Message => "message",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "event" => Some(ActionKind::Event),
            "message" => Some(ActionKind::Message),
            _ => None,
        }
    }
}

/// Something a person did on a page, waiting to be read by an agent.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Action {
    pub id: String,
    /// Monotonic cursor. Use as `after` to page through actions.
    pub seq: i64,
    pub page_id: String,
    pub kind: ActionKind,
    /// Event name (e.g. `"approve"`). `"message"` for typed messages.
    pub name: String,
    pub payload: Value,
    pub display_id: Option<String>,
    pub created_at: i64,
    /// Set once an agent has acknowledged the action.
    pub delivered_at: Option<i64>,
}

/// Body for posting an event from a display.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PostAction {
    pub name: String,
    #[serde(default)]
    pub payload: Value,
}

/// Body for posting a typed message from a display.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PostMessage {
    pub text: String,
}

/// A paired screen (browser, phone, tablet, desktop window).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Display {
    pub id: String,
    pub name: String,
    pub created_at: i64,
    pub last_seen: Option<i64>,
    pub online: bool,
}

/// A line an agent says on a page.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Say {
    pub id: String,
    pub page_id: String,
    pub text: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SayRequest {
    pub text: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ShowRequest {
    /// `"all"` (default), a display id, or a display name.
    #[serde(default)]
    pub on: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotifyRequest {
    pub text: String,
    #[serde(default)]
    pub page_id: Option<String>,
    #[serde(default)]
    pub on: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AckRequest {
    pub ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AckResponse {
    pub acknowledged: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairCode {
    pub code: String,
    pub expires_at: i64,
    /// Full URL a display can open to pair in one step.
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairRequest {
    pub code: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairResponse {
    pub token: String,
    pub display: Display,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Status {
    pub version: String,
    pub protocol: u32,
    pub url: String,
    pub urls: Vec<String>,
    pub network: String,
    pub pages: usize,
    pub displays: usize,
    pub displays_online: usize,
    pub pending_actions: usize,
    #[serde(default)]
    pub https: bool,
    #[serde(default)]
    pub autowake: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiError {
    pub error: String,
}

/// Events pushed from the runtime to displays over WebSocket.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerEvent {
    /// Sent once after the socket opens.
    Hello {
        display: Display,
    },
    /// A page was created or its HTML/title changed. Displays reload it.
    PageUpserted {
        page: Page,
    },
    /// Only the state changed. Displays push it into the frame live.
    PageState {
        id: String,
        state: Value,
        version: u64,
    },
    PageDeleted {
        id: String,
    },
    Say {
        say: Say,
    },
    /// Ask displays to bring a page to the front. `display_id` of `None`
    /// means every display.
    Show {
        page_id: String,
        display_id: Option<String>,
    },
    Notify {
        text: String,
        page_id: Option<String>,
        display_id: Option<String>,
    },
    /// An action was recorded (lets other displays show activity).
    ActionRecorded {
        action: Action,
    },
    /// An agent picked up actions.
    ActionsDelivered {
        ids: Vec<String>,
    },
}

/// Apply an RFC 7386 JSON merge patch in place.
pub fn merge_patch(target: &mut Value, patch: &Value) {
    match patch {
        Value::Object(patch_map) => {
            if !target.is_object() {
                *target = Value::Object(Default::default());
            }
            let target_map = target.as_object_mut().expect("object");
            for (key, value) in patch_map {
                if value.is_null() {
                    target_map.remove(key);
                } else {
                    let entry = target_map.entry(key.clone()).or_insert(Value::Null);
                    merge_patch(entry, value);
                }
            }
        }
        other => *target = other.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn merge_patch_rfc7386_examples() {
        let cases = [
            (json!({"a":"b"}), json!({"a":"c"}), json!({"a":"c"})),
            (json!({"a":"b"}), json!({"b":"c"}), json!({"a":"b","b":"c"})),
            (json!({"a":"b"}), json!({"a":null}), json!({})),
            (
                json!({"a":"b","b":"c"}),
                json!({"a":null}),
                json!({"b":"c"}),
            ),
            (json!({"a":["b"]}), json!({"a":"c"}), json!({"a":"c"})),
            (json!({"a":"c"}), json!({"a":["b"]}), json!({"a":["b"]})),
            (
                json!({"a":{"b":"c"}}),
                json!({"a":{"b":"d","c":null}}),
                json!({"a":{"b":"d"}}),
            ),
            (json!(["a", "b"]), json!(["c", "d"]), json!(["c", "d"])),
            (json!({"a":"b"}), json!(["c"]), json!(["c"])),
            (json!({"e":null}), json!({"a":1}), json!({"e":null,"a":1})),
            (json!([1, 2]), json!({"a":"b","c":null}), json!({"a":"b"})),
            (
                json!({}),
                json!({"a":{"bb":{"ccc":null}}}),
                json!({"a":{"bb":{}}}),
            ),
        ];
        for (mut target, patch, expected) in cases {
            merge_patch(&mut target, &patch);
            assert_eq!(target, expected);
        }
    }

    #[test]
    fn server_event_is_tagged() {
        let ev = ServerEvent::PageDeleted { id: "pg_1".into() };
        let s = serde_json::to_string(&ev).unwrap();
        assert_eq!(s, r#"{"type":"page_deleted","id":"pg_1"}"#);
    }
}
