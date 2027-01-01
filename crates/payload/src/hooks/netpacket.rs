//! netpacket 组：对 `steamclient64.dll` 的收发报文做应用层改写。
//!
//! 发送方向（msgtype `0x2E6` `ClientGamesPlayed` / `0x1522` `ClientGamesPlayedWithDataBlob`）：
//! 解析 `CMsgClientGamesPlayed`，把每条 `GamePlayed.owner_id > 1`（家庭共享借用）改写为 `1`
//! （自有），服务器便不会按“借用并发”限制处理。
//! * `BBuildAndAsyncSendFrame`（仅第 2 参数 `dl == 2` 的通道）→ `bbuild_hook`
//! * `UdpQueueEncrypt` → `udpq_hook`
//!
//! 接收方向（`RecvPkt` → `recv_hook`）：
//! * `0x24BD` `ClientSharedLibraryLockStatus`：把负载清空（保留 msgtype 与 proto header），
//!   客户端不再看到“家庭共享库被锁定/占用”；
//! * `0x24BE` `ClientSharedLibraryStopPlaying`：把负载清空，客户端收不到“停止游玩”指令；
//! * `0x92/0x93/0x98`（`ServiceMethod` / `ServiceMethodResponse` / `ServiceMethodSendToClient`）：
//!   若 proto header 的 `target_job_name`（field 12）包含 `NotifyRunningApps`，则把负载
//!   `CFamilyGroupsClient_NotifyRunningApps_Notification` 的 `running_apps`（field 2，repeated）
//!   全部去掉——“正在运行共享游戏”的通知变为空列表，出借者/借阅者都不会被锁定。
//!
//! 开关语义：接收方向改写受 `ProtectionEnabled || SilentMode` 控制，
//! 发送方向改写受 `ProtectionEnabled` 控制（见 `config`）。
//!
//! 报文布局（steamclient 内部 netpacket）：
//! `[u32 头: 最高位=1 表示带 proto header | 低 31 位为 msgtype][u32 proto header 长度][proto header][protobuf 负载]`。
//! 改写后的整包写入 8 槽环形缓冲（每槽 ≤ 0x100400 字节），避免异步发送/后续处理期间缓冲被释放。
//!
//! 接收钩子拿到的不是裸缓冲，而是 Steam 内部的报文对象；缓冲指针与长度在对象中的偏移随版本可能变化，
//! 因此按一组保守校验规则在 `{0x10, 8, 0x18, 0x20, 0x28}` 中探测并缓存（见 `recv_layout`）。

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use crate::config;
use crate::detour;
use crate::log;
use crate::module::Module;

/// `k_EMsgClientGamesPlayed`
const MSG_GAMES_PLAYED: u32 = 0x2E6;
/// `k_EMsgClientGamesPlayedWithDataBlob`
const MSG_GAMES_PLAYED_BLOB: u32 = 0x1522;
/// `k_EMsgServiceMethod`
const MSG_SERVICE_METHOD: u32 = 0x92;
/// `k_EMsgServiceMethodResponse`
const MSG_SERVICE_METHOD_RESPONSE: u32 = 0x93;
/// `k_EMsgServiceMethodSendToClient`
const MSG_SERVICE_METHOD_SEND_TO_CLIENT: u32 = 0x98;
/// `k_EMsgClientSharedLibraryLockStatus`
const MSG_SHARED_LIBRARY_LOCK_STATUS: u32 = 0x24BD;
/// `k_EMsgClientSharedLibraryStopPlaying`
const MSG_SHARED_LIBRARY_STOP_PLAYING: u32 = 0x24BE;

/// `CMsgClientGamesPlayed.GamePlayed.owner_id` 字段号
const FIELD_OWNER_ID: u64 = 12;
/// `CMsgProtoBufHeader.target_job_name` 字段号
const FIELD_TARGET_JOB_NAME: u64 = 12;
/// `CFamilyGroupsClient_NotifyRunningApps_Notification.running_apps` 字段号（repeated）
const FIELD_RUNNING_APPS: u64 = 2;

/// `target_job_name` 里标识“家庭组运行中应用通知”的子串
const JOB_NOTIFY_RUNNING_APPS: &[u8] = b"NotifyRunningApps";

const MAX_PACKET: usize = 0x100400;
const RING_SLOTS: usize = 8;

/// BBuildAndAsyncSendFrame 的四套特征码（覆盖不同构建）
pub(crate) const BBUILD_PATTERNS: &[&str] = &[
    "48 8B C4 55 48 8D 68 ? 48 81 EC C0 00 00 00 48 89 70 ? 49 8B F0",
    "48 8B C4 55 48 8D 68 ? 48 81 EC C0 00 00 00 48 89 70 ?",
    "48 8B C4 55 48 8D 68 ? 48 81 EC C0 00 00 00",
    "48 8B C4 55 48 8D 68 A1 48 81 EC C0 00 00 00",
];

/// UdpQueueEncrypt 的两套特征码
pub(crate) const UDPQ_PATTERNS: &[&str] = &[
    "40 53 55 56 57 41 56 41 57 48 83 EC 38 48 83 79",
    "48 89 6C 24 10 48 89 74 24 18 57 41 56 41 57 48 83 EC 30 48 83 79",
];

/// RecvPkt 的三套特征码（当前 Steam 构建命中第一套）
pub(crate) const RECV_PATTERNS: &[&str] = &[
    "48 8B C4 55 48 8D A8 ? ? ? ? 48 81 EC 10 05 00 00",
    "48 8B C4 55 48 8D A8 E8 FB FF FF",
    "48 8B C4 55 48 8D A8 98 F6 FF FF",
];

static ORIG_BBUILD: AtomicUsize = AtomicUsize::new(0);
static ORIG_UDPQ: AtomicUsize = AtomicUsize::new(0);
static ORIG_RECV: AtomicUsize = AtomicUsize::new(0);

/// 收到的 netpacket 对象中 `(缓冲指针, 长度)` 的偏移；`usize::MAX` 表示尚未探测成功。
static RECV_LAYOUT: AtomicUsize = AtomicUsize::new(usize::MAX);

// (ctx, channel, buf, len) -> bool
type BBuildFn = unsafe extern "system" fn(usize, u8, usize, u32) -> u8;
// (ctx, buf, len, flag) -> bool
type UdpFn = unsafe extern "system" fn(usize, usize, u32, u8) -> u8;
// (rcx, pkt) -> bool
type RecvFn = unsafe extern "system" fn(usize, usize) -> u8;

struct Ring {
    slots: Vec<Vec<u8>>,
    next: usize,
}

/// 发送方向（`0x2E6/0x1522`）改写缓冲
static OUT_RING: Mutex<Option<Ring>> = Mutex::new(None);
/// 接收方向（`0x24BD/0x24BE/NotifyRunningApps`）改写缓冲
static RECV_RING: Mutex<Option<Ring>> = Mutex::new(None);

// ------------------------------------------------------------ protobuf 工具

fn read_varint(b: &[u8], pos: &mut usize) -> Option<u64> {
    let mut v = 0u64;
    let mut shift = 0u32;
    loop {
        let byte = *b.get(*pos)?;
        *pos += 1;
        if shift >= 64 {
            return None;
        }
        v |= ((byte & 0x7f) as u64) << shift;
        if byte & 0x80 == 0 {
            return Some(v);
        }
        shift += 7;
    }
}

fn write_varint(out: &mut Vec<u8>, mut v: u64) {
    loop {
        let mut b = (v & 0x7f) as u8;
        v >>= 7;
        if v != 0 {
            b |= 0x80;
        }
        out.push(b);
        if v == 0 {
            break;
        }
    }
}

/// 跳过一个已知 wire 类型的字段体，返回字段体结束位置。
fn skip_body(b: &[u8], pos: &mut usize, wire: u64) -> Option<()> {
    match wire {
        0 => {
            read_varint(b, pos)?;
        }
        1 => {
            *pos = pos.checked_add(8)?;
            if *pos > b.len() {
                return None;
            }
        }
        2 => {
            let l = read_varint(b, pos)? as usize;
            *pos = pos.checked_add(l)?;
            if *pos > b.len() {
                return None;
            }
        }
        5 => {
            *pos = pos.checked_add(4)?;
            if *pos > b.len() {
                return None;
            }
        }
        _ => return None, // group 等少见类型：放弃改写（保持原包）
    }
    Some(())
}

/// 处理单条 `GamePlayed` 子消息：把 `owner_id > 1` 改写为 `1`。
/// 返回 `(新字节, 是否发生改写)`；解析失败返回 `None`。
fn transform_game_played(entry: &[u8]) -> Option<(Vec<u8>, bool)> {
    let mut out = Vec::with_capacity(entry.len());
    let mut pos = 0usize;
    let mut changed = false;
    while pos < entry.len() {
        let start = pos;
        let key = read_varint(entry, &mut pos)?;
        let field = key >> 3;
        let wire = key & 7;
        match wire {
            0 => {
                let v = read_varint(entry, &mut pos)?;
                if field == FIELD_OWNER_ID && v > 1 {
                    // 原样保留 tag 编码（0x60），值改成 1
                    out.extend_from_slice(&entry[start..start + 1]);
                    out.push(0x01);
                    changed = true;
                } else {
                    out.extend_from_slice(&entry[start..pos]);
                }
            }
            _ => {
                skip_body(entry, &mut pos, wire)?;
                out.extend_from_slice(&entry[start..pos]);
            }
        }
    }
    Some((out, changed))
}

/// 改写 `CMsgClientGamesPlayed` 负载；没有借用条目时返回 `None`。
fn rewrite_games_played(body: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(body.len());
    let mut pos = 0usize;
    let mut changed = false;
    while pos < body.len() {
        let start = pos;
        let key = read_varint(body, &mut pos)?;
        let key_end = pos;
        let field = key >> 3;
        let wire = key & 7;
        if field == 1 && wire == 2 {
            let l = read_varint(body, &mut pos)? as usize;
            let end = pos.checked_add(l)?;
            if end > body.len() {
                return None;
            }
            let val = &body[pos..end];
            pos = end;
            match transform_game_played(val) {
                Some((new_val, ch)) => {
                    if ch {
                        changed = true;
                        out.extend_from_slice(&body[start..key_end]);
                        write_varint(&mut out, new_val.len() as u64);
                        out.extend_from_slice(&new_val);
                    } else {
                        out.extend_from_slice(&body[start..pos]);
                    }
                }
                None => out.extend_from_slice(&body[start..pos]),
            }
        } else {
            skip_body(body, &mut pos, wire)?;
            out.extend_from_slice(&body[start..pos]);
        }
    }
    if changed {
        Some(out)
    } else {
        None
    }
}

/// 从 proto header 中取出 field 12（`target_job_name`）字符串；多次出现时以最后一次为准。
fn proto_hdr_target_job_name(hdr: &[u8]) -> Option<&[u8]> {
    let mut pos = 0usize;
    let mut found: Option<&[u8]> = None;
    while pos < hdr.len() {
        let key = read_varint(hdr, &mut pos)?;
        let field = key >> 3;
        let wire = key & 7;
        if field == FIELD_TARGET_JOB_NAME && wire == 2 {
            let l = read_varint(hdr, &mut pos)? as usize;
            let end = pos.checked_add(l)?;
            if end > hdr.len() {
                return None;
            }
            found = Some(&hdr[pos..end]);
            pos = end;
        } else {
            skip_body(hdr, &mut pos, wire)?;
        }
    }
    found
}

/// 去掉顶层 protobuf 消息中指定字段的全部条目；一个都没删时返回 `None`。
fn strip_field(body: &[u8], target_field: u64) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(body.len());
    let mut pos = 0usize;
    let mut removed = false;
    while pos < body.len() {
        let start = pos;
        let key = read_varint(body, &mut pos)?;
        let field = key >> 3;
        let wire = key & 7;
        skip_body(body, &mut pos, wire)?;
        if field == target_field {
            removed = true;
        } else {
            out.extend_from_slice(&body[start..pos]);
        }
    }
    removed.then_some(out)
}

fn contains_bytes(hay: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && hay.windows(needle.len()).any(|w| w == needle)
}

// ------------------------------------------------------------ 环形缓冲

/// 把 `parts` 拼进环形缓冲的下一槽；返回 `(槽指针, 总长度)`。
fn ring_store(ring: &Mutex<Option<Ring>>, parts: &[&[u8]]) -> Option<(usize, u32)> {
    let total: usize = parts.iter().map(|p| p.len()).sum();
    if total == 0 || total > MAX_PACKET {
        return None;
    }
    let mut guard = ring.lock().ok()?;
    let ring = guard.get_or_insert_with(|| Ring {
        slots: (0..RING_SLOTS).map(|_| Vec::new()).collect(),
        next: 0,
    });
    let idx = ring.next % RING_SLOTS;
    ring.next = (idx + 1) % RING_SLOTS;
    let slot = &mut ring.slots[idx];
    slot.clear();
    slot.reserve(total);
    for p in parts {
        slot.extend_from_slice(p);
    }
    Some((slot.as_ptr() as usize, slot.len() as u32))
}

// ------------------------------------------------------------ 发送方向改写

/// 检查并改写一个**发送**报文；命中并成功改写时返回 `(新缓冲, 新长度)`。
///
/// # Safety
/// `buf` 必须指向长度至少为 `len` 的可读报文数据。
unsafe fn rewrite_outbound_packet(buf: usize, len: u32) -> Option<(usize, u32)> {
    let len = len as usize;
    if buf == 0 || !(8..=MAX_PACKET).contains(&len) {
        return None;
    }
    let data = std::slice::from_raw_parts(buf as *const u8, len);
    let first = u32::from_le_bytes([data[0], data[1], data[2], data[3]]);
    if first & 0x8000_0000 == 0 {
        return None; // 无 proto header
    }
    let msg = first & 0x7fff_ffff;
    if msg != MSG_GAMES_PLAYED && msg != MSG_GAMES_PLAYED_BLOB {
        return None;
    }
    let hdr_len = u32::from_le_bytes([data[4], data[5], data[6], data[7]]) as usize;
    let body_off = hdr_len.checked_add(8)?;
    if body_off > len {
        return None;
    }
    let new_body = rewrite_games_played(&data[body_off..])?;
    ring_store(&OUT_RING, &[&data[..body_off], &new_body])
}

// ------------------------------------------------------------ 接收方向改写

/// 检查并改写一个**接收**报文；命中并成功改写时返回 `(新缓冲, 新长度)`。
///
/// # Safety
/// `buf` 必须指向长度至少为 `len` 的可读报文数据。
unsafe fn rewrite_inbound_packet(buf: usize, len: u32) -> Option<(usize, u32)> {
    let len = len as usize;
    if buf == 0 || !(8..=MAX_PACKET).contains(&len) {
        return None;
    }
    let data = std::slice::from_raw_parts(buf as *const u8, len);
    let first = u32::from_le_bytes([data[0], data[1], data[2], data[3]]);
    if first & 0x8000_0000 == 0 {
        return None;
    }
    let msg = first & 0x7fff_ffff;
    let hdr_len = u32::from_le_bytes([data[4], data[5], data[6], data[7]]) as usize;
    let body_off = hdr_len.checked_add(8)?;
    if body_off > len {
        return None;
    }

    match msg {
        // 共享库锁定状态 / 停止游玩：清空负载（保留 msgtype 与 proto header）
        MSG_SHARED_LIBRARY_LOCK_STATUS | MSG_SHARED_LIBRARY_STOP_PLAYING => {
            ring_store(&RECV_RING, &[&data[..body_off]])
        }
        // 客户端服务方法：命中 FamilyGroups.NotifyRunningApps 时清空 running_apps 列表
        MSG_SERVICE_METHOD | MSG_SERVICE_METHOD_RESPONSE | MSG_SERVICE_METHOD_SEND_TO_CLIENT => {
            let job = proto_hdr_target_job_name(&data[8..body_off])?;
            if !contains_bytes(job, JOB_NOTIFY_RUNNING_APPS) {
                return None;
            }
            let payload = &data[body_off..];
            if payload.is_empty() {
                return None; // 已是空负载，无需替换
            }
            let stripped = strip_field(payload, FIELD_RUNNING_APPS)?;
            ring_store(&RECV_RING, &[&data[..body_off], &stripped])
        }
        _ => None,
    }
}

// ------------------------------------------------------------ 接收报文对象布局探测

/// 校验 `pkt + off` 处是否是合法的 `(缓冲指针, 长度)` 对。
///
/// # Safety
/// `pkt` 必须指向至少 `off + 12` 字节可读的报文对象。
unsafe fn valid_packet_fields(pkt: usize, off: usize) -> bool {
    let ptr = ((pkt + off) as *const u64).read_unaligned();
    let len = ((pkt + off + 8) as *const u32).read_unaligned();
    if !(0x1_0000..=0x7fff_fffd_ffffu64 + 0x1_0000).contains(&ptr) {
        return false;
    }
    if !(8..=0x10_0000u32).contains(&len) {
        return false;
    }
    let (ptr, len) = (ptr as usize, len as usize);
    // 探测阶段只读一次，先确认这块内存可读，避免候选偏移不是真字段时解引用野指针
    if !crate::hooks::readable_range(ptr, len.min(8)) {
        return false;
    }
    let word = (ptr as *const u32).read_unaligned();
    if word & 0x8000_0000 == 0 {
        return false;
    }
    let msg_type = word & 0x7fff_ffff;
    if !(1..=0x4e1f).contains(&msg_type) {
        return false;
    }
    let hdr_len = ((ptr + 4) as *const u32).read_unaligned() as usize;
    if hdr_len == 0 || hdr_len > 0x400 {
        return false;
    }
    hdr_len <= len - 8 && hdr_len + 8 <= len
}

/// 取得（必要时探测）接收报文对象里 `(缓冲指针, 长度)` 的字段偏移。
///
/// # Safety
/// `pkt` 必须指向 Steam 传入的报文对象。
unsafe fn recv_layout(pkt: usize) -> Option<usize> {
    let cached = RECV_LAYOUT.load(Ordering::Acquire);
    if cached != usize::MAX {
        return Some(cached);
    }
    // 常见构建的报文对象是 buf=+0x10 / len=+0x18，故优先探测 0x10；
    // 其余候选用于兼容布局不同的构建。
    for off in [0x10usize, 0x8, 0x18, 0x20, 0x28] {
        if valid_packet_fields(pkt, off) {
            RECV_LAYOUT.store(off, Ordering::Release);
            log::info(&format!(
                "RecvPkt 报文对象布局探测成功: buf=+{off:#x}, len=+{:#x}",
                off + 8
            ));
            return Some(off);
        }
    }
    None
}

// ------------------------------------------------------------ 钩子回调

unsafe extern "system" fn bbuild_hook(ctx: usize, dl: u8, buf: usize, len: u32) -> u8 {
    let orig = ORIG_BBUILD.load(Ordering::Acquire);
    if orig == 0 {
        return 0;
    }
    let f: BBuildFn = std::mem::transmute(orig);
    if dl == 2 && config::protection() {
        if let Some((p, n)) = rewrite_outbound_packet(buf, len) {
            return f(ctx, dl, p, n);
        }
    }
    f(ctx, dl, buf, len)
}

unsafe extern "system" fn udpq_hook(ctx: usize, buf: usize, len: u32, flag: u8) -> u8 {
    let orig = ORIG_UDPQ.load(Ordering::Acquire);
    if orig == 0 {
        return 0;
    }
    let f: UdpFn = std::mem::transmute(orig);
    if config::protection() {
        if let Some((p, n)) = rewrite_outbound_packet(buf, len) {
            return f(ctx, p, n, flag);
        }
    }
    f(ctx, buf, len, flag)
}

unsafe extern "system" fn recv_hook(rcx: usize, rdx: usize) -> u8 {
    let orig = ORIG_RECV.load(Ordering::Acquire);
    if orig == 0 {
        return 0;
    }
    let f: RecvFn = std::mem::transmute(orig);
    if rdx != 0 && (config::protection() || config::silent()) {
        if let Some(off) = recv_layout(rdx) {
            let ptr = ((rdx + off) as *const u64).read_unaligned() as usize;
            let len = ((rdx + off + 8) as *const u32).read_unaligned();
            if let Some((p, n)) = rewrite_inbound_packet(ptr, len) {
                ((rdx + off) as *mut u64).write_unaligned(p as u64);
                ((rdx + off + 8) as *mut u32).write_unaligned(n);
            }
        }
    }
    f(rcx, rdx)
}

/// 本组三个钩子的函数地址：`(bbuild, udpq, recv)`。
pub fn hook_addrs() -> (usize, usize, usize) {
    (
        bbuild_hook as *const () as usize,
        udpq_hook as *const () as usize,
        recv_hook as *const () as usize,
    )
}

/// 安装 netpacket 组钩子；每个钩子独立安装，单个失败不影响其它。返回 `(bbuild, udpq, recv)` 入口。
pub fn install(module: &Module) -> (Option<u64>, Option<u64>, Option<u64>) {
    let mut out = (None, None, None);

    match module.locate_fn(BBUILD_PATTERNS) {
        Some(addr) => {
            match unsafe { detour::install(addr as usize, bbuild_hook as *const () as usize) } {
                Ok(d) => {
                    ORIG_BBUILD.store(d.trampoline, Ordering::Release);
                    crate::hooks::set_bbuild_target(addr);
                    out.0 = Some(addr);
                    log::info(&format!(
                        "netpacket: BBuildAndAsyncSendFrame 钩子已安装 @ {addr:#x}"
                    ));
                }
                Err(e) => log::info(&format!(
                    "netpacket: BBuildAndAsyncSendFrame 挂钩失败 @ {addr:#x}: {e}"
                )),
            }
        }
        None => log::info("netpacket: 未找到 BBuildAndAsyncSendFrame 特征码"),
    }

    match module.locate_fn(UDPQ_PATTERNS) {
        Some(addr) => {
            match unsafe { detour::install(addr as usize, udpq_hook as *const () as usize) } {
                Ok(d) => {
                    ORIG_UDPQ.store(d.trampoline, Ordering::Release);
                    crate::hooks::set_udpq_target(addr);
                    out.1 = Some(addr);
                    log::info(&format!(
                        "netpacket: UdpQueueEncrypt 钩子已安装 @ {addr:#x}"
                    ));
                }
                Err(e) => log::info(&format!(
                    "netpacket: UdpQueueEncrypt 挂钩失败 @ {addr:#x}: {e}"
                )),
            }
        }
        None => log::info("netpacket: 未找到 UdpQueueEncrypt 特征码"),
    }

    match module.locate_fn(RECV_PATTERNS) {
        Some(addr) => {
            match unsafe { detour::install(addr as usize, recv_hook as *const () as usize) } {
                Ok(d) => {
                    ORIG_RECV.store(d.trampoline, Ordering::Release);
                    crate::hooks::set_recv_target(addr);
                    out.2 = Some(addr);
                    log::info(&format!("netpacket: RecvPkt 钩子已安装 @ {addr:#x}"));
                }
                Err(e) => log::info(&format!("netpacket: RecvPkt 挂钩失败 @ {addr:#x}: {e}")),
            }
        }
        None => log::info("netpacket: 未找到 RecvPkt 特征码"),
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enc_varint(v: u64) -> Vec<u8> {
        let mut o = Vec::new();
        write_varint(&mut o, v);
        o
    }

    /// 构造一条 GamePlayed：field2(fixed64)=appid | field12(owner_id)=v | field7 string
    fn game_played(appid: u64, owner: u64) -> Vec<u8> {
        let mut e = Vec::new();
        e.push((2 << 3) | 1); // field 2, fixed64
        e.extend_from_slice(&appid.to_le_bytes());
        e.push((7 << 3) | 2); // field 7, string
        e.extend_from_slice(&enc_varint(4));
        e.extend_from_slice(b"test");
        e.push(12 << 3); // field 12, varint owner_id
        e.extend_from_slice(&enc_varint(owner));
        e
    }

    fn games_played_msg(entries: &[Vec<u8>]) -> Vec<u8> {
        let mut m = Vec::new();
        for e in entries {
            m.push((1 << 3) | 2); // games_played
            m.extend_from_slice(&enc_varint(e.len() as u64));
            m.extend_from_slice(e);
        }
        // 外层 field2 client_os_type=1
        m.push(2 << 3);
        m.push(1);
        m
    }

    fn parse_entry_owner(e: &[u8]) -> Option<u64> {
        let mut pos = 0usize;
        while pos < e.len() {
            let k = read_varint(e, &mut pos)?;
            let f = k >> 3;
            let w = k & 7;
            if f == 12 && w == 0 {
                return read_varint(e, &mut pos);
            }
            skip_body(e, &mut pos, w)?;
        }
        None
    }

    /// 构造一个带 proto header 的 netpacket：`hdr` 原样放入、`body` 作为负载。
    fn pkt(msg: u32, hdr: &[u8], body: &[u8]) -> Vec<u8> {
        let mut p = Vec::new();
        p.extend_from_slice(&(msg | 0x8000_0000).to_le_bytes());
        p.extend_from_slice(&(hdr.len() as u32).to_le_bytes());
        p.extend_from_slice(hdr);
        p.extend_from_slice(body);
        p
    }

    /// 构造 proto header，其中 field 12 = target_job_name。
    fn proto_hdr_with_job(name: &[u8]) -> Vec<u8> {
        let mut h = Vec::new();
        h.push((1 << 3) | 1); // field 1 steamid fixed64
        h.extend_from_slice(&0x1234_5678u64.to_le_bytes());
        h.push((12 << 3) | 2); // field 12 target_job_name
        h.extend_from_slice(&enc_varint(name.len() as u64));
        h.extend_from_slice(name);
        h
    }

    fn notify_running_apps_msg(group: u64, apps: &[(u32, &[u64])]) -> Vec<u8> {
        let mut m = Vec::new();
        m.push(1 << 3); // family_groupid
        m.extend_from_slice(&enc_varint(group));
        for (appid, members) in apps {
            let mut r = Vec::new();
            r.push(1 << 3);
            r.extend_from_slice(&enc_varint(*appid as u64));
            for mbr in *members {
                let mut pm = Vec::new();
                pm.push((1 << 3) | 1);
                pm.extend_from_slice(&mbr.to_le_bytes());
                pm.push((2 << 3) | 1);
                pm.extend_from_slice(&mbr.to_le_bytes());
                r.push((3 << 3) | 2);
                r.extend_from_slice(&enc_varint(pm.len() as u64));
                r.extend_from_slice(&pm);
            }
            m.push((2 << 3) | 2);
            m.extend_from_slice(&enc_varint(r.len() as u64));
            m.extend_from_slice(&r);
        }
        m
    }

    fn parse_top_fields(msg: &[u8]) -> Vec<(u64, u64, &[u8])> {
        let mut out = Vec::new();
        let mut pos = 0usize;
        while pos < msg.len() {
            let key = read_varint(msg, &mut pos).unwrap();
            let f = key >> 3;
            let w = key & 7;
            let start = pos;
            skip_body(msg, &mut pos, w).unwrap();
            out.push((f, w, &msg[start..pos]));
        }
        out
    }

    #[test]
    fn owner_id_borrowed_rewritten_to_one() {
        let msg = games_played_msg(&[game_played(5589670, 76561198000000002)]);
        let out = rewrite_games_played(&msg).expect("borrowed entry should be rewritten");
        // 外层结构不变：field1 len + entry + field2
        let mut pos = 0;
        let key = read_varint(&out, &mut pos).unwrap();
        assert_eq!(key, (1 << 3) | 2);
        let l = read_varint(&out, &mut pos).unwrap() as usize;
        let entry = &out[pos..pos + l];
        assert_eq!(parse_entry_owner(entry), Some(1));
        // 其它字段保留
        assert!(entry.windows(4).any(|w| w == b"test"));
    }

    #[test]
    fn owner_id_zero_or_one_untouched() {
        assert!(rewrite_games_played(&games_played_msg(&[game_played(70, 0)])).is_none());
        assert!(rewrite_games_played(&games_played_msg(&[game_played(70, 1)])).is_none());
    }

    #[test]
    fn mixed_entries_only_borrowed_changes() {
        let msg = games_played_msg(&[game_played(70, 0), game_played(5589670, 999)]);
        let out = rewrite_games_played(&msg).expect("has borrowed entry");
        let mut pos = 0;
        let mut owners = Vec::new();
        while pos < out.len() {
            let k = read_varint(&out, &mut pos).unwrap();
            let f = k >> 3;
            let w = k & 7;
            if f == 1 && w == 2 {
                let l = read_varint(&out, &mut pos).unwrap() as usize;
                owners.push(parse_entry_owner(&out[pos..pos + l]));
                pos += l;
            } else {
                skip_body(&out, &mut pos, w).unwrap();
            }
        }
        assert_eq!(owners, vec![Some(0), Some(1)]);
    }

    #[test]
    fn garbage_body_not_rewritten() {
        assert!(rewrite_games_played(&[0xff, 0xff, 0xff]).is_none());
        assert!(rewrite_games_played(&[]).is_none());
    }

    /// 整包路径：带 proto header 的 0x2E6 / 0x1522 报文会被改写并写入环形缓冲。
    #[test]
    fn full_packet_rewrite_path() {
        let body = games_played_msg(&[game_played(5589670, 76561198000000002)]);
        let orig = pkt(MSG_GAMES_PLAYED, &[0x08, 0x01, 0x10, 0x02], &body);
        let (ptr, len) =
            unsafe { rewrite_outbound_packet(orig.as_ptr() as usize, orig.len() as u32) }
                .expect("0x2E6 should be rewritten");
        let out = unsafe { std::slice::from_raw_parts(ptr as *const u8, len as usize) };
        assert_eq!(&out[..8], &orig[..8]);
        assert_eq!(&out[8..12], &[0x08, 0x01, 0x10, 0x02]);
        assert!(
            out.len() > 12 && out.len() < orig.len(),
            "owner_id 从大 varint 缩成 1 字节"
        );
        let new_body = &out[12..];
        // 重新解析确认 owner_id 已改为 1
        let mut pos = 0;
        let k = read_varint(new_body, &mut pos).unwrap();
        assert_eq!(k, (1 << 3) | 2);
        let l = read_varint(new_body, &mut pos).unwrap() as usize;
        assert_eq!(parse_entry_owner(&new_body[pos..pos + l]), Some(1));

        // 相同负载换成 0x1522 同样命中
        let pkt2 = pkt(MSG_GAMES_PLAYED_BLOB, &[0x08, 0x01, 0x10, 0x02], &body);
        assert!(
            unsafe { rewrite_outbound_packet(pkt2.as_ptr() as usize, pkt2.len() as u32) }.is_some()
        );
        // 其它消息类型不动
        let pkt3 = pkt(0x2E5, &[0x08, 0x01, 0x10, 0x02], &body);
        assert!(
            unsafe { rewrite_outbound_packet(pkt3.as_ptr() as usize, pkt3.len() as u32) }.is_none()
        );
        // 非法长度/空指针安全拒绝
        assert!(unsafe { rewrite_outbound_packet(0, 100) }.is_none());
        assert!(unsafe { rewrite_outbound_packet(orig.as_ptr() as usize, 4) }.is_none());
    }

    // ---------- 接收方向 ----------

    #[test]
    fn proto_header_target_job_name_extracted() {
        let h = proto_hdr_with_job(b"FamilyGroups.NotifyRunningApps#1");
        assert_eq!(
            proto_hdr_target_job_name(&h),
            Some(&b"FamilyGroups.NotifyRunningApps#1"[..])
        );
        // 无 field 12 → None
        assert_eq!(proto_hdr_target_job_name(&[0x08, 0x01]), None);
        // 截断的 field 12 → None
        assert_eq!(proto_hdr_target_job_name(&[0x62, 0x10, b'a']), None);
    }

    #[test]
    fn notify_running_apps_strips_running_apps() {
        let msg = notify_running_apps_msg(123456, &[(5589670, &[111, 222]), (70, &[])]);
        assert_eq!(
            parse_top_fields(&msg).iter().filter(|f| f.0 == 2).count(),
            2
        );
        let out = strip_field(&msg, FIELD_RUNNING_APPS).expect("should remove field 2");
        let fields = parse_top_fields(&out);
        assert!(fields.iter().all(|f| f.0 != 2), "field 2 must be gone");
        assert_eq!(fields.len(), 1);
        assert_eq!(fields[0].0, 1);
        assert_eq!(read_varint(fields[0].2, &mut 0), Some(123456));
        // 没有 field 2 时返回 None
        assert!(strip_field(&enc_varint((8 << 3) | 123456), FIELD_RUNNING_APPS).is_none());
    }

    #[test]
    fn inbound_lock_status_and_stop_playing_become_empty_payload() {
        for msg in [
            MSG_SHARED_LIBRARY_LOCK_STATUS,
            MSG_SHARED_LIBRARY_STOP_PLAYING,
        ] {
            let hdr = proto_hdr_with_job(b"whatever");
            let orig = pkt(msg, &hdr, &[0x0a, 0x04, 1, 2, 3, 4]);
            let (ptr, len) =
                unsafe { rewrite_inbound_packet(orig.as_ptr() as usize, orig.len() as u32) }
                    .expect("should blank payload");
            let out = unsafe { std::slice::from_raw_parts(ptr as *const u8, len as usize) };
            let expect_len = 8 + hdr.len();
            assert_eq!(out.len(), expect_len);
            assert_eq!(&out[..4], &orig[..4]);
            assert_eq!(&out[4..8], &(hdr.len() as u32).to_le_bytes());
            assert_eq!(&out[8..], &hdr[..]);
        }
    }

    #[test]
    fn inbound_notify_running_apps_rewritten_only_when_job_matches() {
        let body = notify_running_apps_msg(777, &[(5589670, &[111])]);
        let hdr = proto_hdr_with_job(b"FamilyGroups.NotifyRunningApps#1");
        let orig = pkt(MSG_SERVICE_METHOD_SEND_TO_CLIENT, &hdr, &body);
        let (ptr, len) =
            unsafe { rewrite_inbound_packet(orig.as_ptr() as usize, orig.len() as u32) }
                .expect("NotifyRunningApps should be rewritten");
        let out = unsafe { std::slice::from_raw_parts(ptr as *const u8, len as usize) };
        let body_off = 8 + hdr.len();
        assert_eq!(&out[..body_off], &orig[..body_off]);
        let fields = parse_top_fields(&out[body_off..]);
        assert_eq!(fields.len(), 1);
        assert_eq!(fields[0].0, 1);

        // 三种包装消息类型都命中
        for msg in [MSG_SERVICE_METHOD, MSG_SERVICE_METHOD_RESPONSE] {
            let p = pkt(msg, &hdr, &body);
            assert!(
                unsafe { rewrite_inbound_packet(p.as_ptr() as usize, p.len() as u32) }.is_some()
            );
        }

        // job 名不匹配 → 不动
        let hdr2 = proto_hdr_with_job(b"FamilyGroups.NotifyGroupChanged#1");
        let p2 = pkt(MSG_SERVICE_METHOD_SEND_TO_CLIENT, &hdr2, &body);
        assert!(unsafe { rewrite_inbound_packet(p2.as_ptr() as usize, p2.len() as u32) }.is_none());

        // 空负载 → 不动（无需替换）
        let p3 = pkt(MSG_SERVICE_METHOD_SEND_TO_CLIENT, &hdr, &[]);
        assert!(unsafe { rewrite_inbound_packet(p3.as_ptr() as usize, p3.len() as u32) }.is_none());

        // 其它消息类型不动
        let p4 = pkt(0x2E6, &hdr, &body);
        assert!(unsafe { rewrite_inbound_packet(p4.as_ptr() as usize, p4.len() as u32) }.is_none());
    }

    #[test]
    fn inbound_ring_slots_rotate_and_stay_valid() {
        let hdr = proto_hdr_with_job(b"x");
        let p = pkt(MSG_SHARED_LIBRARY_LOCK_STATUS, &hdr, &[1, 2, 3]);
        let mut ptrs = Vec::new();
        for _ in 0..(RING_SLOTS + 2) {
            let (ptr, len) =
                unsafe { rewrite_inbound_packet(p.as_ptr() as usize, p.len() as u32) }.unwrap();
            let out = unsafe { std::slice::from_raw_parts(ptr as *const u8, len as usize) };
            assert_eq!(out.len(), 8 + hdr.len());
            ptrs.push(ptr);
        }
        // 前 8 个槽互不相同（8 槽环），第 9 个回到第 1 个槽
        let uniq: std::collections::HashSet<_> = ptrs[..RING_SLOTS].iter().collect();
        assert_eq!(uniq.len(), RING_SLOTS);
        assert_eq!(ptrs[RING_SLOTS], ptrs[0]);
    }
}
