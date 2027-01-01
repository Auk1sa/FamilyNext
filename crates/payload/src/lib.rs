//! FamilyNext.dll —— 注入到 Steam 进程内的解锁内核。
//!
//! 作者：Auk1sa
//!
//! 模块与职责：
//! * 控制面：命名管道 `\\.\pipe\FamilyNextUnlocker`
//!   （`PING` / `GET_STATUS` / `GET_HOOKS` / `SET_PROTECTION` / `SET_SILENT` / `SET_CUSTOM_NAME`）；
//! * 配置：`HKCU\Software\FamilyNextUnlocker`（ProtectionEnabled / SilentMode / CustomNameEnabled）；
//! * 解锁核心（package）：`CheckAppOwnership` 结果结构体原地改写 + `BIsSubscribedFromFamilySharing` 短路；
//! * 网络报文（netpacket）：出站 `0x2E6/0x1522` 改写 `GamePlayed.owner_id`；入站 `0x24BD`/`0x24BE`
//!   清空负载，`ServiceMethod*` 中 `target_job_name` 含 `NotifyRunningApps` 时清空 `running_apps`；
//! * 杂项（misc）：`SpawnProcess` 拦截 `gameoverlayui.exe` / `steamerrorreporter`；
//! * 传输层：按 `-udp/-forceudp/-websocket`、`FAMILYNEXT_TRANSPORT/FORCE_UDP`、
//!   `HKCU\Software\FamilyNext\Transport\TransportMode` 决定模式并改写两处 `SETL`；
//! * `FAMILYNEXT_DISABLE` 逗号列表按 `misc` / `netpacket` / `package` 分组禁用。
//!
//! 初始化顺序：读取配置 → 定位 `steamclient64.dll` → 安装 Hook → 应用传输补丁 → 最后启动管道，
//! 因此管道一旦可用即代表 Hook 已安装完毕。

#![allow(non_snake_case)]

mod config;
mod detour;
mod hooks;
mod log;
mod module;
mod pattern;
mod pipe;
mod transport;

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Foundation::{BOOL, HINSTANCE};
use windows::Win32::System::LibraryLoader::DisableThreadLibraryCalls;

pub const DLL_NAME: &str = "FamilyNext.dll";
pub const AUTHOR: &str = "Auk1sa";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

const DLL_PROCESS_ATTACH: u32 = 1;

static INIT_ONCE: AtomicBool = AtomicBool::new(false);

/// DLL 入口。只做最小动作（禁用线程回调 + 起初始化线程），重活在 `init` 里做，
/// 避免在加载器锁内做模块扫描/代码改写。
#[no_mangle]
pub extern "system" fn DllMain(hmodule: HINSTANCE, reason: u32, _reserved: *mut c_void) -> BOOL {
    if reason == DLL_PROCESS_ATTACH {
        unsafe {
            let _ = DisableThreadLibraryCalls(hmodule);
        }
        let _ = std::thread::Builder::new()
            .name("fn-init".into())
            .spawn(move || {
                // 线程内兜底：即便初始化路径意外 panic 也只终止本线程，不拖垮宿主 Steam
                if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| init(hmodule))).is_err()
                {
                    log::info("初始化线程捕获到 panic，已隔离");
                }
            });
    }
    BOOL(1)
}

fn init(hmodule: HINSTANCE) {
    if INIT_ONCE.swap(true, Ordering::SeqCst) {
        return;
    }
    log::info(&format!(
        "{DLL_NAME} v{VERSION} by {AUTHOR} 开始初始化 (hmodule={:#x})",
        hmodule.0 as usize
    ));
    config::load();
    log::info(&format!(
        "配置: protection={} silent={} custom_name={}",
        config::protection(),
        config::silent(),
        config::custom_name()
    ));

    match module::Module::find("steamclient64.dll") {
        Some(module) => {
            log::info(&format!(
                "steamclient64.dll 基址={:#x} 大小={:#x}",
                module.base, module.size
            ));
            hooks::install_all(&module);
            let mode = transport::resolve_mode();
            log::info(&format!("传输模式解析结果: {mode}"));
            transport::apply_transport_patch(&module, mode);
        }
        None => log::info("steamclient64.dll 尚未加载，Hook 与传输补丁跳过（控制面仍可用）"),
    }

    // 控制面最后启动：管道一旦出现就代表上面的 Hook 安装已经结束，
    // 管理器的 GET_HOOKS 不会读到「装了一半」的中间状态。
    match pipe::spawn_server() {
        Ok(_) => log::info("命名管道服务已启动"),
        Err(e) => log::info(&format!("命名管道线程启动失败: {e}")),
    }
}
