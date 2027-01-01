//! 传输层选项：解析传输模式，并按模式改写 `steamclient64.dll` 中的两处 `SETL`。
//!
//! 模式优先级：
//! 1. 命令行 `-udp` / `-forceudp` → 2，`-websocket` → 1；
//! 2. 环境变量 `FAMILYNEXT_TRANSPORT`（非空且 <32 字节，未知值按 0）；
//! 3. 环境变量 `FAMILYNEXT_FORCE_UDP` 为 `1`/`true` → 2；
//! 4. 注册表 `HKCU\Software\FamilyNext\Transport` 的 `TransportMode`（REG_SZ）；
//! 5. 默认 0。
//!
//! 补丁规则：模式非 0 时改写两处 `SETL`：
//! * 模式 2（UDP）：`B1 01 90`（mov cl,1; nop） / `B0 01 90`（mov al,1; nop）——强制为真；
//! * 其它模式：`31 C9 90`（xor ecx,ecx; nop） / `31 C0 90`（xor eax,eax; nop）——强制为假。
//!
//! 定位策略：先按「同一函数内恰好各含一处 `0F 9C C1` 与 `0F 9C C0`，且全模块唯一」配对定位；
//! 定位失败再回退到裸特征码要求唯一命中。

use std::sync::atomic::{AtomicU32, Ordering};

use crate::config;
use crate::detour;
use crate::log;
use crate::module::Module;

static MODE: AtomicU32 = AtomicU32::new(0);

/// 最近一次解析出的传输模式（0/1/2），供 `GET_HOOKS` 报告。
pub fn mode() -> u32 {
    MODE.load(Ordering::Acquire)
}

pub const ENV_TRANSPORT: &str = "FAMILYNEXT_TRANSPORT";
pub const ENV_FORCE_UDP: &str = "FAMILYNEXT_FORCE_UDP";
pub const KEY_TRANSPORT: &str = r"Software\FamilyNext\Transport";
pub const VALUE_MODE: &str = "TransportMode";

/// 字符串 → 模式。`websocket`/`ws`/`1` → 1；`udp`/`2` → 2；其余 → 0。
pub fn parse_transport(s: &str) -> u32 {
    match s.trim().to_ascii_lowercase().as_str() {
        "websocket" | "ws" | "1" => 1,
        "udp" | "2" => 2,
        _ => 0,
    }
}

/// 命令行参数判定；返回 `Some(2)`/`Some(1)`，无匹配返回 `None`。
pub fn mode_from_args(args: &[String]) -> Option<u32> {
    if args
        .iter()
        .any(|a| a.eq_ignore_ascii_case("-udp") || a.eq_ignore_ascii_case("-forceudp"))
    {
        return Some(2);
    }
    if args.iter().any(|a| a.eq_ignore_ascii_case("-websocket")) {
        return Some(1);
    }
    None
}

/// 完整优先级解析。
pub fn resolve_mode() -> u32 {
    let args: Vec<String> = std::env::args().collect();
    if let Some(m) = mode_from_args(&args) {
        return m;
    }
    if let Ok(v) = std::env::var(ENV_TRANSPORT) {
        if !v.is_empty() && v.len() < 32 {
            return parse_transport(&v);
        }
    }
    if let Ok(v) = std::env::var(ENV_FORCE_UDP) {
        if v == "1" || v.eq_ignore_ascii_case("true") {
            return 2;
        }
    }
    if let Some(s) = config::reg_get_string(KEY_TRANSPORT, VALUE_MODE) {
        let s = s.trim().to_string();
        if !s.is_empty() && s.len() < 32 {
            return parse_transport(&s);
        }
    }
    0
}

/// 按模式改写两处 SETL。任何一步不满足（模式 0 / 定位失败 / 写入失败）只记日志，不抛错。
pub fn apply_transport_patch(module: &Module, mode: u32) {
    MODE.store(mode, Ordering::Release);
    if mode == 0 {
        log::info("传输模式 0（默认）：不改写 SETL");
        return;
    }
    let (setl_cl, setl_al) = match module.locate_setl_pair() {
        Some((cl, al)) => {
            log::info(&format!(
                "SETL 配对定位成功: CL @ {cl:#x}, AL @ {al:#x}（同一函数内唯一）"
            ));
            (cl, al)
        }
        None => match (module.locate(&["0F 9C C1"]), module.locate(&["0F 9C C0"])) {
            (Some(cl), Some(al)) => (cl, al),
            _ => {
                log::info("SETL CL/AL 未唯一命中，跳过传输补丁");
                return;
            }
        },
    };
    let (patch_cl, patch_al) = if mode == 2 {
        ([0xB1u8, 0x01, 0x90], [0xB0u8, 0x01, 0x90])
    } else {
        ([0x31u8, 0xC9, 0x90], [0x31u8, 0xC0, 0x90])
    };
    for (addr, bytes, name) in [
        (setl_cl, patch_cl, "SETL CL"),
        (setl_al, patch_al, "SETL AL"),
    ] {
        match unsafe { detour::write_code(addr as usize, &bytes) } {
            Ok(()) => log::info(&format!(
                "传输补丁 {name} @ {addr:#x} -> {:02X?} (mode={mode})",
                bytes
            )),
            Err(e) => log::info(&format!("传输补丁 {name} @ {addr:#x} 失败: {e}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transport_strings() {
        assert_eq!(parse_transport("udp"), 2);
        assert_eq!(parse_transport("UDP"), 2);
        assert_eq!(parse_transport("2"), 2);
        assert_eq!(parse_transport("websocket"), 1);
        assert_eq!(parse_transport(" WS "), 1);
        assert_eq!(parse_transport("1"), 1);
        assert_eq!(parse_transport("default"), 0);
        assert_eq!(parse_transport("steam"), 0);
        assert_eq!(parse_transport("auto"), 0);
        assert_eq!(parse_transport("off"), 0);
        assert_eq!(parse_transport("0"), 0);
        assert_eq!(parse_transport("whatever"), 0);
    }

    #[test]
    fn args_priority() {
        let a = vec!["steam.exe".to_string(), "-udp".into()];
        assert_eq!(mode_from_args(&a), Some(2));
        let b = vec![
            "steam.exe".to_string(),
            "-FORCEUDP".into(),
            "-websocket".into(),
        ];
        assert_eq!(mode_from_args(&b), Some(2));
        let c = vec!["steam.exe".to_string(), "-websocket".into()];
        assert_eq!(mode_from_args(&c), Some(1));
        let d = vec!["steam.exe".to_string(), "-silent".into()];
        assert_eq!(mode_from_args(&d), None);
    }
}
