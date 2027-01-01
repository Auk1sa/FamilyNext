# Changelog

本项目遵循 [语义化版本](https://semver.org/lang/zh-CN/)。

## [2.0.0] - 2027-01-01

首个独立仓库版本：Cargo workspace 双 crate、纯 Rust 实现、全新文档与 CI。

### Added

- **解锁内核（`FamilyNext.dll`）**
  - 授权层：`CheckAppOwnership` 结构体原地改写、`BIsSubscribedFromFamilySharing` 短路钩子
  - 报文层：出站 `0x2E6` / `0x1522` 改写 `GamePlayed.owner_id`；入站 `0x24BD` / `0x24BE` 清空负载、`ServiceMethod*` 中剥掉 `NotifyRunningApps.running_apps`
  - 杂项层：`SpawnProcess` 拦截 `gameoverlayui.exe` / `steamerrorreporter`（汇编尾跳跳板 + 延迟冲突检测）
  - 传输层：按模式改写两处 `SETL`（同函数配对定位）
  - 自研 5 字节 `E9` + relay + trampoline 内联 Hook 引擎，支持与 Detours 风格钩子双向串链
  - 控制管道 `\\.\pipe\FamilyNextUnlocker`：`PING` / `GET_STATUS` / `GET_HOOKS` / `SET_*`
  - 配置注册表 `HKCU\Software\FamilyNextUnlocker`，原子布尔缓存
  - 环境变量：`FAMILYNEXT_TRANSPORT`、`FAMILYNEXT_FORCE_UDP`、`FAMILYNEXT_DISABLE`、`FAMILYNEXT_LOG`、`FAMILYNEXT_LOG_DIR`
- **加载器（`FamilyNext.exe`）**
  - 进程监视 + 抢先注入（`steamclient64.dll` 出现即注入）、迟到注入检测与自动重启选项
  - 注入后通过 `GET_HOOKS` 校验钩子实时状态（含 `check=2` 兼容判定与未就绪重试）
  - cpui 暗色界面、Win32 托盘、一键重启 Steam、`steam.cfg` 禁止更新、开机自启
  - 回退 DLL 命名（`FamilyNext.<16位hex>.dll`）与启动清理
  - 配置 `%LOCALAPPDATA%\FamilyNext\config.ini`（新增 `Language=auto|zh|en`）
  - 中英双语界面与日志：启动时跟随系统 UI 语言自动切换（`FAMILYNEXT_LANG=zh|en` 可覆盖）
- **工程**
  - Cargo workspace：`crates/payload` + `crates/loader`，统一 2.0.0 版本与 release profile
  - 32 + 11 项单元测试（含真实 `steamclient64.dll` 特征码回归）
  - `build.bat`、`scripts/verify.ps1`、GitHub Actions（fmt / clippy / test / 校验 / Release）
  - 文档：README（功能与原理）提供 6 种语言版本（简体中文 / English / 繁體中文 / 日本語 / 한국어 / Русский）、`docs/PROTOCOL.md`、`docs/ARCHITECTURE.md`
  - 许可证：整个项目（含 `FamilyNext.dll` 载荷源码）以 **MIT** 完全开源
  - Release 同时提供独立 `FamilyNext.dll` 与 `FamilyNext.exe`
