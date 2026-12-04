//! 读取“当前选中的文字”。
//!
//! 做法：等用户松开快捷键里的修饰键 → 模拟 Ctrl+C → 等剪贴板序号变化 → 读文本 → 恢复原剪贴板。
//! 已知局限：
//! - 禁止复制的内容、以管理员身份运行的窗口（本程序未提权时）取不到。
//! - 原剪贴板只恢复纯文本或图片；富文本格式、复制的文件列表会丢失。
//! - 开启了 Win+V 剪贴板历史时，这次复制会出现在历史里。

use serde::Serialize;

use crate::i18n::Lang;

#[derive(Debug, Clone, Serialize, Default)]
pub struct Capture {
    pub text: Option<String>,
    pub error: Option<String>,
    pub source_title: String,
    pub source_app: String,
    /// 本次取词各步骤的结果，写入日志用于排查
    #[serde(skip)]
    pub log: String,
}

#[cfg(windows)]
pub fn capture(lang: Lang) -> Capture {
    win::capture(lang)
}

#[cfg(not(windows))]
pub fn capture(lang: Lang) -> Capture {
    Capture {
        error: Some(lang.pick("当前系统不支持划词采集（仅支持 Windows）", "Text capture is only supported on Windows.").into()),
        ..Default::default()
    }
}

#[cfg(windows)]
mod win {
    use super::Capture;
    use crate::i18n::Lang;
    use std::mem::size_of;
    use std::thread::sleep;
    use std::time::{Duration, Instant};
    use windows::core::PWSTR;
    use windows::Win32::Foundation::{CloseHandle, HWND};
    use windows::Win32::System::DataExchange::GetClipboardSequenceNumber;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
        KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_C, VK_CONTROL, VK_LMENU, VK_LSHIFT,
        VK_LWIN, VK_MENU, VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT, VK_LCONTROL,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId,
    };

    const MODIFIERS: [VIRTUAL_KEY; 8] = [
        VK_LCONTROL, VK_RCONTROL, VK_LMENU, VK_RMENU, VK_LSHIFT, VK_RSHIFT, VK_LWIN, VK_RWIN,
    ];

    fn is_down(vk: VIRTUAL_KEY) -> bool {
        unsafe { (GetAsyncKeyState(vk.0 as i32) as u16 & 0x8000) != 0 }
    }

    fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) },
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    fn send(inputs: &[INPUT]) {
        unsafe {
            SendInput(inputs, size_of::<INPUT>() as i32);
        }
    }

    /// 等用户松开修饰键，否则 Ctrl+C 会变成 Ctrl+Alt+C 之类。超时就补发抬起事件。
    fn release_modifiers() {
        let deadline = Instant::now() + Duration::from_millis(600);
        while Instant::now() < deadline && MODIFIERS.iter().any(|&vk| is_down(vk)) {
            sleep(Duration::from_millis(15));
        }
        let still: Vec<INPUT> = MODIFIERS
            .iter()
            .filter(|&&vk| is_down(vk))
            .map(|&vk| key(vk, true))
            .collect();
        if !still.is_empty() {
            send(&still);
            // 通用的 VK_SHIFT/VK_MENU 也抬一次，部分程序只认通用码
            send(&[key(VK_SHIFT, true), key(VK_MENU, true)]);
            sleep(Duration::from_millis(20));
        }
    }

    fn window_title(hwnd: HWND) -> String {
        let mut buf = [0u16; 512];
        let n = unsafe { GetWindowTextW(hwnd, &mut buf) };
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }

    fn process_name(hwnd: HWND) -> String {
        unsafe {
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == 0 {
                return String::new();
            }
            let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
                return String::new();
            };
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(
                handle,
                PROCESS_NAME_WIN32,
                PWSTR(buf.as_mut_ptr()),
                &mut len,
            )
            .is_ok();
            let _ = CloseHandle(handle);
            if !ok {
                return String::new();
            }
            let path = String::from_utf16_lossy(&buf[..len as usize]);
            path.rsplit('\\').next().unwrap_or("").to_string()
        }
    }

    enum Saved {
        Text(String),
        Image(arboard::ImageData<'static>),
        Empty,
    }

    /// 发送一次 Ctrl+C，等剪贴板序号变化。返回是否变化及耗时。
    fn copy_once(wait: Duration) -> (bool, u128) {
        let t0 = Instant::now();
        let before = unsafe { GetClipboardSequenceNumber() };
        send(&[key(VK_CONTROL, false), key(VK_C, false), key(VK_C, true), key(VK_CONTROL, true)]);
        let deadline = t0 + wait;
        while Instant::now() < deadline {
            if unsafe { GetClipboardSequenceNumber() } != before {
                return (true, t0.elapsed().as_millis());
            }
            sleep(Duration::from_millis(10));
        }
        (false, t0.elapsed().as_millis())
    }

    /// 剪贴板序号变化后，源程序可能还没写完（网页常先清空再异步写入），多读几次。
    fn read_text(cb: &mut arboard::Clipboard) -> Option<String> {
        for _ in 0..10 {
            if let Ok(t) = cb.get_text() {
                let t = t.trim().to_string();
                if !t.is_empty() {
                    return Some(t);
                }
            }
            sleep(Duration::from_millis(40));
        }
        None
    }

    /// 兜底：通过 UI Automation 直接读取焦点控件里选中的文字，不经过剪贴板。
    /// Chrome/Edge 网页、Word、记事本等支持；很多 PDF 阅读器不支持。
    fn uia_selection() -> Option<String> {
        use windows::core::Interface;
        use windows::Win32::System::Com::{
            CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
            COINIT_APARTMENTTHREADED,
        };
        use windows::Win32::UI::Accessibility::{
            CUIAutomation, IUIAutomation, IUIAutomationTextPattern, UIA_TextPatternId,
        };
        unsafe {
            let inited = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
            let result = (|| -> windows::core::Result<String> {
                let auto: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
                let el = auto.GetFocusedElement()?;
                let pat = el.GetCurrentPattern(UIA_TextPatternId)?;
                let pat: IUIAutomationTextPattern = pat.cast()?;
                let ranges = pat.GetSelection()?;
                let mut out = String::new();
                for i in 0..ranges.Length()? {
                    let text = ranges.GetElement(i)?.GetText(-1)?;
                    if !out.is_empty() {
                        out.push('\n');
                    }
                    out.push_str(&text.to_string());
                }
                Ok(out)
            })();
            if inited {
                CoUninitialize();
            }
            result.ok().map(|t| t.trim().to_string()).filter(|t| !t.is_empty())
        }
    }

    pub fn capture(lang: Lang) -> Capture {
        let hwnd = unsafe { GetForegroundWindow() };
        let source_title = window_title(hwnd);
        let source_app = process_name(hwnd);
        let mut log: Vec<String> = Vec::new();
        let done = |text: Option<String>, error: Option<&str>, log: Vec<String>| Capture {
            text,
            error: error.map(str::to_string),
            source_title: source_title.clone(),
            source_app: source_app.clone(),
            log: log.join("; "),
        };

        let mut cb = match arboard::Clipboard::new() {
            Ok(c) => c,
            Err(e) => {
                let msg = if lang.is_en() { format!("Cannot open the clipboard: {e}") } else { format!("无法打开剪贴板：{e}") };
                return done(None, Some(&msg), log);
            }
        };
        let saved = if let Ok(t) = cb.get_text() {
            Saved::Text(t)
        } else if let Ok(img) = cb.get_image() {
            Saved::Image(img.to_owned_img())
        } else {
            Saved::Empty
        };

        release_modifiers();
        // 修饰键刚抬起时，部分程序（尤其浏览器）还没处理完按键状态，稍等再发 Ctrl+C
        sleep(Duration::from_millis(50));

        // 第一次失败后再试一次，等待更久：网页应用的复制有时是异步的
        let mut text = None;
        let mut clipboard_changed = false;
        for (attempt, wait_ms) in [(1, 500u64), (2, 1000)] {
            let (changed, ms) = copy_once(Duration::from_millis(wait_ms));
            log.push(format!("ctrl+c#{attempt}: {}", if changed { format!("changed {ms}ms") } else { format!("no change {ms}ms") }));
            if changed {
                clipboard_changed = true;
                text = read_text(&mut cb);
                log.push(format!("read: {}", if text.is_some() { "ok" } else { "no text" }));
                if text.is_some() {
                    break;
                }
            }
            sleep(Duration::from_millis(60));
        }

        if clipboard_changed {
            let _ = match saved {
                Saved::Text(t) => cb.set_text(t),
                Saved::Image(img) => cb.set_image(img),
                Saved::Empty => cb.clear(),
            };
        }

        if text.is_none() {
            text = uia_selection();
            log.push(format!("uia: {}", if text.is_some() { "ok" } else { "none" }));
        }

        match text {
            Some(t) => done(Some(t), None, log),
            None if clipboard_changed => done(None, Some(lang.pick(
                "复制到的内容不是文字。如果这是 PDF，它可能是扫描件或图片，没有可复制的文字层。",
                "The copied content is not text. If this is a PDF, it may be a scan or image with no text layer.",
            )), log),
            None => done(None, Some(lang.pick(
                "没有取到选中的文字。请确认已选中文字；也可以试试先手动 Ctrl+C，若手动也复制不了，说明该内容禁止复制或没有文字层。",
                "No selected text was captured. Make sure text is selected, or try Ctrl+C manually; if that fails too, the content is copy-protected or has no text layer.",
            )), log),
        }
    }
}
