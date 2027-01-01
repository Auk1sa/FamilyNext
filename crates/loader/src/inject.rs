//! DLL 注入（CreateRemoteThread + LoadLibraryW）与就绪管道通信。
//! 控制协议：`命令 空格 参数`，一行一条；DLL 回一行以 `\n` 结尾（详见 docs/PROTOCOL.md）。

use std::ffi::c_void;
use std::time::{Duration, Instant};

use windows::core::{s, w, PCWSTR};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_PIPE_BUSY, GENERIC_READ, GENERIC_WRITE,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FindClose, FindFirstFileW, FindNextFileW, ReadFile, WriteFile,
    FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_MODE, OPEN_EXISTING, WIN32_FIND_DATAW,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::Memory::{
    VirtualAllocEx, VirtualFreeEx, MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE,
};
use windows::Win32::System::Pipes::{PeekNamedPipe, WaitNamedPipeW};
use windows::Win32::System::Threading::{
    CreateRemoteThread, GetExitCodeThread, OpenProcess, WaitForSingleObject, PROCESS_CREATE_THREAD,
    PROCESS_QUERY_INFORMATION, PROCESS_VM_OPERATION, PROCESS_VM_READ, PROCESS_VM_WRITE,
};

use crate::sys::{file_exists, module_base, pcwstr, to_wide};
use crate::{tr, trf};

/// 最近一次 Win32 错误码（0 = 无错误）
pub fn last_error() -> u32 {
    match unsafe { windows::Win32::Foundation::GetLastError() } {
        Ok(()) => 0,
        Err(e) => e.code().0 as u32 & 0xFFFF,
    }
}

/// 返回 LoadLibrary 的退出码（HMODULE 低 32 位）
pub fn inject_dll(pid: u32, dll_path: &str) -> Result<u32, String> {
    if !file_exists(dll_path) {
        return Err(tr!("DLL 不存在", "DLL not found").into());
    }
    let hp = unsafe {
        OpenProcess(
            PROCESS_CREATE_THREAD
                | PROCESS_QUERY_INFORMATION
                | PROCESS_VM_OPERATION
                | PROCESS_VM_WRITE
                | PROCESS_VM_READ,
            false,
            pid,
        )
    }
    .map_err(|e| {
        if e.code() == ERROR_ACCESS_DENIED.to_hresult() {
            tr!(
                "打开进程被拒绝（权限不足，可能需要以管理员身份运行）",
                "OpenProcess was denied (insufficient privileges; try running as administrator)",
            )
            .to_string()
        } else {
            trf!(
                "OpenProcess 失败 {}",
                "OpenProcess failed ({})",
                e.code().0 as u32 & 0xFFFF
            )
        }
    })?;

    let result = unsafe { inject_with_handle(hp, pid, dll_path) };
    unsafe {
        let _ = CloseHandle(hp);
    }
    result
}

unsafe fn inject_with_handle(
    hp: windows::Win32::Foundation::HANDLE,
    pid: u32,
    dll_path: &str,
) -> Result<u32, String> {
    // 本地 LoadLibraryW 地址 + 远程 kernel32 基址差 → 远程 LoadLibraryW
    let local_k32 = GetModuleHandleW(w!("kernel32.dll")).map_err(|e| {
        trf!(
            "GetModuleHandleW(kernel32) 失败 {e}",
            "GetModuleHandleW(kernel32) failed: {e}"
        )
    })?;
    let local_load = GetProcAddress(local_k32, s!("LoadLibraryW")).ok_or(tr!(
        "GetProcAddress(LoadLibraryW) 失败",
        "GetProcAddress(LoadLibraryW) failed"
    ))?;
    let remote_base = module_base(pid, "kernel32.dll").ok_or(tr!(
        "无法获取目标进程 kernel32 基址",
        "Cannot get the kernel32 base address in the target process"
    ))?;
    let start_addr = local_load as usize + (remote_base - local_k32.0 as usize);

    let wide = to_wide(dll_path);
    let bytes = wide.len() * 2;
    let remote = VirtualAllocEx(hp, None, bytes, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
    if remote.is_null() {
        return Err(trf!(
            "VirtualAllocEx 失败 {}",
            "VirtualAllocEx failed ({})",
            last_error()
        ));
    }

    let mut ok =
        Err::<u32, String>(tr!("WriteProcessMemory 失败", "WriteProcessMemory failed").into());
    let w = windows::Win32::System::Diagnostics::Debug::WriteProcessMemory(
        hp,
        remote,
        wide.as_ptr() as *const c_void,
        bytes,
        None,
    );
    if w.is_ok() {
        let th = CreateRemoteThread(
            hp,
            None,
            0,
            Some(std::mem::transmute::<
                usize,
                unsafe extern "system" fn(*mut c_void) -> u32,
            >(start_addr)),
            Some(remote),
            0,
            None,
        );
        match th {
            Ok(th) => {
                let _ = WaitForSingleObject(th, 15_000);
                let mut code = 0u32;
                let _ = GetExitCodeThread(th, &mut code);
                let _ = CloseHandle(th);
                if code == 0 {
                    ok = Err(tr!(
                        "DLL 在目标进程内加载失败（位数不匹配或缺依赖）",
                        "DLL failed to load in the target process (bitness mismatch or missing dependency)"
                    )
                    .into());
                } else {
                    ok = Ok(code);
                }
            }
            Err(e) => {
                ok = Err(trf!(
                    "CreateRemoteThread 失败 {}",
                    "CreateRemoteThread failed ({})",
                    e.code().0 as u32 & 0xFFFF
                ))
            }
        }
    }
    let _ = VirtualFreeEx(hp, remote, 0, MEM_RELEASE);
    ok
}

// ---------------------------------------------------------------- 管道

pub fn pipe_base(p: &str) -> String {
    if p.is_empty() {
        return String::new();
    }
    let s = p.replace('/', "\\");
    let low = s.to_lowercase();
    let s = match low.rfind("pipe\\") {
        Some(i) => s[i + 5..].to_string(),
        None => s,
    };
    s.trim_matches('\\').to_string()
}

pub fn pipe_full(p: &str) -> String {
    let b = pipe_base(p);
    if b.is_empty() {
        String::new()
    } else {
        format!(r"\\.\pipe\{}", b)
    }
}

/// 不建立连接地判断管道是否存在：枚举 \\.\pipe\ 目录。
/// （不要用 `CreateFile` 开关来探测：那会真实占用一次服务端连接）
pub fn pipe_exists(full: &str) -> bool {
    if full.is_empty() {
        return false;
    }
    let want = full.to_lowercase();
    unsafe {
        let mut fd = WIN32_FIND_DATAW::default();
        let Ok(h) = FindFirstFileW(pcwstr(&to_wide(r"\\.\pipe\*")), &mut fd) else {
            return false;
        };
        let mut hit = false;
        loop {
            let name = crate::sys::wide_to_string(&fd.cFileName).to_lowercase();
            if format!(r"\\.\pipe\{}", name) == want {
                hit = true;
                break;
            }
            if FindNextFileW(h, &mut fd).is_err() {
                break;
            }
        }
        let _ = FindClose(h);
        hit
    }
}

pub fn wait_pipe(full: &str, timeout_ms: u64) -> bool {
    if full.is_empty() {
        return false;
    }
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    loop {
        if pipe_exists(full) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

pub fn pipe_call(full: &str, cmd: &str, arg: &str, timeout_ms: u64) -> Option<String> {
    if full.is_empty() {
        return None;
    }
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    let wide = to_wide(full);
    let h = loop {
        let h = unsafe {
            CreateFileW(
                PCWSTR(wide.as_ptr()),
                GENERIC_READ.0 | GENERIC_WRITE.0,
                FILE_SHARE_MODE(0),
                None,
                OPEN_EXISTING,
                FILE_FLAGS_AND_ATTRIBUTES(0),
                None,
            )
        };
        match h {
            Ok(h) => break h,
            Err(e) if e.code() == ERROR_PIPE_BUSY.to_hresult() && Instant::now() < deadline => {
                unsafe {
                    let _ = WaitNamedPipeW(PCWSTR(wide.as_ptr()), 200);
                }
                continue;
            }
            Err(_) => return None,
        }
    };

    let payload = format!("{} {}", cmd, arg).into_bytes();
    let mut wrote = 0u32;
    let ok = unsafe { WriteFile(h, Some(&payload), Some(&mut wrote), None) };
    if ok.is_err() {
        unsafe {
            let _ = CloseHandle(h);
        }
        return None;
    }

    let mut out = Vec::new();
    let mut buf = [0u8; 2048];
    while Instant::now() < deadline {
        let mut avail = 0u32;
        let peek = unsafe { PeekNamedPipe(h, None, 0, None, Some(&mut avail), None) };
        if peek.is_ok() && avail > 0 {
            let n = (avail as usize).min(buf.len() - 1);
            let mut got = 0u32;
            let r = unsafe { ReadFile(h, Some(&mut buf[..n]), Some(&mut got), None) };
            if r.is_ok() && got > 0 {
                out.extend_from_slice(&buf[..got as usize]);
                if out.contains(&b'\n') {
                    break;
                }
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    unsafe {
        let _ = CloseHandle(h);
    }
    let s = String::from_utf8_lossy(&out);
    Some(s.trim_end_matches(['\r', '\n', ' ']).to_string())
}

/// 查询状态；若保护未开且配置允许，则开启并**回读确认**后再记日志
pub fn ensure_protection(full: &str, auto_enable: bool) -> String {
    let st = match pipe_call(full, "GET_STATUS", "1", 1500) {
        Some(s) if !s.is_empty() => s,
        _ => {
            crate::log!("{}", tr!("状态无应答", "No response to status query"));
            return String::new();
        }
    };
    if st.contains("protection=1") {
        return st;
    }
    if !auto_enable {
        crate::log!(
            "{}",
            tr!(
                "保护是关闭的（AutoEnableProtection=false，未自动开启）",
                "Protection is off (AutoEnableProtection=false, not enabled automatically)"
            )
        );
        return st;
    }
    match pipe_call(full, "SET_PROTECTION", "1", 1500) {
        Some(r) if !r.is_empty() => {
            let again = pipe_call(full, "GET_STATUS", "1", 1500).unwrap_or_default();
            if again.contains("protection=1") {
                crate::log!("{}", tr!("已开启保护", "Protection enabled"));
                again
            } else {
                crate::log!(
                    "{}",
                    trf!(
                        "开启保护未确认（应答：{r}）",
                        "Protection enable not confirmed (reply: {r})"
                    )
                );
                again
            }
        }
        _ => {
            crate::log!(
                "{}",
                tr!("开启保护无应答", "No response to enabling protection")
            );
            st
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pipe_path_normalisation() {
        assert_eq!(
            pipe_base(r"\\.\pipe\FamilyNextUnlocker"),
            "FamilyNextUnlocker"
        );
        assert_eq!(
            pipe_base(r"//./pipe/FamilyNextUnlocker"),
            "FamilyNextUnlocker"
        );
        assert_eq!(pipe_base("FamilyNextUnlocker"), "FamilyNextUnlocker");
        assert_eq!(
            pipe_full(r"\\.\pipe\FamilyNextUnlocker"),
            r"\\.\pipe\FamilyNextUnlocker"
        );
        assert_eq!(
            pipe_full("FamilyNextUnlocker"),
            r"\\.\pipe\FamilyNextUnlocker"
        );
        assert_eq!(pipe_full(""), "");
        assert!(!pipe_exists(""));
    }
}
