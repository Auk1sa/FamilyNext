//! 解锁核心：`CheckAppOwnership` + `BIsSubscribedFromFamilySharing` 两个内联 Hook。
//!
//! * `CheckAppOwnership(self, appId: u32, info: *mut AppOwnershipInfo, arg4)`：
//!   先调原函数拿到结果，再检查 `info`：
//!   `(info[0x35] != 0 || info[0x31] != 0) && *(u32*)(info + 0x14) >= 1 && info[0x25] == 0`
//!   命中则原地改写：`*(u16*)(info+0x2B)=0`、`info[0x31]=0`、`info[0x24]=1`、`*(u32*)(info+4)=4`
//!   并强制返回 true（1）。
//! * `BIsSubscribedFromFamilySharing(a, b: u32, c, d)`：
//!   `b != 0` → 直接返回 false（0）；`b == 0` → 调原函数。

use std::ptr;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::config;
use crate::detour;
use crate::module::Module;

// ---- CheckAppOwnership 的两套特征码（对应 steamclient 不同构建，要求恰好唯一命中）
pub(crate) const CHECK_PATTERNS: &[&str] = &[
    "48 8B C4 89 50 ? 48 89 48 ? 55 53",
    "48 8B C4 89 50 10 48 89 48 08 55 53",
];

// ---- BIsSubscribedFromFamilySharing 的三套特征码（前两套是函数体，第三套是返回片段；
//      命中后都会经 .pdata 归一化到函数入口）
pub(crate) const FAMILY_PATTERNS: &[&str] = &[
    "48 83 EC 58 81 64 24 ? ? ? ? ? 4C 8D 44 24 ? 48 8B 49 ? 33 C0 8B 15 ? ? ? ? C6 44 24 ? ? 81 E2 FF FF FF 00 81 64 24 ? ? ? ? ? 88 44 24 ? 81 64 24 ? ? ? ? ? 80 3D ? ? ? ? ? 48 89 44 24 ? 0F 44 15 ? ? ? ? 48 89 44 24 ? 48 89 44 24 ? 48 89 44 24 ? 48 8B 01 FF 90 ? ? ? ? 8B 44 24 ? C1 E8 03",
    "48 83 EC 58 81 64 24 ? ? ? ? ? 33 C0 44 0F B6 05 ? ? ? ? 48 8B 49 ? 41 80 E0 03 48 89 44 24 ? 48 89 44 24 ? 48 89 44 24 ? 48 89 44 24 ? C6 44 24 ? ? 81 64 24 ? ? ? ? ? 88 44 24 ? 81 64 24 ? ? ? ? ? 48 8B 01 4C 8B 88 ? ? ? ? 48 8B 05 ? ? ? ? 8B D0 25 FF FF FF 00 C1 EA 02 81 E2 00 00 00 3F 0B D0 41 80 F8 02 4C 8D 44 24 ? 0F 44 15 ? ? ? ? 41 FF D1 8B 44 24 ? C1 E8 03",
    "8B 44 24 24 C1 E8 05 24 01 48 83 C4 58 C3",
];

/// 原 `CheckAppOwnership` 的 trampoline
static ORIG_CHECK: AtomicUsize = AtomicUsize::new(0);
/// 原 `BIsSubscribedFromFamilySharing` 的 trampoline
static ORIG_FAMILY: AtomicUsize = AtomicUsize::new(0);

type CheckFn = unsafe extern "system" fn(usize, u32, *mut u8, usize) -> u8;
type FamilyFn = unsafe extern "system" fn(usize, u32, usize, usize) -> u8;

// ------------------------------------------------------------ AppOwnershipInfo

/// 是否满足解锁条件（字段偏移由 `AppOwnershipInfo` 布局逆向分析得到）。
///
/// # Safety
/// `p` 必须指向有效的 `AppOwnershipInfo` 结构体（至少 0x36 字节）。
#[inline]
pub unsafe fn is_unlock_candidate(p: *const u8) -> bool {
    if std::ptr::read_volatile(p.add(0x35)) == 0 && std::ptr::read_volatile(p.add(0x31)) == 0 {
        return false;
    }
    std::ptr::read_volatile(p.add(0x14) as *const u32) >= 1
        && std::ptr::read_volatile(p.add(0x25)) == 0
}

/// 原地把 `AppOwnershipInfo` 改写为「已拥有可用」。
///
/// # Safety
/// 同 [`is_unlock_candidate`]。
#[inline]
pub unsafe fn apply_unlock(p: *mut u8) {
    ptr::write_volatile(p.add(0x2B) as *mut u16, 0);
    ptr::write_volatile(p.add(0x31), 0);
    ptr::write_volatile(p.add(0x24), 1);
    ptr::write_volatile(p.add(0x04) as *mut u32, 4);
}

unsafe extern "system" fn check_app_ownership_hook(
    a: usize,
    b: u32,
    info: *mut u8,
    d: usize,
) -> u8 {
    let orig = ORIG_CHECK.load(Ordering::Acquire);
    let mut result: u8 = 0;
    if orig != 0 {
        let f: CheckFn = std::mem::transmute(orig);
        result = f(a, b, info, d);
    }
    if info.is_null() || !config::protection() {
        return result;
    }
    if is_unlock_candidate(info) {
        apply_unlock(info);
        return 1;
    }
    result
}

unsafe extern "system" fn family_sharing_hook(a: usize, b: u32, c: usize, d: usize) -> u8 {
    if b != 0 {
        return 0;
    }
    let orig = ORIG_FAMILY.load(Ordering::Acquire);
    if orig != 0 {
        let f: FamilyFn = std::mem::transmute(orig);
        return f(a, 0, c, d);
    }
    0
}

/// 安装两个 package 钩子；返回 `(CheckAppOwnership 入口, BIsSubscribedFromFamilySharing 入口)`。
pub fn install(module: &Module) -> Result<(u64, u64), String> {
    let check_addr = module
        .locate_fn(CHECK_PATTERNS)
        .ok_or_else(|| "未找到 CheckAppOwnership 特征码".to_string())?;
    let check_detour = unsafe {
        detour::install(
            check_addr as usize,
            check_app_ownership_hook as *const () as usize,
        )?
    };
    crate::hooks::set_check_target(check_addr);
    ORIG_CHECK.store(check_detour.trampoline, Ordering::Release);

    let fam_addr = module
        .locate_fn(FAMILY_PATTERNS)
        .ok_or_else(|| "未找到 BIsSubscribedFromFamilySharing 特征码".to_string())?;
    let fam_detour =
        unsafe { detour::install(fam_addr as usize, family_sharing_hook as *const () as usize)? };
    crate::hooks::set_family_target(fam_addr);
    ORIG_FAMILY.store(fam_detour.trampoline, Ordering::Release);

    Ok((check_addr, fam_addr))
}

/// 返回本 DLL 两个 package 钩子函数地址（供状态探测比对）。
pub fn hook_addrs() -> (usize, usize) {
    (
        check_app_ownership_hook as *const () as usize,
        family_sharing_hook as *const () as usize,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn candidate_and_unlock_fields() {
        let mut info = [0u8; 0x40];
        // 不满足：没有任何标记
        unsafe { assert!(!is_unlock_candidate(info.as_ptr())) };

        // 满足：f31 != 0 && u14 >= 1 && f25 == 0
        info[0x31] = 1;
        info[0x14] = 1;
        unsafe { assert!(is_unlock_candidate(info.as_ptr())) };

        // f25 != 0 时不满足（原本已拥有/被锁定）
        info[0x25] = 1;
        unsafe { assert!(!is_unlock_candidate(info.as_ptr())) };
        info[0x25] = 0;

        // u14 == 0 时不满足
        info[0x14] = 0;
        unsafe { assert!(!is_unlock_candidate(info.as_ptr())) };
        info[0x14] = 2;

        // f35 单独也能触发
        info[0x31] = 0;
        info[0x35] = 1;
        unsafe { assert!(is_unlock_candidate(info.as_ptr())) };

        // 改写结果
        info[0x2B] = 0xAB;
        info[0x2C] = 0xCD;
        info[0x24] = 0;
        unsafe { apply_unlock(info.as_mut_ptr()) };
        assert_eq!(u16::from_le_bytes([info[0x2B], info[0x2C]]), 0);
        assert_eq!(info[0x31], 0);
        assert_eq!(info[0x24], 1);
        assert_eq!(u32::from_le_bytes(info[4..8].try_into().unwrap()), 4);
    }
}
