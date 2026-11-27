//! 本地 SQLite 存储。
//!
//! 字段为后两期预留：
//! - 第二期（周回顾）：status / review_week / plan_text
//! - 第三期（技能检索、Drive 同步）：knowledge_category / tags / embedding / remote_id / synced_at
//! 所有记录使用 UUID 主键 + updated_at + 软删除（deleted_at），方便多端同步时判断冲突与删除。

use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub const CATEGORIES: [&str; 3] = ["inspiration", "skill", "knowledge"];

/// 每次结构变化追加一条迁移，PRAGMA user_version 记录已执行到哪一条。
const MIGRATIONS: &[&str] = &[
    // v1
    r#"
    CREATE TABLE notes (
        id                 TEXT PRIMARY KEY,
        category           TEXT NOT NULL CHECK (category IN ('inspiration','skill','knowledge')),
        content            TEXT NOT NULL,
        note               TEXT NOT NULL DEFAULT '',
        source_title       TEXT NOT NULL DEFAULT '',
        source_app         TEXT NOT NULL DEFAULT '',
        source_url         TEXT,
        created_at         INTEGER NOT NULL,
        updated_at         INTEGER NOT NULL,
        deleted_at         INTEGER,
        -- 第二期：inbox(待回顾) / reviewed(已回顾) / planned(已排期) / done(已完成) / archived(已归档)
        status             TEXT NOT NULL DEFAULT 'inbox',
        review_week        TEXT,            -- ISO 周，如 2026-W49
        plan_text          TEXT,            -- 灵感的软排期，用户手写，不做提醒
        -- 第三期
        knowledge_category TEXT,
        tags               TEXT NOT NULL DEFAULT '[]',   -- JSON 数组
        embedding          BLOB,            -- 技能检索用向量（f32 小端序）
        embedding_model    TEXT,
        remote_id          TEXT,            -- Google Drive 文件 ID
        synced_at          INTEGER
    );
    CREATE INDEX idx_notes_category ON notes(category, created_at DESC);
    CREATE INDEX idx_notes_status   ON notes(status);
    CREATE INDEX idx_notes_updated  ON notes(updated_at);

    CREATE TABLE settings (
        key   TEXT PRIMARY KEY,
        value TEXT NOT NULL
    );
    "#,
];

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn open(path: &Path) -> rusqlite::Result<Connection> {
    let mut conn = Connection::open(path)?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    migrate(&mut conn)?;
    Ok(conn)
}

fn migrate(conn: &mut Connection) -> rusqlite::Result<()> {
    let current: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    for (i, sql) in MIGRATIONS.iter().enumerate().skip(current as usize) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", (i + 1) as i64)?;
        tx.commit()?;
    }
    Ok(())
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Note {
    pub id: String,
    pub category: String,
    pub content: String,
    pub note: String,
    pub source_title: String,
    pub source_app: String,
    pub source_url: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub status: String,
    pub review_week: Option<String>,
    pub plan_text: Option<String>,
    pub knowledge_category: Option<String>,
    pub tags: Vec<String>,
}

const NOTE_COLUMNS: &str = "id, category, content, note, source_title, source_app, source_url, \
    created_at, updated_at, status, review_week, plan_text, knowledge_category, tags";

fn row_to_note(r: &Row) -> rusqlite::Result<Note> {
    let tags_json: String = r.get(13)?;
    Ok(Note {
        id: r.get(0)?,
        category: r.get(1)?,
        content: r.get(2)?,
        note: r.get(3)?,
        source_title: r.get(4)?,
        source_app: r.get(5)?,
        source_url: r.get(6)?,
        created_at: r.get(7)?,
        updated_at: r.get(8)?,
        status: r.get(9)?,
        review_week: r.get(10)?,
        plan_text: r.get(11)?,
        knowledge_category: r.get(12)?,
        tags: serde_json::from_str(&tags_json).unwrap_or_default(),
    })
}

pub struct NewNote<'a> {
    pub category: &'a str,
    pub content: &'a str,
    pub source_title: &'a str,
    pub source_app: &'a str,
}

pub fn insert_note(conn: &Connection, n: NewNote) -> Result<Note, String> {
    if !CATEGORIES.contains(&n.category) {
        return Err(format!("未知分类：{}", n.category));
    }
    let content = n.content.trim();
    if content.is_empty() {
        return Err("内容为空".into());
    }
    let id = uuid::Uuid::new_v4().to_string();
    let ts = now_ms();
    conn.execute(
        "INSERT INTO notes (id, category, content, source_title, source_app, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
        params![id, n.category, content, n.source_title, n.source_app, ts],
    )
    .map_err(|e| e.to_string())?;
    get_note(conn, &id)?.ok_or_else(|| "保存后读取失败".into())
}

pub fn get_note(conn: &Connection, id: &str) -> Result<Option<Note>, String> {
    conn.query_row(
        &format!("SELECT {NOTE_COLUMNS} FROM notes WHERE id = ?1"),
        [id],
        row_to_note,
    )
    .optional()
    .map_err(|e| e.to_string())
}

pub fn list_notes(
    conn: &Connection,
    category: Option<&str>,
    query: Option<&str>,
) -> Result<Vec<Note>, String> {
    let mut sql = format!("SELECT {NOTE_COLUMNS} FROM notes WHERE deleted_at IS NULL");
    let mut args: Vec<String> = Vec::new();
    if let Some(c) = category.filter(|c| !c.is_empty()) {
        args.push(c.to_string());
        sql.push_str(&format!(" AND category = ?{}", args.len()));
    }
    if let Some(q) = query.map(str::trim).filter(|q| !q.is_empty()) {
        // LIKE 对中文比 FTS5 默认分词更可靠；数据量在万条以内足够快。
        let escaped = q.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
        args.push(format!("%{escaped}%"));
        let i = args.len();
        sql.push_str(&format!(
            " AND (content LIKE ?{i} ESCAPE '\\' OR note LIKE ?{i} ESCAPE '\\' OR source_title LIKE ?{i} ESCAPE '\\')"
        ));
    }
    sql.push_str(" ORDER BY created_at DESC LIMIT 1000");
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(rusqlite::params_from_iter(args.iter()), row_to_note)
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

pub fn update_note(
    conn: &Connection,
    id: &str,
    category: &str,
    content: &str,
    note: &str,
) -> Result<Note, String> {
    if !CATEGORIES.contains(&category) {
        return Err(format!("未知分类：{category}"));
    }
    if content.trim().is_empty() {
        return Err("内容不能为空".into());
    }
    let changed = conn
        .execute(
            "UPDATE notes SET category = ?2, content = ?3, note = ?4, updated_at = ?5
             WHERE id = ?1 AND deleted_at IS NULL",
            params![id, category, content.trim(), note, now_ms()],
        )
        .map_err(|e| e.to_string())?;
    if changed == 0 {
        return Err("记录不存在或已删除".into());
    }
    get_note(conn, id)?.ok_or_else(|| "记录不存在".into())
}

/// 软删除：保留行以便同步时把“删除”传播到云端。
pub fn delete_note(conn: &Connection, id: &str) -> Result<(), String> {
    let ts = now_ms();
    conn.execute(
        "UPDATE notes SET deleted_at = ?2, updated_at = ?2 WHERE id = ?1 AND deleted_at IS NULL",
        params![id, ts],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn counts(conn: &Connection) -> Result<Vec<(String, i64)>, String> {
    let mut stmt = conn
        .prepare("SELECT category, COUNT(*) FROM notes WHERE deleted_at IS NULL GROUP BY category")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

pub fn get_setting(conn: &Connection, key: &str) -> Option<String> {
    conn.query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0))
        .optional()
        .ok()
        .flatten()
}

pub fn set_setting(conn: &Connection, key: &str, value: &str) -> Result<(), String> {
    conn.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mem() -> Connection {
        let mut c = Connection::open_in_memory().unwrap();
        migrate(&mut c).unwrap();
        c
    }

    #[test]
    fn crud_roundtrip() {
        let c = mem();
        let n = insert_note(
            &c,
            NewNote { category: "skill", content: "  用 SendInput 模拟按键  ", source_title: "MSDN", source_app: "msedge.exe" },
        )
        .unwrap();
        assert_eq!(n.content, "用 SendInput 模拟按键");
        assert_eq!(n.status, "inbox");
        assert_eq!(list_notes(&c, Some("skill"), None).unwrap().len(), 1);
        assert_eq!(list_notes(&c, Some("knowledge"), None).unwrap().len(), 0);
        assert_eq!(list_notes(&c, None, Some("SendInput")).unwrap().len(), 1);
        assert_eq!(list_notes(&c, None, Some("MSDN")).unwrap().len(), 1);
        assert_eq!(list_notes(&c, None, Some("100%")).unwrap().len(), 0);

        let u = update_note(&c, &n.id, "knowledge", "新内容", "备注").unwrap();
        assert_eq!(u.category, "knowledge");
        assert!(u.updated_at >= n.updated_at);

        delete_note(&c, &n.id).unwrap();
        assert!(list_notes(&c, None, None).unwrap().is_empty());
        assert!(update_note(&c, &n.id, "skill", "x", "").is_err());
    }

    #[test]
    fn rejects_bad_input() {
        let c = mem();
        assert!(insert_note(&c, NewNote { category: "x", content: "a", source_title: "", source_app: "" }).is_err());
        assert!(insert_note(&c, NewNote { category: "skill", content: "  ", source_title: "", source_app: "" }).is_err());
    }

    #[test]
    fn settings_upsert() {
        let c = mem();
        assert_eq!(get_setting(&c, "hotkey"), None);
        set_setting(&c, "hotkey", "Ctrl+Alt+KeyQ").unwrap();
        set_setting(&c, "hotkey", "Ctrl+Alt+KeyW").unwrap();
        assert_eq!(get_setting(&c, "hotkey").as_deref(), Some("Ctrl+Alt+KeyW"));
    }

    #[test]
    fn migration_is_idempotent() {
        let mut c = mem();
        migrate(&mut c).unwrap();
        let v: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(v, MIGRATIONS.len() as i64);
    }
}
