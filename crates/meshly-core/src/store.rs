//! SQLite persistence for pages, actions, displays and agent messages.

use std::path::Path;
use std::sync::Mutex;

use meshly_protocol::{Action, ActionKind, Display, FileMeta, Page, PageSummary, Say, Wake};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde_json::Value;

use crate::{ids, now_ms};

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("not found")]
    NotFound,
    #[error("database error: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("serialization error: {0}")]
    Json(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, StoreError>;

const SCHEMA: &str = r#"
PRAGMA journal_mode = WAL;
PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS pages (
    id          TEXT PRIMARY KEY,
    title       TEXT NOT NULL,
    html        TEXT NOT NULL,
    state       TEXT NOT NULL DEFAULT '{}',
    version     INTEGER NOT NULL DEFAULT 1,
    owner       TEXT,
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS actions (
    seq          INTEGER PRIMARY KEY AUTOINCREMENT,
    id           TEXT NOT NULL UNIQUE,
    page_id      TEXT NOT NULL REFERENCES pages(id) ON DELETE CASCADE,
    kind         TEXT NOT NULL,
    name         TEXT NOT NULL,
    payload      TEXT NOT NULL DEFAULT 'null',
    display_id   TEXT,
    created_at   INTEGER NOT NULL,
    delivered_at INTEGER
);
CREATE INDEX IF NOT EXISTS actions_pending ON actions(delivered_at, seq);

CREATE TABLE IF NOT EXISTS displays (
    id          TEXT PRIMARY KEY,
    name        TEXT NOT NULL,
    token_hash  TEXT NOT NULL UNIQUE,
    created_at  INTEGER NOT NULL,
    last_seen   INTEGER
);

CREATE TABLE IF NOT EXISTS says (
    id          TEXT PRIMARY KEY,
    page_id     TEXT NOT NULL REFERENCES pages(id) ON DELETE CASCADE,
    text        TEXT NOT NULL,
    created_at  INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS says_page ON says(page_id, created_at);

CREATE TABLE IF NOT EXISTS files (
    id          TEXT PRIMARY KEY,
    page_id     TEXT REFERENCES pages(id) ON DELETE SET NULL,
    name        TEXT NOT NULL,
    mime        TEXT NOT NULL,
    size        INTEGER NOT NULL,
    origin      TEXT NOT NULL,
    created_at  INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS files_page ON files(page_id);
"#;

/// Columns added after the first release; applied when missing.
const MIGRATIONS: &[(&str, &str, &str)] =
    &[("pages", "wake", "ALTER TABLE pages ADD COLUMN wake TEXT")];

/// Filter for listing actions.
#[derive(Debug, Clone, Default)]
pub struct ActionFilter {
    /// Only actions with `seq > after`.
    pub after: Option<i64>,
    pub page_id: Option<String>,
    /// Only actions on pages owned by this session or by nobody.
    pub owner: Option<String>,
    /// Only actions no agent has acknowledged yet.
    pub pending_only: bool,
    pub limit: Option<usize>,
}

pub struct Store {
    conn: Mutex<Connection>,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        Self::init(conn)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        conn.execute_batch(SCHEMA)?;
        for (table, column, sql) in MIGRATIONS {
            let exists: bool = conn
                .prepare(&format!(
                    "SELECT 1 FROM pragma_table_info('{table}') WHERE name = ?1"
                ))?
                .exists([column])?;
            if !exists {
                conn.execute_batch(sql)?;
            }
        }
        Ok(Store {
            conn: Mutex::new(conn),
        })
    }

    fn conn(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    // ---------------------------------------------------------------- pages

    pub fn create_page(
        &self,
        title: &str,
        html: &str,
        state: Value,
        owner: Option<&str>,
    ) -> Result<Page> {
        let now = now_ms();
        let page = Page {
            id: ids::new_id("pg"),
            title: title.to_string(),
            html: html.to_string(),
            state,
            version: 1,
            owner: owner.map(str::to_string),
            wake: None,
            created_at: now,
            updated_at: now,
        };
        self.conn().execute(
            "INSERT INTO pages (id, title, html, state, version, owner, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                page.id,
                page.title,
                page.html,
                serde_json::to_string(&page.state)?,
                page.version as i64,
                page.owner,
                page.created_at,
                page.updated_at
            ],
        )?;
        Ok(page)
    }

    pub fn get_page(&self, id: &str) -> Result<Page> {
        self.conn()
            .query_row(
                "SELECT id, title, html, state, version, owner, created_at, updated_at, wake
                 FROM pages WHERE id = ?1",
                [id],
                row_to_page,
            )
            .optional()?
            .ok_or(StoreError::NotFound)
    }

    pub fn list_pages(&self) -> Result<Vec<PageSummary>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, title, version, owner, created_at, updated_at
             FROM pages ORDER BY updated_at DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(PageSummary {
                id: r.get(0)?,
                title: r.get(1)?,
                version: r.get::<_, i64>(2)? as u64,
                owner: r.get(3)?,
                created_at: r.get(4)?,
                updated_at: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Persist a modified page, bumping its version.
    pub fn save_page(&self, page: &mut Page) -> Result<()> {
        page.version += 1;
        page.updated_at = now_ms();
        let changed = self.conn().execute(
            "UPDATE pages SET title = ?2, html = ?3, state = ?4, version = ?5, updated_at = ?6
             WHERE id = ?1",
            params![
                page.id,
                page.title,
                page.html,
                serde_json::to_string(&page.state)?,
                page.version as i64,
                page.updated_at
            ],
        )?;
        if changed == 0 {
            return Err(StoreError::NotFound);
        }
        Ok(())
    }

    pub fn delete_page(&self, id: &str) -> Result<()> {
        let changed = self
            .conn()
            .execute("DELETE FROM pages WHERE id = ?1", [id])?;
        if changed == 0 {
            return Err(StoreError::NotFound);
        }
        Ok(())
    }

    /// Give an unowned page to an agent session. Returns false when another
    /// session already owns it.
    pub fn claim_page(&self, id: &str, owner: &str, wake: Option<&Wake>) -> Result<bool> {
        let wake = wake.map(serde_json::to_string).transpose()?;
        let changed = self.conn().execute(
            "UPDATE pages SET owner = ?2, wake = COALESCE(?3, wake)
             WHERE id = ?1 AND (owner IS NULL OR owner = ?2)",
            params![id, owner, wake],
        )?;
        if changed == 0 {
            self.get_page(id)?; // NotFound if it does not exist
            return Ok(false);
        }
        Ok(true)
    }

    pub fn count_pages(&self) -> Result<usize> {
        Ok(self
            .conn()
            .query_row("SELECT COUNT(*) FROM pages", [], |r| r.get::<_, i64>(0))?
            as usize)
    }

    // -------------------------------------------------------------- actions

    pub fn add_action(
        &self,
        page_id: &str,
        kind: ActionKind,
        name: &str,
        payload: Value,
        display_id: Option<&str>,
    ) -> Result<Action> {
        let conn = self.conn();
        let id = ids::new_id("act");
        let now = now_ms();
        conn.execute(
            "INSERT INTO actions (id, page_id, kind, name, payload, display_id, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                id,
                page_id,
                kind.as_str(),
                name,
                serde_json::to_string(&payload)?,
                display_id,
                now
            ],
        )?;
        Ok(Action {
            id,
            seq: conn.last_insert_rowid(),
            page_id: page_id.to_string(),
            kind,
            name: name.to_string(),
            payload,
            display_id: display_id.map(str::to_string),
            created_at: now,
            delivered_at: None,
        })
    }

    pub fn list_actions(&self, filter: &ActionFilter) -> Result<Vec<Action>> {
        let mut sql = String::from(
            "SELECT a.id, a.seq, a.page_id, a.kind, a.name, a.payload, a.display_id,
                    a.created_at, a.delivered_at
             FROM actions a JOIN pages p ON p.id = a.page_id WHERE a.seq > ?1",
        );
        let mut args: Vec<Box<dyn rusqlite::ToSql>> = vec![Box::new(filter.after.unwrap_or(0))];
        if let Some(page) = &filter.page_id {
            args.push(Box::new(page.clone()));
            sql.push_str(&format!(" AND a.page_id = ?{}", args.len()));
        }
        if let Some(owner) = &filter.owner {
            args.push(Box::new(owner.clone()));
            sql.push_str(&format!(
                " AND (p.owner IS NULL OR p.owner = ?{})",
                args.len()
            ));
        }
        if filter.pending_only {
            sql.push_str(" AND a.delivered_at IS NULL");
        }
        sql.push_str(" ORDER BY a.seq ASC");
        args.push(Box::new(filter.limit.unwrap_or(100).min(1000) as i64));
        sql.push_str(&format!(" LIMIT ?{}", args.len()));

        let conn = self.conn();
        let mut stmt = conn.prepare(&sql)?;
        let params: Vec<&dyn rusqlite::ToSql> = args.iter().map(|b| b.as_ref()).collect();
        let rows = stmt.query_map(params.as_slice(), row_to_action)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Mark actions delivered. Returns the ids that were newly acknowledged.
    pub fn ack_actions(&self, ids: &[String]) -> Result<Vec<String>> {
        let now = now_ms();
        let conn = self.conn();
        let mut acked = Vec::new();
        for id in ids {
            let n = conn.execute(
                "UPDATE actions SET delivered_at = ?2 WHERE id = ?1 AND delivered_at IS NULL",
                params![id, now],
            )?;
            if n > 0 {
                acked.push(id.clone());
            }
        }
        Ok(acked)
    }

    pub fn count_pending(&self) -> Result<usize> {
        Ok(self.conn().query_row(
            "SELECT COUNT(*) FROM actions WHERE delivered_at IS NULL",
            [],
            |r| r.get::<_, i64>(0),
        )? as usize)
    }

    // ------------------------------------------------------------- displays

    pub fn add_display(&self, name: &str, token_hash: &str) -> Result<Display> {
        let now = now_ms();
        let id = ids::new_id("dsp");
        self.conn().execute(
            "INSERT INTO displays (id, name, token_hash, created_at, last_seen)
             VALUES (?1, ?2, ?3, ?4, ?4)",
            params![id, name, token_hash, now],
        )?;
        Ok(Display {
            id,
            name: name.to_string(),
            created_at: now,
            last_seen: Some(now),
            online: false,
        })
    }

    pub fn display_by_token_hash(&self, token_hash: &str) -> Result<Option<Display>> {
        Ok(self
            .conn()
            .query_row(
                "SELECT id, name, created_at, last_seen FROM displays WHERE token_hash = ?1",
                [token_hash],
                row_to_display,
            )
            .optional()?)
    }

    pub fn list_displays(&self) -> Result<Vec<Display>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, name, created_at, last_seen FROM displays ORDER BY created_at ASC",
        )?;
        let rows = stmt.query_map([], row_to_display)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn touch_display(&self, id: &str) -> Result<()> {
        self.conn().execute(
            "UPDATE displays SET last_seen = ?2 WHERE id = ?1",
            params![id, now_ms()],
        )?;
        Ok(())
    }

    pub fn remove_display(&self, id: &str) -> Result<()> {
        let n = self
            .conn()
            .execute("DELETE FROM displays WHERE id = ?1", [id])?;
        if n == 0 {
            return Err(StoreError::NotFound);
        }
        Ok(())
    }

    // ---------------------------------------------------------------- files

    pub fn add_file(
        &self,
        page_id: Option<&str>,
        name: &str,
        mime: &str,
        size: u64,
        origin: &str,
    ) -> Result<FileMeta> {
        let id = ids::new_token("fl");
        let now = now_ms();
        self.conn().execute(
            "INSERT INTO files (id, page_id, name, mime, size, origin, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![id, page_id, name, mime, size as i64, origin, now],
        )?;
        Ok(FileMeta {
            url: format!("/f/{id}"),
            id,
            page_id: page_id.map(str::to_string),
            name: name.to_string(),
            mime: mime.to_string(),
            size,
            origin: origin.to_string(),
            created_at: now,
        })
    }

    pub fn get_file(&self, id: &str) -> Result<FileMeta> {
        self.conn()
            .query_row(
                "SELECT id, page_id, name, mime, size, origin, created_at FROM files WHERE id = ?1",
                [id],
                row_to_file,
            )
            .optional()?
            .ok_or(StoreError::NotFound)
    }

    pub fn list_files(&self, page_id: Option<&str>) -> Result<Vec<FileMeta>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, page_id, name, mime, size, origin, created_at FROM files
             WHERE ?1 IS NULL OR page_id = ?1 ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map([page_id], row_to_file)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn delete_file(&self, id: &str) -> Result<()> {
        let n = self
            .conn()
            .execute("DELETE FROM files WHERE id = ?1", [id])?;
        if n == 0 {
            return Err(StoreError::NotFound);
        }
        Ok(())
    }

    // ----------------------------------------------------------------- says

    pub fn add_say(&self, page_id: &str, text: &str) -> Result<Say> {
        let say = Say {
            id: ids::new_id("say"),
            page_id: page_id.to_string(),
            text: text.to_string(),
            created_at: now_ms(),
        };
        self.conn().execute(
            "INSERT INTO says (id, page_id, text, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![say.id, say.page_id, say.text, say.created_at],
        )?;
        Ok(say)
    }

    pub fn list_says(&self, page_id: &str, limit: usize) -> Result<Vec<Say>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, page_id, text, created_at FROM (
                SELECT * FROM says WHERE page_id = ?1 ORDER BY created_at DESC LIMIT ?2
             ) ORDER BY created_at ASC",
        )?;
        let rows = stmt.query_map(params![page_id, limit as i64], |r| {
            Ok(Say {
                id: r.get(0)?,
                page_id: r.get(1)?,
                text: r.get(2)?,
                created_at: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }
}

fn row_to_page(r: &Row<'_>) -> rusqlite::Result<Page> {
    let state: String = r.get(3)?;
    Ok(Page {
        id: r.get(0)?,
        title: r.get(1)?,
        html: r.get(2)?,
        state: serde_json::from_str(&state).unwrap_or(Value::Null),
        version: r.get::<_, i64>(4)? as u64,
        owner: r.get(5)?,
        wake: r
            .get::<_, Option<String>>(8)?
            .and_then(|w| serde_json::from_str(&w).ok()),
        created_at: r.get(6)?,
        updated_at: r.get(7)?,
    })
}

fn row_to_action(r: &Row<'_>) -> rusqlite::Result<Action> {
    let kind: String = r.get(3)?;
    let payload: String = r.get(5)?;
    Ok(Action {
        id: r.get(0)?,
        seq: r.get(1)?,
        page_id: r.get(2)?,
        kind: ActionKind::parse(&kind).unwrap_or(ActionKind::Event),
        name: r.get(4)?,
        payload: serde_json::from_str(&payload).unwrap_or(Value::Null),
        display_id: r.get(6)?,
        created_at: r.get(7)?,
        delivered_at: r.get(8)?,
    })
}

fn row_to_file(r: &Row<'_>) -> rusqlite::Result<FileMeta> {
    let id: String = r.get(0)?;
    Ok(FileMeta {
        url: format!("/f/{id}"),
        id,
        page_id: r.get(1)?,
        name: r.get(2)?,
        mime: r.get(3)?,
        size: r.get::<_, i64>(4)? as u64,
        origin: r.get(5)?,
        created_at: r.get(6)?,
    })
}

fn row_to_display(r: &Row<'_>) -> rusqlite::Result<Display> {
    Ok(Display {
        id: r.get(0)?,
        name: r.get(1)?,
        created_at: r.get(2)?,
        last_seen: r.get(3)?,
        online: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn page_lifecycle() {
        let s = Store::open_in_memory().unwrap();
        let mut p = s
            .create_page("Hi", "<p>hi</p>", json!({"n": 1}), None)
            .unwrap();
        assert_eq!(p.version, 1);
        p.state = json!({"n": 2});
        s.save_page(&mut p).unwrap();
        let back = s.get_page(&p.id).unwrap();
        assert_eq!(back.version, 2);
        assert_eq!(back.state, json!({"n": 2}));
        assert_eq!(s.list_pages().unwrap().len(), 1);
        s.delete_page(&p.id).unwrap();
        assert!(matches!(s.get_page(&p.id), Err(StoreError::NotFound)));
    }

    #[test]
    fn actions_pending_ack_and_owner_filter() {
        let s = Store::open_in_memory().unwrap();
        let mine = s.create_page("A", "", json!({}), Some("sess-1")).unwrap();
        let other = s.create_page("B", "", json!({}), Some("sess-2")).unwrap();
        let shared = s.create_page("C", "", json!({}), None).unwrap();
        let a1 = s
            .add_action(&mine.id, ActionKind::Event, "go", json!(1), None)
            .unwrap();
        s.add_action(&other.id, ActionKind::Event, "go", json!(2), None)
            .unwrap();
        s.add_action(
            &shared.id,
            ActionKind::Message,
            "message",
            json!({"text":"x"}),
            None,
        )
        .unwrap();

        let f = ActionFilter {
            owner: Some("sess-1".into()),
            pending_only: true,
            ..Default::default()
        };
        let got = s.list_actions(&f).unwrap();
        assert_eq!(got.len(), 2);

        let acked = s.ack_actions(&[a1.id.clone(), a1.id.clone()]).unwrap();
        assert_eq!(acked, vec![a1.id.clone()]);
        assert_eq!(s.list_actions(&f).unwrap().len(), 1);
        assert_eq!(s.count_pending().unwrap(), 2);

        let after = ActionFilter {
            after: Some(a1.seq),
            ..Default::default()
        };
        assert_eq!(s.list_actions(&after).unwrap().len(), 2);
    }

    #[test]
    fn claim_and_files() {
        let s = Store::open_in_memory().unwrap();
        let p = s.create_page("A", "", json!({}), None).unwrap();
        let wake = Wake {
            agent: "claude-code".into(),
            session: "s1".into(),
            cwd: Some("/tmp".into()),
        };
        assert!(s.claim_page(&p.id, "s1", Some(&wake)).unwrap());
        assert!(s.claim_page(&p.id, "s1", None).unwrap());
        assert!(!s.claim_page(&p.id, "s2", None).unwrap());
        let back = s.get_page(&p.id).unwrap();
        assert_eq!(back.owner.as_deref(), Some("s1"));
        assert_eq!(back.wake, Some(wake));

        let f = s
            .add_file(Some(&p.id), "a.png", "image/png", 3, "upload")
            .unwrap();
        assert!(f.id.starts_with("fl_"));
        assert_eq!(s.get_file(&f.id).unwrap().name, "a.png");
        assert_eq!(s.list_files(Some(&p.id)).unwrap().len(), 1);
        assert_eq!(s.list_files(None).unwrap().len(), 1);
        s.delete_page(&p.id).unwrap();
        assert_eq!(s.get_file(&f.id).unwrap().page_id, None);
    }

    #[test]
    fn displays_by_token() {
        let s = Store::open_in_memory().unwrap();
        let d = s.add_display("Phone", "hash1").unwrap();
        let found = s.display_by_token_hash("hash1").unwrap().unwrap();
        assert_eq!(found.id, d.id);
        assert!(s.display_by_token_hash("nope").unwrap().is_none());
        s.remove_display(&d.id).unwrap();
        assert!(s.list_displays().unwrap().is_empty());
    }

    #[test]
    fn says_are_returned_oldest_first() {
        let s = Store::open_in_memory().unwrap();
        let p = s.create_page("A", "", json!({}), None).unwrap();
        s.add_say(&p.id, "one").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(2));
        s.add_say(&p.id, "two").unwrap();
        let says = s.list_says(&p.id, 10).unwrap();
        assert_eq!(
            says.iter().map(|s| s.text.as_str()).collect::<Vec<_>>(),
            ["one", "two"]
        );
    }
}
