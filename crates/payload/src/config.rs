//! 配置：`HKCU\Software\FamilyNextUnlocker` 三开关（运行时镜像为原子布尔）。
//!
//! 默认值：`ProtectionEnabled=1`、`SilentMode=0`、`CustomNameEnabled=1`；
//! 值不存在时保持默认，读到 `0` 关闭 / 非 `0` 打开。

use std::sync::atomic::{AtomicBool, Ordering};

use windows::core::PCWSTR;
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_DWORD, REG_SZ, REG_VALUE_TYPE,
};

pub const FAMILY_KEY: &str = r"Software\FamilyNextUnlocker";
pub const VAL_PROTECTION: &str = "ProtectionEnabled";
pub const VAL_SILENT: &str = "SilentMode";
pub const VAL_CUSTOM_NAME: &str = "CustomNameEnabled";

static PROTECTION: AtomicBool = AtomicBool::new(true);
static SILENT: AtomicBool = AtomicBool::new(false);
static CUSTOM_NAME: AtomicBool = AtomicBool::new(true);

// ------------------------------------------------------------ 注册表底层

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// 读 DWORD；键/值不存在或类型不符返回 `None`。
pub fn reg_get_dword(path: &str, name: &str) -> Option<u32> {
    unsafe {
        let mut key = HKEY::default();
        let wp = wide(path);
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(wp.as_ptr()),
            0,
            KEY_QUERY_VALUE,
            &mut key,
        )
        .ok()?;
        let wn = wide(name);
        let mut val: u32 = 0;
        let mut size = 4u32;
        let mut ty = REG_VALUE_TYPE::default();
        let r = RegQueryValueExW(
            key,
            PCWSTR(wn.as_ptr()),
            None,
            Some(&mut ty),
            Some(&mut val as *mut u32 as *mut u8),
            Some(&mut size),
        );
        let _ = RegCloseKey(key);
        match r {
            Ok(()) if ty == REG_DWORD && size == 4 => Some(val),
            _ => None,
        }
    }
}

/// 读 REG_SZ；不存在/类型不符返回 `None`。
pub fn reg_get_string(path: &str, name: &str) -> Option<String> {
    unsafe {
        let mut key = HKEY::default();
        let wp = wide(path);
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(wp.as_ptr()),
            0,
            KEY_QUERY_VALUE,
            &mut key,
        )
        .ok()?;
        let wn = wide(name);
        let mut buf = [0u16; 64];
        let mut size = (buf.len() * 2) as u32;
        let mut ty = REG_VALUE_TYPE::default();
        let r = RegQueryValueExW(
            key,
            PCWSTR(wn.as_ptr()),
            None,
            Some(&mut ty),
            Some(buf.as_mut_ptr() as *mut u8),
            Some(&mut size),
        );
        let _ = RegCloseKey(key);
        if r.is_err() || ty != REG_SZ || size < 2 {
            return None;
        }
        let chars = (size as usize / 2).min(buf.len());
        let end = buf[..chars].iter().position(|&c| c == 0).unwrap_or(chars);
        Some(String::from_utf16_lossy(&buf[..end]))
    }
}

/// 写 DWORD；键不存在时自动创建。
pub fn reg_set_dword(path: &str, name: &str, val: u32) -> bool {
    unsafe {
        let mut key = HKEY::default();
        let wp = wide(path);
        let opened = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(wp.as_ptr()),
            0,
            KEY_SET_VALUE,
            &mut key,
        )
        .is_ok()
            || RegCreateKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(wp.as_ptr()),
                0,
                None,
                Default::default(),
                KEY_SET_VALUE,
                None,
                &mut key,
                None,
            )
            .is_ok();
        if !opened {
            return false;
        }
        let wn = wide(name);
        let r = RegSetValueExW(
            key,
            PCWSTR(wn.as_ptr()),
            0,
            REG_DWORD,
            Some(&val.to_le_bytes()),
        );
        let _ = RegCloseKey(key);
        r.is_ok()
    }
}

// ------------------------------------------------------------ 三开关

/// 注册表值（或缺失）→ 开关：`None` 用默认值，`Some(0)` 关，`Some(非0)` 开。
#[inline]
fn from_reg(v: Option<u32>, default: bool) -> bool {
    match v {
        None => default,
        Some(0) => false,
        Some(_) => true,
    }
}

/// 启动时从注册表载入三开关（缺失项保留默认值）。
pub fn load() {
    PROTECTION.store(
        from_reg(reg_get_dword(FAMILY_KEY, VAL_PROTECTION), true),
        Ordering::Relaxed,
    );
    SILENT.store(
        from_reg(reg_get_dword(FAMILY_KEY, VAL_SILENT), false),
        Ordering::Relaxed,
    );
    CUSTOM_NAME.store(
        from_reg(reg_get_dword(FAMILY_KEY, VAL_CUSTOM_NAME), true),
        Ordering::Relaxed,
    );
}

pub fn protection() -> bool {
    PROTECTION.load(Ordering::Relaxed)
}
pub fn silent() -> bool {
    SILENT.load(Ordering::Relaxed)
}
pub fn custom_name() -> bool {
    CUSTOM_NAME.load(Ordering::Relaxed)
}

/// 先更新运行时镜像，再写入注册表（`SET_*` 命令使用）。
pub fn set_protection(v: bool) {
    PROTECTION.store(v, Ordering::Relaxed);
    reg_set_dword(FAMILY_KEY, VAL_PROTECTION, u32::from(v));
}
pub fn set_silent(v: bool) {
    SILENT.store(v, Ordering::Relaxed);
    reg_set_dword(FAMILY_KEY, VAL_SILENT, u32::from(v));
}
pub fn set_custom_name(v: bool) {
    CUSTOM_NAME.store(v, Ordering::Relaxed);
    reg_set_dword(FAMILY_KEY, VAL_CUSTOM_NAME, u32::from(v));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_value_mapping() {
        // 缺失 → 默认；0 → 关；任意非 0 → 开
        assert!(from_reg(None, true));
        assert!(!from_reg(None, false));
        assert!(!from_reg(Some(0), true));
        assert!(from_reg(Some(1), false));
        assert!(from_reg(Some(0xDEAD_BEEF), false));
    }
}
