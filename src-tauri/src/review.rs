//! 第二期：每周回顾、下周待办、可选的 AI 建议。

use crate::i18n::{self, Lang};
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
const K_PROVIDER: &str = "ai_provider";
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
    let notify_lang = {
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
            Some(i18n::current(&conn))
        } else {
            None
        }
    };
    if let Some(lang) = notify_lang {
        let _ = app
            .notification()
            .builder()
            .title(lang.pick("该做每周回顾了", "Time for your weekly review"))
            .body(lang.pick(
                "整理这周收集的灵感、技能和知识，给下周排个计划。",
                "Sort through the ideas, skills, and knowledge you saved this week and plan next week.",
            ))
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
pub struct ProviderStatus {
    id: &'static str,
    name: &'static str,
    configured: bool,
    model: String,
    base_url: String,
    embed_model: String,
    can_embed: bool,
}

#[derive(Serialize)]
pub struct AiStatus {
    /// 当前选用的服务是否已配置密钥
    configured: bool,
    provider: &'static str,
    name: &'static str,
    model: String,
    can_embed: bool,
    auto_summarize: bool,
    providers: Vec<ProviderStatus>,
}

// 每个服务的设置分开存，切换服务不会丢掉另一个的配置。Gemini 的模型名沿用旧键 ai_model。
fn model_key(p: ai::Provider) -> String {
    match p {
        ai::Provider::Gemini => "ai_model".into(),
        _ => format!("ai_model.{}", p.id()),
    }
}

fn setting_or(conn: &rusqlite::Connection, key: &str, default: &str) -> String {
    db::get_setting(conn, key).filter(|v| !v.trim().is_empty()).unwrap_or_else(|| default.to_string())
}

fn current_provider(conn: &rusqlite::Connection) -> ai::Provider {
    db::get_setting(conn, K_PROVIDER).and_then(|p| ai::Provider::parse(&p)).unwrap_or(ai::Provider::Gemini)
}

/// 某个服务的配置（不含密钥）。
fn config_of(conn: &rusqlite::Connection, p: ai::Provider, key: String) -> ai::Config {
    let (base_url, embed_model) = match p {
        ai::Provider::OpenAi => (setting_or(conn, "ai_base_url.openai", ""), setting_or(conn, "ai_embed_model.openai", "")),
        _ => (p.default_base_url().to_string(), String::new()),
    };
    ai::Config { provider: p, key, model: setting_or(conn, &model_key(p), p.default_model()), base_url, embed_model }
}

/// 当前服务的完整配置；没配置密钥时返回 None，所有流程走手动。
pub fn ai_config(conn: &rusqlite::Connection) -> Option<ai::Config> {
    let p = current_provider(conn);
    let key = ai::load_key(p)?;
    Some(config_of(conn, p, key))
}

fn ai_status_of(conn: &rusqlite::Connection) -> AiStatus {
    let lang = i18n::current(conn);
    let cur = current_provider(conn);
    let providers: Vec<ProviderStatus> = ai::PROVIDERS
        .iter()
        .map(|&p| {
            let c = config_of(conn, p, String::new());
            ProviderStatus {
                id: p.id(),
                name: p.name_for(lang),
                configured: ai::load_key(p).is_some(),
                can_embed: c.can_embed(),
                model: c.model,
                base_url: c.base_url,
                embed_model: c.embed_model,
            }
        })
        .collect();
    let me = providers.iter().find(|s| s.id == cur.id()).expect("provider listed");
    AiStatus {
        configured: me.configured,
        provider: cur.id(),
        name: cur.name_for(lang),
        model: me.model.clone(),
        can_embed: me.can_embed,
        auto_summarize: db::get_auto_summarize(conn),
        providers,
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
    for c in db::REVIEW_CATEGORIES {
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
/// 返回 (cat_key, status, display_label, content, outcome)。
fn reviewed_since_raw(conn: &rusqlite::Connection, since: i64, lang: Lang) -> CmdResult<Vec<(String, String, String, String, String)>> {
    let mut stmt = conn
        .prepare(
            "SELECT category, content, status, plan_text, knowledge_category, tags FROM notes
             WHERE deleted_at IS NULL AND reviewed_at >= ?1 ORDER BY category, reviewed_at",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([since], |r| {
            let cat: String = r.get(0)?;
            let content: String = r.get(1)?;
            let status: String = r.get(2)?;
            let plan: Option<String> = r.get(3)?;
            let kc: Option<String> = r.get(4)?;
            let tags: String = r.get(5)?;
            let outcome = match (cat.as_str(), status.as_str()) {
                ("inspiration", "planned") => {
                    let p = plan.unwrap_or_default();
                    if lang.is_en() {
                        if p.is_empty() { "Planned for next week".into() } else { format!("Planned: {p}") }
                    } else {
                        format!("排进下周：{p}")
                    }
                }
                ("inspiration", "archived") => lang.pick("丢弃", "Discarded").into(),
                ("inspiration", _) => lang.pick("先留着", "Kept for later").into(),
                ("skill", _) => {
                    let list: Vec<String> = serde_json::from_str(&tags).unwrap_or_default();
                    if lang.is_en() {
                        format!("Tags: {}", list.join(", "))
                    } else {
                        format!("标签：{}", list.join("、"))
                    }
                }
                ("knowledge", _) => {
                    let c = kc.unwrap_or_default();
                    if lang.is_en() { format!("Category: {c}") } else { format!("分类：{c}") }
                }
                ("action", _) => lang.pick("升级为“下一个就办”", "Promoted to Next Action").into(),
                _ => status.clone(),
            };
            let label = match cat.as_str() {
                "inspiration" => lang.pick("灵感", "Idea"),
                "skill" => lang.pick("技能", "Skill"),
                "action" => lang.pick("下一个就办", "Next Action"),
                _ => lang.pick("知识", "Knowledge"),
            };
            Ok((cat, status, label.to_string(), content, outcome))
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

fn reviewed_since(conn: &rusqlite::Connection, since: i64, lang: Lang) -> CmdResult<Vec<(String, String, String)>> {
    Ok(reviewed_since_raw(conn, since, lang)?
        .into_iter()
        .map(|(_, _, label, content, outcome)| (label, content, outcome))
        .collect())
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
    let lang = i18n::current(&conn);
    let cur = current(&conn);
    let review = db::ensure_review(&conn, &cur.period, &cur.target_week)?;
    let handled = reviewed_since(&conn, review.created_at, lang)?;
    Ok(ReviewProgress { review, handled })
}

#[tauri::command]
pub fn complete_review(app: AppHandle, state: State<AppState>, summary: String) -> CmdResult<db::Review> {
    let conn = state.db.lock().unwrap();
    let lang = i18n::current(&conn);
    let cur = current(&conn);
    let review = db::ensure_review(&conn, &cur.period, &cur.target_week)?;
    let handled = reviewed_since_raw(&conn, review.created_at, lang)?;
    let count = |cat: &str, pred: &dyn Fn(&str) -> bool| {
        handled.iter().filter(|(c, st, _, _, _)| c == cat && pred(st)).count()
    };
    let stats = json!({
        "planned": count("inspiration", &|st| st == "planned"),
        "kept": count("inspiration", &|st| st != "planned" && st != "archived"),
        "archived": count("inspiration", &|st| st == "archived"),
        "promoted": count("action", &|_| true),
        "skills": count("skill", &|_| true),
        "knowledge": count("knowledge", &|_| true),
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

/// 先用一个极短请求验证，通过才保存，并切换为当前服务。密钥留空表示沿用已保存的。
#[tauri::command]
pub async fn ai_set_key(
    app: AppHandle,
    provider: String,
    key: String,
    model: String,
    base_url: Option<String>,
    embed_model: Option<String>,
) -> CmdResult<()> {
    let lang = i18n::current(&app.state::<AppState>().db.lock().unwrap());
    let p = ai::Provider::parse(&provider).ok_or_else(|| lang.pick("未知的 AI 服务", "Unknown AI provider"))?;
    let key = key.trim().to_string();
    let key = if key.is_empty() {
        ai::load_key(p).ok_or_else(|| lang.pick("请填写 API 密钥", "Please enter an API key"))?
    } else {
        key
    };
    let model = model.trim();
    let cfg = ai::Config {
        provider: p,
        key: key.clone(),
        model: if model.is_empty() { p.default_model().to_string() } else { model.to_string() },
        base_url: match p {
            ai::Provider::OpenAi => base_url.unwrap_or_default().trim().to_string(),
            _ => p.default_base_url().to_string(),
        },
        embed_model: match p {
            ai::Provider::OpenAi => embed_model.unwrap_or_default().trim().to_string(),
            _ => String::new(),
        },
    };
    if p == ai::Provider::OpenAi && cfg.base_url.is_empty() {
        return Err(lang.pick("请填写接口地址。", "Please enter an endpoint URL.").into());
    }
    let c2 = cfg.clone();
    tauri::async_runtime::spawn_blocking(move || ai::test(&c2, lang)).await.map_err(|e| e.to_string())??;
    ai::save_key(p, &key, lang)?;
    let state = app.state::<AppState>();
    let conn = state.db.lock().unwrap();
    db::set_setting(&conn, &model_key(p), &cfg.model)?;
    if p == ai::Provider::OpenAi {
        db::set_setting(&conn, "ai_base_url.openai", &cfg.base_url)?;
        db::set_setting(&conn, "ai_embed_model.openai", &cfg.embed_model)?;
    }
    db::set_setting(&conn, K_PROVIDER, p.id())?;
    Ok(())
}

/// 删除某个服务的密钥。
#[tauri::command]
pub fn ai_clear_key(state: State<AppState>, provider: String) -> CmdResult<()> {
    let lang = i18n::current(&state.db.lock().unwrap());
    ai::delete_key(ai::Provider::parse(&provider).ok_or_else(|| lang.pick("未知的 AI 服务", "Unknown AI provider"))?, lang)
}

fn ai_ctx(app: &AppHandle) -> CmdResult<(ai::Config, Lang)> {
    let state = app.state::<AppState>();
    let conn = state.db.lock().unwrap();
    let lang = i18n::current(&conn);
    let cfg = ai_config(&conn).ok_or_else(|| lang.pick("未配置 AI 服务", "AI service is not configured").to_string())?;
    Ok((cfg, lang))
}

fn load_notes(app: &AppHandle, ids: &[String]) -> CmdResult<Vec<db::Note>> {
    db::get_notes(&app.state::<AppState>().db.lock().unwrap(), ids)
}

/// 返回与 ids 一一对应的建议标签。只给建议，不写库，由用户确认后保存。
#[tauri::command]
pub async fn ai_suggest_tags(app: AppHandle, ids: Vec<String>) -> CmdResult<Vec<Vec<String>>> {
    let (cfg, lang) = ai_ctx(&app)?;
    let notes = load_notes(&app, &ids)?;
    let existing = db::all_tags(&app.state::<AppState>().db.lock().unwrap())?;
    tauri::async_runtime::spawn_blocking(move || {
        let items: Vec<ai::Item> = notes.iter().map(|n| ai::Item { content: &n.content, note: &n.note }).collect();
        ai::suggest_skill_tags(&cfg, &items, &existing, lang)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn ai_suggest_categories(app: AppHandle, ids: Vec<String>) -> CmdResult<Vec<String>> {
    let (cfg, lang) = ai_ctx(&app)?;
    let notes = load_notes(&app, &ids)?;
    let existing = db::all_knowledge_categories(&app.state::<AppState>().db.lock().unwrap())?;
    tauri::async_runtime::spawn_blocking(move || {
        let items: Vec<ai::Item> = notes.iter().map(|n| ai::Item { content: &n.content, note: &n.note }).collect();
        ai::suggest_knowledge_categories(&cfg, &items, &existing, lang)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn ai_summary(app: AppHandle) -> CmdResult<String> {
    let (cfg, lang) = ai_ctx(&app)?;
    let handled = {
        let state = app.state::<AppState>();
        let conn = state.db.lock().unwrap();
        let cur = current(&conn);
        let review = db::ensure_review(&conn, &cur.period, &cur.target_week)?;
        reviewed_since(&conn, review.created_at, lang)?
    };
    if handled.is_empty() {
        return Err(lang.pick("这次回顾还没有处理任何条目。", "No items have been processed in this review yet.").into());
    }
    let digest = ai::digest(&handled);
    tauri::async_runtime::spawn_blocking(move || ai::weekly_summary(&cfg, &digest, lang))
        .await
        .map_err(|e| e.to_string())?
}
