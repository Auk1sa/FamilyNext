//! 应用共享状态 + 日志宏。

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use crate::config::Config;
use crate::logger::Logger;
use crate::{tr, trf};

#[derive(Clone, Debug, PartialEq)]
pub enum HookState {
    Idle,
    Waiting { pid: u32 },
    Ready { pid: u32, latency_ms: u64 },
    Late { pid: u32, age_s: u64 },
    Failed { pid: u32, why: String },
}

impl HookState {
    pub fn label(&self) -> String {
        match self {
            HookState::Idle => tr!("等待 Steam 启动", "Waiting for Steam to start").into(),
            HookState::Waiting { pid } => trf!(
                "PID {pid}：等待 steamclient64.dll 加载…",
                "PID {pid}: waiting for steamclient64.dll to load…"
            ),
            HookState::Ready { pid, latency_ms: 0 } => {
                trf!("已处于解锁状态（PID {pid}）", "Already unlocked (PID {pid})")
            }
            HookState::Ready { pid, latency_ms } => trf!(
                "已解锁（PID {pid}，模块出现→注入完成 {latency_ms} ms）",
                "Unlocked (PID {pid}, module seen → injection done in {latency_ms} ms)"
            ),
            HookState::Late { pid, age_s } => trf!(
                "需重启 Steam（PID {pid} 注入偏晚，进程已运行 {age_s} s，可能错过登录握手）",
                "Steam restart required (PID {pid} injected late; process has run {age_s} s and may have missed the sign-in handshake)"
            ),
            HookState::Failed { why, .. } => trf!("未成功：{why}", "Not successful: {why}"),
        }
    }
    pub fn needs_restart(&self) -> bool {
        matches!(self, HookState::Late { .. } | HookState::Failed { .. })
    }
}

pub struct App {
    pub cfg: Mutex<Config>,
    pub logger: Logger,
    pub hook: Mutex<HookState>,
    pub restart_busy: AtomicBool,
    pub stop: AtomicBool,
    pub dll_path: String,
    pub data_dir: PathBuf,
}

impl App {
    pub fn cfg(&self) -> Config {
        self.cfg.lock().unwrap().clone()
    }
    pub fn set_hook(&self, s: HookState) {
        *self.hook.lock().unwrap() = s;
        crate::ui::wake();
    }
    pub fn hook_label(&self) -> String {
        self.hook.lock().unwrap().label()
    }
}

pub static APP: OnceLock<App> = OnceLock::new();

pub fn app() -> &'static App {
    APP.get().expect("App 未初始化")
}

pub fn stopping() -> bool {
    app().stop.load(Ordering::SeqCst)
}

#[macro_export]
macro_rules! log {
    ($($arg:tt)*) => {{
        $crate::app::app().logger.write(&format!($($arg)*));
        $crate::ui::wake();
    }};
}
