mod ai;
mod db;
mod review;
mod schedule;
mod search;
mod skills;
mod backup;
mod selection;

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
}

pub(crate) type CmdResult<T> = Result<T, String>;

// ---------- 快捷键 ----------

fn parse_hotkey(s: &str) -> CmdResult<Shortcut> {
    s.parse::<Shortcut>().map_err(|e| format!("快捷键格式无效（{s}）：{e}"))
}

fn register_hotkey(app: &AppHandle, s: &str) -> CmdResult<()> {
    let sc = parse_hotkey(s)?;
    app.global_shortcut().register(sc).map_err(|e| {
        format!("“{s}” 注册失败，很可能已被其他程序占用，请换一个组合。（{e}）")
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
        let cap = selection::capture();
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
        let cap = selection::capture();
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
    Ok(note)
}

#[tauri::command]
fn list_notes(
    state: State<AppState>,
    category: Option<String>,
    query: Option<String>,
    starred_first: Option<bool>,
) -> CmdResult<Vec<db::Note>> {
    db::list_notes(&state.db.lock().unwrap(), category.as_deref(), query.as_deref(), starred_first.unwrap_or(false))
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
    let n = db::update_note(&state.db.lock().unwrap(), &id, &category, &content, &note)?;
    notify_changed(&app);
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
}

#[tauri::command]
fn get_settings(app: AppHandle, state: State<AppState>) -> Settings {
    Settings {
        hotkey: state.hotkey.lock().unwrap().clone(),
        search_hotkey: state.search_hotkey.lock().unwrap().clone(),
        hotkey_error: state.hotkey_error.lock().unwrap().clone(),
        autostart: app.autolaunch().is_enabled().unwrap_or(false),
        data_dir: app.path().app_data_dir().map(|p| p.display().to_string()).unwrap_or_default(),
    }
}

/// 换快捷键：先注册新的，成功后再注销旧的并保存；失败则保持旧的不变。
/// kind = "capture"（划词保存）或 "search"（检索技能）。
#[tauri::command]
fn set_hotkey(app: AppHandle, state: State<AppState>, hotkey: String, kind: Option<String>) -> CmdResult<String> {
    let is_search = kind.as_deref() == Some("search");
    let new_sc = parse_hotkey(&hotkey)?;
    if new_sc.mods.is_empty() {
        return Err("至少要包含 Ctrl、Alt 或 Shift 中的一个，否则会影响正常打字。".into());
    }
    if new_sc.mods.contains(tauri_plugin_global_shortcut::Modifiers::SUPER) {
        return Err("不支持 Win 键：松开 Win 键会弹出开始菜单，干扰取词。".into());
    }
    let (slot, other, key) = if is_search {
        (&state.search_hotkey, &state.hotkey, SEARCH_HOTKEY_KEY)
    } else {
        (&state.hotkey, &state.search_hotkey, HOTKEY_KEY)
    };
    let other_s = other.lock().unwrap().clone();
    if parse_hotkey(&other_s).ok() == Some(new_sc) {
        return Err("和另一个快捷键重复了，请换一个。".into());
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

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "打开笔记本", true, None::<&str>)?;
    let review = MenuItem::with_id(app, "review", "每周回顾", true, None::<&str>)?;
    let todos = MenuItem::with_id(app, "todos", "下周待办", true, None::<&str>)?;
    let skills = MenuItem::with_id(app, "skills", "找技能", true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "设置", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&open, &skills, &review, &todos, &settings, &sep, &quit])?;

    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip("Synapse 笔记")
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

pub fn run() {
    tauri::Builder::default()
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
            let handle = app.handle().clone();
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let conn = db::open(&dir.join("synapse.db"))?;
            let hotkey = db::get_setting(&conn, HOTKEY_KEY).unwrap_or_else(|| DEFAULT_HOTKEY.to_string());
            review::ensure_anchor(&conn);
            let search_hotkey =
                db::get_setting(&conn, SEARCH_HOTKEY_KEY).unwrap_or_else(|| DEFAULT_SEARCH_HOTKEY.to_string());

            app.manage(AppState {
                db: Mutex::new(conn),
                hotkey: Mutex::new(hotkey.clone()),
                search_hotkey: Mutex::new(search_hotkey.clone()),
                pending_query: Mutex::new(None),
                hotkey_error: Mutex::new(None),
                pending: Mutex::new(None),
                capturing: AtomicBool::new(false),
            });

            build_tray(&handle)?;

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
                *err = Some(match err.take() { Some(prev) => format!("{prev}\n检索快捷键：{e}"), None => format!("检索快捷键：{e}") });
            }

            // 开机自启时安静地待在托盘；手动启动或快捷键冲突时打开主窗口
            let autostarted = std::env::args().any(|a| a == AUTOSTART_ARG);
            if hotkey_failed {
                show_main(&handle, Some("settings"));
            } else if !autostarted {
                show_main(&handle, None);
            }
            review::spawn_scheduler(handle.clone());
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
        .run(tauri::generate_context!())
        .expect("启动 Synapse 笔记失败");
}
