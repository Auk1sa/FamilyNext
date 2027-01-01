//! `%LOCALAPPDATA%\FamilyNext\config.ini` 读写；缺失的键一律使用默认值。

use std::fs;
use std::path::Path;

#[derive(Clone, Debug)]
pub struct Config {
    pub targets: String,
    pub delay_ms: u64,
    pub poll_ms: u64,
    pub inject_existing: bool,
    pub launch_steam: bool,
    pub steam_path: String,
    pub inject_enabled: bool,
    pub require_module: String,
    pub ready_pipe: String,
    pub ready_timeout_ms: u64,
    pub auto_enable_protection: bool,
    pub shutdown_timeout_ms: u64,
    pub force_kill_steam: bool,
    pub dll_override: String,
    // ---- 注入时序与迟到判定
    /// 发现新进程的轮询间隔（毫秒）
    pub process_poll_ms: u64,
    /// 等待 RequireModule 出现时的自旋间隔（毫秒）
    pub module_poll_ms: u64,
    /// 首次看到进程时模块已存在、且进程已运行超过这个毫秒数 → 判定为「迟到注入」
    pub late_inject_warn_ms: u64,
    /// 迟到注入后自动重启 Steam（默认关：只在日志/状态里提示）
    pub auto_restart_on_late_inject: bool,
    /// 界面语言：`auto`（跟随系统）/ `zh` / `en`
    pub language: String,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            targets: "steam.exe".into(),
            delay_ms: 2000,
            poll_ms: 300,
            inject_existing: true,
            launch_steam: false,
            steam_path: String::new(),
            inject_enabled: true,
            require_module: "steamclient64.dll".into(),
            ready_pipe: r"\\.\pipe\FamilyNextUnlocker".into(),
            ready_timeout_ms: 8000,
            auto_enable_protection: true,
            shutdown_timeout_ms: 20000,
            force_kill_steam: false,
            dll_override: String::new(),
            process_poll_ms: 30,
            module_poll_ms: 1,
            late_inject_warn_ms: 15_000,
            auto_restart_on_late_inject: false,
            language: "auto".into(),
        }
    }
}

pub const DEFAULT_TEMPLATE: &str = "[General]\r\n\
; 进程启动后最少等多少毫秒再注入。配了 RequireModule 之后这一项会被忽略\r\n\
DelayMs=2000\r\n\
; 轮询间隔（毫秒）。解锁关闭时的休眠间隔；进程发现间隔见 ProcessPollMs\r\n\
PollMs=300\r\n\
InjectExisting=true\r\n\
LaunchSteamOnStart=false\r\n\
SteamPath=\r\n\
InjectEnabled=true\r\n\
; 注入前要求目标进程已加载的模块（逗号分隔），留空 = 不等待\r\n\
RequireModule=steamclient64.dll\r\n\
; 注入后的就绪信号：DLL 建出这个管道\r\n\
ReadyPipe=\\\\.\\pipe\\FamilyNextUnlocker\r\n\
ReadyTimeoutMs=8000\r\n\
AutoEnableProtection=true\r\n\
ShutdownTimeoutMs=20000\r\n\
ForceKillSteam=false\r\n\
Targets=steam.exe\r\n\
DllOverride=\r\n\
; 发现新 steam.exe 的轮询间隔（毫秒）\r\n\
ProcessPollMs=30\r\n\
; 等待 RequireModule 出现时的自旋间隔（毫秒）\r\n\
ModulePollMs=1\r\n\
; 首次看到进程时模块已加载、且进程已运行超过该毫秒数 → 判定为迟到注入并提示重启 Steam\r\n\
LateInjectWarnMs=15000\r\n\
; 迟到注入后自动重启 Steam\r\n\
AutoRestartOnLateInject=false\r\n\
; 界面语言：auto（跟随系统）/ zh / en\r\n\
Language=auto\r\n";

/// 英文版默认配置模板（界面语言为英文时写入）。
pub const DEFAULT_TEMPLATE_EN: &str = "[General]\r\n\
; Minimum milliseconds to wait after the process starts before injecting. Ignored when RequireModule is set\r\n\
DelayMs=2000\r\n\
; Poll interval (ms). Idle interval when unlocking is off; process discovery interval is ProcessPollMs\r\n\
PollMs=300\r\n\
InjectExisting=true\r\n\
LaunchSteamOnStart=false\r\n\
SteamPath=\r\n\
InjectEnabled=true\r\n\
; Modules that must be loaded in the target process before injecting (comma separated); empty = do not wait\r\n\
RequireModule=steamclient64.dll\r\n\
; Readiness signal after injection: the DLL creates this pipe\r\n\
ReadyPipe=\\\\.\\pipe\\FamilyNextUnlocker\r\n\
ReadyTimeoutMs=8000\r\n\
AutoEnableProtection=true\r\n\
ShutdownTimeoutMs=20000\r\n\
ForceKillSteam=false\r\n\
Targets=steam.exe\r\n\
DllOverride=\r\n\
; Poll interval for discovering new steam.exe processes (ms)\r\n\
ProcessPollMs=30\r\n\
; Spin interval while waiting for RequireModule (ms)\r\n\
ModulePollMs=1\r\n\
; Module already loaded on first sight and process running longer than this (ms) → late injection, prompt to restart Steam\r\n\
LateInjectWarnMs=15000\r\n\
; Restart Steam automatically after late injection\r\n\
AutoRestartOnLateInject=false\r\n\
; UI language: auto (follow system) / zh / en\r\n\
Language=auto\r\n";

/// 当前界面语言对应的默认配置模板。
pub fn default_template() -> &'static str {
    if crate::i18n::is_en() {
        DEFAULT_TEMPLATE_EN
    } else {
        DEFAULT_TEMPLATE
    }
}

fn get_bool(v: &str, def: bool) -> bool {
    let l = v.trim().to_lowercase();
    match l.as_str() {
        "" => def,
        "1" | "true" | "yes" | "on" => true,
        _ => false,
    }
}

fn get_u64(v: &str, def: u64) -> u64 {
    v.trim().parse::<u64>().unwrap_or(def)
}

impl Config {
    pub fn targets_list(&self) -> Vec<String> {
        let t: Vec<String> = self
            .targets
            .split(';')
            .flat_map(|s| s.split(','))
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
        if t.is_empty() {
            vec!["steam.exe".into()]
        } else {
            t
        }
    }

    pub fn require_modules(&self) -> Vec<String> {
        self.require_module
            .split(',')
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty())
            .collect()
    }
}

pub fn load(path: &Path) -> Config {
    if !path.is_file() {
        let _ = fs::write(path, default_template());
    }
    let mut c = Config::default();
    let raw = match fs::read(path) {
        Ok(b) => String::from_utf8_lossy(&b).into_owned(),
        Err(_) => return c,
    };
    let mut rewrite_pipe: Option<String> = None;
    for line in raw.lines() {
        let line = line.trim();
        if line.is_empty()
            || line.starts_with(';')
            || line.starts_with('#')
            || line.starts_with('[')
        {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let k = k.trim().to_lowercase();
        let v = v.trim().to_string();
        match k.as_str() {
            "targets" => c.targets = if v.is_empty() { "steam.exe".into() } else { v },
            "delayms" => c.delay_ms = get_u64(&v, 2000),
            "pollms" => c.poll_ms = get_u64(&v, 300),
            "injectexisting" => c.inject_existing = get_bool(&v, true),
            "launchsteamonstart" => c.launch_steam = get_bool(&v, false),
            "steampath" => c.steam_path = v,
            "injectenabled" => c.inject_enabled = get_bool(&v, true),
            "requiremodule" => c.require_module = v,
            "readypipe" => {
                // DLL 固定创建新管道；配置里的旧管道名或其它自定义值一律回落默认值并回写配置文件
                if v.to_ascii_lowercase().ends_with("familynextunlocker") {
                    c.ready_pipe = v;
                } else {
                    c.ready_pipe = Config::default().ready_pipe;
                    rewrite_pipe = Some(c.ready_pipe.clone());
                }
            }
            "readytimeoutms" => c.ready_timeout_ms = get_u64(&v, 8000),
            "autoenableprotection" => c.auto_enable_protection = get_bool(&v, true),
            "shutdowntimeoutms" => c.shutdown_timeout_ms = get_u64(&v, 20000),
            "forcekillsteam" => c.force_kill_steam = get_bool(&v, false),
            "dlloverride" => c.dll_override = v,
            "processpollms" => c.process_poll_ms = get_u64(&v, 30),
            "modulepollms" => c.module_poll_ms = get_u64(&v, 1),
            "lateinjectwarnms" => c.late_inject_warn_ms = get_u64(&v, 15_000),
            "autorestartonlateinject" => c.auto_restart_on_late_inject = get_bool(&v, false),
            "language" => {
                c.language = if v.is_empty() { "auto".into() } else { v };
            }
            _ => {}
        }
    }
    if let Some(p) = rewrite_pipe {
        set_ini_value(path, "ReadyPipe", &p);
    }
    // 夹取到安全范围
    c.poll_ms = c.poll_ms.clamp(100, 60_000);
    c.process_poll_ms = c.process_poll_ms.clamp(5, 5_000);
    c.module_poll_ms = c.module_poll_ms.clamp(0, 500);
    c.ready_timeout_ms = c.ready_timeout_ms.clamp(0, 120_000);
    c.shutdown_timeout_ms = c.shutdown_timeout_ms.clamp(1_000, 600_000);
    c.delay_ms = c.delay_ms.min(600_000);
    c.late_inject_warn_ms = c.late_inject_warn_ms.clamp(0, 3_600_000);
    c
}

/// 只改 InjectEnabled 这一行，保留其余内容（含注释）
pub fn save_inject_enabled(path: &Path, on: bool) {
    let raw = fs::read_to_string(path).unwrap_or_default();
    let want = format!("InjectEnabled={}", if on { "true" } else { "false" });
    let mut out = String::new();
    let mut found = false;
    for line in raw.split('\n') {
        let l = line.trim_end_matches('\r');
        if l.trim_start().to_lowercase().starts_with("injectenabled") {
            out.push_str(&want);
            found = true;
        } else {
            out.push_str(l);
        }
        out.push_str("\r\n");
    }
    if !found {
        out.push_str(&want);
        out.push_str("\r\n");
    }
    let _ = fs::write(path, out);
}

/// 只改配置文件里指定键的一行（不存在则追加），保留其余内容与注释。
fn set_ini_value(path: &Path, key: &str, value: &str) {
    let raw = fs::read_to_string(path).unwrap_or_default();
    let want = format!("{key}={value}");
    let mut out = String::new();
    let mut found = false;
    for line in raw.split('\n') {
        let l = line.trim_end_matches('\r');
        let is_key = l
            .trim_start()
            .split_once('=')
            .map(|(k, _)| k.trim().eq_ignore_ascii_case(key))
            .unwrap_or(false);
        if is_key && !found {
            out.push_str(&want);
            found = true;
        } else {
            out.push_str(l);
        }
        out.push_str("\r\n");
    }
    if !found {
        out.push_str(&want);
        out.push_str("\r\n");
    }
    let _ = fs::write(path, out);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_ini(tag: &str) -> std::path::PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!(
            "familynext-test-{tag}-{}-{nanos}.ini",
            std::process::id()
        ))
    }

    #[test]
    fn ready_pipe_legacy_value_is_migrated_and_rewritten() {
        let p = temp_ini("legacy");
        let legacy = "[General]\r\nReadyPipe=\\\\.\\pipe\\LegacyPipe\r\nInjectEnabled=false\r\n";
        fs::write(&p, legacy).unwrap();
        let c = load(&p);
        assert_eq!(c.ready_pipe, r"\\.\pipe\FamilyNextUnlocker");
        assert!(!c.inject_enabled);
        let rewritten = fs::read_to_string(&p).unwrap();
        assert!(
            rewritten.contains(r"ReadyPipe=\\.\pipe\FamilyNextUnlocker"),
            "{rewritten}"
        );
        assert!(!rewritten.contains("LegacyPipe"));
        assert!(rewritten.contains("InjectEnabled=false"));
        let _ = fs::remove_file(&p);
    }

    #[test]
    fn ready_pipe_new_value_is_kept() {
        let p = temp_ini("newpipe");
        fs::write(&p, "ReadyPipe=\\\\.\\pipe\\FamilyNextUnlocker\r\n").unwrap();
        let before = fs::read(&p).unwrap();
        let c = load(&p);
        assert_eq!(c.ready_pipe, r"\\.\pipe\FamilyNextUnlocker");
        assert_eq!(fs::read(&p).unwrap(), before, "合法配置不应被改写");
        let _ = fs::remove_file(&p);
    }

    #[test]
    fn language_key_is_parsed_and_defaulted() {
        let p = temp_ini("lang");
        fs::write(&p, "[General]\r\nLanguage=en\r\n").unwrap();
        assert_eq!(load(&p).language, "en");
        let p2 = temp_ini("lang-default");
        let c = load(&p2);
        assert_eq!(c.language, "auto");
        let written = fs::read_to_string(&p2).unwrap();
        assert!(written.contains("Language=auto"), "{written}");
        let _ = fs::remove_file(&p);
        let _ = fs::remove_file(&p2);
    }

    #[test]
    fn default_template_roundtrip() {
        let p = temp_ini("template");
        let c = load(&p);
        assert_eq!(c.ready_pipe, r"\\.\pipe\FamilyNextUnlocker");
        assert_eq!(c.require_module, "steamclient64.dll");
        assert_eq!(c.poll_ms, 300);
        assert_eq!(c.targets_list(), vec!["steam.exe".to_string()]);
        let written = fs::read_to_string(&p).unwrap();
        assert!(written.contains(r"ReadyPipe=\\.\pipe\FamilyNextUnlocker"));
        let _ = fs::remove_file(&p);
    }
}
