//! 界面与后端文案的语言支持（简体中文 / English）。
//!
//! 偏好保存在 settings 表（key = "language"，取值 "auto" | "zh" | "en"），默认 "auto" 跟随系统。

use crate::db;

pub const K_LANGUAGE: &str = "language";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    Zh,
    En,
}

impl Lang {
    pub fn is_en(self) -> bool {
        matches!(self, Lang::En)
    }

    pub fn pick<'a>(self, zh: &'a str, en: &'a str) -> &'a str {
        match self {
            Lang::Zh => zh,
            Lang::En => en,
        }
    }
}

pub fn normalize_pref(s: &str) -> &'static str {
    let lower = s.trim().to_ascii_lowercase();
    if lower == "zh" || lower.starts_with("zh-") || lower.starts_with("zh_") {
        "zh"
    } else if lower == "en" || lower.starts_with("en-") || lower.starts_with("en_") {
        "en"
    } else {
        "auto"
    }
}

#[cfg(windows)]
pub fn detect_system_lang() -> Lang {
    use windows::Win32::Globalization::GetUserDefaultUILanguage;
    // 主语言 ID（低 10 位）：0x04 为 LANG_CHINESE
    let lang_id = unsafe { GetUserDefaultUILanguage() };
    if (lang_id & 0x3ff) == 0x04 {
        Lang::Zh
    } else {
        Lang::En
    }
}

#[cfg(not(windows))]
pub fn detect_system_lang() -> Lang {
    for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(v) = std::env::var(key) {
            let v = v.trim();
            if !v.is_empty() && v != "C" && v != "POSIX" {
                return if v.to_ascii_lowercase().starts_with("zh") {
                    Lang::Zh
                } else {
                    Lang::En
                };
            }
        }
    }
    Lang::Zh
}

pub fn resolve(pref: Option<&str>) -> Lang {
    match pref.map(normalize_pref) {
        Some("zh") => Lang::Zh,
        Some("en") => Lang::En,
        _ => detect_system_lang(),
    }
}

pub fn pref(conn: &rusqlite::Connection) -> String {
    normalize_pref(db::get_setting(conn, K_LANGUAGE).as_deref().unwrap_or("auto")).to_string()
}

pub fn current(conn: &rusqlite::Connection) -> Lang {
    resolve(db::get_setting(conn, K_LANGUAGE).as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_and_resolves_preferences() {
        assert_eq!(normalize_pref("zh-CN"), "zh");
        assert_eq!(normalize_pref("EN-us"), "en");
        assert_eq!(normalize_pref("auto"), "auto");
        assert_eq!(normalize_pref("unknown"), "auto");
        assert_eq!(resolve(Some("zh")), Lang::Zh);
        assert_eq!(resolve(Some("en")), Lang::En);
        assert_eq!(Lang::Zh.pick("中", "EN"), "中");
        assert_eq!(Lang::En.pick("中", "EN"), "EN");
    }
}
