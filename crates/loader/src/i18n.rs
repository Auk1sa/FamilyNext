//! 界面与日志的中英双语支持：默认跟随系统 UI 语言自动切换。
//!
//! 选择顺序：环境变量 `FAMILYNEXT_LANG`（`zh` / `en`）→ `config.ini` 的 `Language`（`auto` / `zh` / `en`）
//! → 系统 UI 语言（中文系统用中文，其余用英文）。
//!
//! 用法：静态文案用 `tr!("中文", "English")`，带插值的文案用
//! `trf!("PID {} 注入失败：{}", "PID {} injection failed: {}", pid, msg)`。

use std::sync::atomic::{AtomicU8, Ordering};

pub const ZH: u8 = 0;
pub const EN: u8 = 1;

static LANG: AtomicU8 = AtomicU8::new(ZH);

/// Win32 主语言 ID：中文（`LANG_CHINESE`）与英文（`LANG_ENGLISH`）
const PRIMARY_LANG_CHINESE: u16 = 0x04;

/// 解析语言标签；`auto` / `system` / 空串 / 无法识别返回 `None`。
pub fn parse_tag(tag: &str) -> Option<u8> {
    let t = tag.trim().to_ascii_lowercase();
    if t.is_empty() || t == "auto" || t == "system" {
        return None;
    }
    if t == "zh" || t.starts_with("zh-") || t.starts_with("zh_") || t == "cn" || t == "chinese" {
        Some(ZH)
    } else if t == "en" || t.starts_with("en-") || t.starts_with("en_") || t == "english" {
        Some(EN)
    } else {
        None
    }
}

/// 由 Win32 LANGID（`GetUserDefaultUILanguage` 的返回值）推断界面语言：
/// 中文界面 → 中文，其余（含英文及其他语言）→ 英文。
pub fn from_lang_id(lang_id: u16) -> u8 {
    if lang_id & 0x03FF == PRIMARY_LANG_CHINESE {
        ZH
    } else {
        EN
    }
}

/// 纯函数形式的解析优先级：环境变量 > 配置文件 > 系统语言。
pub fn resolve(env: Option<&str>, config: &str, system_lang_id: u16) -> u8 {
    if let Some(l) = env.and_then(parse_tag) {
        return l;
    }
    if let Some(l) = parse_tag(config) {
        return l;
    }
    from_lang_id(system_lang_id)
}

pub fn set(lang: u8) {
    LANG.store(lang, Ordering::Relaxed);
}

pub fn current() -> u8 {
    LANG.load(Ordering::Relaxed)
}

pub fn is_en() -> bool {
    current() == EN
}

/// 按系统语言（或环境变量 / 配置覆盖）初始化界面语言。须在显示任何界面或写日志之前调用。
pub fn init(config_lang: &str) {
    let env = std::env::var("FAMILYNEXT_LANG").ok();
    let sys_id = unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() };
    set(resolve(env.as_deref(), config_lang, sys_id));
}

/// 给定语言下二选一。
#[inline]
pub fn pick(lang: u8, zh: &'static str, en: &'static str) -> &'static str {
    if lang == EN {
        en
    } else {
        zh
    }
}

/// 按当前界面语言二选一。
#[inline]
pub fn t(zh: &'static str, en: &'static str) -> &'static str {
    pick(current(), zh, en)
}

/// 静态双语文案：`tr!("中文", "English")` → `&'static str`。
#[macro_export]
macro_rules! tr {
    ($zh:literal, $en:literal $(,)?) => {
        $crate::i18n::t($zh, $en)
    };
}

/// 带插值的双语文案：两套模板占位符数量须一致。
#[macro_export]
macro_rules! trf {
    ($zh:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        if $crate::i18n::is_en() {
            format!($en $(, $arg)*)
        } else {
            format!($zh $(, $arg)*)
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tag_parsing() {
        assert_eq!(parse_tag("zh"), Some(ZH));
        assert_eq!(parse_tag("zh-CN"), Some(ZH));
        assert_eq!(parse_tag(" ZH_tw "), Some(ZH));
        assert_eq!(parse_tag("chinese"), Some(ZH));
        assert_eq!(parse_tag("en"), Some(EN));
        assert_eq!(parse_tag("en-US"), Some(EN));
        assert_eq!(parse_tag("English"), Some(EN));
        assert_eq!(parse_tag("auto"), None);
        assert_eq!(parse_tag(""), None);
        assert_eq!(parse_tag("fr-FR"), None);
    }

    #[test]
    fn system_language_mapping() {
        // 0x0804 = zh-CN，0x0404 = zh-TW，0x0C04 = zh-HK → 中文
        assert_eq!(from_lang_id(0x0804), ZH);
        assert_eq!(from_lang_id(0x0404), ZH);
        assert_eq!(from_lang_id(0x0C04), ZH);
        // 0x0409 = en-US，0x0809 = en-GB，0x0411 = ja-JP → 英文（非中文界面默认英文）
        assert_eq!(from_lang_id(0x0409), EN);
        assert_eq!(from_lang_id(0x0809), EN);
        assert_eq!(from_lang_id(0x0411), EN);
    }

    #[test]
    fn precedence_env_over_config_over_system() {
        assert_eq!(resolve(Some("en"), "zh", 0x0804), EN);
        assert_eq!(resolve(Some("zh"), "en", 0x0409), ZH);
        assert_eq!(resolve(Some("auto"), "zh", 0x0409), ZH);
        assert_eq!(resolve(None, "en", 0x0804), EN);
        assert_eq!(resolve(None, "auto", 0x0804), ZH);
        assert_eq!(resolve(None, "auto", 0x0409), EN);
        assert_eq!(resolve(None, "", 0x0411), EN);
    }

    #[test]
    fn macros_follow_current_language() {
        set(ZH);
        assert_eq!(tr!("中文", "English"), "中文");
        assert_eq!(trf!("PID {} 失败", "PID {} failed", 7), "PID 7 失败");
        set(EN);
        assert_eq!(tr!("中文", "English"), "English");
        assert_eq!(trf!("PID {} 失败", "PID {} failed", 7), "PID 7 failed");
        set(ZH);
    }
}
