//! 进程监视：发现新的 steam.exe → 等 RequireModule 出现 → 立即注入 → 等就绪管道 → 查询钩子状态。
//!
//! 关键设计：
//! 1. 每个 PID 独立线程处理，模块自旋不阻塞其他 PID；
//! 2. 模块自旋间隔 ModulePollMs（默认 1ms）+ PEB 直读，缩短「模块出现 → 注入完成」的延迟并记录延迟；
//! 3. 「迟到注入」判定：首次看到进程时模块已在、进程已运行 > LateInjectWarnMs → 明确提示需重启 Steam
//!    （可选自动重启）；
//! 4. 就绪判定：等载荷的控制管道出现后调用 `GET_HOOKS`，两个核心钩子（check / family）均被接管
//!    才判定成功；`check=2` 表示该入口由其它模块的跳转接管（两层钩子已串链），同样视为就绪。

use std::collections::HashSet;
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::app::{app, App, HookState};
use crate::inject::{ensure_protection, inject_dll, pipe_call, pipe_full, wait_pipe};
use crate::sys::{
    list_processes, module_present, now_100ns, payload_present, process_create_time, process_image,
};

/// 我们自己拉起的同映像辅助进程（如 `steam.exe -shutdown`），不当作注入目标
fn ignored() -> &'static Mutex<HashSet<u32>> {
    static IGN: OnceLock<Mutex<HashSet<u32>>> = OnceLock::new();
    IGN.get_or_init(|| Mutex::new(HashSet::new()))
}
pub fn ignore_pid(pid: u32) {
    ignored().lock().unwrap().insert(pid);
}
pub fn is_ignored(pid: u32) -> bool {
    ignored().lock().unwrap().contains(&pid)
}
const MAX_WAIT_MODULE_MS: u64 = 20_000;

pub fn spawn_watcher() -> JoinHandle<()> {
    std::thread::Builder::new()
        .name("watcher".into())
        .spawn(watcher_loop)
        .expect("spawn watcher")
}

fn is_target(cfg: &crate::config::Config, name: &str) -> bool {
    cfg.targets_list().iter().any(|t| t == name)
}

fn watcher_loop() {
    let mut handled: HashSet<(u32, u64)> = HashSet::new();
    let mut order: std::collections::VecDeque<(u32, u64)> = Default::default();
    while !crate::app::stopping() {
        let cfg = app().cfg();
        if !cfg.inject_enabled {
            std::thread::sleep(Duration::from_millis(cfg.poll_ms));
            continue;
        }
        for p in list_processes() {
            if !is_target(&cfg, &p.name) || is_ignored(p.pid) {
                continue;
            }
            let Some(ct) = process_create_time(p.pid) else {
                continue;
            };
            let key = (p.pid, ct);
            if handled.contains(&key) {
                continue;
            }
            let age_ms = now_100ns().saturating_sub(ct) / 10_000;
            // InjectExisting=false：只处理「刚起来」的进程（≤2s），老进程不碰
            if !cfg.inject_existing && age_ms > 2_000 {
                handled.insert(key);
                order.push_back(key);
                continue;
            }
            // 预先就存在、且没有加载目标模块的老进程（辅助进程）：静默忽略
            if age_ms > MAX_WAIT_MODULE_MS && !module_ready(p.pid, &cfg) {
                handled.insert(key);
                order.push_back(key);
                while order.len() > 256 {
                    if let Some(old) = order.pop_front() {
                        handled.remove(&old);
                    }
                }
                continue;
            }
            handled.insert(key);
            order.push_back(key);
            while order.len() > 256 {
                if let Some(old) = order.pop_front() {
                    handled.remove(&old);
                }
            }
            app().set_hook(HookState::Waiting { pid: p.pid });
            let cfg2 = cfg.clone();
            std::thread::Builder::new()
                .name(format!("inject-{}", p.pid))
                .spawn(move || handle_pid(p.pid, ct, age_ms, cfg2))
                .ok();
        }
        std::thread::sleep(Duration::from_millis(cfg.process_poll_ms));
    }
}

fn module_ready(pid: u32, cfg: &crate::config::Config) -> bool {
    let reqs = cfg.require_modules();
    if reqs.is_empty() {
        return true;
    }
    reqs.iter().any(|m| module_present(pid, m))
}

/// 处理单个 PID；`age_ms` = 首次发现时进程已运行的毫秒数
pub fn handle_pid(pid: u32, ct: u64, age_ms: u64, cfg: crate::config::Config) {
    if is_ignored(pid) {
        return;
    }
    let first_saw_module = module_ready(pid, &cfg);
    let late = first_saw_module && age_ms > cfg.late_inject_warn_ms;

    if !first_saw_module {
        // 自旋等模块出现（抢在登录握手之前）
        let t0 = Instant::now();
        loop {
            if crate::app::stopping() {
                return;
            }
            let total_age = now_100ns().saturating_sub(ct) / 10_000;
            if is_ignored(pid) {
                return;
            }
            if total_age > MAX_WAIT_MODULE_MS || t0.elapsed() > Duration::from_millis(15_000) {
                // 进程已退出（辅助进程）或另一 Steam 已解锁：静默放弃，不写日志、不覆盖状态
                let gone = process_create_time(pid).is_none();
                let other_ready = matches!(*app().hook.lock().unwrap(), HookState::Ready { pid: p, .. } if p != pid);
                if gone || other_ready {
                    return;
                }
                crate::log!(
                    "{}",
                    crate::trf!(
                        "PID {} 等 {} 超时",
                        "PID {} timed out waiting for {}",
                        pid,
                        cfg.require_module
                    )
                );
                app().set_hook(HookState::Failed {
                    pid,
                    why: crate::tr!("等待模块超时", "Timed out waiting for the module").into(),
                });
                return;
            }
            if module_ready(pid, &cfg) {
                break;
            }
            std::thread::sleep(Duration::from_millis(cfg.module_poll_ms));
        }
    }

    let t_module = Instant::now();

    if payload_present(pid) {
        crate::log!(
            "{}",
            crate::trf!(
                "PID {} 已解锁，跳过",
                "PID {} already unlocked, skipping",
                pid
            )
        );
        app().set_hook(HookState::Ready { pid, latency_ms: 0 });
        return;
    }

    let res = inject_dll(pid, &app().dll_path);
    let latency_ms = t_module.elapsed().as_millis() as u64;
    match res {
        Ok(_) => {}
        Err(msg) => {
            crate::log!(
                "{}",
                crate::trf!(
                    "PID {} 注入失败：{}",
                    "PID {} injection failed: {}",
                    pid,
                    msg
                )
            );
            app().set_hook(HookState::Failed { pid, why: msg });
            return;
        }
    }

    std::thread::sleep(Duration::from_millis(150));
    if !payload_present(pid) {
        let why = crate::tr!("注入后未找到模块", "Module not found after injection").to_string();
        crate::log!(
            "{}",
            crate::trf!(
                "PID {} 注入后未找到模块",
                "PID {} module not found after injection",
                pid
            )
        );
        app().set_hook(HookState::Failed { pid, why });
        return;
    }

    if late {
        let age_s = age_ms / 1000;
        crate::log!(
            "{}",
            crate::trf!(
                "⚠ PID {} 注入偏晚（已运行 {}s），可能未生效，请重启 Steam",
                "⚠ PID {} injected late (running for {} s); it may not take effect, please restart Steam",
                pid,
                age_s
            )
        );
        app().set_hook(HookState::Late { pid, age_s });
        if cfg.auto_restart_on_late_inject {
            crate::log!("{}", crate::tr!("自动重启 Steam", "Auto-restarting Steam"));
            crate::steam::spawn_restart();
        }
        return;
    }

    let full = pipe_full(&cfg.ready_pipe);
    if full.is_empty() {
        app().set_hook(HookState::Ready { pid, latency_ms });
        return;
    }
    if !wait_pipe(&full, cfg.ready_timeout_ms) {
        let why = crate::tr!("hook 未就绪", "Hooks not ready").to_string();
        crate::log!(
            "{}",
            crate::trf!(
                "PID {} 注入后 hook 未就绪，请重启 Steam",
                "PID {} hooks not ready after injection, please restart Steam",
                pid
            )
        );
        app().set_hook(HookState::Failed { pid, why });
        return;
    }
    // 管道就绪后向 DLL 查询各钩子的实时状态（0=未挂钩 1=本 DLL 2=外部跳转占用）；
    // 若恰逢安装尾声（部分状态仍为 0），短轮询等待其完成，而不是立刻判失败。
    let info = query_hooks(&full);
    match hook_verdict(&info) {
        HookVerdict::Ready {
            check,
            family,
            spawn,
        } => {
            let note = if check == 2 {
                crate::tr!(
                    "（CheckAppOwnership 由其它模块接管）",
                    " (CheckAppOwnership taken over by another module)"
                )
            } else {
                ""
            };
            crate::log!(
                "{}",
                crate::trf!(
                    "已解锁 Steam · PID {} · 注入延迟 {} ms · 钩子 check={} family={} spawn={}{}",
                    "Steam unlocked · PID {} · injection latency {} ms · hooks check={} family={} spawn={}{}",
                    pid,
                    latency_ms,
                    check,
                    family,
                    spawn,
                    note
                )
            );
            ensure_protection(&full, cfg.auto_enable_protection);
            app().set_hook(HookState::Ready { pid, latency_ms });
        }
        HookVerdict::NotReady { check, family } => {
            let why = crate::trf!(
                "钩子未就位（check={check} family={family}）",
                "Hooks not ready (check={check} family={family})"
            );
            crate::log!(
                "{}",
                crate::trf!(
                    "PID {} {} · 请重启 Steam 或查看载荷日志",
                    "PID {} {} · please restart Steam or check the payload log",
                    pid,
                    why
                )
            );
            app().set_hook(HookState::Failed { pid, why });
        }
        HookVerdict::Legacy => {
            // 载荷不响应 GET_HOOKS（如不实现该命令的 DLL）：退回「管道就绪即成功」的兼容行为
            crate::log!(
                "{}",
                crate::trf!(
                    "已解锁 Steam · PID {} · 注入延迟 {} ms",
                    "Steam unlocked · PID {} · injection latency {} ms",
                    pid,
                    latency_ms
                )
            );
            ensure_protection(&full, cfg.auto_enable_protection);
            app().set_hook(HookState::Ready { pid, latency_ms });
        }
    }
}

/// 从 `OK version=2.0.0 check=1 family=1 spawn=1 transport=0` 这类应答中取某个键的数值。
fn kv_u8(line: &str, key: &str) -> Option<u8> {
    line.split_whitespace().find_map(|tok| {
        let (k, v) = tok.split_once('=')?;
        if k == key {
            v.parse().ok()
        } else {
            None
        }
    })
}

/// `GET_HOOKS` 应答的判定结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HookVerdict {
    /// 两个核心钩子均已由本 DLL 或其它模块接管（check/family 非 0）
    Ready { check: u8, family: u8, spawn: u8 },
    /// 至少一个核心钩子完全未挂钩
    NotReady { check: u8, family: u8 },
    /// 应答里没有 check/family 字段（不支持 GET_HOOKS 的载荷或出错），走兼容分支
    Legacy,
}

fn hook_verdict(info: &str) -> HookVerdict {
    match (kv_u8(info, "check"), kv_u8(info, "family")) {
        (Some(c), Some(f)) if c != 0 && f != 0 => HookVerdict::Ready {
            check: c,
            family: f,
            spawn: kv_u8(info, "spawn").unwrap_or(0),
        },
        (Some(c), Some(f)) => HookVerdict::NotReady {
            check: c,
            family: f,
        },
        _ => HookVerdict::Legacy,
    }
}

/// 查询钩子状态；若尚未就绪则每 120ms 重试，最多等 2.5s（覆盖 DLL 安装尾声的短暂中间态）。
fn query_hooks(full: &str) -> String {
    let deadline = Instant::now() + Duration::from_millis(2500);
    loop {
        let info = pipe_call(full, "GET_HOOKS", "1", 800).unwrap_or_default();
        if info.starts_with("ERR") {
            return info; // 不支持 GET_HOOKS 的载荷返回 ERR，无需等待
        }
        if matches!(hook_verdict(&info), HookVerdict::Ready { .. }) {
            return info;
        }
        if Instant::now() >= deadline {
            return info;
        }
        std::thread::sleep(Duration::from_millis(120));
    }
}

/// UI 开关打开时：对正在运行的目标进程立即注入（在线程池里执行，避免卡 UI）
pub fn spawn_inject_now() {
    std::thread::Builder::new()
        .name("inject-now".into())
        .spawn(|| {
            let cfg = app().cfg();
            for p in list_processes() {
                if !is_target(&cfg, &p.name) {
                    continue;
                }
                let Some(ct) = process_create_time(p.pid) else {
                    continue;
                };
                let age_ms = now_100ns().saturating_sub(ct) / 10_000;
                handle_pid(p.pid, ct, age_ms, cfg.clone());
            }
        })
        .ok();
}

/// 供重启流程用：找到与给定 steam.exe 路径一致的 PID
pub fn pids_for_image(exe: &str) -> Vec<u32> {
    list_processes()
        .into_iter()
        .filter(|p| p.name == "steam.exe")
        .filter(|p| !is_ignored(p.pid))
        .filter(|p| process_image(p.pid).is_some_and(|img| crate::sys::same_path(&img, exe)))
        .map(|p| p.pid)
        .collect()
}

pub fn steam_running() -> bool {
    let cfg = app().cfg();
    list_processes().iter().any(|p| is_target(&cfg, &p.name))
}

#[allow(dead_code)]
fn _assert_send(_: Arc<App>) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_hook_reply() {
        let line = "OK version=2.0.0 check=1 family=1 spawn=1 transport=0";
        assert_eq!(kv_u8(line, "check"), Some(1));
        assert_eq!(kv_u8(line, "family"), Some(1));
        assert_eq!(kv_u8(line, "spawn"), Some(1));
        assert_eq!(kv_u8(line, "check"), Some(1));
        assert_eq!(
            kv_u8(
                "OK version=2.0.0 check=2 family=0 spawn=0 transport=2",
                "family"
            ),
            Some(0)
        );
        assert_eq!(kv_u8("", "check"), None);
        assert_eq!(kv_u8("ERR unknown-command", "check"), None);
    }

    #[test]
    fn hook_verdicts() {
        assert_eq!(
            hook_verdict("OK version=2.0.0 check=1 family=1 spawn=1 transport=0"),
            HookVerdict::Ready {
                check: 1,
                family: 1,
                spawn: 1
            }
        );
        // OpenSteamTool 接管 CheckAppOwnership：check=2 仍视为就绪
        assert_eq!(
            hook_verdict("OK version=2.0.0 check=2 family=1 spawn=0 transport=0"),
            HookVerdict::Ready {
                check: 2,
                family: 1,
                spawn: 0
            }
        );
        // 安装尾声的中间态：family 尚未写入
        assert_eq!(
            hook_verdict("OK version=2.0.0 check=1 family=0 spawn=0 transport=0"),
            HookVerdict::NotReady {
                check: 1,
                family: 0
            }
        );
        // 不支持 GET_HOOKS 的载荷 / 报错 / 空应答
        assert_eq!(hook_verdict("ERR unknown-command"), HookVerdict::Legacy);
        assert_eq!(hook_verdict(""), HookVerdict::Legacy);
    }
}
