#![windows_subsystem = "windows"]
//! FamilyNext 加载器入口。
//!
//! 数据目录：`%LOCALAPPDATA%\FamilyNext\{config.ini,FamilyNext.log,FamilyNext.dll,app.ico}`；
//! 单实例互斥量 `Global\FamilyNext`；命令行参数 `--startup` / `--set-cfg 0|1`。
//! 解锁载荷 `FamilyNext.dll` 构建期内嵌在本 exe 中，运行时释放到数据目录。

mod app;
mod config;
mod i18n;
mod icon;
mod inject;
mod logger;
mod steam;
mod sys;
mod tray;
mod ui;
mod watcher;

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Mutex;

use windows::core::w;
use windows::Win32::Foundation::ERROR_ALREADY_EXISTS;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Shell::{SHGetFolderPathW, CSIDL_FLAG_CREATE, CSIDL_LOCAL_APPDATA};
use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_ICONINFORMATION};

use app::{App, HookState};
use logger::Logger;

const APP_VER: &str = "V2.0 Rust";

/// 内嵌的 FamilyNext.dll（构建期由 build.rs 解析路径并打包，运行时释放）
pub static EMBEDDED_DLL: &[u8] = include_bytes!(env!("FAMILYNEXT_PAYLOAD_DLL"));

fn data_dir() -> PathBuf {
    let mut buf = [0u16; 260];
    let hr = unsafe {
        SHGetFolderPathW(
            None,
            (CSIDL_LOCAL_APPDATA | CSIDL_FLAG_CREATE) as i32,
            None,
            0,
            &mut buf,
        )
    };
    let base = if hr.is_ok() {
        sys::wide_to_string(&buf)
    } else {
        sys::exe_dir()
    };
    PathBuf::from(base).join("FamilyNext")
}

/// 释放内置 DLL。内容一致则不重写（Steam 可能正锁着旧文件）；
/// 被占用且内容不一致时，写到带内容哈希后缀的新文件名，保证新版本仍可注入。
fn release_dll(dir: &Path, embedded: &[u8]) -> Result<String, String> {
    let out = dir.join("FamilyNext.dll");
    if let Ok(cur) = std::fs::read(&out) {
        if cur == embedded {
            return Ok(out.to_string_lossy().into_owned());
        }
    }
    match std::fs::write(&out, embedded) {
        Ok(()) => Ok(out.to_string_lossy().into_owned()),
        Err(e) => {
            let hash = embedded.chunks(8).fold(0u64, |h, c| {
                h ^ u64::from_le_bytes(c.try_into().unwrap_or([0; 8]))
            });
            let alt = dir.join(format!("FamilyNext.{:016X}.dll", hash));
            std::fs::write(&alt, embedded).map_err(|e2| {
                trf!(
                    "释放 DLL 失败：{e} / {e2}",
                    "Failed to extract DLL: {e} / {e2}"
                )
            })?;
            Ok(alt.to_string_lossy().into_owned())
        }
    }
}

/// 清理历史遗留的回退名载荷（`FamilyNext.<16位十六进制>.dll`）。
/// 仍被进程占用而删不掉的会跳过，下次启动再清。
fn cleanup_alt_dlls(dir: &Path) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_ascii_lowercase();
        let is_alt = name.len() == 31
            && name.starts_with("familynext.")
            && name.ends_with(".dll")
            && name.as_bytes()[11..27]
                .iter()
                .all(|b| b.is_ascii_hexdigit());
        if is_alt {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

fn message_box_str(text: &str, icon: windows::Win32::UI::WindowsAndMessaging::MESSAGEBOX_STYLE) {
    let t = sys::to_wide(text);
    unsafe {
        MessageBoxW(
            None,
            windows::core::PCWSTR(t.as_ptr()),
            w!("Family Next"),
            icon,
        );
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let startup = args.iter().any(|a| a.eq_ignore_ascii_case("--startup"));
    let mut set_cfg: Option<i32> = None;
    for (i, a) in args.iter().enumerate() {
        if a.eq_ignore_ascii_case("--set-cfg") {
            if let Some(v) = args.get(i + 1) {
                set_cfg = v.parse().ok();
            }
        }
    }

    let dir = data_dir();
    let _ = std::fs::create_dir_all(&dir);
    // 托盘图标从落盘的 app.ico 加载（LoadImageW 原生支持 PNG 压缩 ICO）
    let ico_path = dir.join("app.ico");
    if std::fs::read(&ico_path).map_or(true, |b| b != icon::ICO_BYTES) {
        let _ = std::fs::write(&ico_path, icon::ICO_BYTES);
    }
    let cfg_path = dir.join("config.ini");
    let cfg = config::load(&cfg_path);
    i18n::init(&cfg.language);

    // 提权辅助实例：只写/删 steam.cfg 就退出
    if let Some(v) = set_cfg {
        if let Some(p) = steam::steam_cfg_path(&cfg) {
            let _ = steam::write_steam_cfg(&p, v == 1);
        }
        return;
    }

    // 单实例
    let _mutex = unsafe { CreateMutexW(None, false, w!("Global\\FamilyNext")) };
    let already = matches!(
        unsafe { windows::Win32::Foundation::GetLastError() },
        Err(e) if e.code() == ERROR_ALREADY_EXISTS.to_hresult()
    );
    if already {
        if !startup {
            message_box_str(
                tr!(
                    "Family Next 已经在运行了（看系统托盘）",
                    "Family Next is already running (check the system tray)"
                ),
                MB_ICONINFORMATION,
            );
        }
        return;
    }

    steam::ensure_registry_state(false);
    cleanup_alt_dlls(&dir);

    let dll_path = match release_dll(&dir, EMBEDDED_DLL) {
        Ok(p) => Some(p),
        Err(_) => {
            if !cfg.dll_override.is_empty() && sys::file_exists(&cfg.dll_override) {
                Some(cfg.dll_override.clone())
            } else {
                None
            }
        }
    };
    let Some(dll_path) = dll_path else {
        message_box_str(
            tr!("内置 DLL 释放失败", "Failed to extract the embedded DLL"),
            MB_ICONERROR,
        );
        return;
    };

    let a = App {
        cfg: Mutex::new(cfg.clone()),
        logger: Logger::new(&dir.join("FamilyNext.log")),
        hook: Mutex::new(HookState::Idle),
        restart_busy: Default::default(),
        stop: Default::default(),
        dll_path,
        data_dir: dir.clone(),
    };
    if app::APP.set(a).is_err() {
        return;
    }

    log!(
        "{}",
        trf!("Family Next {} 已启动", "Family Next {} started", APP_VER)
    );

    watcher::spawn_watcher();

    if cfg.launch_steam && !watcher::steam_running() {
        if let Some(exe) = steam::query_steam_exe(&cfg) {
            log!("{}", tr!("启动 Steam", "Launching Steam"));
            steam::launch_steam(&exe);
        }
    }

    let (tx, rx) = std::sync::mpsc::channel();
    tray::spawn(tx);

    if let Err(e) = ui::run_app(startup, rx) {
        log!(
            "{}",
            trf!("界面异常退出：{e}", "UI exited unexpectedly: {e}")
        );
    }
    app::app().stop.store(true, Ordering::SeqCst);
}
