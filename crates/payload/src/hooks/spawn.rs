//! `SpawnProcess` 钩子（misc 组）。
//!
//! 拿到 `SpawnProcess` 的参数上下文后匹配目标进程名，命中 `gameoverlayui.exe` /
//! `steamerrorreporter` 就拦截启动（返回 0）。
//!
//! 本实现不依赖 steamclient 内部参数结构体的准确布局，使用**保守的启发式**：
//! 只检查 4 个寄存器参数所指向的可读内存开头（先用 `VirtualQuery` 确认已提交、
//! 可读、无 `PAGE_GUARD`，再最多看 512 字节），大小写不敏感地查找上述进程名。
//! 任一命中即返回 0 不调用原函数；否则转发给原函数。
//!
//! **为什么用汇编跳板而不是在 Rust 里调 trampoline**：`SpawnProcess` 除了 4 个寄存器参数外
//! 还有 7 个栈上传参（`[入口 rsp+0x28]` 起，首参 `[rbp+0x160]` 就是它）。若在 Rust 钩子里
//! `call trampoline` 再 `jmp` 回函数体，原函数看到的 rsp 已经被钩子的栈帧垫高，栈参数会全部
//! 错位。因此入口钩子指向 `fn_spawn_thunk`：它保存 4 个寄存器参数 → 调 `fn_spawn_decide`
//! → 恢复寄存器并把栈还原成“刚被 call 进来”的状态 → 直接 `jmp` 到 trampoline（或返回 0）。
//! 这样 trampoline 看到的就是原封不动的调用栈，栈参数与 home space 都不会被破坏。
//!
//! **延迟 + 冲突检测**：为了与其它同样会挂钩 `SpawnProcess` 的解锁工具安全共存，`misc` 组在
//! 注入时只对入口做快照，延迟 [`SPAWN_DELAY_MS`] 后再比对：入口字节没变才安装，已被其它模块
//! 改写则跳过并记日志。

use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use windows::Win32::System::Memory::{
    VirtualQuery, MEMORY_BASIC_INFORMATION, MEM_COMMIT, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE,
    PAGE_EXECUTE_WRITECOPY, PAGE_GUARD, PAGE_READONLY, PAGE_READWRITE, PAGE_WRITECOPY,
};

use crate::config;
use crate::detour;
use crate::module::Module;

/// `SpawnProcess` 的四套特征码（对应 steamclient 不同构建）。
pub(crate) const SPAWN_PATTERNS: &[&str] = &[
    "48 89 5C 24 ? 4C 89 4C 24 ? 48 89 54 24 ? 55 56 57 41 54 41 55 41 56 41 57 48 8D AC 24",
    "48 89 5C 24 18 4C 89 4C 24 20 48 89 54 24 10 55 56 57 41 54 41 55 41 56 41 57 48 8D AC 24 00 FF FF FF",
    "48 89 5C 24 18 4C 89 4C 24 20 48 89 54 24 10 55 56 57 41 54 41 55 41 56 41 57 48 8D AC 24 20 FF FF FF",
    "48 89 5C 24 18 4C 89 4C 24 20 48 89 54 24 10 55 56 57 41 54 41 55 41 56 41 57 48 8D AC 24 30 FF FF FF",
];

/// 命中即拦截的进程名（小写）。
const BLOCKED_NAMES: &[&[u8]] = &[b"gameoverlayui.exe", b"steamerrorreporter"];

/// 延迟安装的等待时间：给其它钩子工具留出装钩窗口。
pub const SPAWN_DELAY_MS: u64 = 2500;

/// 快照的前缀字节数（足够覆盖入口 E9/CC 等改写）。
const SNAP_LEN: usize = 5;

/// trampoline 地址，由 `fn_spawn_thunk` 的尾跳读取（必须是 `#[no_mangle]` 静态符号）。
#[no_mangle]
pub static SPAWN_ORIG_TRAMP: AtomicUsize = AtomicUsize::new(0);

extern "C" {
    /// 汇编入口跳板（见模块文档）。签名等价于 `extern "system" fn(usize, usize, usize, usize) -> usize`。
    fn fn_spawn_thunk();
}

core::arch::global_asm!(
    ".globl fn_spawn_thunk",
    ".p2align 4",
    "fn_spawn_thunk:",
    // 入口 rsp 指向原调用者的返回地址；先把 4 个寄存器参数压栈保存
    "push rcx",
    "push rdx",
    "push r8",
    "push r9",
    // 4 次 push 后 rsp ≡ 8 (mod 16)；再减 0x28 使 rsp 16 字节对齐并留出 0x20 shadow
    "sub rsp, 0x28",
    "call fn_spawn_decide",
    "add rsp, 0x28",
    "pop r9",
    "pop r8",
    "pop rdx",
    "pop rcx",
    // rsp 已恢复为入口值（[rsp]=返回地址，[rsp+0x28..]=原栈参数，全部原封不动）
    "test al, al",
    "jne 2f",
    // 放行：尾跳到 trampoline（trampoline 执行被搬走的序言后跳回 目标+N）
    "jmp qword ptr [rip + SPAWN_ORIG_TRAMP]",
    "2:",
    // 拦截：直接向原调用者返回 0
    "xor eax, eax",
    "ret",
);

/// 大小写不敏感的 ASCII 子串查找（`needle_lower` 必须已是小写）。
pub fn contains_ascii_ci(hay: &[u8], needle_lower: &[u8]) -> bool {
    let n = needle_lower.len();
    if n == 0 || hay.len() < n {
        return false;
    }
    hay.windows(n).any(|w| {
        w.iter()
            .zip(needle_lower)
            .all(|(a, b)| a.to_ascii_lowercase() == *b)
    })
}

/// 校验 `ptr` 指向的可读内存并返回至多 `want` 字节切片。
unsafe fn readable_prefix(ptr: usize, want: usize) -> Option<&'static [u8]> {
    // 过滤空指针/低地址与非规范用户态地址
    if !(0x1_0000..0x0000_8000_0000_0000).contains(&ptr) {
        return None;
    }
    let mut mbi = MEMORY_BASIC_INFORMATION::default();
    let r = VirtualQuery(
        Some(ptr as *const c_void),
        &mut mbi,
        std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
    );
    if r == 0 || mbi.State != MEM_COMMIT || (mbi.Protect.0 & PAGE_GUARD.0) != 0 {
        return None;
    }
    let base_prot = mbi.Protect.0 & 0xFF;
    let readable = base_prot == PAGE_READONLY.0
        || base_prot == PAGE_READWRITE.0
        || base_prot == PAGE_WRITECOPY.0
        || base_prot == PAGE_EXECUTE_READ.0
        || base_prot == PAGE_EXECUTE_READWRITE.0
        || base_prot == PAGE_EXECUTE_WRITECOPY.0;
    if !readable {
        return None;
    }
    let region_end = (mbi.BaseAddress as usize).saturating_add(mbi.RegionSize);
    let avail = region_end.saturating_sub(ptr).min(want);
    if avail == 0 {
        return None;
    }
    Some(std::slice::from_raw_parts(ptr as *const u8, avail))
}

/// 某个参数是否指向被拦截的进程名。
unsafe fn arg_is_blocked(ptr: usize) -> bool {
    let Some(mem) = readable_prefix(ptr, 512) else {
        return false;
    };
    BLOCKED_NAMES.iter().any(|n| contains_ascii_ci(mem, n))
}

/// 是否拦截本次 `SpawnProcess`（由汇编跳板调用，参数即原函数的前 4 个寄存器参数）。
#[no_mangle]
#[inline(never)]
pub extern "system" fn fn_spawn_decide(a: usize, b: usize, c: usize, d: usize) -> u8 {
    if config::protection() && [a, b, c, d].iter().any(|&p| unsafe { arg_is_blocked(p) }) {
        1
    } else {
        0
    }
}

/// 注入时对 `SpawnProcess` 入口做的快照；延迟后再比对，确认没被第三方钩子占用。
pub struct SpawnSnapshot {
    target: u64,
    head: [u8; SNAP_LEN],
}

/// 在注入时定位 `SpawnProcess` 并记录入口字节快照。
pub fn snapshot(module: &Module) -> Option<SpawnSnapshot> {
    let target = module.locate_fn(SPAWN_PATTERNS)?;
    let mut head = [0u8; SNAP_LEN];
    unsafe {
        std::ptr::copy_nonoverlapping(target as usize as *const u8, head.as_mut_ptr(), SNAP_LEN);
    }
    Some(SpawnSnapshot { target, head })
}

/// 延迟到期后调用：入口字节与快照一致才安装钩子；已被其它模块改写（如被其它工具挂钩）则跳过。
pub fn install_after_delay(snap: &SpawnSnapshot) -> Result<u64, String> {
    let mut now = [0u8; SNAP_LEN];
    unsafe {
        std::ptr::copy_nonoverlapping(
            snap.target as usize as *const u8,
            now.as_mut_ptr(),
            SNAP_LEN,
        );
    }
    if now != snap.head {
        return Err(format!(
            "入口已被其它模块改写（首 {SNAP_LEN} 字节 {:02x?} → {:02x?}），跳过以避开钩子冲突",
            snap.head, now
        ));
    }
    let d = unsafe { detour::install(snap.target as usize, fn_spawn_thunk as *const () as usize)? };
    crate::hooks::set_spawn_target(snap.target);
    SPAWN_ORIG_TRAMP.store(d.trampoline, Ordering::Release);
    Ok(snap.target)
}

/// 返回 SpawnProcess 钩子入口地址（汇编跳板；供状态探测比对）。
pub fn hook_addr() -> usize {
    fn_spawn_thunk as *const () as usize
}

/// 供外部读取延迟时间（文档/日志用）。
pub fn delay() -> Duration {
    Duration::from_millis(SPAWN_DELAY_MS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Diagnostics::Debug::FlushInstructionCache;
    use windows::Win32::System::Memory::{VirtualAlloc, VirtualFree, MEM_RELEASE, MEM_RESERVE};
    use windows::Win32::System::Threading::GetCurrentProcess;

    #[test]
    fn ascii_ci_match() {
        assert!(contains_ascii_ci(
            b"C://Steam//bin//GameOverlayUI.exe -pid 1",
            b"gameoverlayui.exe"
        ));
        assert!(contains_ascii_ci(
            b"STEAMERRORREPORTER",
            b"steamerrorreporter"
        ));
        assert!(!contains_ascii_ci(
            b"C://Steam//steam.exe",
            b"gameoverlayui.exe"
        ));
        assert!(!contains_ascii_ci(b"", b"x"));
        assert!(!contains_ascii_ci(b"abc", b""));
    }

    #[test]
    fn invalid_pointers_rejected() {
        unsafe {
            assert!(readable_prefix(0, 64).is_none());
            assert!(readable_prefix(0x1234, 64).is_none());
            assert!(!arg_is_blocked(0));
        }
    }

    /// 假目标：`sum = rcx+rdx+r8+r9 + [rsp+0x28] + [rsp+0x30]`（故意读取两个栈参数，
    /// 若跳板没有保持调用栈原样，这里算出来的结果就会错）。
    fn fake_target_code() -> [u8; 23] {
        [
            0x48, 0x89, 0xC8, // mov rax, rcx
            0x48, 0x01, 0xD0, // add rax, rdx
            0x4C, 0x01, 0xC0, // add rax, r8
            0x4C, 0x01, 0xC8, // add rax, r9
            0x48, 0x03, 0x44, 0x24, 0x28, // add rax, [rsp+0x28]
            0x48, 0x03, 0x44, 0x24, 0x30, // add rax, [rsp+0x30]
            0xC3, // ret
        ]
    }

    #[test]
    fn thunk_preserves_stack_args_and_blocks() {
        unsafe {
            let page = VirtualAlloc(
                None,
                0x1000,
                MEM_COMMIT | MEM_RESERVE,
                PAGE_EXECUTE_READWRITE,
            );
            assert!(!page.is_null(), "VirtualAlloc failed");
            let code = fake_target_code();
            std::ptr::copy_nonoverlapping(code.as_ptr(), page as *mut u8, code.len());
            let _ = FlushInstructionCache(GetCurrentProcess(), Some(page), code.len());

            let d = detour::install(page as usize, fn_spawn_thunk as *const () as usize)
                .expect("detour install on fake target");
            SPAWN_ORIG_TRAMP.store(d.trampoline, Ordering::Release);
            crate::hooks::set_spawn_target(page as usize as u64);

            type F6 = extern "system" fn(usize, usize, usize, usize, usize, usize) -> usize;
            let f: F6 = std::mem::transmute(page);

            // 1) 普通放行：6 个参数（4 寄存器 + 2 栈）全都要被原函数正确读到
            let got = f(1, 2, 4, 8, 16, 32);
            assert_eq!(got, 63, "栈参数被破坏（期望 63，实得 {got}）");

            // 2) 命中拦截名：返回 0，不进入原函数
            let mut buf = b"xx C://Steam//bin//GameOverlayUI.exe -pid 1 yy".to_vec();
            buf.push(0);
            let got = f(buf.as_ptr() as usize, 2, 4, 8, 16, 32);
            assert_eq!(got, 0, "命中 gameoverlayui.exe 应返回 0");
            let got = f(1, 2, 4, 8, 16, 32);
            assert_eq!(got, 63, "拦截之后仍应恢复正常放行");

            // 收尾：卸掉跳板指向的 trampoline 引用，释放页面（测试进程内无其它线程会再调用它）
            SPAWN_ORIG_TRAMP.store(0, Ordering::Release);
            let _ = VirtualFree(page, 0, MEM_RELEASE);
        }
    }
}
