mod ai;
mod db;
mod i18n;
mod review;
mod schedule;
mod search;
mod skills;
mod backup;
mod selection;

use i18n::Lang;
use selection::Capture;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, State, WindowEvent};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt as _};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

const DEFAULT_HOTKEY: &str = "Ctrl+Alt+KeyQ";
const HOTKEY_KEY: &str = "hotkey";
const DEFAULT_SEARCH_HOTKEY: &str = "Ctrl+Alt+KeyS";
const SEARCH_HOTKEY_KEY: &str = "search_hotkey";
const AUTOSTART_ARG: &str = "--autostart";

#[derive(Serialize, Clone, Default)]
struct BackfillStatus {
    running: bool,
    done: usize,
    total: usize,
    enriched: usize,
    stopped: bool,
    error: Option<String>,
}

pub(crate) struct AppState {
    db: Mutex<rusqlite::Connection>,
    /// 当前生效的快捷键字符串（与设置中保存的一致）
    hotkey: Mutex<String>,
    /// 技能检索快捷键：选中任务描述后按下，直接检索相关技能
    search_hotkey: Mutex<String>,
    /// 启动时注册快捷键失败的原因，显示在设置页
    hotkey_error: Mutex<Option<String>>,
    pending: Mutex<Option<Capture>>,
    /// 检索快捷键取到的任务描述，主窗口加载时来取
    pending_query: Mutex<Option<String>>,
    capturing: AtomicBool,
    /// 旧笔记摘要补生成：中断标志与进度状态
    backfill_cancel: AtomicBool,
    backfill_state: Mutex<BackfillStatus>,
    /// 历史笔记向量后台补算运行标志（防止重复启动）
    embedding_running: AtomicBool,
}

pub(crate) type CmdResult<T> = Result<T, String>;

fn current_lang(app: &AppHandle) -> Lang {
    let st = app.state::<AppState>();
    let conn = st.db.lock().unwrap();
    i18n::current(&conn)
}

// ---------- 快捷键 ----------

fn parse_hotkey(s: &str) -> CmdResult<Shortcut> {
    s.parse::<Shortcut>().map_err(|e| format!("Invalid hotkey ({s}): {e}"))
}

fn register_hotkey(app: &AppHandle, s: &str) -> CmdResult<()> {
    let sc = parse_hotkey(s)?;
    let lang = current_lang(app);
    app.global_shortcut().register(sc).map_err(|e| {
        if lang.is_en() {
            format!("Failed to register \"{s}\". It may already be in use by another app. ({e})")
        } else {
            format!("“{s}” 注册失败，很可能已被其他程序占用，请换一个组合。（{e}）")
        }
    })
}

fn unregister_hotkey(app: &AppHandle, s: &str) {
    if let Ok(sc) = parse_hotkey(s) {
        let _ = app.global_shortcut().unregister(sc);
    }
}

fn is_search_shortcut(app: &AppHandle, sc: &Shortcut) -> bool {
    let s = app.state::<AppState>().search_hotkey.lock().unwrap().clone();
    parse_hotkey(&s).map(|x| x == *sc).unwrap_or(false)
}

/// 检索快捷键：取选中的文字，打开“找技能”页并直接检索。
fn on_search_hotkey(app: &AppHandle) {
    let state = app.state::<AppState>();
    if state.capturing.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let lang = current_lang(&app);
        let cap = selection::capture(lang);
        append_capture_log(&app, &cap);
        app.state::<AppState>().capturing.store(false, Ordering::SeqCst);
        match cap.text {
            Some(t) => {
                *app.state::<AppState>().pending_query.lock().unwrap() = Some(t.clone());
                show_main(&app, Some("skills"));
                let _ = app.emit_to("main", "skill-query", t);
            }
            None => show_capture(&app, cap),
        }
    });
}

fn on_hotkey(app: &AppHandle) {
    let state = app.state::<AppState>();
    if state.capturing.swap(true, Ordering::SeqCst) {
        return; // 上一次还没结束
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let lang = current_lang(&app);
        let cap = selection::capture(lang);
        append_capture_log(&app, &cap);
        show_capture(&app, cap);
        app.state::<AppState>().capturing.store(false, Ordering::SeqCst);
    });
}

/// 每次取词追加一行到 capture.log（不记录选中的正文），超过 256KB 时清空重来。
fn append_capture_log(app: &AppHandle, cap: &Capture) {
    use std::io::Write;
    let Ok(dir) = app.path().app_data_dir() else { return };
    let path = dir.join("capture.log");
    if std::fs::metadata(&path).map(|m| m.len() > 256 * 1024).unwrap_or(false) {
        let _ = std::fs::remove_file(&path);
    }
    let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) else { return };
    let result = match &cap.text {
        Some(t) => format!("ok {} chars", t.chars().count()),
        None => "FAIL".to_string(),
    };
    let _ = writeln!(f, "{}\t{}\t{}\t{}", db::now_ms(), cap.source_app, result, cap.log);
}

fn show_capture(app: &AppHandle, cap: Capture) {
    let Some(win) = app.get_webview_window("capture") else { return };
    *app.state::<AppState>().pending.lock().unwrap() = Some(cap.clone());

    // 弹窗出现在鼠标右下方，超出屏幕时往回收
    if let Ok(cursor) = app.cursor_position() {
        let (cx, cy) = (cursor.x, cursor.y);
        let monitor = app.monitor_from_point(cx, cy).ok().flatten();
        let scale = monitor.as_ref().map(|m| m.scale_factor()).unwrap_or(1.0);
        let (w, h) = (400.0 * scale, 236.0 * scale);
        let (mut x, mut y) = (cx + 12.0 * scale, cy + 16.0 * scale);
        if let Some(m) = monitor {
            let (mx, my) = (m.position().x as f64, m.position().y as f64);
            let (mw, mh) = (m.size().width as f64, m.size().height as f64);
            if x + w > mx + mw { x = (cx - w - 12.0 * scale).max(mx); }
            if y + h > my + mh { y = (cy - h - 16.0 * scale).max(my); }
        }
        let _ = win.set_position(PhysicalPosition::new(x as i32, y as i32));
    }
    let _ = win.emit_to("capture", "capture", &cap);
    let _ = win.show();
    let _ = win.set_focus();
}

pub(crate) fn show_main(app: &AppHandle, page: Option<&str>) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        if let Some(p) = page {
            let _ = win.emit_to("main", "navigate", p);
        }
    }
}

fn notify_changed(app: &AppHandle) {
    let _ = app.emit_to("main", "notes-changed", ());
}

/// 摘要就绪后只通知替换单张卡片，不发 notes-changed，避免列表重载和滚动跳动。
fn emit_note_enriched(app: &AppHandle, id: &str, summary: &str) {
    let _ = app.emit_to(
        "main",
        "note-enriched",
        serde_json::json!({ "id": id, "ai_summary": summary }),
    );
}

/// 后台异步生成单条长笔记摘要：不持锁调网络，失败静默记日志。
fn spawn_summarize(app: AppHandle, id: String, content: String) {
    if !db::needs_summary(&content) {
        return;
    }
    std::thread::spawn(move || {
        let (cfg, lang) = {
            let state = app.state::<AppState>();
            let conn = state.db.lock().unwrap();
            if !db::get_auto_summarize(&conn) || !db::can_auto_summarize(&conn, &id, &content) {
                return;
            }
            (review::ai_config(&conn), i18n::current(&conn))
        };
        let Some(cfg) = cfg.filter(|c| !c.model.trim().is_empty()) else {
            return;
        };
        match ai::summarize(&cfg, &content, lang) {
            Ok(summary) if !summary.is_empty() => {
                let wrote = {
                    let state = app.state::<AppState>();
                    let conn = state.db.lock().unwrap();
                    db::set_ai_summary_auto(&conn, &id, &content, &summary).unwrap_or(false)
                };
                if wrote {
                    emit_note_enriched(&app, &id, &summary);
                }
            }
            Ok(_) => {}
            Err(e) => log::warn!("后台生成长文摘要失败 ({id})：{e}"),
        }
    });
}

// ---------- 命令：笔记 ----------

#[tauri::command]
fn save_note(
    app: AppHandle,
    state: State<AppState>,
    category: String,
    content: String,
    source_title: String,
    source_app: String,
    note: Option<String>,
) -> CmdResult<db::Note> {
    let note = {
        let conn = state.db.lock().unwrap();
        db::insert_note(
            &conn,
            db::NewNote {
                category: &category,
                content: &content,
                source_title: &source_title,
                source_app: &source_app,
                note: note.as_deref().unwrap_or(""),
            },
        )?
    };
    *state.pending.lock().unwrap() = None;
    notify_changed(&app);
    spawn_summarize(app, note.id.clone(), note.content.clone());
    Ok(note)
}

#[tauri::command]
async fn list_notes(
    app: AppHandle,
    category: Option<String>,
    query: Option<String>,
    starred_first: Option<bool>,
    sort: Option<String>,
) -> CmdResult<Vec<db::Note>> {
    if app.try_state::<AppState>().is_none() {
        return Err("程序还在启动，请稍候".into());
    }
    if sort.as_deref() == Some("focus") {
        return tauri::async_runtime::spawn_blocking(move || {
            skills::list_by_focus(&app, category.as_deref(), query.as_deref())
        })
        .await
        .map_err(|e| e.to_string())?;
    }
    let starred = sort.as_deref() == Some("star") || starred_first.unwrap_or(false);
    let state = app.state::<AppState>();
    let conn = state.db.lock().unwrap();
    db::list_notes(&conn, category.as_deref(), query.as_deref(), starred)
}

// ---------- 命令：下一个就办、星标、动机（0.5） ----------

#[derive(Serialize)]
struct ActionQueue {
    limit: i64,
    open: i64,
    items: Vec<db::Note>,
}

/// 置顶区数据：未完成的全部 + 最近完成的 done_limit 条。
#[tauri::command]
fn list_actions(state: State<AppState>, done_limit: Option<i64>) -> CmdResult<ActionQueue> {
    let conn = state.db.lock().unwrap();
    Ok(ActionQueue {
        limit: db::ACTION_LIMIT,
        open: db::open_action_count(&conn, None)?,
        items: db::list_actions(&conn, done_limit.unwrap_or(3))?,
    })
}

#[tauri::command]
fn set_action_done(app: AppHandle, state: State<AppState>, id: String, done: bool) -> CmdResult<db::Note> {
    let n = db::set_action_done(&state.db.lock().unwrap(), &id, done)?;
    notify_changed(&app);
    Ok(n)
}

#[tauri::command]
fn promote_to_action(app: AppHandle, state: State<AppState>, id: String) -> CmdResult<db::Note> {
    let n = db::promote_to_action(&state.db.lock().unwrap(), &id)?;
    notify_changed(&app);
    Ok(n)
}

#[tauri::command]
fn demote_to_inspiration(app: AppHandle, state: State<AppState>, id: String) -> CmdResult<db::Note> {
    let n = db::demote_to_inspiration(&state.db.lock().unwrap(), &id)?;
    notify_changed(&app);
    Ok(n)
}

#[tauri::command]
fn set_starred(state: State<AppState>, id: String, starred: bool) -> CmdResult<db::Note> {
    // 不发 notes-changed：前端就地更新这一张卡片，避免整个列表重排、滚动跳动
    db::set_starred(&state.db.lock().unwrap(), &id, starred)
}

#[tauri::command]
fn set_note_text(state: State<AppState>, id: String, note: String) -> CmdResult<db::Note> {
    db::set_note_text(&state.db.lock().unwrap(), &id, &note)
}

#[tauri::command]
fn set_note_summary(state: State<AppState>, id: String, summary: String) -> CmdResult<db::Note> {
    // 就地更新或清除单张卡片的摘要，不发 notes-changed
    db::set_ai_summary_manual(&state.db.lock().unwrap(), &id, &summary)
}

// ---------- 命令：长文摘要补生成与主攻方向（0.6） ----------

const BACKFILL_BATCH: usize = 5;

#[derive(Serialize)]
struct BackfillView {
    running: bool,
    done: usize,
    total: usize,
    enriched: usize,
    stopped: bool,
    error: Option<String>,
    eligible: usize,
}

#[tauri::command]
fn summary_backfill_status(state: State<AppState>) -> CmdResult<BackfillView> {
    let st = state.backfill_state.lock().unwrap().clone();
    let eligible = db::notes_missing_summary(&state.db.lock().unwrap())?.len();
    Ok(BackfillView {
        running: st.running,
        done: st.done,
        total: st.total,
        enriched: st.enriched,
        stopped: st.stopped,
        error: st.error,
        eligible,
    })
}

fn emit_backfill_progress(app: &AppHandle, st: &BackfillStatus) {
    let _ = app.emit_to("main", "summary-backfill-progress", st);
}

#[tauri::command]
fn start_summary_backfill(app: AppHandle, state: State<AppState>) -> CmdResult<BackfillStatus> {
    {
        let cur = state.backfill_state.lock().unwrap();
        if cur.running {
            return Ok(cur.clone());
        }
    }
    let pending = {
        let conn = state.db.lock().unwrap();
        let lang = i18n::current(&conn);
        let cfg = review::ai_config(&conn)
            .ok_or_else(|| lang.pick("请先配置并保存 AI 服务密钥。", "Please configure and save an AI provider key first."))?;
        if cfg.model.trim().is_empty() {
            return Err(lang.pick("请先在设置中填写模型名。", "Please enter a model name in Settings first.").into());
        }
        db::notes_missing_summary(&conn)?
    };
    state.backfill_cancel.store(false, Ordering::SeqCst);
    let init = BackfillStatus {
        running: !pending.is_empty(),
        done: 0,
        total: pending.len(),
        enriched: 0,
        stopped: false,
        error: None,
    };
    *state.backfill_state.lock().unwrap() = init.clone();
    if pending.is_empty() {
        return Ok(init);
    }

    let app2 = app.clone();
    std::thread::spawn(move || {
        let mut done = 0usize;
        let mut enriched = 0usize;
        let total = pending.len();
        let mut last_err: Option<String> = None;

        for chunk in pending.chunks(BACKFILL_BATCH) {
            let st = app2.state::<AppState>();
            if st.backfill_cancel.load(Ordering::SeqCst) {
                let snap = BackfillStatus { running: false, done, total, enriched, stopped: true, error: last_err.take() };
                *st.backfill_state.lock().unwrap() = snap.clone();
                emit_backfill_progress(&app2, &snap);
                return;
            }

            // 锁内只取当前配置并过滤仍需要生成摘要的记录，立刻释放锁
            let (cfg, active, lang): (Option<ai::Config>, Vec<(String, String)>, Lang) = {
                let conn = st.db.lock().unwrap();
                let cfg = review::ai_config(&conn);
                let lang = i18n::current(&conn);
                let active = chunk
                    .iter()
                    .filter(|(id, content)| db::can_auto_summarize(&conn, id, content))
                    .cloned()
                    .collect();
                (cfg, active, lang)
            };
            let Some(cfg) = cfg.filter(|c| !c.model.trim().is_empty()) else {
                let snap = BackfillStatus {
                    running: false,
                    done,
                    total,
                    enriched,
                    stopped: true,
                    error: Some(lang.pick("AI 服务配置已清除，补生成已停止。", "AI provider configuration was cleared; backfill stopped.").into()),
                };
                *st.backfill_state.lock().unwrap() = snap.clone();
                emit_backfill_progress(&app2, &snap);
                return;
            };

            if !active.is_empty() {
                let refs: Vec<&str> = active.iter().map(|(_, c)| c.as_str()).collect();
                let summaries = match ai::summarize_batch(&cfg, &refs, lang) {
                    Ok(list) => Some(list),
                    Err(e) if active.len() > 1 => {
                        log::warn!("批量生成摘要失败，尝试逐条降级：{e}");
                        let mut single_out = Vec::with_capacity(active.len());
                        let mut any_ok = false;
                        for (_, c) in &active {
                            if st.backfill_cancel.load(Ordering::SeqCst) {
                                break;
                            }
                            match ai::summarize(&cfg, c, lang) {
                                Ok(s) => {
                                    any_ok = true;
                                    single_out.push(s);
                                }
                                Err(e2) => {
                                    last_err = Some(e2);
                                    single_out.push(String::new());
                                }
                            }
                        }
                        if any_ok { Some(single_out) } else { None }
                    }
                    Err(e) => {
                        last_err = Some(e);
                        None
                    }
                };

                if st.backfill_cancel.load(Ordering::SeqCst) {
                    let snap = BackfillStatus { running: false, done, total, enriched, stopped: true, error: last_err.take() };
                    *st.backfill_state.lock().unwrap() = snap.clone();
                    emit_backfill_progress(&app2, &snap);
                    return;
                }

                match summaries {
                    Some(list) => {
                        let mut newly_enriched: Vec<(String, String)> = Vec::new();
                        {
                            let conn = st.db.lock().unwrap();
                            for ((id, content), sum) in active.iter().zip(list) {
                                if !sum.is_empty()
                                    && db::set_ai_summary_auto(&conn, id, content, &sum).unwrap_or(false)
                                {
                                    enriched += 1;
                                    newly_enriched.push((id.clone(), sum));
                                }
                            }
                        }
                        for (id, sum) in newly_enriched {
                            emit_note_enriched(&app2, &id, &sum);
                        }
                    }
                    None => {
                        // 整批请求均失败（常见于断网或额度耗尽），停止后续批次并反馈原因
                        let snap = BackfillStatus { running: false, done, total, enriched, stopped: true, error: last_err.take() };
                        *st.backfill_state.lock().unwrap() = snap.clone();
                        emit_backfill_progress(&app2, &snap);
                        return;
                    }
                }
            }

            done += chunk.len();
            let snap = BackfillStatus { running: done < total, done, total, enriched, stopped: false, error: None };
            *st.backfill_state.lock().unwrap() = snap.clone();
            emit_backfill_progress(&app2, &snap);
            if done < total {
                std::thread::sleep(std::time::Duration::from_millis(120));
            }
        }
    });

    Ok(init)
}

#[tauri::command]
fn stop_summary_backfill(state: State<AppState>) {
    state.backfill_cancel.store(true, Ordering::SeqCst);
}

#[tauri::command]
fn set_auto_summarize(state: State<AppState>, enabled: bool) -> CmdResult<bool> {
    db::set_auto_summarize(&state.db.lock().unwrap(), enabled)
}

#[tauri::command]
fn get_focus(state: State<AppState>) -> String {
    db::get_focus(&state.db.lock().unwrap())
}

#[tauri::command]
fn set_focus(app: AppHandle, state: State<AppState>, focus: String) -> CmdResult<String> {
    let saved = db::set_focus(&state.db.lock().unwrap(), &focus)?;
    let _ = app.emit_to("main", "focus-changed", &saved);
    Ok(saved)
}

#[tauri::command]
fn note_counts(state: State<AppState>) -> CmdResult<Vec<(String, i64)>> {
    db::counts(&state.db.lock().unwrap())
}

#[tauri::command]
fn update_note(
    app: AppHandle,
    state: State<AppState>,
    id: String,
    category: String,
    content: String,
    note: String,
) -> CmdResult<db::Note> {
    let (content_changed, n) = {
        let conn = state.db.lock().unwrap();
        let old = db::get_note(&conn, &id)?.map(|x| x.content);
        let n = db::update_note(&conn, &id, &category, &content, &note)?;
        (old.as_deref() != Some(n.content.as_str()), n)
    };
    notify_changed(&app);
    if content_changed {
        spawn_summarize(app, n.id.clone(), n.content.clone());
    }
    Ok(n)
}

#[tauri::command]
fn delete_note(app: AppHandle, state: State<AppState>, id: String) -> CmdResult<()> {
    db::delete_note(&state.db.lock().unwrap(), &id)?;
    notify_changed(&app);
    Ok(())
}

#[tauri::command]
fn get_pending_capture(state: State<AppState>) -> Option<Capture> {
    state.pending.lock().unwrap().clone()
}

#[tauri::command]
fn hide_capture(app: AppHandle) {
    if let Some(w) = app.get_webview_window("capture") {
        let _ = w.hide();
    }
}

// ---------- 命令：设置 ----------

#[derive(Serialize)]
struct Settings {
    hotkey: String,
    search_hotkey: String,
    hotkey_error: Option<String>,
    autostart: bool,
    data_dir: String,
    focus: String,
    language: String,
}

#[tauri::command]
fn get_settings(app: AppHandle, state: State<AppState>) -> Settings {
    let (focus, language) = {
        let conn = state.db.lock().unwrap();
        (db::get_focus(&conn), i18n::pref(&conn))
    };
    Settings {
        hotkey: state.hotkey.lock().unwrap().clone(),
        search_hotkey: state.search_hotkey.lock().unwrap().clone(),
        hotkey_error: state.hotkey_error.lock().unwrap().clone(),
        autostart: app.autolaunch().is_enabled().unwrap_or(false),
        data_dir: app.path().app_data_dir().map(|p| p.display().to_string()).unwrap_or_default(),
        focus,
        language,
    }
}

#[tauri::command]
fn get_language(state: State<AppState>) -> String {
    i18n::pref(&state.db.lock().unwrap())
}

#[tauri::command]
fn set_language(app: AppHandle, state: State<AppState>, language: String) -> CmdResult<String> {
    let pref = i18n::normalize_pref(&language);
    db::set_setting(&state.db.lock().unwrap(), i18n::K_LANGUAGE, pref)?;
    let lang = i18n::resolve(Some(pref));
    apply_native_locale(&app, lang);
    let _ = app.emit("language-changed", pref);
    Ok(pref.to_string())
}

/// 换快捷键：先注册新的，成功后再注销旧的并保存；失败则保持旧的不变。
/// kind = "capture"（划词保存）或 "search"（检索技能）。
#[tauri::command]
fn set_hotkey(app: AppHandle, state: State<AppState>, hotkey: String, kind: Option<String>) -> CmdResult<String> {
    let lang = i18n::current(&state.db.lock().unwrap());
    let is_search = kind.as_deref() == Some("search");
    let new_sc = parse_hotkey(&hotkey)?;
    if new_sc.mods.is_empty() {
        return Err(lang.pick(
            "至少要包含 Ctrl、Alt 或 Shift 中的一个，否则会影响正常打字。",
            "Must include at least one modifier key (Ctrl, Alt, or Shift) so it doesn't interfere with typing.",
        ).into());
    }
    if new_sc.mods.contains(tauri_plugin_global_shortcut::Modifiers::SUPER) {
        return Err(lang.pick(
            "不支持 Win 键：松开 Win 键会弹出开始菜单，干扰取词。",
            "Win key is not supported because releasing it opens the Start menu and disrupts text capture.",
        ).into());
    }
    let (slot, other, key) = if is_search {
        (&state.search_hotkey, &state.hotkey, SEARCH_HOTKEY_KEY)
    } else {
        (&state.hotkey, &state.search_hotkey, HOTKEY_KEY)
    };
    let other_s = other.lock().unwrap().clone();
    if parse_hotkey(&other_s).ok() == Some(new_sc) {
        return Err(lang.pick("和另一个快捷键重复了，请换一个。", "This shortcut is already used by the other action. Please choose another.").into());
    }
    let old = slot.lock().unwrap().clone();
    let old_registered = parse_hotkey(&old)
        .map(|sc| app.global_shortcut().is_registered(sc))
        .unwrap_or(false);
    if old_registered && parse_hotkey(&old).ok() == Some(new_sc) {
        return Ok(hotkey);
    }
    register_hotkey(&app, &hotkey)?;
    if old_registered {
        unregister_hotkey(&app, &old);
    }
    db::set_setting(&state.db.lock().unwrap(), key, &hotkey)?;
    *slot.lock().unwrap() = hotkey.clone();
    *state.hotkey_error.lock().unwrap() = None;
    Ok(hotkey)
}

/// 在设置页录制新快捷键时暂停两个快捷键，避免按到它们时触发采集或检索。
#[tauri::command]
fn pause_hotkey(app: AppHandle, state: State<AppState>, paused: bool) -> CmdResult<()> {
    let all = [state.hotkey.lock().unwrap().clone(), state.search_hotkey.lock().unwrap().clone()];
    let mut errors = Vec::new();
    for cur in all {
        let Ok(sc) = parse_hotkey(&cur) else { continue };
        let registered = app.global_shortcut().is_registered(sc);
        if paused && registered {
            unregister_hotkey(&app, &cur);
        } else if !paused && !registered {
            // 恢复失败（例如录制期间被别的程序抢走）时把原因显示出来
            if let Err(e) = register_hotkey(&app, &cur) {
                errors.push(e);
            }
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        let e = errors.join("\n");
        *state.hotkey_error.lock().unwrap() = Some(e.clone());
        Err(e)
    }
}

#[tauri::command]
fn take_pending_query(state: State<AppState>) -> Option<String> {
    state.pending_query.lock().unwrap().take()
}

#[tauri::command]
fn set_autostart(app: AppHandle, enabled: bool) -> CmdResult<bool> {
    let al = app.autolaunch();
    if enabled { al.enable() } else { al.disable() }.map_err(|e| e.to_string())?;
    al.is_enabled().map_err(|e| e.to_string())
}

// ---------- 启动 ----------

/// 退出：先注销快捷键、关掉窗口，再正常退出；1.5 秒后仍未退出就强制结束进程，
/// 避免残留进程占用文件导致卸载失败。
fn quit_app(app: &AppHandle) {
    let _ = app.global_shortcut().unregister_all();
    for (_, w) in app.webview_windows() {
        let _ = w.destroy();
    }
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_millis(1500));
        std::process::exit(0);
    });
    app.exit(0);
}

fn build_tray_menu(app: &AppHandle, lang: Lang) -> tauri::Result<Menu<tauri::Wry>> {
    let open = MenuItem::with_id(app, "open", lang.pick("打开笔记本", "Open Notebook"), true, None::<&str>)?;
    let review = MenuItem::with_id(app, "review", lang.pick("每周回顾", "Weekly Review"), true, None::<&str>)?;
    let todos = MenuItem::with_id(app, "todos", lang.pick("下周待办", "Next Week's Todos"), true, None::<&str>)?;
    let skills = MenuItem::with_id(app, "skills", lang.pick("找技能", "Find Skills"), true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", lang.pick("设置", "Settings"), true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", lang.pick("退出", "Quit"), true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    Menu::with_items(app, &[&open, &skills, &review, &todos, &settings, &sep, &quit])
}

fn apply_native_locale(app: &AppHandle, lang: Lang) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.set_title(lang.pick("Synapse 笔记", "Synapse Notebook"));
    }
    if let Some(w) = app.get_webview_window("capture") {
        let _ = w.set_title(lang.pick("保存划词", "Quick Capture"));
    }
    if let Some(tray) = app.tray_by_id("main") {
        if let Ok(menu) = build_tray_menu(app, lang) {
            let _ = tray.set_menu(Some(menu));
        }
        let _ = tray.set_tooltip(Some(lang.pick("Synapse 笔记", "Synapse Notebook")));
    }
}

fn build_tray(app: &AppHandle, lang: Lang) -> tauri::Result<()> {
    let menu = build_tray_menu(app, lang)?;

    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip(lang.pick("Synapse 笔记", "Synapse Notebook"))
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, ev| match ev.id().as_ref() {
            "open" => show_main(app, Some("notes")),
            "review" => show_main(app, Some("review")),
            "todos" => show_main(app, Some("todos")),
            "skills" => show_main(app, Some("skills")),
            "settings" => show_main(app, Some("settings")),
            "quit" => quit_app(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, ev| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                show_main(tray.app_handle(), None);
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

/// 崩溃和启动失败的记录位置：%APPDATA%\com.synapse.notebook\crash.log。
/// 发行版 panic = "abort" 且没有控制台，不记下来就完全看不到原因。
fn crash_log_path() -> Option<std::path::PathBuf> {
    std::env::var_os("APPDATA").map(|d| std::path::PathBuf::from(d).join("com.synapse.notebook").join("crash.log"))
}

fn append_crash_log(msg: &str) {
    use std::io::Write;
    let Some(path) = crash_log_path() else { return };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if std::fs::metadata(&path).map(|m| m.len() > 256 * 1024).unwrap_or(false) {
        let _ = std::fs::remove_file(&path);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(f, "{}\tv{}\t{}", db::now_ms(), env!("CARGO_PKG_VERSION"), msg.replace('\n', " | "));
    }
}

/// 启动失败时弹一个系统对话框，避免“双击没反应”。
fn show_fatal(msg: &str) {
    #[cfg(windows)]
    {
        use windows::core::HSTRING;
        use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
        let lang = i18n::detect_system_lang();
        let text = HSTRING::from(if lang.is_en() {
            format!("{msg}\n\nDetails were written to %APPDATA%\\com.synapse.notebook\\crash.log.")
        } else {
            format!("{msg}\n\n详细记录在 %APPDATA%\\com.synapse.notebook\\crash.log，可以发给开发者。")
        });
        let title = HSTRING::from(lang.pick("Synapse 笔记无法启动", "Synapse Notebook failed to start"));
        unsafe {
            MessageBoxW(None, &text, &title, MB_OK | MB_ICONERROR);
        }
    }
    #[cfg(not(windows))]
    eprintln!("{msg}");
}

#[cfg(test)]
mod startup_tests {
    /// 防回归：所有窗口都必须由 setup 在注册 AppState 之后创建。
    #[test]
    fn windows_are_created_in_setup() {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).expect("tauri.conf.json 不是合法 JSON");
        let windows = conf["app"]["windows"].as_array().expect("没有窗口配置");
        assert!(!windows.is_empty());
        for w in windows {
            assert_eq!(w["create"], serde_json::Value::Bool(false), "窗口 {} 必须设置 \"create\": false", w["label"]);
        }
    }
}

pub fn run() {
    append_crash_log("进程启动");
    // 任何线程 panic 都会让整个程序退出（panic = "abort"），先把原因写下来
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let loc = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        let msg = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_default();
        let thread = std::thread::current().name().unwrap_or("?").to_string();
        append_crash_log(&format!("PANIC thread={thread} at {loc}: {msg}"));
        default_hook(info);
    }));
    let result = tauri::Builder::default()
        // 必须最先注册：重复启动时只唤出已有窗口
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main(app, None);
        }))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, Some(vec![AUTOSTART_ARG])))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, sc, ev| {
                    if ev.state() == ShortcutState::Pressed {
                        if is_search_shortcut(app, sc) {
                            on_search_hotkey(app);
                        } else {
                            on_hotkey(app);
                        }
                    }
                })
                .build(),
        )
        .setup(|app| {
            append_crash_log("setup: 开始");
            let handle = app.handle().clone();
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let conn = db::open(&dir.join("synapse.db")).map_err(|e| {
                let msg = format!("打开或升级数据库失败：{e}");
                append_crash_log(&msg); // 对话框在 run() 返回错误后统一弹
                e
            })?;
            append_crash_log("setup: 数据库已打开");
            let hotkey = db::get_setting(&conn, HOTKEY_KEY).unwrap_or_else(|| DEFAULT_HOTKEY.to_string());
            review::ensure_anchor(&conn);
            let search_hotkey =
                db::get_setting(&conn, SEARCH_HOTKEY_KEY).unwrap_or_else(|| DEFAULT_SEARCH_HOTKEY.to_string());

            let initial_lang = i18n::current(&conn);
            app.manage(AppState {
                db: Mutex::new(conn),
                hotkey: Mutex::new(hotkey.clone()),
                search_hotkey: Mutex::new(search_hotkey.clone()),
                pending_query: Mutex::new(None),
                hotkey_error: Mutex::new(None),
                pending: Mutex::new(None),
                capturing: AtomicBool::new(false),
                backfill_cancel: AtomicBool::new(false),
                backfill_state: Mutex::new(BackfillStatus::default()),
                embedding_running: AtomicBool::new(false),
            });

            // 窗口在 tauri.conf.json 里设为 "create": false，到这里（AppState 已注册）才创建。
            // 否则网页可能在 setup 完成前就调用命令，命令里的 app.state() 会直接 panic，
            // 发行版 panic = "abort"，表现为双击后程序闪退（0.6.0 的问题）。
            for cfg in app.config().app.windows.clone() {
                tauri::WebviewWindowBuilder::from_config(app.handle(), &cfg)?.build()?;
            }
            append_crash_log("setup: 窗口已创建");

            build_tray(&handle, initial_lang)?;
            apply_native_locale(&handle, initial_lang);

            let hotkey_failed = match register_hotkey(&handle, &hotkey) {
                Ok(()) => false,
                Err(e) => {
                    *app.state::<AppState>().hotkey_error.lock().unwrap() = Some(e);
                    true
                }
            };
            // 检索快捷键注册失败不打断启动，只在设置页提示
            if let Err(e) = register_hotkey(&handle, &search_hotkey) {
                let st = app.state::<AppState>();
                let mut err = st.hotkey_error.lock().unwrap();
                let prefix = initial_lang.pick("检索快捷键：", "Search shortcut: ");
                *err = Some(match err.take() { Some(prev) => format!("{prev}\n{prefix}{e}"), None => format!("{prefix}{e}") });
            }

            // 开机自启时安静地待在托盘；手动启动或快捷键冲突时打开主窗口
            let autostarted = std::env::args().any(|a| a == AUTOSTART_ARG);
            if hotkey_failed {
                show_main(&handle, Some("settings"));
            } else if !autostarted {
                show_main(&handle, None);
            }
            review::spawn_scheduler(handle.clone());
            append_crash_log("setup: 完成");
            Ok(())
        })
        .on_window_event(|win, ev| match ev {
            // 关闭主窗口 = 最小化到托盘
            WindowEvent::CloseRequested { api, .. } if win.label() == "main" => {
                api.prevent_close();
                let _ = win.hide();
            }
            // 点到别处时收起划词弹窗
            WindowEvent::Focused(false) if win.label() == "capture" => {
                let _ = win.hide();
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            save_note,
            list_notes,
            note_counts,
            update_note,
            delete_note,
            get_pending_capture,
            hide_capture,
            get_settings,
            get_language,
            set_language,
            set_hotkey,
            pause_hotkey,
            set_autostart,
            take_pending_query,
            list_actions,
            set_action_done,
            promote_to_action,
            demote_to_inspiration,
            set_starred,
            set_note_text,
            set_note_summary,
            set_auto_summarize,
            summary_backfill_status,
            start_summary_backfill,
            stop_summary_backfill,
            get_focus,
            set_focus,
            skills::search_skills,
            backup::backup_status,
            backup::backup_choose_dir,
            backup::backup_clear_dir,
            backup::backup_now,
            backup::backup_restore,
            review::snooze_review,
            review::get_review_state,
            review::set_review_schedule,
            review::review_items,
            review::plan_inspiration,
            review::keep_for_later,
            review::archive_note,
            review::set_done,
            review::set_plan_text,
            review::set_skill_tags,
            review::set_knowledge_category,
            review::all_tags,
            review::all_knowledge_categories,
            review::list_todos,
            review::list_reviews,
            review::begin_review,
            review::complete_review,
            review::ai_status,
            review::ai_set_key,
            review::ai_clear_key,
            review::ai_suggest_tags,
            review::ai_suggest_categories,
            review::ai_summary,
        ])
        .run(tauri::generate_context!());
    if let Err(e) = result {
        let msg = format!("启动失败：{e}");
        append_crash_log(&msg);
        show_fatal(&msg);
        std::process::exit(1);
    }
}
