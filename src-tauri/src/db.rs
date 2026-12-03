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

pub const CATEGORIES: [&str; 4] = ["inspiration", "skill", "knowledge", "action"];
/// 每周回顾只处理这三类；“下一个就办”（action）不进回顾流。
pub const REVIEW_CATEGORIES: [&str; 3] = ["inspiration", "skill", "knowledge"];
/// “下一个就办”同时未完成的上限，防止堆积。
pub const ACTION_LIMIT: i64 = 5;
/// 满了时返回的错误以此开头，前端据此显示“改存为灵感”。
pub const ACTION_FULL: &str = "ACTION_FULL";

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
    // v2：周回顾
    r#"
    ALTER TABLE notes ADD COLUMN reviewed_at INTEGER;
    ALTER TABLE notes ADD COLUMN done_at INTEGER;
    CREATE TABLE reviews (
        id           TEXT PRIMARY KEY,
        period       TEXT NOT NULL UNIQUE,   -- 本次回顾对应的计划时间日期，如 2026-11-29
        target_week  TEXT NOT NULL,          -- 灵感排进的“下周”，ISO 周
        created_at   INTEGER NOT NULL,
        completed_at INTEGER,
        summary      TEXT NOT NULL DEFAULT '',
        stats        TEXT NOT NULL DEFAULT '{}'  -- JSON
    );
    "#,
    // v3：技能检索向量的计算时间
    r#"
    ALTER TABLE notes ADD COLUMN embedded_at INTEGER;
    "#,
    // v4（0.5）：新增“下一个就办”分类（action）和手动星标。
    // SQLite 不能修改 CHECK 约束，只能重建表；列顺序与旧表一致，数据原样复制。
    // action 的状态：inbox = 未完成，done = 已完成（done_at 记完成时间）。
    r#"
    CREATE TABLE notes_v4 (
        id                 TEXT PRIMARY KEY,
        category           TEXT NOT NULL CHECK (category IN ('inspiration','skill','knowledge','action')),
        content            TEXT NOT NULL,
        note               TEXT NOT NULL DEFAULT '',
        source_title       TEXT NOT NULL DEFAULT '',
        source_app         TEXT NOT NULL DEFAULT '',
        source_url         TEXT,
        created_at         INTEGER NOT NULL,
        updated_at         INTEGER NOT NULL,
        deleted_at         INTEGER,
        status             TEXT NOT NULL DEFAULT 'inbox',
        review_week        TEXT,
        plan_text          TEXT,
        knowledge_category TEXT,
        tags               TEXT NOT NULL DEFAULT '[]',
        embedding          BLOB,
        embedding_model    TEXT,
        remote_id          TEXT,
        synced_at          INTEGER,
        reviewed_at        INTEGER,
        done_at            INTEGER,
        embedded_at        INTEGER,
        starred            INTEGER NOT NULL DEFAULT 0
    );
    INSERT INTO notes_v4 (id, category, content, note, source_title, source_app, source_url, created_at, updated_at,
        deleted_at, status, review_week, plan_text, knowledge_category, tags, embedding, embedding_model, remote_id,
        synced_at, reviewed_at, done_at, embedded_at)
    SELECT id, category, content, note, source_title, source_app, source_url, created_at, updated_at,
        deleted_at, status, review_week, plan_text, knowledge_category, tags, embedding, embedding_model, remote_id,
        synced_at, reviewed_at, done_at, embedded_at FROM notes;
    DROP TABLE notes;
    ALTER TABLE notes_v4 RENAME TO notes;
    CREATE INDEX idx_notes_category ON notes(category, created_at DESC);
    CREATE INDEX idx_notes_status   ON notes(status);
    CREATE INDEX idx_notes_updated  ON notes(updated_at);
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
    pub done_at: Option<i64>,
    pub reviewed_at: Option<i64>,
    pub starred: bool,
}

const NOTE_COLUMNS: &str = "id, category, content, note, source_title, source_app, source_url, \
    created_at, updated_at, status, review_week, plan_text, knowledge_category, tags, done_at, reviewed_at, starred";
/// NOTE_COLUMNS 的列数；在它后面追加的列从这个下标开始读。
const NOTE_NCOLS: usize = 17;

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
        done_at: r.get(14)?,
        reviewed_at: r.get(15)?,
        starred: r.get::<_, i64>(16)? != 0,
    })
}

pub struct NewNote<'a> {
    pub category: &'a str,
    pub content: &'a str,
    pub source_title: &'a str,
    pub source_app: &'a str,
    /// 采集时写的“为什么记它”，存进 note（备注）字段
    pub note: &'a str,
}

/// 未完成的“下一个就办”条数（exclude 用于排除正在改动的那一条）。
pub fn open_action_count(conn: &Connection, exclude: Option<&str>) -> Result<i64, String> {
    conn.query_row(
        "SELECT COUNT(*) FROM notes WHERE deleted_at IS NULL AND category = 'action' AND status != 'done'
           AND id != COALESCE(?1, '')",
        [exclude],
        |r| r.get(0),
    )
    .map_err(|e| e.to_string())
}

fn ensure_action_room(conn: &Connection, exclude: Option<&str>) -> Result<(), String> {
    if open_action_count(conn, exclude)? >= ACTION_LIMIT {
        return Err(format!("{ACTION_FULL}：“下一个就办”已有 {ACTION_LIMIT} 项未完成，先完成或降级一项。"));
    }
    Ok(())
}

pub fn insert_note(conn: &Connection, n: NewNote) -> Result<Note, String> {
    if !CATEGORIES.contains(&n.category) {
        return Err(format!("未知分类：{}", n.category));
    }
    let content = n.content.trim();
    if content.is_empty() {
        return Err("内容为空".into());
    }
    if n.category == "action" {
        ensure_action_room(conn, None)?;
    }
    let id = uuid::Uuid::new_v4().to_string();
    let ts = now_ms();
    conn.execute(
        "INSERT INTO notes (id, category, content, note, source_title, source_app, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
        params![id, n.category, content, n.note.trim(), n.source_title, n.source_app, ts],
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

/// category 为空且不搜索时列出灵感/技能/知识（“下一个就办”在置顶区单独显示）。
pub fn list_notes(
    conn: &Connection,
    category: Option<&str>,
    query: Option<&str>,
    starred_first: bool,
) -> Result<Vec<Note>, String> {
    let mut sql = format!("SELECT {NOTE_COLUMNS} FROM notes WHERE deleted_at IS NULL");
    let mut args: Vec<String> = Vec::new();
    if let Some(c) = category.filter(|c| !c.is_empty()) {
        args.push(c.to_string());
        sql.push_str(&format!(" AND category = ?{}", args.len()));
    } else if query.map(str::trim).unwrap_or("").is_empty() {
        // 不搜索时，“全部”不含下一个就办（它们在置顶区）；搜索时一起搜
        sql.push_str(" AND category != 'action'");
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
    sql.push_str(if starred_first {
        " ORDER BY starred DESC, created_at DESC LIMIT 1000"
    } else {
        " ORDER BY created_at DESC LIMIT 1000"
    });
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
    let cur = get_note(conn, id)?.ok_or("记录不存在或已删除")?;
    if cur.category != category && (category == "action" || cur.category == "action") {
        // 改进或改出“下一个就办”：状态重置为未处理，避免带着旧分类的状态（已排期/已完成）
        if category == "action" {
            ensure_action_room(conn, Some(id))?;
        }
        set_fields(conn, id, "status = 'inbox', done_at = NULL, review_week = NULL, plan_text = NULL", &[])?;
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


// ---------- 第二期：周回顾 ----------

/// 待回顾的条目：status = inbox 的所有条目（未处理的会一直留到下次）。
/// 灵感还包括以前排期但没完成的（target_week 早于本次目标周）。
pub fn review_items(conn: &Connection, category: &str, target_week: &str) -> Result<Vec<Note>, String> {
    let mut stmt = conn
        .prepare(&format!(
            "SELECT {NOTE_COLUMNS} FROM notes
             WHERE deleted_at IS NULL AND category = ?1
               AND (status = 'inbox'
                    OR (?1 = 'inspiration' AND status = 'planned' AND (review_week IS NULL OR review_week < ?2)))
             ORDER BY created_at ASC"
        ))
        .map_err(|e| e.to_string())?;
    let rows = stmt.query_map(params![category, target_week], row_to_note).map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

fn set_fields(conn: &Connection, id: &str, sql_set: &str, extra: &[&dyn rusqlite::ToSql]) -> Result<Note, String> {
    let ts = now_ms();
    let mut args: Vec<&dyn rusqlite::ToSql> = vec![&id, &ts];
    args.extend_from_slice(extra);
    let changed = conn
        .execute(
            &format!("UPDATE notes SET {sql_set}, updated_at = ?2 WHERE id = ?1 AND deleted_at IS NULL"),
            args.as_slice(),
        )
        .map_err(|e| e.to_string())?;
    if changed == 0 {
        return Err("记录不存在或已删除".into());
    }
    get_note(conn, id)?.ok_or_else(|| "记录不存在".into())
}

/// 灵感 → 下周待办。plan_text 是用户自己写的排期文字，不做提醒。
pub fn plan_inspiration(conn: &Connection, id: &str, target_week: &str, plan_text: &str) -> Result<Note, String> {
    set_fields(
        conn,
        id,
        "status = 'planned', review_week = ?3, plan_text = ?4, reviewed_at = ?2, done_at = NULL",
        &[&target_week, &plan_text.trim()],
    )
}

/// 先留着：回到待回顾，下次回顾再处理。
pub fn keep_for_later(conn: &Connection, id: &str) -> Result<Note, String> {
    set_fields(conn, id, "status = 'inbox', reviewed_at = ?2", &[])
}

/// 丢弃：归档而不是删除，列表里仍可查到。
pub fn archive_note(conn: &Connection, id: &str) -> Result<Note, String> {
    set_fields(conn, id, "status = 'archived', reviewed_at = ?2", &[])
}

pub fn set_done(conn: &Connection, id: &str, done: bool) -> Result<Note, String> {
    if done {
        set_fields(conn, id, "status = 'done', done_at = ?2", &[])
    } else {
        set_fields(conn, id, "status = 'planned', done_at = NULL", &[])
    }
}

pub fn set_plan_text(conn: &Connection, id: &str, plan_text: &str) -> Result<Note, String> {
    set_fields(conn, id, "plan_text = ?3", &[&plan_text.trim()])
}

// ---------- 0.5：下一个就办、星标 ----------

/// 置顶区：未完成在前（按加入时间），再附上最近完成的若干条。
pub fn list_actions(conn: &Connection, done_limit: i64) -> Result<Vec<Note>, String> {
    let mut stmt = conn
        .prepare(&format!(
            "SELECT * FROM (SELECT {NOTE_COLUMNS} FROM notes
               WHERE deleted_at IS NULL AND category = 'action' AND status != 'done' ORDER BY created_at ASC)
             UNION ALL
             SELECT * FROM (SELECT {NOTE_COLUMNS} FROM notes
               WHERE deleted_at IS NULL AND category = 'action' AND status = 'done' ORDER BY done_at DESC LIMIT ?1)"
        ))
        .map_err(|e| e.to_string())?;
    let rows = stmt.query_map([done_limit], row_to_note).map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

/// 勾选完成 / 取消完成。取消完成时也要受上限约束。
pub fn set_action_done(conn: &Connection, id: &str, done: bool) -> Result<Note, String> {
    let cur = get_note(conn, id)?.ok_or("记录不存在")?;
    if cur.category != "action" {
        return Err("不是“下一个就办”的条目".into());
    }
    if done {
        set_fields(conn, id, "status = 'done', done_at = ?2", &[])
    } else {
        ensure_action_room(conn, Some(id))?;
        set_fields(conn, id, "status = 'inbox', done_at = NULL", &[])
    }
}

/// 灵感 → 下一个就办（周回顾里或灵感列表里升级）。会清掉原来的下周排期。
pub fn promote_to_action(conn: &Connection, id: &str) -> Result<Note, String> {
    let cur = get_note(conn, id)?.ok_or("记录不存在")?;
    if cur.category == "action" {
        return Ok(cur);
    }
    ensure_action_room(conn, Some(id))?;
    set_fields(
        conn,
        id,
        "category = 'action', status = 'inbox', review_week = NULL, plan_text = NULL, done_at = NULL, reviewed_at = ?2",
        &[],
    )
}

/// 下一个就办 → 灵感：回到待回顾，下次周回顾再处理。
pub fn demote_to_inspiration(conn: &Connection, id: &str) -> Result<Note, String> {
    set_fields(conn, id, "category = 'inspiration', status = 'inbox', done_at = NULL, reviewed_at = NULL", &[])
}

pub fn set_starred(conn: &Connection, id: &str, starred: bool) -> Result<Note, String> {
    set_fields(conn, id, "starred = ?3", &[&(starred as i64)])
}

/// 只改动机/备注，不动其他字段（卡片上就地编辑用）。
pub fn set_note_text(conn: &Connection, id: &str, note: &str) -> Result<Note, String> {
    set_fields(conn, id, "note = ?3", &[&note.trim()])
}

fn clean_tags(tags: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for t in tags {
        let t = t.trim().trim_start_matches('#').trim();
        if !t.is_empty() && !out.iter().any(|o| o == t) {
            out.push(t.chars().take(30).collect());
        }
    }
    out
}

/// 技能：标上服务于哪些任务/主题，并标记为已回顾。
pub fn set_skill_tags(conn: &Connection, id: &str, tags: &[String]) -> Result<Note, String> {
    let json = serde_json::to_string(&clean_tags(tags)).unwrap();
    set_fields(conn, id, "tags = ?3, status = 'reviewed', reviewed_at = ?2", &[&json])
}

/// 知识：归类并标记为已回顾。
pub fn set_knowledge_category(conn: &Connection, id: &str, category: &str) -> Result<Note, String> {
    let c = category.trim();
    if c.is_empty() {
        return Err("分类不能为空".into());
    }
    set_fields(conn, id, "knowledge_category = ?3, status = 'reviewed', reviewed_at = ?2", &[&c])
}

/// 所有已用过的技能标签，按使用次数排序。
pub fn all_tags(conn: &Connection) -> Result<Vec<String>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT j.value, COUNT(*) c FROM notes, json_each(notes.tags) j
             WHERE notes.deleted_at IS NULL GROUP BY j.value ORDER BY c DESC, j.value",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(0)).map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

pub fn all_knowledge_categories(conn: &Connection) -> Result<Vec<String>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT knowledge_category, COUNT(*) c FROM notes
             WHERE deleted_at IS NULL AND knowledge_category IS NOT NULL AND knowledge_category != ''
             GROUP BY knowledge_category ORDER BY c DESC, knowledge_category",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(0)).map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

/// 待办：已排期和已完成的灵感，按目标周倒序。
pub fn list_todos(conn: &Connection) -> Result<Vec<Note>, String> {
    let mut stmt = conn
        .prepare(&format!(
            "SELECT {NOTE_COLUMNS} FROM notes
             WHERE deleted_at IS NULL AND category = 'inspiration' AND status IN ('planned','done')
             ORDER BY review_week DESC, status = 'done', updated_at DESC LIMIT 500"
        ))
        .map_err(|e| e.to_string())?;
    let rows = stmt.query_map([], row_to_note).map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

pub fn get_notes(conn: &Connection, ids: &[String]) -> Result<Vec<Note>, String> {
    let mut out = Vec::new();
    for id in ids {
        if let Some(n) = get_note(conn, id)? {
            out.push(n);
        }
    }
    Ok(out)
}

#[derive(Debug, Serialize, Clone)]
pub struct Review {
    pub id: String,
    pub period: String,
    pub target_week: String,
    pub created_at: i64,
    pub completed_at: Option<i64>,
    pub summary: String,
    pub stats: serde_json::Value,
}

fn row_to_review(r: &Row) -> rusqlite::Result<Review> {
    let stats: String = r.get(6)?;
    Ok(Review {
        id: r.get(0)?,
        period: r.get(1)?,
        target_week: r.get(2)?,
        created_at: r.get(3)?,
        completed_at: r.get(4)?,
        summary: r.get(5)?,
        stats: serde_json::from_str(&stats).unwrap_or(serde_json::Value::Null),
    })
}

const REVIEW_COLUMNS: &str = "id, period, target_week, created_at, completed_at, summary, stats";

pub fn get_review(conn: &Connection, period: &str) -> Result<Option<Review>, String> {
    conn.query_row(
        &format!("SELECT {REVIEW_COLUMNS} FROM reviews WHERE period = ?1"),
        [period],
        row_to_review,
    )
    .optional()
    .map_err(|e| e.to_string())
}

/// 取得（不存在则创建）某个周期的回顾记录。
pub fn ensure_review(conn: &Connection, period: &str, target_week: &str) -> Result<Review, String> {
    conn.execute(
        "INSERT OR IGNORE INTO reviews (id, period, target_week, created_at) VALUES (?1, ?2, ?3, ?4)",
        params![uuid::Uuid::new_v4().to_string(), period, target_week, now_ms()],
    )
    .map_err(|e| e.to_string())?;
    get_review(conn, period)?.ok_or_else(|| "创建回顾记录失败".into())
}

pub fn complete_review(conn: &Connection, period: &str, summary: &str, stats: &serde_json::Value) -> Result<Review, String> {
    conn.execute(
        "UPDATE reviews SET completed_at = ?2, summary = ?3, stats = ?4 WHERE period = ?1",
        params![period, now_ms(), summary, stats.to_string()],
    )
    .map_err(|e| e.to_string())?;
    get_review(conn, period)?.ok_or_else(|| "回顾记录不存在".into())
}

pub fn list_reviews(conn: &Connection, limit: i64) -> Result<Vec<Review>, String> {
    let mut stmt = conn
        .prepare(&format!(
            "SELECT {REVIEW_COLUMNS} FROM reviews WHERE completed_at IS NOT NULL ORDER BY period DESC LIMIT ?1"
        ))
        .map_err(|e| e.to_string())?;
    let rows = stmt.query_map([limit], row_to_review).map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

// ---------- 第三期：技能检索 ----------

pub struct SkillRow {
    pub note: Note,
    pub embedding: Option<Vec<u8>>,
    pub embedding_model: Option<String>,
    pub embedded_at: Option<i64>,
}

impl SkillRow {
    /// 向量缺失、内容改过、或换了模型时需要重算。
    pub fn needs_embedding(&self, model: &str) -> bool {
        self.embedding.is_none()
            || self.embedding_model.as_deref() != Some(model)
            || self.embedded_at.unwrap_or(0) < self.note.updated_at
    }

    /// 用于计算向量的文本：内容 + 备注 + 标签。
    pub fn embed_text(&self) -> String {
        let mut t = self.note.content.clone();
        if !self.note.note.is_empty() {
            t.push_str("\n备注：");
            t.push_str(&self.note.note);
        }
        if !self.note.tags.is_empty() {
            t.push_str("\n标签：");
            t.push_str(&self.note.tags.join("、"));
        }
        t
    }
}

pub fn skills_for_search(conn: &Connection) -> Result<Vec<SkillRow>, String> {
    let mut stmt = conn
        .prepare(&format!(
            "SELECT {NOTE_COLUMNS}, embedding, embedding_model, embedded_at FROM notes
             WHERE deleted_at IS NULL AND category = 'skill' AND status != 'archived'"
        ))
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(SkillRow {
                note: row_to_note(r)?,
                embedding: r.get(NOTE_NCOLS)?,
                embedding_model: r.get(NOTE_NCOLS + 1)?,
                embedded_at: r.get(NOTE_NCOLS + 2)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

/// 写入向量，不改 updated_at（不算用户修改）。
pub fn set_embedding(conn: &Connection, id: &str, blob: &[u8], model: &str) -> Result<(), String> {
    conn.execute(
        "UPDATE notes SET embedding = ?2, embedding_model = ?3, embedded_at = ?4 WHERE id = ?1",
        params![id, blob, model, now_ms()],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

// ---------- 第三期：备份与恢复 ----------

const EXPORT_COLUMNS: &[&str] = &[
    "id", "category", "content", "note", "source_title", "source_app", "source_url", "created_at",
    "updated_at", "deleted_at", "status", "review_week", "plan_text", "knowledge_category", "tags",
    "reviewed_at", "done_at", "starred",
];
const REVIEW_EXPORT_COLUMNS: &[&str] =
    &["id", "period", "target_week", "created_at", "completed_at", "summary", "stats"];

fn rows_to_json(conn: &Connection, table: &str, cols: &[&str]) -> Result<Vec<serde_json::Value>, String> {
    let mut stmt = conn
        .prepare(&format!("SELECT {} FROM {table}", cols.join(", ")))
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            let mut m = serde_json::Map::new();
            for (i, c) in cols.iter().enumerate() {
                let v: rusqlite::types::Value = r.get(i)?;
                m.insert(
                    c.to_string(),
                    match v {
                        rusqlite::types::Value::Null => serde_json::Value::Null,
                        rusqlite::types::Value::Integer(n) => n.into(),
                        rusqlite::types::Value::Real(f) => f.into(),
                        rusqlite::types::Value::Text(t) => t.into(),
                        rusqlite::types::Value::Blob(_) => serde_json::Value::Null,
                    },
                );
            }
            Ok(serde_json::Value::Object(m))
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

/// 全量导出（含软删除的记录，以便恢复时也能传播删除）。不含向量，恢复后会重算。
pub fn export_all(conn: &Connection) -> Result<serde_json::Value, String> {
    Ok(serde_json::json!({
        "format": "synapse-notebook-backup",
        "version": 1,
        "exported_at": now_ms(),
        "notes": rows_to_json(conn, "notes", EXPORT_COLUMNS)?,
        "reviews": rows_to_json(conn, "reviews", REVIEW_EXPORT_COLUMNS)?,
    }))
}

fn json_to_sql(v: &serde_json::Value) -> rusqlite::types::Value {
    match v {
        serde_json::Value::Null => rusqlite::types::Value::Null,
        serde_json::Value::Number(n) => n
            .as_i64()
            .map(rusqlite::types::Value::Integer)
            .unwrap_or_else(|| rusqlite::types::Value::Real(n.as_f64().unwrap_or(0.0))),
        serde_json::Value::String(s) => rusqlite::types::Value::Text(s.clone()),
        other => rusqlite::types::Value::Text(other.to_string()),
    }
}

#[derive(Debug, Serialize, Default, PartialEq)]
pub struct ImportResult {
    pub inserted: usize,
    pub updated: usize,
    pub skipped: usize,
}

/// 合并导入：本地没有的插入；两边都有时，updated_at 较新的一方为准。
pub fn import_merge(conn: &mut Connection, backup: &serde_json::Value) -> Result<ImportResult, String> {
    if backup["format"] != "synapse-notebook-backup" {
        return Err("不是 Synapse 笔记的备份文件".into());
    }
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let mut res = ImportResult::default();
    let placeholders: Vec<String> = (1..=EXPORT_COLUMNS.len()).map(|i| format!("?{i}")).collect();
    let insert_sql = format!(
        "INSERT OR REPLACE INTO notes ({}) VALUES ({})",
        EXPORT_COLUMNS.join(", "),
        placeholders.join(", ")
    );
    for n in backup["notes"].as_array().cloned().unwrap_or_default() {
        let Some(id) = n["id"].as_str() else { res.skipped += 1; continue };
        if n["category"].as_str().map(|c| !CATEGORIES.contains(&c)).unwrap_or(true) {
            res.skipped += 1;
            continue;
        }
        let remote_updated = n["updated_at"].as_i64().unwrap_or(0);
        let local: Option<i64> = tx
            .query_row("SELECT updated_at FROM notes WHERE id = ?1", [id], |r| r.get(0))
            .optional()
            .map_err(|e| e.to_string())?;
        match local {
            Some(l) if l >= remote_updated => { res.skipped += 1; continue; }
            Some(_) => res.updated += 1,
            None => res.inserted += 1,
        }
        // 旧版本的备份没有新列（如 starred），用列默认值补上，避免 NOT NULL 报错
        let vals: Vec<rusqlite::types::Value> = EXPORT_COLUMNS
            .iter()
            .map(|c| match (*c, &n[*c]) {
                ("starred", serde_json::Value::Null) => rusqlite::types::Value::Integer(0),
                ("starred", serde_json::Value::Bool(b)) => rusqlite::types::Value::Integer(*b as i64),
                ("note" | "source_title" | "source_app", serde_json::Value::Null) => rusqlite::types::Value::Text(String::new()),
                ("tags", serde_json::Value::Null) => rusqlite::types::Value::Text("[]".into()),
                ("status", serde_json::Value::Null) => rusqlite::types::Value::Text("inbox".into()),
                (_, v) => json_to_sql(v),
            })
            .collect();
        tx.execute(&insert_sql, rusqlite::params_from_iter(vals)).map_err(|e| e.to_string())?;
    }
    for r in backup["reviews"].as_array().cloned().unwrap_or_default() {
        let vals: Vec<rusqlite::types::Value> = REVIEW_EXPORT_COLUMNS
            .iter()
            .map(|c| if *c == "stats" { rusqlite::types::Value::Text(r[*c].as_str().unwrap_or("{}").to_string()) } else { json_to_sql(&r[*c]) })
            .collect();
        tx.execute(
            "INSERT OR IGNORE INTO reviews (id, period, target_week, created_at, completed_at, summary, stats)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            rusqlite::params_from_iter(vals),
        )
        .map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(res)
}

/// 已归类的知识，按分类分组。
pub fn knowledge_by_category(conn: &Connection) -> Result<std::collections::BTreeMap<String, Vec<Note>>, String> {
    let mut stmt = conn
        .prepare(&format!(
            "SELECT {NOTE_COLUMNS} FROM notes
             WHERE deleted_at IS NULL AND category = 'knowledge'
               AND knowledge_category IS NOT NULL AND knowledge_category != ''
             ORDER BY created_at"
        ))
        .map_err(|e| e.to_string())?;
    let rows = stmt.query_map([], row_to_note).map_err(|e| e.to_string())?;
    let mut map = std::collections::BTreeMap::new();
    for n in rows {
        let n = n.map_err(|e| e.to_string())?;
        map.entry(n.knowledge_category.clone().unwrap_or_default()).or_insert_with(Vec::new).push(n);
    }
    Ok(map)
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
            NewNote { category: "skill", content: "  用 SendInput 模拟按键  ", source_title: "MSDN", source_app: "msedge.exe", note: "" },
        )
        .unwrap();
        assert_eq!(n.content, "用 SendInput 模拟按键");
        assert_eq!(n.status, "inbox");
        assert_eq!(list_notes(&c, Some("skill"), None, false).unwrap().len(), 1);
        assert_eq!(list_notes(&c, Some("knowledge"), None, false).unwrap().len(), 0);
        assert_eq!(list_notes(&c, None, Some("SendInput"), false).unwrap().len(), 1);
        assert_eq!(list_notes(&c, None, Some("MSDN"), false).unwrap().len(), 1);
        assert_eq!(list_notes(&c, None, Some("100%"), false).unwrap().len(), 0);

        let u = update_note(&c, &n.id, "knowledge", "新内容", "备注").unwrap();
        assert_eq!(u.category, "knowledge");
        assert!(u.updated_at >= n.updated_at);

        delete_note(&c, &n.id).unwrap();
        assert!(list_notes(&c, None, None, false).unwrap().is_empty());
        assert!(update_note(&c, &n.id, "skill", "x", "").is_err());
    }

    #[test]
    fn rejects_bad_input() {
        let c = mem();
        assert!(insert_note(&c, NewNote { category: "x", content: "a", source_title: "", source_app: "", note: "" }).is_err());
        assert!(insert_note(&c, NewNote { category: "skill", content: "  ", source_title: "", source_app: "", note: "" }).is_err());
    }

    #[test]
    fn settings_upsert() {
        let c = mem();
        assert_eq!(get_setting(&c, "hotkey"), None);
        set_setting(&c, "hotkey", "Ctrl+Alt+KeyQ").unwrap();
        set_setting(&c, "hotkey", "Ctrl+Alt+KeyW").unwrap();
        assert_eq!(get_setting(&c, "hotkey").as_deref(), Some("Ctrl+Alt+KeyW"));
    }

    fn add(c: &Connection, cat: &str, text: &str) -> Note {
        insert_note(c, NewNote { category: cat, content: text, source_title: "", source_app: "", note: "" }).unwrap()
    }

    #[test]
    fn review_flow() {
        let c = mem();
        let a = add(&c, "inspiration", "灵感A");
        let b = add(&c, "inspiration", "灵感B");
        let d = add(&c, "inspiration", "灵感C");
        assert_eq!(review_items(&c, "inspiration", "2026-W49").unwrap().len(), 3);

        plan_inspiration(&c, &a.id, "2026-W49", " 周三晚上 ").unwrap();
        keep_for_later(&c, &b.id).unwrap();
        archive_note(&c, &d.id).unwrap();
        // 已排进本周目标的不再出现；留着的仍在
        let left = review_items(&c, "inspiration", "2026-W49").unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].id, b.id);
        let todos = list_todos(&c).unwrap();
        assert_eq!(todos.len(), 1);
        assert_eq!(todos[0].plan_text.as_deref(), Some("周三晚上"));

        // 下一周回顾时，上周没完成的待办会回来
        assert_eq!(review_items(&c, "inspiration", "2026-W50").unwrap().len(), 2);
        set_done(&c, &a.id, true).unwrap();
        assert_eq!(review_items(&c, "inspiration", "2026-W50").unwrap().len(), 1);
        assert!(list_todos(&c).unwrap()[0].done_at.is_some());
    }

    #[test]
    fn skill_tags_and_knowledge_categories() {
        let c = mem();
        let s1 = add(&c, "skill", "技能1");
        let s2 = add(&c, "skill", "技能2");
        let k = add(&c, "knowledge", "知识1");
        set_skill_tags(&c, &s1.id, &["#Rust".into(), "Rust".into(), " 桌面开发 ".into(), "".into()]).unwrap();
        let n = set_skill_tags(&c, &s2.id, &["Rust".into()]).unwrap();
        assert_eq!(n.status, "reviewed");
        assert_eq!(get_note(&c, &s1.id).unwrap().unwrap().tags, vec!["Rust", "桌面开发"]);
        assert_eq!(all_tags(&c).unwrap(), vec!["Rust", "桌面开发"]);
        assert!(review_items(&c, "skill", "2026-W49").unwrap().is_empty());

        assert!(set_knowledge_category(&c, &k.id, "  ").is_err());
        set_knowledge_category(&c, &k.id, "数据库").unwrap();
        assert_eq!(all_knowledge_categories(&c).unwrap(), vec!["数据库"]);
    }

    #[test]
    fn reviews_records() {
        let c = mem();
        let r = ensure_review(&c, "2026-11-29", "2026-W49").unwrap();
        let r2 = ensure_review(&c, "2026-11-29", "2026-W49").unwrap();
        assert_eq!(r.id, r2.id);
        assert!(list_reviews(&c, 10).unwrap().is_empty());
        complete_review(&c, "2026-11-29", "小结", &serde_json::json!({"planned": 1})).unwrap();
        let all = list_reviews(&c, 10).unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].summary, "小结");
    }

    #[test]
    fn embeddings_staleness() {
        let c = mem();
        let n = add(&c, "skill", "技能");
        let row = |c: &Connection| skills_for_search(c).unwrap().into_iter().next().unwrap();
        assert!(row(&c).needs_embedding("m1"));
        set_embedding(&c, &n.id, &[0, 0, 128, 63], "m1").unwrap();
        assert!(!row(&c).needs_embedding("m1"));
        assert!(row(&c).needs_embedding("m2"));
        std::thread::sleep(std::time::Duration::from_millis(5));
        set_skill_tags(&c, &n.id, &["写周报".into()]).unwrap();
        assert!(row(&c).needs_embedding("m1"));
        assert!(row(&c).embed_text().contains("写周报"));
    }

    #[test]
    fn backup_roundtrip_and_merge() {
        let mut a = mem();
        let k = add(&a, "knowledge", "知识");
        set_knowledge_category(&a, &k.id, "数据库").unwrap();
        let gone = add(&a, "skill", "删掉的");
        delete_note(&a, &gone.id).unwrap();
        ensure_review(&a, "2026-11-29", "2026-W49").unwrap();
        let backup = export_all(&a).unwrap();
        assert_eq!(backup["notes"].as_array().unwrap().len(), 2);

        // 恢复到空库
        let mut b = mem();
        let r = import_merge(&mut b, &backup).unwrap();
        assert_eq!(r, ImportResult { inserted: 2, updated: 0, skipped: 0 });
        assert_eq!(list_notes(&b, None, None, false).unwrap().len(), 1);
        assert_eq!(knowledge_by_category(&b).unwrap()["数据库"].len(), 1);
        assert!(get_review(&b, "2026-11-29").unwrap().is_some());

        // 再导一次：没有变化
        assert_eq!(import_merge(&mut b, &backup).unwrap().skipped, 2);

        // 本地更新后，旧备份不覆盖本地
        std::thread::sleep(std::time::Duration::from_millis(5));
        update_note(&b, &k.id, "knowledge", "本地新内容", "").unwrap();
        import_merge(&mut b, &backup).unwrap();
        assert_eq!(get_note(&b, &k.id).unwrap().unwrap().content, "本地新内容");

        // 备份较新时覆盖本地
        std::thread::sleep(std::time::Duration::from_millis(5));
        update_note(&a, &k.id, "knowledge", "远端更新", "").unwrap();
        let r = import_merge(&mut b, &export_all(&a).unwrap()).unwrap();
        assert_eq!(r.updated, 1);
        assert_eq!(get_note(&b, &k.id).unwrap().unwrap().content, "远端更新");

        assert!(import_merge(&mut b, &serde_json::json!({"format": "x"})).is_err());
    }

    #[test]
    fn action_queue_limit_and_lifecycle() {
        let c = mem();
        let ids: Vec<String> = (0..ACTION_LIMIT).map(|i| add(&c, "action", &format!("行动{i}")).id).collect();
        assert_eq!(open_action_count(&c, None).unwrap(), ACTION_LIMIT);
        // 满了：新建、升级、改分类都被拒绝，错误以 ACTION_FULL 开头
        let e = insert_note(&c, NewNote { category: "action", content: "第六", source_title: "", source_app: "", note: "" }).unwrap_err();
        assert!(e.starts_with(ACTION_FULL));
        let insp = add(&c, "inspiration", "灵感");
        assert!(promote_to_action(&c, &insp.id).unwrap_err().starts_with(ACTION_FULL));
        assert!(update_note(&c, &insp.id, "action", "灵感", "").unwrap_err().starts_with(ACTION_FULL));
        // 改自己的内容不受上限影响
        update_note(&c, &ids[0], "action", "行动0 改", "").unwrap();

        // 完成一条就腾出位置
        let d = set_action_done(&c, &ids[0], true).unwrap();
        assert_eq!(d.status, "done");
        assert!(d.done_at.is_some());
        let p = promote_to_action(&c, &insp.id).unwrap();
        assert_eq!((p.category.as_str(), p.status.as_str()), ("action", "inbox"));
        // 再取消完成会超限
        assert!(set_action_done(&c, &ids[0], false).unwrap_err().starts_with(ACTION_FULL));

        // 置顶区：未完成按加入顺序在前，已完成在后
        let list = list_actions(&c, 10).unwrap();
        assert_eq!(list.len(), 6);
        assert_eq!(list.last().unwrap().id, ids[0]);
        assert!(list[..5].iter().all(|n| n.status != "done"));

        // 降级为灵感：回到待回顾，进入下次周回顾
        let back = demote_to_inspiration(&c, &insp.id).unwrap();
        assert_eq!((back.category.as_str(), back.status.as_str()), ("inspiration", "inbox"));
        assert!(review_items(&c, "inspiration", "2026-W49").unwrap().iter().any(|n| n.id == insp.id));
        // 下一个就办不出现在“全部”列表和回顾里
        assert!(list_notes(&c, None, None, false).unwrap().iter().all(|n| n.category != "action"));
        assert_eq!(list_notes(&c, None, Some("行动"), false).unwrap().len(), 5);
        assert_eq!(list_notes(&c, Some("action"), None, false).unwrap().len(), 5);
    }

    #[test]
    fn planned_inspiration_promoted_leaves_todos() {
        let c = mem();
        let a = add(&c, "inspiration", "灵感");
        plan_inspiration(&c, &a.id, "2026-W49", "周三").unwrap();
        assert_eq!(list_todos(&c).unwrap().len(), 1);
        let p = promote_to_action(&c, &a.id).unwrap();
        assert!(p.plan_text.is_none() && p.review_week.is_none());
        assert!(list_todos(&c).unwrap().is_empty());
        // 已完成的行动改回别的分类：状态重置，不会冒充“已完成的待办”
        set_action_done(&c, &a.id, true).unwrap();
        let n = update_note(&c, &a.id, "inspiration", "灵感", "").unwrap();
        assert_eq!(n.status, "inbox");
        assert!(n.done_at.is_none());
        assert!(list_todos(&c).unwrap().is_empty());
    }

    #[test]
    fn why_note_and_star() {
        let c = mem();
        let n = insert_note(&c, NewNote { category: "knowledge", content: "原文", source_title: "", source_app: "", note: " 3 月考试用 " }).unwrap();
        assert_eq!(n.note, "3 月考试用");
        assert!(!n.starred);
        std::thread::sleep(std::time::Duration::from_millis(5));
        let newer = add(&c, "knowledge", "后记的");
        set_starred(&c, &n.id, true).unwrap();
        let plain = list_notes(&c, None, None, false).unwrap();
        assert_eq!(plain[0].id, newer.id);
        let starred = list_notes(&c, None, None, true).unwrap();
        assert_eq!(starred[0].id, n.id);
        assert!(starred[0].starred);
        assert_eq!(set_note_text(&c, &n.id, "改了").unwrap().note, "改了");
        // 动机也能被搜到
        assert_eq!(list_notes(&c, None, Some("改了"), false).unwrap().len(), 1);
    }

    #[test]
    fn backup_compat_with_new_fields() {
        let a = mem();
        let s = add(&a, "skill", "技能");
        set_starred(&a, &s.id, true).unwrap();
        add(&a, "action", "行动");
        let backup = export_all(&a).unwrap();
        let mut b = mem();
        assert_eq!(import_merge(&mut b, &backup).unwrap().inserted, 2);
        assert!(get_note(&b, &s.id).unwrap().unwrap().starred);
        assert_eq!(open_action_count(&b, None).unwrap(), 1);

        // 0.4 及更早的备份：没有 starred 列
        let mut old = backup.clone();
        for n in old["notes"].as_array_mut().unwrap() {
            n.as_object_mut().unwrap().remove("starred");
            n["id"] = format!("old-{}", n["id"].as_str().unwrap()).into();
        }
        let mut c2 = mem();
        assert_eq!(import_merge(&mut c2, &old).unwrap().inserted, 2);
        assert!(list_notes(&c2, None, None, false).unwrap().iter().all(|n| !n.starred));
    }

    #[test]
    fn v3_database_upgrades_to_v4() {
        // 模拟 0.4 的数据库：只执行前三条迁移，写入数据，再升级
        let mut c = Connection::open_in_memory().unwrap();
        for sql in &MIGRATIONS[..3] {
            c.execute_batch(sql).unwrap();
        }
        c.pragma_update(None, "user_version", 3).unwrap();
        c.execute(
            "INSERT INTO notes (id, category, content, note, created_at, updated_at, status, tags, embedding, embedded_at)
             VALUES ('x', 'skill', '旧技能', '旧备注', 1, 2, 'reviewed', '[\"Rust\"]', X'0000803F', 3)",
            [],
        )
        .unwrap();
        migrate(&mut c).unwrap();
        let n = get_note(&c, "x").unwrap().unwrap();
        assert_eq!((n.content.as_str(), n.note.as_str(), n.status.as_str()), ("旧技能", "旧备注", "reviewed"));
        assert_eq!(n.tags, vec!["Rust"]);
        assert!(!n.starred);
        let row = skills_for_search(&c).unwrap().into_iter().next().unwrap();
        assert_eq!(row.embedding.as_deref(), Some(&[0u8, 0, 128, 63][..]));
        assert_eq!(row.embedded_at, Some(3));
        // 新分类可写入
        add(&c, "action", "行动");
    }

    #[test]
    fn migration_is_idempotent() {
        let mut c = mem();
        migrate(&mut c).unwrap();
        let v: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(v, MIGRATIONS.len() as i64);
    }
}
