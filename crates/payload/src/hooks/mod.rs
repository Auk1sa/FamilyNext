//! Hook 装配（`misc` / `netpacket` / `package` 三组）。
//!
//! 同时记录各 Hook 的目标入口，并**实时读取入口机器码**判定状态（`GET_HOOKS` 用）：
//! * `0`：未挂钩（原始字节 / 对应组被禁用 / 安装失败）；
//! * `1`：入口仍是本 DLL 的跳转：`E9 rel32` → relay（`FF 25 00 00 00 00 <hook>`），
//!   或旧式直接 `FF 25 00 00 00 00 <hook>`；
//! * `2`：入口被其它模块的跳转占用（例如其它解锁工具盖在上层；两层钩子通过 trampoline
//!   串成链时，本 DLL 的逻辑仍可能在内层执行）。

pub mod netpacket;
pub mod ownership;
pub mod spawn;

use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};

use windows::Win32::System::Memory::{
    VirtualQuery, MEMORY_BASIC_INFORMATION, MEM_COMMIT, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE,
    PAGE_EXECUTE_WRITECOPY, PAGE_READONLY, PAGE_READWRITE, PAGE_WRITECOPY,
};

use crate::log;
use crate::module::Module;

static T_CHECK: AtomicUsize = AtomicUsize::new(0);
static T_FAMILY: AtomicUsize = AtomicUsize::new(0);
static T_SPAWN: AtomicUsize = AtomicUsize::new(0);
static T_BBUILD: AtomicUsize = AtomicUsize::new(0);
static T_UDPQ: AtomicUsize = AtomicUsize::new(0);
static T_RECV: AtomicUsize = AtomicUsize::new(0);

pub(crate) fn set_check_target(addr: u64) {
    T_CHECK.store(addr as usize, Ordering::Release);
}

pub(crate) fn set_family_target(addr: u64) {
    T_FAMILY.store(addr as usize, Ordering::Release);
}

pub(crate) fn set_spawn_target(addr: u64) {
    T_SPAWN.store(addr as usize, Ordering::Release);
}

pub(crate) fn set_bbuild_target(addr: u64) {
    T_BBUILD.store(addr as usize, Ordering::Release);
}

pub(crate) fn set_udpq_target(addr: u64) {
    T_UDPQ.store(addr as usize, Ordering::Release);
}

pub(crate) fn set_recv_target(addr: u64) {
    T_RECV.store(addr as usize, Ordering::Release);
}

/// `FAMILYNEXT_DISABLE`：逗号分隔的组名，命中即跳过该组 Hook。
pub fn group_disabled(group: &str) -> bool {
    let Ok(v) = std::env::var("FAMILYNEXT_DISABLE") else {
        return false;
    };
    v.split(',').any(|s| s.trim().eq_ignore_ascii_case(group))
}

/// 安装全部启用的 Hook 组；单个组失败只记日志，不影响其它组。
pub fn install_all(module: &Module) {
    if group_disabled("misc") {
        log::info("misc 组被 FAMILYNEXT_DISABLE 禁用");
    } else {
        // SpawnProcess 带栈上传参且常被其它解锁工具同时挂钩：这里只做入口快照，
        // 延迟 2.5s（留给第三方钩子安装窗口）后再比对入口字节，确认无人占用才安装。
        match spawn::snapshot(module) {
            Some(snap) => {
                let _ = std::thread::Builder::new()
                    .name("fn-spawn".into())
                    .spawn(move || {
                        std::thread::sleep(spawn::delay());
                        match spawn::install_after_delay(&snap) {
                            Ok(addr) => log::info(&format!(
                                "SpawnProcess 钩子已安装 @ {addr:#x}（延迟 {} ms）",
                                spawn::SPAWN_DELAY_MS
                            )),
                            Err(e) => log::info(&format!("SpawnProcess 钩子跳过: {e}")),
                        }
                    });
            }
            None => log::info("SpawnProcess 特征码未唯一命中，misc 钩子跳过"),
        }
    }

    if group_disabled("netpacket") {
        log::info("netpacket 组被 FAMILYNEXT_DISABLE 禁用");
    } else {
        let (bbuild, udpq, recv) = netpacket::install(module);
        log::info(&format!(
            "netpacket 钩子汇总: BBuildAndAsyncSendFrame={}, UdpQueueEncrypt={}, RecvPkt={}",
            opt_addr(bbuild),
            opt_addr(udpq),
            opt_addr(recv)
        ));
    }

    if group_disabled("package") {
        log::info("package 组被 FAMILYNEXT_DISABLE 禁用");
    } else {
        match ownership::install(module) {
            Ok((a, b)) => log::info(&format!(
                "package 钩子已安装: CheckAppOwnership @ {a:#x}, BIsSubscribedFromFamilySharing @ {b:#x}"
            )),
            Err(e) => log::info(&format!("package 钩子安装不完整: {e}")),
        }
    }
    log::info(&format!("钩子状态: {}", report_fields()));
}

/// 把可选地址格式化为十六进制或 `未安装`。
fn opt_addr(a: Option<u64>) -> String {
    match a {
        Some(v) => format!("{v:#x}"),
        None => "未安装".to_string(),
    }
}

/// 这段内存是否可读（已提交、非 Guard、可读保护）。
pub(crate) fn readable_range(addr: usize, len: usize) -> bool {
    if addr == 0 {
        return false;
    }
    unsafe {
        let mut mbi = MEMORY_BASIC_INFORMATION::default();
        let r = VirtualQuery(
            Some(addr as *const c_void),
            &mut mbi,
            std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
        );
        if r == 0 || mbi.State != MEM_COMMIT {
            return false;
        }
        let prot = mbi.Protect;
        let readable = prot == PAGE_READONLY
            || prot == PAGE_READWRITE
            || prot == PAGE_WRITECOPY
            || prot == PAGE_EXECUTE_READ
            || prot == PAGE_EXECUTE_READWRITE
            || prot == PAGE_EXECUTE_WRITECOPY;
        let end = addr.saturating_add(len);
        let region_end = (mbi.BaseAddress as usize).saturating_add(mbi.RegionSize);
        readable && end <= region_end
    }
}

/// relay 是否就是本 DLL 给 `own_hook` 生成的 `FF 25 00 00 00 00 <hook>` 桩。
unsafe fn is_our_relay(relay: usize, own_hook: usize) -> bool {
    if !readable_range(relay, 16) {
        return false;
    }
    let q = relay as *const u8;
    if std::ptr::read_volatile(q) != 0xFF || std::ptr::read_volatile(q.add(1)) != 0x25 {
        return false;
    }
    let disp = i32::from_le_bytes([
        std::ptr::read_volatile(q.add(2)),
        std::ptr::read_volatile(q.add(3)),
        std::ptr::read_volatile(q.add(4)),
        std::ptr::read_volatile(q.add(5)),
    ]);
    if disp != 0 {
        return false;
    }
    let mut tgt = [0u8; 8];
    for (i, b) in tgt.iter_mut().enumerate() {
        *b = std::ptr::read_volatile(q.add(6 + i));
    }
    usize::try_from(u64::from_le_bytes(tgt)).ok() == Some(own_hook)
}

/// 探测 `target` 入口当前由谁占用。`own_hook` 为本 DLL 对应钩子函数地址。
fn probe_target(target: usize, own_hook: usize) -> u8 {
    if target == 0 || own_hook == 0 || !readable_range(target, 8) {
        return 0;
    }
    unsafe {
        let p = target as *const u8;
        let b0 = std::ptr::read_volatile(p);
        if b0 == 0xE9 {
            let rel = i32::from_le_bytes([
                std::ptr::read_volatile(p.add(1)),
                std::ptr::read_volatile(p.add(2)),
                std::ptr::read_volatile(p.add(3)),
                std::ptr::read_volatile(p.add(4)),
            ]);
            let relay = (target as i64 + 5 + rel as i64) as usize;
            return if is_our_relay(relay, own_hook) { 1 } else { 2 };
        }
        if b0 == 0xFF && std::ptr::read_volatile(p.add(1)) == 0x25 {
            // 另一种形态：`FF 25 disp32`（disp=0，紧随 8 字节绝对地址）
            let disp = i32::from_le_bytes([
                std::ptr::read_volatile(p.add(2)),
                std::ptr::read_volatile(p.add(3)),
                std::ptr::read_volatile(p.add(4)),
                std::ptr::read_volatile(p.add(5)),
            ]);
            if disp == 0 {
                let mut q = [0u8; 8];
                for (i, b) in q.iter_mut().enumerate() {
                    *b = std::ptr::read_volatile(p.add(6 + i));
                }
                if usize::try_from(u64::from_le_bytes(q)).ok() == Some(own_hook) {
                    return 1;
                }
            }
            return 2;
        }
        0
    }
}

/// 六个钩子的当前状态 `(check, family, spawn, bbuild, udpq, recv)`，取值见模块文档。
pub fn states() -> (u8, u8, u8, u8, u8, u8) {
    let (c_hook, f_hook) = ownership::hook_addrs();
    let (b_hook, u_hook, r_hook) = netpacket::hook_addrs();
    (
        probe_target(T_CHECK.load(Ordering::Acquire), c_hook),
        probe_target(T_FAMILY.load(Ordering::Acquire), f_hook),
        probe_target(T_SPAWN.load(Ordering::Acquire), spawn::hook_addr()),
        probe_target(T_BBUILD.load(Ordering::Acquire), b_hook),
        probe_target(T_UDPQ.load(Ordering::Acquire), u_hook),
        probe_target(T_RECV.load(Ordering::Acquire), r_hook),
    )
}

/// `check=.. family=.. spawn=.. bbuild=.. udpq=.. recv=..`（供 `GET_HOOKS` 与日志使用）。
pub fn report_fields() -> String {
    let (c, f, s, b, u, r) = states();
    format!("check={c} family={f} spawn={s} bbuild={b} udpq={u} recv={r}")
}

/// `GET_HOOKS` 应答行（不含换行）；追加字段不影响既有命令协议。
pub fn reply_line() -> String {
    format!(
        "OK version={} {} transport={}",
        crate::VERSION,
        report_fields(),
        crate::transport::mode()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_without_install_is_zero() {
        assert_eq!(states(), (0, 0, 0, 0, 0, 0));
        assert!(report_fields().starts_with("check=0 family=0 spawn=0 bbuild=0 udpq=0 recv=0"));
        let line = reply_line();
        assert!(line.starts_with("OK version="));
        assert!(line.contains(" check=0 family=0 spawn=0 "));
        assert!(line.ends_with(" transport=0"));
    }

    #[test]
    fn probe_recognises_our_e9_relay_and_foreign_jump() {
        // 构造 [relay: FF25 00000000 <hook>][target: E9 rel32 → relay, 90 90]
        let mut buf = vec![0u8; 64];
        let base = buf.as_mut_ptr() as usize;
        let relay = base;
        let target = base + 16;
        let hook = base + 0x30;
        buf[0..6].copy_from_slice(&[0xFF, 0x25, 0, 0, 0, 0]);
        buf[6..14].copy_from_slice(&(hook as u64).to_le_bytes());
        let rel = relay as i64 - (target as i64 + 5);
        buf[16] = 0xE9;
        buf[17..21].copy_from_slice(&(rel as i32).to_le_bytes());
        buf[21] = 0x90;
        // 读 target 入口按 E9 解析 relay → 命中 own_hook → 1
        assert_eq!(probe_target(target, hook), 1);
        // 若 hook 地址不匹配，同一条 E9 被判为外部跳转 → 2
        assert_eq!(probe_target(target, hook + 1), 2);
        // 原字节（非跳转）→ 0
        assert_eq!(probe_target(target + 0x20, hook), 0);
    }
}
