//! x64 内联 Hook 引擎（指令重定位用 `iced-x86` 的 `BlockEncoder`）。
//!
//! 为什么不用现成 detour crate：这里只需要「安装一次、进程存活期内不卸载」这一种模式，
//! 自己实现可以把依赖压到单一 `iced-x86`，并且重定位失败时**明确拒绝**而不是强行写入。
//!
//! 打补丁形态：**5 字节相对跳转 `E9 rel32` → 目标 ±2GB 内的 relay（`FF 25 00 00 00 00 <hook u64>`）**，
//! 被覆盖的序言指令（恰好 ≥5 字节）整体搬到同一 2GB 窗口内的 trampoline，末尾再跳回
//! `target + stolen`；入口多覆盖的字节一律填 **NOP（0x90）** 而不是 `CC`。
//!
//! 这样设计是为了和别的内联 Hook 引擎（如其它解锁工具常用的 Detours 风格 5 字节 `E9`）共存：
//! * 若别的工具在我们之后挂钩：它会把入口的 `E9` 当作一条指令搬进它的 trampoline，
//!   于是它的「调用原函数」实际跳到我们的 relay → 我们的钩子 → 我们的 trampoline → 原函数，
//!   两层钩子串成链（NOP 填充保证它按 +5 恢复执行时能安全滑到原指令边界）；
//! * 若别的工具已经先挂了 `E9`：我们照常解析这条 `E9` 进 trampoline（就等价于调用对方钩子），
//!   入口只改写前 5 字节，对方 trampoline 的恢复点（target+6）保持原样，同样串成链。

use std::ffi::c_void;

use iced_x86::{
    BlockEncoder, BlockEncoderOptions, Decoder, DecoderOptions, FlowControl, Instruction,
    InstructionBlock,
};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Diagnostics::Debug::FlushInstructionCache;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD, THREADENTRY32,
};
use windows::Win32::System::Memory::{
    VirtualAlloc, VirtualFree, VirtualProtect, MEM_COMMIT, MEM_RELEASE, MEM_RESERVE,
    PAGE_EXECUTE_READWRITE, PAGE_PROTECTION_FLAGS,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, GetCurrentThreadId, OpenThread, ResumeThread,
    SuspendThread, THREAD_SUSPEND_RESUME,
};

/// 入口相对跳转指令长度：`E9 rel32`（5 字节）。
pub const JMP_SIZE: usize = 5;

/// relay 桩：`FF 25 00 00 00 00`（6）+ 8 字节 hook 地址。
const RELAY_SIZE: usize = 16;

#[derive(Debug, Clone, Copy)]
pub struct Detour {
    /// 重定位后的原函数序言入口（可直接按原 ABI 调用）
    pub trampoline: usize,
}

/// 在已确认可写的页面上写入机器码：改保护 → 写 → 还原 → 刷新指令缓存。
pub unsafe fn write_code(addr: usize, bytes: &[u8]) -> Result<(), String> {
    if bytes.is_empty() {
        return Ok(());
    }
    let page = addr & !0xFFF;
    let span = (addr + bytes.len()).saturating_sub(page);
    let mut old = PAGE_PROTECTION_FLAGS(0);
    VirtualProtect(
        page as *const c_void,
        span,
        PAGE_EXECUTE_READWRITE,
        &mut old,
    )
    .map_err(|e| format!("VirtualProtect({addr:#x}) 失败: {e}"))?;
    std::ptr::copy_nonoverlapping(bytes.as_ptr(), addr as *mut u8, bytes.len());
    let mut tmp = PAGE_PROTECTION_FLAGS(0);
    let _ = VirtualProtect(page as *const c_void, span, old, &mut tmp);
    let _ = FlushInstructionCache(
        GetCurrentProcess(),
        Some(addr as *const c_void),
        bytes.len(),
    );
    Ok(())
}

/// 在 `target` 入口安装跳转到 `hook` 的 detour；成功返回 trampoline 地址（可调用原函数）。
///
/// # Safety
/// `target` 必须是目标进程内可执行、可解码的函数入口；`hook` 必须与目标 ABI 匹配。
pub unsafe fn install(target: usize, hook: usize) -> Result<Detour, String> {
    if target == 0 || hook == 0 {
        return Err("空地址".into());
    }

    // 1. 解码序言，直到覆盖 ≥ JMP_SIZE 字节（整条指令边界）
    let code = std::slice::from_raw_parts(target as *const u8, 64);
    let mut dec = Decoder::with_ip(64, code, target as u64, DecoderOptions::NONE);
    let mut instrs: Vec<Instruction> = Vec::new();
    let mut stolen = 0usize;
    while stolen < JMP_SIZE {
        let ins = dec.decode();
        if ins.is_invalid() {
            return Err(format!("目标 {target:#x} 处指令无法解码"));
        }
        let len = ins.len();
        if len == 0 || len > 15 {
            return Err(format!("目标 {target:#x} 处指令长度非法"));
        }
        match ins.flow_control() {
            FlowControl::Return | FlowControl::Interrupt | FlowControl::Exception => {
                return Err(format!(
                    "目标 {target:#x} 序言含 {:?} 指令，拒绝挂钩",
                    ins.flow_control()
                ));
            }
            _ => {}
        }
        stolen += len;
        instrs.push(ins);
        if instrs.len() > 16 {
            return Err("序言指令过多，拒绝挂钩".into());
        }
    }

    // 2. 在目标 ±2GB 内分配一页：前 16 字节放 relay，后面放 trampoline
    let page = alloc_near(target, 0x1000)
        .ok_or_else(|| "无法在目标 ±2GB 范围内分配 trampoline 内存".to_string())?;
    let relay = page as usize;
    let tramp = relay + RELAY_SIZE;

    // 3. relay: FF 25 00 00 00 00 <hook u64>（绝对间接跳转，不破坏寄存器）
    let mut relay_code = Vec::with_capacity(RELAY_SIZE);
    relay_code.extend_from_slice(&[0xFF, 0x25, 0, 0, 0, 0]);
    relay_code.extend_from_slice(&(hook as u64).to_le_bytes());
    std::ptr::copy_nonoverlapping(relay_code.as_ptr(), relay as *mut u8, relay_code.len());

    // 4. 用 BlockEncoder 把序言搬到 trampoline
    let block = InstructionBlock::new(&instrs, tramp as u64);
    let res = match BlockEncoder::encode(64, block, BlockEncoderOptions::NONE) {
        Ok(r) => r,
        Err(e) => {
            let _ = VirtualFree(page, 0, MEM_RELEASE);
            return Err(format!("BlockEncoder 重定位失败: {e}"));
        }
    };
    if !res.reloc_infos.is_empty() {
        let _ = VirtualFree(page, 0, MEM_RELEASE);
        return Err("序言需要额外的绝对重定位，放弃挂钩".into());
    }

    // 5. trampoline = 重定位后的序言 + 跳回 target + stolen
    let mut tramp_code = res.code_buffer;
    tramp_code.extend_from_slice(&[0xFF, 0x25, 0, 0, 0, 0]);
    tramp_code.extend_from_slice(&((target + stolen) as u64).to_le_bytes());
    if tramp_code.len() > 0x1000 - RELAY_SIZE {
        let _ = VirtualFree(page, 0, MEM_RELEASE);
        return Err("trampoline 超出单页容量".into());
    }
    std::ptr::copy_nonoverlapping(tramp_code.as_ptr(), tramp as *mut u8, tramp_code.len());
    let _ = FlushInstructionCache(
        GetCurrentProcess(),
        Some(page),
        RELAY_SIZE + tramp_code.len(),
    );

    // 6. 入口写 5 字节 E9 rel32 → relay，多余被覆盖字节全部填 NOP（便于第三方 trampoline 滑过）
    let rel = relay as i64 - (target as i64 + JMP_SIZE as i64);
    if !(i32::MIN as i64..=i32::MAX as i64).contains(&rel) {
        let _ = VirtualFree(page, 0, MEM_RELEASE);
        return Err("relay 超出 E9 可达范围".into());
    }
    let mut patch = Vec::with_capacity(stolen);
    patch.push(0xE9);
    patch.extend_from_slice(&(rel as i32).to_le_bytes());
    patch.resize(stolen, 0x90);
    let suspended = suspend_other_threads();
    let wr = write_code(target, &patch);
    resume_threads(&suspended);
    if let Err(e) = wr {
        let _ = VirtualFree(page, 0, MEM_RELEASE);
        return Err(e);
    }

    Ok(Detour { trampoline: tramp })
}

/// 挂起当前进程内除本线程外的所有线程；返回成功挂起的句柄列表。
unsafe fn suspend_other_threads() -> Vec<HANDLE> {
    let mut out = Vec::new();
    let pid = GetCurrentProcessId();
    let tid = GetCurrentThreadId();
    let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) else {
        return out;
    };
    let mut te = THREADENTRY32 {
        dwSize: std::mem::size_of::<THREADENTRY32>() as u32,
        ..Default::default()
    };
    if Thread32First(snap, &mut te).is_ok() {
        loop {
            if te.th32OwnerProcessID == pid && te.th32ThreadID != tid {
                if let Ok(h) = OpenThread(THREAD_SUSPEND_RESUME, false, te.th32ThreadID) {
                    if SuspendThread(h) != u32::MAX {
                        out.push(h);
                    } else {
                        let _ = CloseHandle(h);
                    }
                }
            }
            if Thread32Next(snap, &mut te).is_err() {
                break;
            }
        }
    }
    let _ = CloseHandle(snap);
    out
}

/// 恢复并关闭 [`suspend_other_threads`] 返回的线程句柄。
unsafe fn resume_threads(handles: &[HANDLE]) {
    for h in handles {
        let _ = ResumeThread(*h);
        let _ = CloseHandle(*h);
    }
}

/// 在 `target` 附近（±2GB 内）申请一页 RWX 内存。
/// 先按 64KB 粒度走近处空洞，失败再放宽到 1MB 粒度；每次申请都校验与 target 的距离。
unsafe fn alloc_near(target: usize, size: usize) -> Option<*mut c_void> {
    const GRAN: usize = 0x1_0000;
    let start = target & !(GRAN - 1);
    let rounds: [(usize, usize); 2] = [
        (GRAN, 512),       // ±32MB，64KB 步长
        (0x10_0000, 4096), // ±4GB 范围，1MB 步长
    ];
    for (step, steps) in rounds {
        for i in 1..=steps {
            let dist = (i as isize) * (step as isize);
            for sign in [1isize, -1] {
                let Some(hint) = start.checked_add_signed(sign * dist) else {
                    continue;
                };
                if hint < 0x1_0000 || hint.abs_diff(target) > 0x7FF0_0000 {
                    continue;
                }
                let p = VirtualAlloc(
                    Some(hint as *const c_void),
                    size,
                    MEM_COMMIT | MEM_RESERVE,
                    PAGE_EXECUTE_READWRITE,
                );
                if !p.is_null() {
                    return Some(p);
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced_x86::{Decoder, DecoderOptions};

    fn steal_size(bytes: &[u8]) -> (usize, usize) {
        let mut dec = Decoder::with_ip(64, bytes, 0x1000, DecoderOptions::NONE);
        let mut n = 0usize;
        let mut total = 0usize;
        loop {
            let ins = dec.decode();
            assert!(!ins.is_invalid());
            total += ins.len();
            n += 1;
            if total >= JMP_SIZE {
                break;
            }
        }
        (n, total)
    }

    /// 序言按整条指令覆盖到 ≥5 字节即可；NOP 填充到 stolen 长度。
    #[test]
    fn decode_prologue_reaches_jmp_size() {
        assert_eq!(JMP_SIZE, 5);
        // mov [rsp+8], rbx（5 字节）本身就是一条指令 → 只偷 1 条
        let spawn_like: &[u8] = &[0x48, 0x89, 0x5C, 0x24, 0x08, 0x55, 0x56, 0x57];
        assert_eq!(steal_size(spawn_like), (1, 5));
        // CheckAppOwnership 风格：3 + 3 字节 → 偷两条共 6 字节（补 1 个 NOP）
        let check_like: &[u8] = &[0x48, 0x8B, 0xC4, 0x89, 0x50, 0x10, 0x48, 0x89, 0x48, 0x08];
        assert_eq!(steal_size(check_like), (2, 6));
        // 已是外部 E9 钩子：只偷这条 5 字节 E9
        let foreign_hook: &[u8] = &[0xE9, 0x03, 0xCC, 0x90, 0xC3, 0xCC, 0x48, 0x8B];
        assert_eq!(steal_size(foreign_hook), (1, 5));
    }
}
