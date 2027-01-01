//! Steam 相关：定位 steam.exe、重启、steam.cfg、开机自启、DLL 状态注册表。

use std::ffi::c_void;
use std::path::{Path, PathBuf};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, ERROR_FILE_NOT_FOUND, GENERIC_WRITE, HANDLE};
use windows::Win32::Security::{
    DuplicateTokenEx, SecurityImpersonation, TokenPrimary, TOKEN_ALL_ACCESS, TOKEN_ASSIGN_PRIMARY,
    TOKEN_DUPLICATE, TOKEN_QUERY,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, DeleteFileW, GetFileAttributesW, SetFileAttributesW, WriteFile, CREATE_ALWAYS,
    FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_READONLY, FILE_SHARE_READ, INVALID_FILE_ATTRIBUTES,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, KEY_WRITE, REG_DWORD, REG_SAM_FLAGS, REG_SZ,
};
use windows::Win32::System::Threading::{
    CreateProcessWithTokenW, OpenProcess, OpenProcessToken, TerminateProcess, CREATE_NO_WINDOW,
    LOGON_WITH_PROFILE, PROCESS_INFORMATION, PROCESS_TERMINATE, STARTUPINFOW,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{GetShellWindow, GetWindowThreadProcessId};

use crate::app::{app, HookState};
use crate::sys::{exe_path, file_exists, is_admin, normalize_path, to_wide};
use crate::{tr, trf};

// userenv.dll（windows 0.52 未绑定）
#[link(name = "userenv")]
extern "system" {
    fn CreateEnvironmentBlock(token: *mut *mut c_void, htoken: HANDLE, binherit: i32) -> i32;
    fn DestroyEnvironmentBlock(block: *mut c_void) -> i32;
}

pub const REG_PATH: &str = r"Software\FamilyNextUnlocker";
pub const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub const APP_ID: &str = "FamilyNext";

// ---------------------------------------------------------------- 注册表

fn with_key(path: &str, access: REG_SAM_FLAGS, create: bool, f: impl FnOnce(HKEY)) {
    unsafe {
        let mut key = HKEY::default();
        let wp = to_wide(path);
        let ok = if create {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(wp.as_ptr()),
                0,
                None,
                Default::default(),
                access,
                None,
                &mut key,
                None,
            )
            .is_ok()
        } else {
            RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(wp.as_ptr()), 0, access, &mut key).is_ok()
        };
        if !ok {
            return;
        }
        f(key);
        let _ = RegCloseKey(key);
    }
}

fn reg_get_dword(key: HKEY, name: &str) -> Option<u32> {
    unsafe {
        let mut val = 0u32;
        let mut size = 4u32;
        let mut typ = Default::default();
        let ok = RegQueryValueExW(
            key,
            PCWSTR(to_wide(name).as_ptr()),
            None,
            Some(&mut typ),
            Some(&mut val as *mut u32 as *mut u8),
            Some(&mut size),
        )
        .is_ok();
        if ok {
            Some(val)
        } else {
            None
        }
    }
}

fn reg_set_dword(key: HKEY, name: &str, val: u32) {
    unsafe {
        let _ = RegSetValueExW(
            key,
            PCWSTR(to_wide(name).as_ptr()),
            0,
            REG_DWORD,
            Some(&val.to_le_bytes()),
        );
    }
}

/// 初始化载荷读取的状态值（注册表键与载荷 `config` 模块共用）
pub fn ensure_registry_state(force_protection: bool) {
    let mut added = String::new();
    with_key(REG_PATH, KEY_READ | KEY_WRITE, true, |k| {
        const ITEMS: &[(&str, u32)] = &[
            ("SchemaVersion", 2),
            ("LegacyImported", 1),
            ("SilentMode", 0),
            ("ProtectionEnabled", 1),
            ("CustomNameEnabled", 0),
            ("MinimizeToTray", 1),
            ("WindowScale", 1000),
        ];
        for (name, val) in ITEMS {
            if reg_get_dword(k, name).is_none() {
                reg_set_dword(k, name, *val);
                added.push(' ');
                added.push_str(name);
            }
        }
        if force_protection {
            if let Some(cur) = reg_get_dword(k, "ProtectionEnabled") {
                if cur != 1 {
                    reg_set_dword(k, "ProtectionEnabled", 1);
                    added.push_str(" ProtectionEnabled=1");
                }
            }
        }
    });
    if !added.is_empty() {
        crate::log!(
            "{}",
            trf!("初始化 DLL 状态:{}", "Initialized DLL state:{}", added)
        );
    }
}

pub fn autostart_enabled() -> bool {
    let mut on = false;
    with_key(RUN_KEY, KEY_READ, false, |k| unsafe {
        let mut buf = [0u16; 1024];
        let mut size = (buf.len() * 2) as u32;
        let mut typ = Default::default();
        on = RegQueryValueExW(
            k,
            PCWSTR(to_wide(APP_ID).as_ptr()),
            None,
            Some(&mut typ),
            Some(buf.as_mut_ptr() as *mut u8),
            Some(&mut size),
        )
        .is_ok();
    });
    on
}

pub fn set_autostart(on: bool) {
    with_key(RUN_KEY, KEY_SET_VALUE, false, |k| unsafe {
        if on {
            let cmd = format!("\"{}\" --startup", exe_path());
            let w = to_wide(&cmd);
            let _ = RegSetValueExW(
                k,
                PCWSTR(to_wide(APP_ID).as_ptr()),
                0,
                REG_SZ,
                Some(std::slice::from_raw_parts(
                    w.as_ptr() as *const u8,
                    w.len() * 2,
                )),
            );
            crate::log!(
                "{}",
                tr!("随 Steam 启动：已开启", "Launch with Steam: enabled")
            );
        } else {
            let _ = RegDeleteValueW(k, PCWSTR(to_wide(APP_ID).as_ptr()));
            crate::log!(
                "{}",
                tr!("随 Steam 启动：已关闭", "Launch with Steam: disabled")
            );
        }
    });
}

// ---------------------------------------------------------------- 定位 Steam

pub fn query_steam_exe(cfg: &crate::config::Config) -> Option<String> {
    if !cfg.steam_path.trim().is_empty() {
        let p = Path::new(cfg.steam_path.trim()).join("steam.exe");
        if p.is_file() {
            return Some(p.to_string_lossy().into_owned());
        }
    }
    // HKCU\Software\Valve\Steam\SteamPath
    let mut from_reg: Option<String> = None;
    with_key(r"Software\Valve\Steam", KEY_READ, false, |k| unsafe {
        let mut buf = [0u16; 1024];
        let mut size = (buf.len() * 2) as u32;
        let mut typ = Default::default();
        if RegQueryValueExW(
            k,
            PCWSTR(to_wide("SteamPath").as_ptr()),
            None,
            Some(&mut typ),
            Some(buf.as_mut_ptr() as *mut u8),
            Some(&mut size),
        )
        .is_ok()
        {
            from_reg = Some(crate::sys::wide_to_string(&buf));
        }
    });
    if let Some(dir) = from_reg {
        let p = normalize_path(&format!("{}\\steam.exe", dir.trim_end_matches('\\')));
        if file_exists(&p) {
            return Some(p);
        }
    }
    for alt in [
        r"C:\Program Files (x86)\Steam\steam.exe",
        r"C:\Program Files\Steam\steam.exe",
    ] {
        if file_exists(alt) {
            return Some(alt.to_string());
        }
    }
    None
}

pub fn steam_cfg_path(cfg: &crate::config::Config) -> Option<String> {
    let exe = query_steam_exe(cfg)?;
    let dir = exe.rfind('\\')?;
    Some(format!("{}\\steam.cfg", &exe[..dir]))
}

/// 去掉只读属性：只读文件的 DeleteFile / CREATE_ALWAYS 都会返回 ERROR_ACCESS_DENIED(5)，
/// 与是否管理员无关（steam.cfg 常常是只读的）
fn clear_readonly(wp: PCWSTR) {
    unsafe {
        let attr = GetFileAttributesW(wp);
        if attr != INVALID_FILE_ATTRIBUTES && (attr & FILE_ATTRIBUTE_READONLY.0) != 0 {
            let _ = SetFileAttributesW(wp, FILE_ATTRIBUTE_NORMAL);
        }
    }
}

pub fn write_steam_cfg(target: &str, on: bool) -> Result<(), u32> {
    let target = target.to_string();
    unsafe {
        let wide = to_wide(&target);
        let wp = PCWSTR(wide.as_ptr());
        clear_readonly(wp);
        if on {
            let h = CreateFileW(
                wp,
                GENERIC_WRITE.0,
                FILE_SHARE_READ,
                None,
                CREATE_ALWAYS,
                FILE_ATTRIBUTE_NORMAL,
                None,
            );
            let h = match h {
                Ok(h) => h,
                Err(e) => return Err(e.code().0 as u32 & 0xFFFF),
            };
            let body = b"BootStrapperInhibitAll=Enable\r\nBootStrapperForceSelfUpdate=False\r\n";
            let mut wrote = 0u32;
            let _ = WriteFile(h, Some(body), Some(&mut wrote), None);
            let _ = CloseHandle(h);
            Ok(())
        } else {
            match DeleteFileW(wp) {
                Ok(()) => Ok(()),
                Err(e) if e.code() == ERROR_FILE_NOT_FOUND.to_hresult() => Ok(()),
                Err(e) => Err(e.code().0 as u32 & 0xFFFF),
            }
        }
    }
}

pub fn run_elevated(flag: &str) {
    unsafe {
        let exe = to_wide(&exe_path());
        let f = to_wide(flag);
        let _ = ShellExecuteW(
            None,
            w!("runas"),
            PCWSTR(exe.as_ptr()),
            PCWSTR(f.as_ptr()),
            None,
            windows::Win32::UI::WindowsAndMessaging::SW_HIDE,
        );
    }
}

// ---------------------------------------------------------------- 以普通用户身份启动

/// 以 shell（普通用户）身份启动命令；成功返回新进程 PID
unsafe fn run_as_user_cmd(cmdline: &str) -> Option<u32> {
    let shell = GetShellWindow();
    if shell.0 == 0 {
        return None;
    }
    let mut pid = 0u32;
    GetWindowThreadProcessId(shell, Some(&mut pid));
    if pid == 0 {
        return None;
    }
    let Ok(hp) = OpenProcess(
        windows::Win32::System::Threading::PROCESS_QUERY_LIMITED_INFORMATION,
        false,
        pid,
    ) else {
        return None;
    };
    let mut ok = None;
    let mut tok = HANDLE::default();
    if OpenProcessToken(
        hp,
        TOKEN_DUPLICATE | TOKEN_ASSIGN_PRIMARY | TOKEN_QUERY,
        &mut tok,
    )
    .is_ok()
    {
        let mut dup = HANDLE::default();
        if DuplicateTokenEx(
            tok,
            TOKEN_ALL_ACCESS,
            None,
            SecurityImpersonation,
            TokenPrimary,
            &mut dup,
        )
        .is_ok()
        {
            let si = STARTUPINFOW {
                cb: std::mem::size_of::<STARTUPINFOW>() as u32,
                ..Default::default()
            };
            let mut pi = PROCESS_INFORMATION::default();
            let mut buf = to_wide(cmdline);
            // 用目标令牌自己的环境块，避免提权进程把管理员 PATH/APPDATA 传给 Steam
            let mut env: *mut c_void = std::ptr::null_mut();
            let _ = CreateEnvironmentBlock(&mut env, dup, 0);
            if CreateProcessWithTokenW(
                dup,
                LOGON_WITH_PROFILE,
                None,
                windows::core::PWSTR(buf.as_mut_ptr()),
                CREATE_NO_WINDOW,
                Some(env),
                None,
                &si,
                &mut pi,
            )
            .is_ok()
            {
                let _ = CloseHandle(pi.hThread);
                let _ = CloseHandle(pi.hProcess);
                ok = Some(pi.dwProcessId);
            }
            if !env.is_null() {
                let _ = DestroyEnvironmentBlock(env);
            }
            let _ = CloseHandle(dup);
        }
        let _ = CloseHandle(tok);
    }
    let _ = CloseHandle(hp);
    ok
}

pub fn launch_steam(exe: &str) {
    unsafe {
        if is_admin() && run_as_user_cmd(&format!("\"{exe}\"")).is_some() {
            return;
        }
        let e = to_wide(exe);
        let _ = ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(e.as_ptr()),
            None,
            None,
            windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
        );
    }
}

// ---------------------------------------------------------------- 重启

pub fn spawn_restart() {
    if app()
        .restart_busy
        .swap(true, std::sync::atomic::Ordering::SeqCst)
    {
        return;
    }
    app().set_hook(HookState::Idle);
    std::thread::Builder::new()
        .name("restart".into())
        .spawn(|| {
            restart_blocking();
            app()
                .restart_busy
                .store(false, std::sync::atomic::Ordering::SeqCst);
            crate::ui::wake();
        })
        .ok();
}

pub fn restart_blocking() {
    let cfg = app().cfg();
    let Some(exe) = query_steam_exe(&cfg) else {
        crate::log!(
            "{}",
            tr!(
                "找不到 steam.exe（config.ini 可填 SteamPath）",
                "steam.exe not found (set SteamPath in config.ini)"
            )
        );
        return;
    };
    if crate::watcher::pids_for_image(&exe).is_empty() {
        crate::log!(
            "{}",
            tr!(
                "Steam 没在运行，直接启动",
                "Steam is not running; launching it"
            )
        );
        launch_steam(&exe);
        return;
    }
    crate::log!("{}", tr!("正在重启 Steam…", "Restarting Steam…"));

    let cmd = format!("\"{exe}\" -shutdown");
    let mut sent = false;
    if is_admin() {
        if let Some(hpid) = unsafe { run_as_user_cmd(&cmd) } {
            // steam.exe -shutdown 也是 steam.exe 映像：登记为忽略，避免被 watcher 当成待注入目标
            crate::watcher::ignore_pid(hpid);
            sent = true;
        }
    }
    if !sent {
        unsafe {
            let si = STARTUPINFOW {
                cb: std::mem::size_of::<STARTUPINFOW>() as u32,
                ..Default::default()
            };
            let mut pi = PROCESS_INFORMATION::default();
            let mut buf = to_wide(&cmd);
            if windows::Win32::System::Threading::CreateProcessW(
                None,
                windows::core::PWSTR(buf.as_mut_ptr()),
                None,
                None,
                false,
                CREATE_NO_WINDOW,
                None,
                None,
                &si,
                &mut pi,
            )
            .is_ok()
            {
                crate::watcher::ignore_pid(pi.dwProcessId);
                let _ = windows::Win32::System::Threading::WaitForSingleObject(pi.hProcess, 15_000);
                let _ = CloseHandle(pi.hThread);
                let _ = CloseHandle(pi.hProcess);
            }
        }
    }

    let deadline =
        std::time::Instant::now() + std::time::Duration::from_millis(cfg.shutdown_timeout_ms);
    while std::time::Instant::now() < deadline {
        if crate::watcher::pids_for_image(&exe).is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    let rest = crate::watcher::pids_for_image(&exe);
    if !rest.is_empty() {
        if !cfg.force_kill_steam {
            crate::log!(
                "{}",
                tr!(
                    "Steam 没退出，已中止（可能有游戏在运行）",
                    "Steam did not exit; restart aborted (a game may be running)"
                )
            );
            return;
        }
        for p in rest {
            unsafe {
                if let Ok(h) = OpenProcess(PROCESS_TERMINATE, false, p) {
                    let _ = TerminateProcess(h, 1);
                    let _ = CloseHandle(h);
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(1000));
    }
    std::thread::sleep(std::time::Duration::from_millis(1200));
    launch_steam(&exe);
    crate::log!("{}", tr!("Steam 已重启", "Steam restarted"));
}

#[allow(dead_code)]
fn _unused(_: PathBuf) {}
