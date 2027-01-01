#![allow(non_snake_case)]

//! 进程 / 模块 / 时间 / 路径等 Win32 基础封装。
//!
//! 模块检测走「远程 PEB → Ldr 链表」直接 ReadProcessMemory，
//! 不再用 Toolhelp 的模块快照（快照会给每个模块算完整路径和大小，单次毫秒级）。

use std::ffi::c_void;
use std::path::Path;
use std::time::Duration;

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE};
use windows::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::SystemInformation::{GetLocalTime, GetSystemTimeAsFileTime};
use windows::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT,
    PROCESS_QUERY_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_READ,
};
use windows::Win32::UI::Shell::IsUserAnAdmin;

// ---------------------------------------------------------------- 字符串

pub fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn wide_to_string(v: &[u16]) -> String {
    let n = v.iter().position(|&c| c == 0).unwrap_or(v.len());
    String::from_utf16_lossy(&v[..n])
}

pub fn pcwstr(v: &[u16]) -> PCWSTR {
    PCWSTR(v.as_ptr())
}

// ---------------------------------------------------------------- 时间

pub fn now_100ns() -> u64 {
    let ft = unsafe { GetSystemTimeAsFileTime() };
    ((ft.dwHighDateTime as u64) << 32) | ft.dwLowDateTime as u64
}

/// 本地时间：("YYYY-MM-DD", "HH:MM:SS")
pub fn local_stamp() -> (String, String) {
    let st = unsafe { GetLocalTime() };
    (
        format!("{:04}-{:02}-{:02}", st.wYear, st.wMonth, st.wDay),
        format!("{:02}:{:02}:{:02}", st.wHour, st.wMinute, st.wSecond),
    )
}

// ---------------------------------------------------------------- 文件 / 路径

pub fn file_exists(p: &str) -> bool {
    let p = p.trim_end_matches('\\');
    if p.is_empty() {
        return false;
    }
    Path::new(p).is_file()
}

pub fn normalize_path(s: &str) -> String {
    let mut s: String = s.replace('/', "\\");
    while s.len() > 3 && s.ends_with('\\') {
        s.pop();
    }
    s
}

pub fn same_path(a: &str, b: &str) -> bool {
    if a.is_empty() || b.is_empty() {
        return false;
    }
    normalize_path(a).eq_ignore_ascii_case(&normalize_path(b))
}

pub fn exe_path() -> String {
    let mut buf = [0u16; 1024];
    let n = unsafe { windows::Win32::System::LibraryLoader::GetModuleFileNameW(None, &mut buf) };
    wide_to_string(&buf[..n as usize])
}

pub fn exe_dir() -> String {
    let p = exe_path();
    match p.rfind(['\\', '/']) {
        Some(i) => p[..i].to_string(),
        None => ".".to_string(),
    }
}

pub fn is_admin() -> bool {
    unsafe { IsUserAnAdmin().as_bool() }
}

// ---------------------------------------------------------------- 进程列表

#[derive(Clone, Debug)]
pub struct ProcInfo {
    pub pid: u32,
    pub name: String,
}

pub fn list_processes() -> Vec<ProcInfo> {
    let mut out = Vec::with_capacity(512);
    let mut snap = Err(windows::core::Error::from_win32());
    for _ in 0..5 {
        snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
        if snap.is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let Ok(snap) = snap else { return out };
    let mut pe = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    unsafe {
        if Process32FirstW(snap, &mut pe).is_ok() {
            loop {
                out.push(ProcInfo {
                    pid: pe.th32ProcessID,
                    name: wide_to_string(&pe.szExeFile).to_lowercase(),
                });
                if Process32NextW(snap, &mut pe).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
    out
}

pub fn process_image(pid: u32) -> Option<String> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            h,
            PROCESS_NAME_FORMAT(0),
            PWSTR(buf.as_mut_ptr()),
            &mut size,
        )
        .is_ok();
        let _ = CloseHandle(h);
        if ok {
            Some(wide_to_string(&buf))
        } else {
            None
        }
    }
}

/// 进程创建时间（FILETIME，100ns 单位）
pub fn process_create_time(pid: u32) -> Option<u64> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut c, mut e, mut k, mut u) = (
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
        );
        let ok = GetProcessTimes(h, &mut c, &mut e, &mut k, &mut u).is_ok();
        let _ = CloseHandle(h);
        if ok {
            Some(((c.dwHighDateTime as u64) << 32) | c.dwLowDateTime as u64)
        } else {
            None
        }
    }
}

// ---------------------------------------------------------------- 远程模块（PEB → Ldr）

#[repr(C)]
#[derive(Default)]
struct ProcBasicInfo {
    exit_status: i32,
    _pad0: i32,
    peb: usize,
    affinity: usize,
    base_priority: i32,
    _pad1: i32,
    pid: usize,
    ppid: usize,
}

#[link(name = "ntdll")]
extern "system" {
    fn NtQueryInformationProcess(
        h: HANDLE,
        class: i32,
        info: *mut c_void,
        len: u32,
        ret_len: *mut u32,
    ) -> i32;
}

fn rpm(h: HANDLE, addr: usize, buf: &mut [u8]) -> bool {
    if addr == 0 {
        return false;
    }
    let mut got = 0usize;
    unsafe {
        ReadProcessMemory(
            h,
            addr as *const c_void,
            buf.as_mut_ptr() as *mut c_void,
            buf.len(),
            Some(&mut got),
        )
        .is_ok()
            && got == buf.len()
    }
}

fn rd_usize(b: &[u8], off: usize) -> usize {
    usize::from_le_bytes(b[off..off + 8].try_into().unwrap())
}

/// 遍历目标进程（x64）的 InLoadOrderModuleList；`f` 返回 true 表示命中并提前结束。
/// 返回 true = 命中。
pub fn remote_modules<F: FnMut(usize, &str) -> bool>(pid: u32, mut f: F) -> bool {
    unsafe {
        let h = match OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, false, pid) {
            Ok(h) => h,
            Err(_) => return false,
        };
        let mut pbi = ProcBasicInfo::default();
        let st = NtQueryInformationProcess(
            h,
            0, // ProcessBasicInformation
            &mut pbi as *mut _ as *mut c_void,
            std::mem::size_of::<ProcBasicInfo>() as u32,
            std::ptr::null_mut(),
        );
        if st != 0 {
            let _ = CloseHandle(h);
            return false;
        }
        // PEB.Ldr @ +0x18
        let mut peb = [0u8; 0x20];
        if !rpm(h, pbi.peb, &mut peb) {
            let _ = CloseHandle(h);
            return false;
        }
        let ldr = rd_usize(&peb, 0x18);
        // PEB_LDR_DATA.InLoadOrderModuleList @ +0x10
        let mut lh = [0u8; 0x18];
        if !rpm(h, ldr, &mut lh) {
            let _ = CloseHandle(h);
            return false;
        }
        let head = ldr + 0x10;
        let mut cur = rd_usize(&lh, 0x10);
        let mut found = false;
        let mut name_buf = vec![0u8; 520];
        for _ in 0..1024 {
            if cur == 0 || cur == head {
                break;
            }
            // LDR_DATA_TABLE_ENTRY: DllBase @ +0x30, BaseDllName @ +0x58 (Len u16, Max u16, pad4, Buffer ptr @ +0x60)
            let mut e = [0u8; 0x68];
            if !rpm(h, cur, &mut e) {
                break;
            }
            let dll_base = rd_usize(&e, 0x30);
            let len = u16::from_le_bytes([e[0x58], e[0x59]]) as usize;
            let buf_ptr = rd_usize(&e, 0x60);
            let mut name = String::new();
            if len > 0 && len <= 512 && rpm(h, buf_ptr, &mut name_buf[..len]) {
                let (pairs, _) = name_buf[..len].as_chunks::<2>();
                let units: Vec<u16> = pairs.iter().map(|c| u16::from_le_bytes(*c)).collect();
                name = String::from_utf16_lossy(&units).to_lowercase();
            }
            if f(dll_base, &name) {
                found = true;
                break;
            }
            cur = rd_usize(&e, 0x00);
        }
        let _ = CloseHandle(h);
        found
    }
}

pub fn module_present(pid: u32, lower_name: &str) -> bool {
    let want = lower_name.to_lowercase();
    remote_modules(pid, |_, name| name.eq_ignore_ascii_case(&want))
}

/// 本载荷是否已加载：正常名 `FamilyNext.dll`，或目标文件被旧进程占用时的回退名
/// `FamilyNext.<16位十六进制哈希>.dll`（见 main.rs `release_dll`）。
pub fn payload_present(pid: u32) -> bool {
    remote_modules(pid, |_, name| {
        name == "familynext.dll"
            || (name.len() == 31
                && name.starts_with("familynext.")
                && name.ends_with(".dll")
                && name.as_bytes()[11..27]
                    .iter()
                    .all(|b| b.is_ascii_hexdigit()))
    })
}

pub fn module_base(pid: u32, lower_name: &str) -> Option<usize> {
    let want = lower_name.to_lowercase();
    let mut hit = None;
    remote_modules(pid, |base, name| {
        if name.eq_ignore_ascii_case(&want) {
            hit = Some(base);
            true
        } else {
            false
        }
    });
    hit
}
