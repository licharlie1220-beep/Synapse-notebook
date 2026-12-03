//! 备份到本地文件夹。把这个文件夹设在 Google Drive 桌面版（或 OneDrive、坚果云）的
//! 同步目录里，就由同步软件负责上云，本程序不需要任何账号授权。
//!
//! 目录结构：<所选文件夹>/Synapse 笔记/
//!   备份.json                 全部数据（含软删除记录），可用于恢复
//!   历史/备份-YYYY-MM-DD.json 每天一份，保留最近 14 份
//!   知识/<分类>.md            每个知识分类一个可直接阅读的文档

use crate::{db, AppState, CmdResult};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;

pub const K_DIR: &str = "backup_dir";
const K_LAST: &str = "backup_last";
const K_LAST_DAY: &str = "backup_last_day";
const K_LAST_ERR: &str = "backup_last_error";
const ROOT_NAME: &str = "Synapse 笔记";
const BACKUP_NAME: &str = "备份.json";
const KEEP_HISTORY: usize = 14;

/// Windows 文件名不允许的字符换成下划线。
pub fn safe_name(s: &str) -> String {
    let t: String = s
        .chars()
        .map(|c| if "\\/:*?\"<>|".contains(c) || c.is_control() { '_' } else { c })
        .collect();
    let t = t.trim().trim_end_matches('.').trim().to_string();
    if t.is_empty() { "未命名".into() } else { t.chars().take(60).collect() }
}

pub fn knowledge_markdown(cat: &str, notes: &[db::Note], now: &str) -> String {
    let mut md = format!(
        "# {cat}\n\n> 由 Synapse 笔记自动生成，更新于 {now}。共 {} 条。请勿在这里修改，下次备份会覆盖。\n",
        notes.len()
    );
    for n in notes {
        let date = chrono::DateTime::from_timestamp_millis(n.created_at)
            .map(|d| d.with_timezone(&chrono::Local).format("%Y-%m-%d").to_string())
            .unwrap_or_default();
        let src: Vec<&str> = [n.source_app.as_str(), n.source_title.as_str()].into_iter().filter(|s| !s.is_empty()).collect();
        let src = if src.is_empty() { String::new() } else { format!(" · 来自 {}", src.join(" · ")) };
        md.push_str(&format!("\n---\n\n**{date}**{src}\n\n{}\n", n.content));
        if !n.note.is_empty() {
            md.push_str(&format!("\n> 备注：{}\n", n.note.replace('\n', "\n> ")));
        }
    }
    md
}

/// 写文件：先写临时文件再改名，避免同步软件读到写了一半的文件。
fn write_atomic(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, data)?;
    fs::rename(&tmp, path)
}

#[derive(Serialize, Debug)]
pub struct BackupResult {
    pub at: String,
    pub notes: usize,
    pub categories: usize,
    pub path: String,
}

/// 纯文件操作，便于测试。
pub fn write_backup(dir: &Path, export: &serde_json::Value, knowledge: &std::collections::BTreeMap<String, Vec<db::Note>>, now: chrono::NaiveDateTime) -> Result<BackupResult, String> {
    if !dir.is_dir() {
        return Err(format!("备份文件夹不存在：{}", dir.display()));
    }
    let root = dir.join(ROOT_NAME);
    let kn = root.join("知识");
    let hist = root.join("历史");
    for d in [&root, &kn, &hist] {
        fs::create_dir_all(d).map_err(|e| format!("无法创建 {}：{e}", d.display()))?;
    }
    // 防线：本机一条笔记都没有（例如数据被误删、刚重装），而已有备份里有笔记时，不覆盖它。
    // 否则每天的自动备份会在 30 秒内用空数据把唯一的备份冲掉。
    let local_empty = export["notes"].as_array().map(|a| a.is_empty()).unwrap_or(true);
    if local_empty {
        let existing = fs::read(root.join(BACKUP_NAME))
            .ok()
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
            .and_then(|v| v["notes"].as_array().map(|a| a.len()))
            .unwrap_or(0);
        if existing > 0 {
            return Err(format!(
                "本机还没有任何笔记，而备份里有 {existing} 条。为避免覆盖，本次没有备份。如需找回，请点“从备份恢复”。"
            ));
        }
    }
    let data = serde_json::to_vec_pretty(export).map_err(|e| e.to_string())?;
    write_atomic(&root.join(BACKUP_NAME), &data).map_err(|e| format!("写入备份失败：{e}"))?;
    write_atomic(&hist.join(format!("备份-{}.json", now.format("%Y-%m-%d"))), &data).map_err(|e| format!("写入历史备份失败：{e}"))?;

    // 只保留最近的若干份历史
    let mut olds: Vec<PathBuf> = fs::read_dir(&hist)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.file_name().and_then(|n| n.to_str()).map(|n| n.starts_with("备份-") && n.ends_with(".json")).unwrap_or(false))
        .collect();
    olds.sort();
    if olds.len() > KEEP_HISTORY {
        for p in &olds[..olds.len() - KEEP_HISTORY] {
            let _ = fs::remove_file(p);
        }
    }

    let stamp = now.format("%Y-%m-%d %H:%M").to_string();
    let mut wanted = std::collections::HashSet::new();
    for (cat, notes) in knowledge {
        let name = format!("{}.md", safe_name(cat));
        write_atomic(&kn.join(&name), knowledge_markdown(cat, notes, &stamp).as_bytes()).map_err(|e| format!("写入 {name} 失败：{e}"))?;
        wanted.insert(name);
    }
    // 分类合并或删空后，删掉旧文档（只动 .md，不碰用户自己放进来的其他文件）
    for e in fs::read_dir(&kn).map_err(|e| e.to_string())?.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if name.ends_with(".md") && !wanted.contains(&name) {
            let _ = fs::remove_file(e.path());
        }
    }
    Ok(BackupResult {
        at: stamp,
        notes: export["notes"].as_array().map(|a| a.len()).unwrap_or(0),
        categories: knowledge.len(),
        path: root.display().to_string(),
    })
}

fn configured_dir(conn: &rusqlite::Connection) -> Option<PathBuf> {
    db::get_setting(conn, K_DIR).filter(|s| !s.is_empty()).map(PathBuf::from)
}

pub fn backup(app: &AppHandle) -> CmdResult<BackupResult> {
    let state = app.state::<AppState>();
    let (dir, export, knowledge) = {
        let conn = state.db.lock().unwrap();
        (
            configured_dir(&conn).ok_or("还没有选择备份文件夹。")?,
            db::export_all(&conn)?,
            db::knowledge_by_category(&conn)?,
        )
    };
    let now = chrono::Local::now().naive_local();
    let r = write_backup(&dir, &export, &knowledge, now);
    let conn = state.db.lock().unwrap();
    match &r {
        Ok(res) => {
            let _ = db::set_setting(&conn, K_LAST, &res.at);
            let _ = db::set_setting(&conn, K_LAST_DAY, &now.format("%Y-%m-%d").to_string());
            let _ = db::set_setting(&conn, K_LAST_ERR, "");
        }
        Err(e) => {
            let _ = db::set_setting(&conn, K_LAST_ERR, e);
        }
    }
    r
}

/// 后台备份（周回顾完成后、每天一次）。失败只记录，在设置页显示。
pub fn backup_in_background(app: &AppHandle) {
    if configured_dir(&app.state::<AppState>().db.lock().unwrap()).is_none() {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let r = backup(&app);
        let _ = app.emit_to("main", "backup-done", serde_json::json!({ "ok": r.is_ok(), "error": r.err() }));
    });
}

/// 由提醒线程定期调用：今天还没备份过就备份一次。
pub fn daily_check(app: &AppHandle) {
    // 失败后（例如移动硬盘没插）一小时内不重试
    static LAST_TRY: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
    if LAST_TRY.lock().unwrap().map(|t| t.elapsed().as_secs() < 3600).unwrap_or(false) {
        return;
    }
    let due = {
        let st = app.state::<AppState>();
        let conn = st.db.lock().unwrap();
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        configured_dir(&conn).is_some() && db::get_setting(&conn, K_LAST_DAY).as_deref() != Some(today.as_str())
    };
    if due {
        *LAST_TRY.lock().unwrap() = Some(std::time::Instant::now());
        let _ = backup(app);
    }
}

// ---------- 命令 ----------

#[derive(Serialize)]
pub struct BackupStatus {
    dir: Option<String>,
    last: Option<String>,
    last_error: Option<String>,
}

#[tauri::command]
pub fn backup_status(state: State<AppState>) -> BackupStatus {
    let conn = state.db.lock().unwrap();
    BackupStatus {
        dir: configured_dir(&conn).map(|p| p.display().to_string()),
        last: db::get_setting(&conn, K_LAST).filter(|s| !s.is_empty()),
        last_error: db::get_setting(&conn, K_LAST_ERR).filter(|s| !s.is_empty()),
    }
}

/// 弹出系统的“选择文件夹”对话框。返回选中的路径，取消则为 None。
#[tauri::command]
pub async fn backup_choose_dir(app: AppHandle) -> CmdResult<Option<String>> {
    let picked = tauri::async_runtime::spawn_blocking(move || {
        let p = app.dialog().file().set_title("选择备份文件夹（建议选 Google Drive 的同步文件夹）").blocking_pick_folder();
        let path = p.and_then(|f| f.into_path().ok());
        if let Some(path) = &path {
            db::set_setting(&app.state::<AppState>().db.lock().unwrap(), K_DIR, &path.display().to_string())?;
        }
        Ok::<_, String>(path.map(|p| p.display().to_string()))
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok(picked)
}

#[tauri::command]
pub fn backup_clear_dir(state: State<AppState>) -> CmdResult<()> {
    db::set_setting(&state.db.lock().unwrap(), K_DIR, "")
}

#[tauri::command]
pub async fn backup_now(app: AppHandle) -> CmdResult<BackupResult> {
    tauri::async_runtime::spawn_blocking(move || backup(&app)).await.map_err(|e| e.to_string())?
}

/// 从备份文件夹里的 备份.json 合并恢复。
#[tauri::command]
pub async fn backup_restore(app: AppHandle) -> CmdResult<db::ImportResult> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let dir = configured_dir(&state.db.lock().unwrap()).ok_or("还没有选择备份文件夹。")?;
        let file = dir.join(ROOT_NAME).join(BACKUP_NAME);
        let bytes = fs::read(&file).map_err(|_| format!("在 {} 没有找到备份。如果刚换电脑，请等同步软件下载完再试。", file.display()))?;
        let v: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| format!("备份文件损坏：{e}"))?;
        let r = db::import_merge(&mut state.db.lock().unwrap(), &v)?;
        let _ = app.emit_to("main", "notes-changed", ());
        Ok(r)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_local_never_overwrites_nonempty_backup() {
        let dir = std::env::temp_dir().join(format!("synapse-guard-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let now = chrono::NaiveDate::from_ymd_opt(2026, 12, 3).unwrap().and_hms_opt(0, 0, 0).unwrap();
        let full = serde_json::json!({"format": "synapse-notebook-backup", "notes": [{"id": "a"}], "reviews": []});
        let empty = serde_json::json!({"format": "synapse-notebook-backup", "notes": [], "reviews": []});
        let kn = Default::default();
        // 没有旧备份时，空库也可以写（新用户第一次备份）
        let fresh = dir.join("fresh");
        fs::create_dir_all(&fresh).unwrap();
        assert!(write_backup(&fresh, &empty, &kn, now).is_ok());
        // 已有非空备份时，空库被拒绝，原文件不变
        write_backup(&dir, &full, &kn, now).unwrap();
        let err = write_backup(&dir, &empty, &kn, now).unwrap_err();
        assert!(err.contains("没有备份"));
        let kept: serde_json::Value =
            serde_json::from_slice(&fs::read(dir.join(ROOT_NAME).join(BACKUP_NAME)).unwrap()).unwrap();
        assert_eq!(kept["notes"].as_array().unwrap().len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    fn note(content: &str, cat: &str) -> db::Note {
        db::Note {
            id: content.into(),
            category: "knowledge".into(),
            content: content.into(),
            note: "第二行\n第三行".into(),
            source_title: "SQLite 文档".into(),
            source_app: "chrome.exe".into(),
            source_url: None,
            created_at: 0,
            updated_at: 0,
            status: "reviewed".into(),
            review_week: None,
            plan_text: None,
            knowledge_category: Some(cat.into()),
            tags: vec![],
            done_at: None,
            reviewed_at: None,
            starred: false,
            ai_summary: None,
            relevance: None,
        }
    }

    #[test]
    fn safe_names() {
        assert_eq!(safe_name("C/C++: 指针?"), "C_C++_ 指针_");
        assert_eq!(safe_name("  ..."), "未命名");
    }

    #[test]
    fn markdown_has_items_and_notes() {
        let md = knowledge_markdown("数据库", &[note("WAL 允许读写并发", "数据库")], "2026-11-28 10:00");
        assert!(md.starts_with("# 数据库"));
        assert!(md.contains("共 1 条"));
        assert!(md.contains("来自 chrome.exe · SQLite 文档"));
        assert!(md.contains("> 备注：第二行\n> 第三行"));
    }

    #[test]
    fn writes_files_prunes_history_and_stale_categories() {
        let dir = std::env::temp_dir().join(format!("synapse-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let export = serde_json::json!({ "format": "synapse-notebook-backup", "notes": [1, 2] });
        let mut kn = std::collections::BTreeMap::new();
        kn.insert("数据库".to_string(), vec![note("a", "数据库")]);
        kn.insert("C/C++".to_string(), vec![note("b", "C/C++")]);
        let root = dir.join(ROOT_NAME);
        fs::create_dir_all(root.join("知识")).unwrap();
        fs::write(root.join("知识").join("旧分类.md"), "x").unwrap();
        fs::write(root.join("知识").join("我的笔记.txt"), "keep").unwrap();

        for day in 1..=16 {
            let now = chrono::NaiveDate::from_ymd_opt(2026, 11, day).unwrap().and_hms_opt(20, 0, 0).unwrap();
            let r = write_backup(&dir, &export, &kn, now).unwrap();
            assert_eq!((r.notes, r.categories), (2, 2));
        }
        assert!(root.join(BACKUP_NAME).exists());
        assert!(root.join("知识").join("数据库.md").exists());
        assert!(root.join("知识").join("C_C++.md").exists());
        assert!(!root.join("知识").join("旧分类.md").exists());
        assert!(root.join("知识").join("我的笔记.txt").exists());
        let hist = fs::read_dir(root.join("历史")).unwrap().count();
        assert_eq!(hist, KEEP_HISTORY);
        assert!(!root.join("历史").join("备份-2026-11-01.json").exists());
        assert!(root.join("历史").join("备份-2026-11-16.json").exists());

        assert!(write_backup(&dir.join("不存在"), &export, &kn, chrono::Local::now().naive_local()).is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}
