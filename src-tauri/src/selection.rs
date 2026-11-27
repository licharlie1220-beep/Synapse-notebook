//! 读取“当前选中的文字”。
//!
//! 做法：等用户松开快捷键里的修饰键 → 模拟 Ctrl+C → 等剪贴板序号变化 → 读文本 → 恢复原剪贴板。
//! 已知局限：
//! - 禁止复制的内容、以管理员身份运行的窗口（本程序未提权时）取不到。
//! - 原剪贴板只恢复纯文本或图片；富文本格式、复制的文件列表会丢失。
//! - 开启了 Win+V 剪贴板历史时，这次复制会出现在历史里。

use serde::Serialize;

#[derive(Debug, Clone, Serialize, Default)]
pub struct Capture {
    pub text: Option<String>,
    pub error: Option<String>,
    pub source_title: String,
    pub source_app: String,
}

#[cfg(windows)]
pub fn capture() -> Capture {
    win::capture()
}

#[cfg(not(windows))]
pub fn capture() -> Capture {
    Capture {
        error: Some("当前系统不支持划词采集（仅支持 Windows）".into()),
        ..Default::default()
    }
}

#[cfg(windows)]
mod win {
    use super::Capture;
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

    pub fn capture() -> Capture {
        let hwnd = unsafe { GetForegroundWindow() };
        let source_title = window_title(hwnd);
        let source_app = process_name(hwnd);
        let fail = |msg: &str| Capture {
            text: None,
            error: Some(msg.to_string()),
            source_title: source_title.clone(),
            source_app: source_app.clone(),
        };

        let mut cb = match arboard::Clipboard::new() {
            Ok(c) => c,
            Err(e) => return fail(&format!("无法打开剪贴板：{e}")),
        };
        let saved = if let Ok(t) = cb.get_text() {
            Saved::Text(t)
        } else if let Ok(img) = cb.get_image() {
            Saved::Image(img.to_owned_img())
        } else {
            Saved::Empty
        };

        release_modifiers();
        let before = unsafe { GetClipboardSequenceNumber() };
        send(&[key(VK_CONTROL, false), key(VK_C, false), key(VK_C, true), key(VK_CONTROL, true)]);

        let deadline = Instant::now() + Duration::from_millis(600);
        let mut changed = false;
        while Instant::now() < deadline {
            if unsafe { GetClipboardSequenceNumber() } != before {
                changed = true;
                break;
            }
            sleep(Duration::from_millis(15));
        }
        if !changed {
            return fail("没有取到选中的文字。请确认已选中文字；受保护或以管理员身份运行的窗口无法读取。");
        }
        // 序号变化后，源程序可能还在写入多种格式，稍等再读
        sleep(Duration::from_millis(40));
        let mut text = None;
        for _ in 0..5 {
            if let Ok(t) = cb.get_text() {
                text = Some(t);
                break;
            }
            sleep(Duration::from_millis(30));
        }

        let _ = match saved {
            Saved::Text(t) => cb.set_text(t),
            Saved::Image(img) => cb.set_image(img),
            Saved::Empty => cb.clear(),
        };

        match text.map(|t| t.trim().to_string()).filter(|t| !t.is_empty()) {
            Some(t) => Capture { text: Some(t), error: None, source_title, source_app },
            None => fail("复制到的内容不是文字（可能是图片或文件）。"),
        }
    }
}
