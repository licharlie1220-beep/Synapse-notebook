//! 第二期：每周回顾、下周待办、可选的 Gemini 建议。

use crate::schedule::{self, Schedule};
use crate::{ai, db, AppState, CmdResult};
use chrono::{Local, NaiveDateTime};
use serde::Serialize;
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_notification::NotificationExt;

const K_DAY: &str = "review_day";
const K_TIME: &str = "review_time";
const K_ANCHOR: &str = "review_anchor";
const K_PROMPTED: &str = "review_prompted";
const K_SNOOZE: &str = "review_snooze_until";
const K_MODEL: &str = "ai_model";
const DT_FMT: &str = "%Y-%m-%d %H:%M";

fn now() -> NaiveDateTime {
    Local::now().naive_local()
}

fn sched(conn: &rusqlite::Connection) -> Schedule {
    Schedule::parse(db::get_setting(conn, K_DAY).as_deref(), db::get_setting(conn, K_TIME).as_deref())
}

/// 首次运行时记下安装时间：在它之前的计划时间不算“错过”，避免一装好就弹回顾。
pub fn ensure_anchor(conn: &rusqlite::Connection) {
    if db::get_setting(conn, K_ANCHOR).is_none() {
        let _ = db::set_setting(conn, K_ANCHOR, &now().format(DT_FMT).to_string());
    }
}

fn anchor(conn: &rusqlite::Connection) -> NaiveDateTime {
    db::get_setting(conn, K_ANCHOR)
        .and_then(|s| NaiveDateTime::parse_from_str(&s, DT_FMT).ok())
        .unwrap_or_else(now)
}

struct Current {
    period: String,
    target_week: String,
    /// 计划时间已过且还没完成
    due: bool,
    completed: bool,
}

/// 当前应该做的是哪一次回顾：
/// 最近一次计划时间已过、在安装之后、且还没完成 → 就是它（到期）；
/// 否则是下一次（提前做也可以）。
fn current(conn: &rusqlite::Connection) -> Current {
    let s = sched(conn);
    let n = now();
    let last = s.last_due(n);
    let last_p = schedule::period_of(last);
    let last_done = db::get_review(conn, &last_p).ok().flatten().and_then(|r| r.completed_at).is_some();
    let (period, due) = if last >= anchor(conn) && !last_done {
        (last_p, true)
    } else {
        (schedule::period_of(s.next_due(n)), false)
    };
    let date = schedule::parse_period(&period).unwrap();
    let completed = db::get_review(conn, &period).ok().flatten().and_then(|r| r.completed_at).is_some();
    Current { target_week: schedule::target_week(date), period, due, completed }
}

fn current_target_week(state: &State<AppState>) -> String {
    current(&state.db.lock().unwrap()).target_week
}

// ---------- 提醒 ----------

/// 后台每 30 秒检查一次；到点（或开机时发现错过了）就通知并打开回顾页。
pub fn spawn_scheduler(app: AppHandle) {
    std::thread::spawn(move || loop {
        check_due(&app);
        crate::backup::daily_check(&app);
        std::thread::sleep(std::time::Duration::from_secs(30));
    });
}

fn check_due(app: &AppHandle) {
    let state = app.state::<AppState>();
    let should_notify = {
        let conn = state.db.lock().unwrap();
        let cur = current(&conn);
        if !cur.due {
            return;
        }
        let prompted = db::get_setting(&conn, K_PROMPTED).as_deref() == Some(cur.period.as_str());
        let snooze_over = db::get_setting(&conn, K_SNOOZE)
            .and_then(|s| NaiveDateTime::parse_from_str(&s, DT_FMT).ok())
            .map(|t| now() >= t)
            .unwrap_or(false);
        if !prompted || snooze_over {
            let _ = db::set_setting(&conn, K_PROMPTED, &cur.period);
            let _ = db::set_setting(&conn, K_SNOOZE, "");
            true
        } else {
            false
        }
    };
    if should_notify {
        let _ = app
            .notification()
            .builder()
            .title("该做每周回顾了")
            .body("整理这周收集的灵感、技能和知识，给下周排个计划。")
            .show();
        crate::show_main(app, Some("review"));
    }
}

#[tauri::command]
pub fn snooze_review(app: AppHandle, state: State<AppState>, minutes: i64) -> CmdResult<String> {
    let until = now() + chrono::Duration::minutes(minutes.clamp(5, 24 * 60));
    let s = until.format(DT_FMT).to_string();
    db::set_setting(&state.db.lock().unwrap(), K_SNOOZE, &s)?;
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
    }
    Ok(until.format("%H:%M").to_string())
}

// ---------- 回顾状态 ----------

#[derive(Serialize)]
pub struct ReviewState {
    period: String,
    target_week: String,
    target_range: String,
    due: bool,
    completed: bool,
    next_due: String,
    day: u32,
    time: String,
    pending: serde_json::Value,
    ai: AiStatus,
}

#[derive(Serialize)]
pub struct AiStatus {
    configured: bool,
    model: String,
}

fn ai_status_of(conn: &rusqlite::Connection) -> AiStatus {
    AiStatus {
        configured: ai::load_key().is_some(),
        model: db::get_setting(conn, K_MODEL).filter(|m| !m.is_empty()).unwrap_or_else(|| ai::DEFAULT_MODEL.into()),
    }
}

#[tauri::command]
pub fn get_review_state(state: State<AppState>) -> CmdResult<ReviewState> {
    let conn = state.db.lock().unwrap();
    let cur = current(&conn);
    let s = sched(&conn);
    let range = schedule::week_range(&cur.target_week)
        .map(|(a, b)| format!("{} – {}", a.format("%-m/%-d"), b.format("%-m/%-d")))
        .unwrap_or_default();
    let mut pending = serde_json::Map::new();
    for c in db::CATEGORIES {
        pending.insert(c.into(), json!(db::review_items(&conn, c, &cur.target_week)?.len()));
    }
    Ok(ReviewState {
        next_due: s.next_due(now()).format(DT_FMT).to_string(),
        day: s.weekday,
        time: s.time.format("%H:%M").to_string(),
        target_range: range,
        period: cur.period,
        target_week: cur.target_week,
        due: cur.due,
        completed: cur.completed,
        pending: pending.into(),
        ai: ai_status_of(&conn),
    })
}

#[tauri::command]
pub fn set_review_schedule(state: State<AppState>, day: u32, time: String) -> CmdResult<()> {
    if day > 6 {
        return Err("星期无效".into());
    }
    chrono::NaiveTime::parse_from_str(&time, "%H:%M").map_err(|_| "时间格式应为 HH:MM".to_string())?;
    let conn = state.db.lock().unwrap();
    db::set_setting(&conn, K_DAY, &day.to_string())?;
    db::set_setting(&conn, K_TIME, &time)?;
    // 改时间后，从现在起算，不把过去的计划时间当成“错过”
    db::set_setting(&conn, K_ANCHOR, &now().format(DT_FMT).to_string())?;
    Ok(())
}

#[tauri::command]
pub fn review_items(state: State<AppState>, category: String) -> CmdResult<Vec<db::Note>> {
    let tw = current_target_week(&state);
    db::review_items(&state.db.lock().unwrap(), &category, &tw)
}

fn changed(app: &AppHandle) {
    let _ = app.emit_to("main", "notes-changed", ());
}

#[tauri::command]
pub fn plan_inspiration(app: AppHandle, state: State<AppState>, id: String, plan_text: String) -> CmdResult<db::Note> {
    let tw = current_target_week(&state);
    let n = db::plan_inspiration(&state.db.lock().unwrap(), &id, &tw, &plan_text)?;
    changed(&app);
    Ok(n)
}

#[tauri::command]
pub fn keep_for_later(app: AppHandle, state: State<AppState>, id: String) -> CmdResult<db::Note> {
    let n = db::keep_for_later(&state.db.lock().unwrap(), &id)?;
    changed(&app);
    Ok(n)
}

#[tauri::command]
pub fn archive_note(app: AppHandle, state: State<AppState>, id: String) -> CmdResult<db::Note> {
    let n = db::archive_note(&state.db.lock().unwrap(), &id)?;
    changed(&app);
    Ok(n)
}

#[tauri::command]
pub fn set_done(app: AppHandle, state: State<AppState>, id: String, done: bool) -> CmdResult<db::Note> {
    let n = db::set_done(&state.db.lock().unwrap(), &id, done)?;
    changed(&app);
    Ok(n)
}

#[tauri::command]
pub fn set_plan_text(state: State<AppState>, id: String, plan_text: String) -> CmdResult<db::Note> {
    db::set_plan_text(&state.db.lock().unwrap(), &id, &plan_text)
}

#[tauri::command]
pub fn set_skill_tags(app: AppHandle, state: State<AppState>, id: String, tags: Vec<String>) -> CmdResult<db::Note> {
    let n = db::set_skill_tags(&state.db.lock().unwrap(), &id, &tags)?;
    changed(&app);
    Ok(n)
}

#[tauri::command]
pub fn set_knowledge_category(app: AppHandle, state: State<AppState>, id: String, category: String) -> CmdResult<db::Note> {
    let n = db::set_knowledge_category(&state.db.lock().unwrap(), &id, &category)?;
    changed(&app);
    Ok(n)
}

#[tauri::command]
pub fn all_tags(state: State<AppState>) -> CmdResult<Vec<String>> {
    db::all_tags(&state.db.lock().unwrap())
}

#[tauri::command]
pub fn all_knowledge_categories(state: State<AppState>) -> CmdResult<Vec<String>> {
    db::all_knowledge_categories(&state.db.lock().unwrap())
}

#[tauri::command]
pub fn list_todos(state: State<AppState>) -> CmdResult<Vec<db::Note>> {
    db::list_todos(&state.db.lock().unwrap())
}

#[tauri::command]
pub fn list_reviews(state: State<AppState>) -> CmdResult<Vec<db::Review>> {
    db::list_reviews(&state.db.lock().unwrap(), 20)
}

/// 本次回顾处理过的条目（reviewed_at 晚于回顾开始时间）。
fn reviewed_since(conn: &rusqlite::Connection, since: i64) -> CmdResult<Vec<(String, String, String)>> {
    let mut stmt = conn
        .prepare(
            "SELECT category, content, status, plan_text, knowledge_category, tags FROM notes
             WHERE deleted_at IS NULL AND reviewed_at >= ?1 ORDER BY category, reviewed_at",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([since], |r| {
            let cat: String = r.get(0)?;
            let status: String = r.get(2)?;
            let plan: Option<String> = r.get(3)?;
            let kc: Option<String> = r.get(4)?;
            let tags: String = r.get(5)?;
            let outcome = match (cat.as_str(), status.as_str()) {
                ("inspiration", "planned") => format!("排进下周：{}", plan.unwrap_or_default()),
                ("inspiration", "archived") => "丢弃".into(),
                ("inspiration", _) => "先留着".into(),
                ("skill", _) => {
                    let list: Vec<String> = serde_json::from_str(&tags).unwrap_or_default();
                    format!("标签：{}", list.join("、"))
                }
                ("knowledge", _) => format!("分类：{}", kc.unwrap_or_default()),
                _ => status,
            };
            let label = match cat.as_str() { "inspiration" => "灵感", "skill" => "技能", _ => "知识" };
            Ok((label.to_string(), r.get::<_, String>(1)?, outcome))
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

#[derive(Serialize)]
pub struct ReviewProgress {
    review: db::Review,
    handled: Vec<(String, String, String)>,
}

/// 打开回顾页时调用：确保本期回顾记录存在，返回已处理的条目。
#[tauri::command]
pub fn begin_review(state: State<AppState>) -> CmdResult<ReviewProgress> {
    let conn = state.db.lock().unwrap();
    let cur = current(&conn);
    let review = db::ensure_review(&conn, &cur.period, &cur.target_week)?;
    let handled = reviewed_since(&conn, review.created_at)?;
    Ok(ReviewProgress { review, handled })
}

#[tauri::command]
pub fn complete_review(app: AppHandle, state: State<AppState>, summary: String) -> CmdResult<db::Review> {
    let conn = state.db.lock().unwrap();
    let cur = current(&conn);
    let review = db::ensure_review(&conn, &cur.period, &cur.target_week)?;
    let handled = reviewed_since(&conn, review.created_at)?;
    let count = |label: &str, pred: &dyn Fn(&str) -> bool| {
        handled.iter().filter(|(c, _, o)| c == label && pred(o)).count()
    };
    let stats = json!({
        "planned": count("灵感", &|o| o.starts_with("排进下周")),
        "kept": count("灵感", &|o| o == "先留着"),
        "archived": count("灵感", &|o| o == "丢弃"),
        "skills": count("技能", &|_| true),
        "knowledge": count("知识", &|_| true),
    });
    let r = db::complete_review(&conn, &cur.period, summary.trim(), &stats)?;
    let _ = db::set_setting(&conn, K_SNOOZE, "");
    drop(conn);
    changed(&app);
    crate::backup::backup_in_background(&app);
    Ok(r)
}

// ---------- AI（可选） ----------

#[tauri::command]
pub fn ai_status(state: State<AppState>) -> AiStatus {
    ai_status_of(&state.db.lock().unwrap())
}

/// 先用一个极短请求验证，通过才保存。
#[tauri::command]
pub async fn ai_set_key(app: AppHandle, key: String, model: String) -> CmdResult<()> {
    let model = if model.trim().is_empty() { ai::DEFAULT_MODEL.to_string() } else { model.trim().to_string() };
    let key = key.trim().to_string();
    let key = if key.is_empty() { ai::load_key().ok_or("请填写 API 密钥")? } else { key };
    let (k, m) = (key.clone(), model.clone());
    tauri::async_runtime::spawn_blocking(move || ai::test(&k, &m)).await.map_err(|e| e.to_string())??;
    ai::save_key(&key)?;
    db::set_setting(&app.state::<AppState>().db.lock().unwrap(), K_MODEL, &model)?;
    Ok(())
}

#[tauri::command]
pub fn ai_clear_key() -> CmdResult<()> {
    ai::delete_key()
}

fn ai_ctx(app: &AppHandle) -> CmdResult<(String, String)> {
    let key = ai::load_key().ok_or("未配置 Gemini 密钥")?;
    let model = ai_status_of(&app.state::<AppState>().db.lock().unwrap()).model;
    Ok((key, model))
}

fn load_notes(app: &AppHandle, ids: &[String]) -> CmdResult<Vec<db::Note>> {
    db::get_notes(&app.state::<AppState>().db.lock().unwrap(), ids)
}

/// 返回与 ids 一一对应的建议标签。只给建议，不写库，由用户确认后保存。
#[tauri::command]
pub async fn ai_suggest_tags(app: AppHandle, ids: Vec<String>) -> CmdResult<Vec<Vec<String>>> {
    let (key, model) = ai_ctx(&app)?;
    let notes = load_notes(&app, &ids)?;
    let existing = db::all_tags(&app.state::<AppState>().db.lock().unwrap())?;
    tauri::async_runtime::spawn_blocking(move || {
        let items: Vec<ai::Item> = notes.iter().map(|n| ai::Item { content: &n.content, note: &n.note }).collect();
        ai::suggest_skill_tags(&key, &model, &items, &existing)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn ai_suggest_categories(app: AppHandle, ids: Vec<String>) -> CmdResult<Vec<String>> {
    let (key, model) = ai_ctx(&app)?;
    let notes = load_notes(&app, &ids)?;
    let existing = db::all_knowledge_categories(&app.state::<AppState>().db.lock().unwrap())?;
    tauri::async_runtime::spawn_blocking(move || {
        let items: Vec<ai::Item> = notes.iter().map(|n| ai::Item { content: &n.content, note: &n.note }).collect();
        ai::suggest_knowledge_categories(&key, &model, &items, &existing)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn ai_summary(app: AppHandle) -> CmdResult<String> {
    let (key, model) = ai_ctx(&app)?;
    let handled = {
        let state = app.state::<AppState>();
        let conn = state.db.lock().unwrap();
        let cur = current(&conn);
        let review = db::ensure_review(&conn, &cur.period, &cur.target_week)?;
        reviewed_since(&conn, review.created_at)?
    };
    if handled.is_empty() {
        return Err("这次回顾还没有处理任何条目。".into());
    }
    let digest = ai::digest(&handled);
    tauri::async_runtime::spawn_blocking(move || ai::weekly_summary(&key, &model, &digest))
        .await
        .map_err(|e| e.to_string())?
}
