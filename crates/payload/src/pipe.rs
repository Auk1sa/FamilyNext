//! 控制面：命名管道 `\\.\pipe\FamilyNextUnlocker`。
//!
//! 协议（文本行，详细说明见仓库 `docs/PROTOCOL.md`）：
//! * 请求一行，命令与参数以**单个空格**分隔；尾部 `\r` `\n` 空格会被剥掉；
//! * 命令大小写敏感；
//! * `PING` → `PING`
//! * `GET_STATUS` → `OK protection=<0|1> silent=<0|1> custom_name=<0|1>`
//! * `GET_HOOKS` → `OK version=<x.y.z> check=<0|1|2> family=<0|1|2> spawn=<0|1|2>`
//!   `bbuild=<0|1|2> udpq=<0|1|2> recv=<0|1|2> transport=<0|1|2>`
//!   （状态含义：`1`=本 DLL 钩子生效，`2`=入口被其它模块的跳转占用，`0`=未挂钩）
//! * `SET_PROTECTION|SET_SILENT|SET_CUSTOM_NAME <bool>` → 写注册表并回状态行
//! * 参数不是布尔 → `ERR invalid-argument`；未知命令 → `ERR unknown-command`
//! * 布尔：`1`/`true`/`on` 为真，`0`/`false`/`off` 为假。

use std::thread::JoinHandle;
use std::time::Duration;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, ERROR_PIPE_CONNECTED, HANDLE};
use windows::Win32::Storage::FileSystem::{
    FlushFileBuffers, ReadFile, WriteFile, PIPE_ACCESS_DUPLEX,
};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PeekNamedPipe, PIPE_READMODE_BYTE,
    PIPE_TYPE_BYTE, PIPE_WAIT,
};

use crate::config;

pub const PIPE_NAME: &str = r"\\.\pipe\FamilyNextUnlocker";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Ping,
    GetStatus,
    GetHooks,
    SetProtection(bool),
    SetSilent(bool),
    SetCustomName(bool),
    Unknown,
    InvalidArgument,
}

/// 解析布尔参数：`1/true/on` 真，`0/false/off` 假。
pub fn parse_bool(s: &str) -> Option<bool> {
    match s {
        "1" | "true" | "on" => Some(true),
        "0" | "false" | "off" => Some(false),
        _ => None,
    }
}

/// 纯函数：行 → 命令（可单元测试，不触碰注册表）。
pub fn parse_command(raw: &str) -> Command {
    let line = raw.trim_end_matches(['\r', '\n', ' ']);
    let (name, arg) = match line.find(' ') {
        Some(i) => (&line[..i], Some(line[i + 1..].trim_matches(' '))),
        None => (line, None),
    };
    match name {
        "PING" => Command::Ping,
        "GET_STATUS" => Command::GetStatus,
        "GET_HOOKS" => Command::GetHooks,
        "SET_PROTECTION" | "SET_SILENT" | "SET_CUSTOM_NAME" => {
            let Some(v) = arg.and_then(parse_bool) else {
                return Command::InvalidArgument;
            };
            match name {
                "SET_PROTECTION" => Command::SetProtection(v),
                "SET_SILENT" => Command::SetSilent(v),
                _ => Command::SetCustomName(v),
            }
        }
        _ => Command::Unknown,
    }
}

/// 纯函数：生成状态行。
pub fn format_status(protection: bool, silent: bool, custom_name: bool) -> String {
    format!(
        "OK protection={} silent={} custom_name={}",
        u8::from(protection),
        u8::from(silent),
        u8::from(custom_name)
    )
}

fn status_line() -> String {
    format_status(
        config::protection(),
        config::silent(),
        config::custom_name(),
    )
}

/// 纯函数（除 SET_* 的注册表写入外）：命令 → 响应文本。
pub fn execute(cmd: Command) -> String {
    match cmd {
        Command::Ping => "PING".to_string(),
        Command::GetStatus => status_line(),
        Command::GetHooks => crate::hooks::reply_line(),
        Command::SetProtection(v) => {
            config::set_protection(v);
            status_line()
        }
        Command::SetSilent(v) => {
            config::set_silent(v);
            status_line()
        }
        Command::SetCustomName(v) => {
            config::set_custom_name(v);
            status_line()
        }
        Command::Unknown => "ERR unknown-command".to_string(),
        Command::InvalidArgument => "ERR invalid-argument".to_string(),
    }
}

pub fn handle_line(line: &str) -> String {
    execute(parse_command(line))
}

// ------------------------------------------------------------ 服务端线程

/// 启动管道服务线程（单实例、串行服务，失败 500ms 后重建管道）。
pub fn spawn_server() -> std::io::Result<JoinHandle<()>> {
    std::thread::Builder::new()
        .name("fn-pipe".into())
        .spawn(|| {
            if std::panic::catch_unwind(server_loop).is_err() {
                crate::log::info("命名管道线程捕获到 panic，已隔离");
            }
        })
}

fn server_loop() {
    let name = to_wide(PIPE_NAME);
    loop {
        let h = unsafe {
            CreateNamedPipeW(
                PCWSTR(name.as_ptr()),
                PIPE_ACCESS_DUPLEX,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                1,
                4096,
                4096,
                0,
                None,
            )
        };
        if h.is_invalid() {
            std::thread::sleep(Duration::from_millis(500));
            continue;
        }
        unsafe {
            let connected = match ConnectNamedPipe(h, None) {
                Ok(()) => true,
                Err(e) => (e.code().0 as u32 & 0xFFFF) == ERROR_PIPE_CONNECTED.0,
            };
            if connected {
                serve_client(h);
            }
            let _ = DisconnectNamedPipe(h);
            let _ = CloseHandle(h);
        }
    }
}

/// 从管道读出**一条**命令：先阻塞读第一块数据，再在 2ms 内把已到达的剩余数据并进来；
/// 收到 `\n` 或客户端已关闭即结束。客户端（管理器）写请求时不带换行，因此不能依赖 `\n`。
unsafe fn read_line(h: HANDLE) -> Vec<u8> {
    let mut buf: Vec<u8> = Vec::with_capacity(128);
    let mut tmp = [0u8; 256];
    loop {
        let mut got = 0u32;
        let r = ReadFile(h, Some(&mut tmp), Some(&mut got), None);
        if r.is_err() || got == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..got as usize]);
        if buf.contains(&b'\n') || buf.len() >= 1024 {
            break;
        }
        // 看管道里是否还有未读数据；没有则短等一次再确认
        let mut avail = 0u32;
        if PeekNamedPipe(h, None, 0, None, Some(&mut avail), None).is_err() {
            break;
        }
        if avail == 0 {
            std::thread::sleep(Duration::from_millis(2));
            avail = 0;
            if PeekNamedPipe(h, None, 0, None, Some(&mut avail), None).is_err() || avail == 0 {
                break;
            }
        }
    }
    buf
}

unsafe fn serve_client(h: HANDLE) {
    let raw = read_line(h);
    if raw.is_empty() {
        return;
    }
    let line = String::from_utf8_lossy(&raw);
    let resp = handle_line(&line);
    let mut out = resp.into_bytes();
    out.extend_from_slice(b"\r\n");
    let mut wrote = 0u32;
    let _ = WriteFile(h, Some(&out), Some(&mut wrote), None);
    let _ = FlushFileBuffers(h);
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_all_commands() {
        assert_eq!(parse_command("PING"), Command::Ping);
        assert_eq!(parse_command("PING\r\n"), Command::Ping);
        assert_eq!(parse_command("GET_STATUS 1"), Command::GetStatus);
        assert_eq!(parse_command("GET_STATUS"), Command::GetStatus);
        assert_eq!(parse_command("GET_HOOKS"), Command::GetHooks);
        assert_eq!(parse_command("GET_HOOKS 1"), Command::GetHooks);
        assert_eq!(
            parse_command("SET_PROTECTION 1"),
            Command::SetProtection(true)
        );
        assert_eq!(
            parse_command("SET_PROTECTION 0\r\n"),
            Command::SetProtection(false)
        );
        assert_eq!(parse_command("SET_SILENT true"), Command::SetSilent(true));
        assert_eq!(parse_command("SET_SILENT off"), Command::SetSilent(false));
        assert_eq!(
            parse_command("SET_CUSTOM_NAME on "),
            Command::SetCustomName(true)
        );
        assert_eq!(
            parse_command("SET_CUSTOM_NAME false"),
            Command::SetCustomName(false)
        );
    }

    #[test]
    fn unknown_and_invalid() {
        assert_eq!(parse_command("HELLO"), Command::Unknown);
        assert_eq!(parse_command("get_status"), Command::Unknown);
        assert_eq!(parse_command("SET_PROTECTION"), Command::InvalidArgument);
        assert_eq!(
            parse_command("SET_PROTECTION maybe"),
            Command::InvalidArgument
        );
        assert_eq!(parse_command("SET_SILENT 2"), Command::InvalidArgument);
    }

    #[test]
    fn status_and_errors() {
        assert_eq!(
            format_status(true, false, true),
            "OK protection=1 silent=0 custom_name=1"
        );
        assert_eq!(
            format_status(false, true, false),
            "OK protection=0 silent=1 custom_name=0"
        );
        assert_eq!(execute(Command::Ping), "PING");
        let hooks = execute(Command::GetHooks);
        assert!(hooks.starts_with("OK version="), "{hooks}");
        assert!(hooks.contains(" check=0 family=0 spawn=0 "), "{hooks}");
        assert!(hooks.ends_with(" transport=0"), "{hooks}");
        assert_eq!(execute(Command::Unknown), "ERR unknown-command");
        assert_eq!(execute(Command::InvalidArgument), "ERR invalid-argument");
    }

    #[test]
    fn dispatch_without_side_effects() {
        assert_eq!(
            handle_line("GET_STATUS 1"),
            format_status(true, false, true)
        );
        assert_eq!(handle_line("BOGUS 1"), "ERR unknown-command");
    }
}
