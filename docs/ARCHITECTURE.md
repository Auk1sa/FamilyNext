# FamilyNext 架构与模块说明

本文档从源码角度说明两个 crate 的模块划分、关键不变量与数据流；面向想阅读 / 修改代码的开发者。原理概述见根目录 [README](../README.md)，协议细节见 [PROTOCOL.md](PROTOCOL.md)。

---

## 1. Workspace 布局

```text
Cargo.toml                 # workspace：members = crates/payload + crates/loader，统一 release profile
crates/payload/            # familynext-payload → FamilyNext.dll（cdylib）
crates/loader/             # familynext → FamilyNext.exe（bin）
```

- 版本号、作者、edition、repository 在 `[workspace.package]` 统一声明，两个 crate 用 `.version.workspace = true` 继承。
- `[profile.release]`：`opt-level = 3`、`lto = true`、`codegen-units = 1`、`strip = "symbols"`、`panic = "unwind"`。
  - `panic = "unwind"` 是载荷的硬需求：`fn-init` / `fn-pipe` 线程入口用 `catch_unwind` 包裹，后台线程 panic 只终止该线程，不会 abort 宿主 Steam。
- 载荷与加载器之间**唯一的编译期耦合**：`crates/loader/src/main.rs` 的 `include_bytes!(env!("FAMILYNEXT_PAYLOAD_DLL"))`，路径由 `crates/loader/build.rs` 解析（见 §4）。

---

## 2. 载荷 `crates/payload`

### 2.1 初始化流程（`lib.rs`）

```text
DllMain(DLL_PROCESS_ATTACH)
 ├─ DisableThreadLibraryCalls
 └─ spawn("fn-init")  ──▶ catch_unwind(init)
                            ├─ INIT_ONCE 防重入
                            ├─ config::load()              读注册表 → AtomicBool
                            ├─ Module::find("steamclient64.dll")
                            │    ├─ hooks::install_all(&module)
                            │    │    ├─ misc:      spawn::snapshot（延迟 2.5s 后安装）
                            │    │    ├─ netpacket: bbuild / udpq / recv
                            │    │    └─ package:   check / family
                            │    └─ transport::resolve_mode() + apply_transport_patch()
                            └─ pipe::spawn_server()         ← 最后启动
```

不变量：**管道存在 ⇒ 同步钩子安装已结束**。加载器因此可以在管道出现后立即 `GET_HOOKS`（仍带重试兜底）。

### 2.2 模块职责

| 文件 | 职责 | 关键点 |
|---|---|---|
| `lib.rs` | `DllMain`、`init`、版本 / 作者常量 | 不在加载器锁内做重活；`catch_unwind` 隔离 |
| `config.rs` | 注册表三开关读写 + 原子缓存 | 读：缺省 / `0` / 非 `0`；写：先内存后注册表 |
| `pipe.rs` | 命名管道服务端与命令分发 | 纯函数 `parse_command` / `execute` 可单测；每连接串行服务 |
| `module.rs` | 内存 PE 解析：可执行节、`.pdata`、特征码定位 | `function_start` 用 `RUNTIME_FUNCTION` 二分归一；`locate_setl_pair` 同函数配对 |
| `pattern.rs` | 模式串解析与锚点扫描 | 第一个非通配字节作锚；`limit` 用于唯一性判定 |
| `detour.rs` | 内联 Hook 引擎 | 5 字节 `E9` + relay + 同页 trampoline + NOP 填充；写补丁前挂起其它线程 |
| `transport.rs` | 传输模式解析与 SETL 原地补丁 | 模式优先级见 PROTOCOL；补丁 3 字节原地改写 |
| `log.rs` | 按需文件日志 | `OnceLock<Mutex<Option<File>>>`；UTC 时间戳；I/O 失败静默 |
| `hooks/mod.rs` | 分组装配、目标地址登记、状态探测 | `probe_target` 读入口机器码返回 `0/1/2`；`FAMILYNEXT_DISABLE` |
| `hooks/ownership.rs` | 授权层两个钩子 | 结构体原地改写；`ProtectionEnabled` 门控 |
| `hooks/netpacket.rs` | 报文层四个钩子 | protobuf 线格式、双环形缓冲、接收对象布局探测 |
| `hooks/spawn.rs` | `SpawnProcess` | `global_asm!` 尾跳跳板、`VirtualQuery` 可读校验、延迟安装 |

### 2.3 钩子引擎（`detour.rs`）

`install(target, hook)` 流程：

1. 用 `iced-x86` 解码 `target` 处序言，累计到 `stolen >= 5` 字节（整条指令边界）；拒绝 `Return / Interrupt / Exception` 流控或超过 16 条指令；
2. `alloc_near(target, 0x1000)`：在 `target` ±2GB 内寻找空闲页（`VirtualQuery` 步进扫描），失败则拒绝；
3. 页首 16 字节写 **relay**：`FF 25 00 00 00 00 <hook u64>`；
4. 页内 `+0x10` 起放 **trampoline**：用 `BlockEncoder::encode(64, InstructionBlock, tramp_ip)` 重定位序言指令；`reloc_infos` 非空即拒绝；尾部追加 `FF 25 00 00 00 00 <target + stolen u64>`；
5. 挂起同进程其它线程 → `write_code(target, [E9 rel32, 90...])`（按页 `VirtualProtect` RWX → 写 → 还原 → `FlushInstructionCache`）→ 恢复线程；
6. 返回 `Detour { trampoline }`，调用方存入 `AtomicUsize` 供钩子回调尾调。

**为什么 NOP 填充**：让后挂钩的其它 5 字节引擎把入口 `E9` 当作一条完整指令搬走时，其返回地址（`target + 5` 或 `target + 6`）落在 NOP 上能安全滑到原指令边界，从而形成钩子链。

**状态探测**（`hooks::probe_target`）：

```text
读取 target 首字节
├─ 0xE9  → relay = target + 5 + rel32
│           relay 可读且为 FF 25 00000000 <own_hook> ? 1 : 2
├─ 0xFF 0x25 → 兼容另一种形态（disp=0 的 FF25 桩）→ 1 / 2
└─ 其它 → 0
```

### 2.4 授权层（`hooks/ownership.rs`）

- `CheckAppOwnership` 钩子先调原函数（trampoline），再检查 `ProtectionEnabled` 与候选条件；命中后写 `info` 四个字段并返回 `1`。
- `BIsSubscribedFromFamilySharing` 钩子在第二参数 `b != 0` 时短路返回 `0`，否则尾调原函数。
- 两者通过 `hooks::set_check_target` / `set_family_target` 登记入口地址，供状态探测。

### 2.5 报文层（`hooks/netpacket.rs`）

- **发送**：`bbuild_hook`（仅 `dl == 2` 通道）与 `udpq_hook` 调用 `rewrite_outbound_packet(buf, len)`：检查 msgtype 为 `0x2E6` / `0x1522` → 解析 `CMsgClientGamesPlayed` → `GamePlayed.owner_id > 1` 改为 `1` → 整包写入 `OUT_RING`（8 槽）后调用原函数。
- **接收**：`recv_hook(rcx, pkt)` 先按 `recv_layout(pkt)` 取得 `(buf_ptr, len)` 偏移 → `rewrite_inbound_packet`：
  - `0x24BD` / `0x24BE`：只保留 `[u32 头][u32 proto header 长度][proto header]`，负载为空；
  - `0x92 / 0x93 / 0x98`：解析 proto header 的 `target_job_name`（field 12），包含 `NotifyRunningApps` 时解析负载并剥掉 field 2（repeated `running_apps`）；
  - 改写结果写入 `RECV_RING`（独立 8 槽），回写报文对象的指针与长度。
- 任何解析失败 / 长度越界 / 非法指针 → 返回原包透传，绝不 panic。

### 2.6 杂项层（`hooks/spawn.rs`）

- `fn_spawn_thunk`（`global_asm!`）：保存 4 个寄存器参数 → 调 `fn_spawn_decide` → 恢复寄存器与 rsp → 放行时 `jmp [SPAWN_ORIG_TRAMP]`，拦截时 `xor eax,eax; ret`。
- `install_all` 调用 `spawn::snapshot(module)` 只记录 5 字节入口；`fn-spawn` 线程睡 `SPAWN_DELAY_MS = 2500` 后调用 `install_after_delay`：

```text
入口字节 == 快照 ? detour::install(target, fn_spawn_thunk) : 跳过并记日志
```

---

## 3. 加载器 `crates/loader`

### 3.1 主流程（`main.rs`）

```text
解析 --startup / --set-cfg
 ├─ --set-cfg n：写 / 删 steam.cfg 后退出
 ├─ 创建数据目录 %LOCALAPPDATA%\FamilyNext，写 app.ico
 ├─ config::load(config.ini)（缺失时写默认模板）
 ├─ i18n::init(cfg.language)（FAMILYNEXT_LANG > config.ini Language > 系统 UI 语言）
 ├─ 单实例互斥量 Global\FamilyNext（已存在则提示并退出）
 ├─ steam::ensure_registry_state()  补全 HKCU\Software\FamilyNextUnlocker 默认值
 ├─ cleanup_alt_dlls()              清理历史回退名 DLL
 ├─ release_dll(EMBEDDED_DLL)       写 FamilyNext.dll；被占用则写 FamilyNext.<hash>.dll
 ├─ watcher::spawn_watcher()        后台注入线程
 ├─ LaunchSteamOnStart → launch_steam
 └─ tray::spawn + ui::run_app
```

### 3.2 注入时序（`watcher.rs`）

```text
watcher_loop（每 ProcessPollMs 枚举）
 └─ 新 (pid, create_time) 且进程名匹配 Targets
     └─ 独立线程 handle_pid：
         ├─ 等 RequireModule 出现（ModulePollMs 自旋；Module 用 PEB 直读）
         ├─ payload_present(pid) ? → 已解锁，跳过
         ├─ inject_dll(pid, dll_path)（CreateRemoteThread + LoadLibraryW）
         ├─ 150ms 后 payload_present ? 否则 Failed("注入后未找到模块")
         ├─ late ? → Late / 可选自动重启
         ├─ wait_pipe(ready_pipe, ready_timeout_ms)
         ├─ query_hooks：GET_HOOKS 未就绪每 120ms 重试，最多 2.5s
         └─ hook_verdict：
              ├─ Ready(check, family, spawn)   → 日志 + ensure_protection + HookState::Ready
              ├─ NotReady(check, family)       → HookState::Failed
              └─ Legacy（应答无 check/family）→ 退回「管道就绪即成功」
```

`payload_present(pid)` 同时匹配 `familynext.dll` 与 `familynext.<16位hex>.dll`。

### 3.3 注入与管道（`inject.rs`）

- `inject_dll`：`OpenProcess(PROCESS_CREATE_THREAD | QUERY_INFORMATION | VM_OPERATION | VM_WRITE | VM_READ)` → `VirtualAllocEx` 写入 UTF-16 DLL 路径 → `CreateRemoteThread(LoadLibraryW)` → 等线程结束读退出码（HMODULE 低 32 位）；
- `pipe_call`：`CreateFileW` → `WriteFile` 发送请求（**不带换行**）→ `PeekNamedPipe` 轮询 → `ReadFile` 直到收到 `\n` 或超时；`ERROR_PIPE_BUSY` 时 `WaitNamedPipeW` 重试；
- `pipe_exists`：枚举 `\\.\pipe\` 目录判断，不用 `CreateFile` 开关（避免真实占用一次服务端连接）；
- `wait_pipe`：按 `ready_timeout_ms` 等待管道出现。

### 3.4 其余模块

| 文件 | 职责 |
|---|---|
| `config.rs` | `Config` 结构体、INI 读写、范围夹取、`save_inject_enabled`；`ReadyPipe` 非法值回写 |
| `i18n.rs` | 中英双语：`tr!` / `trf!` 宏与当前语言选择；`init` 按「`FAMILYNEXT_LANG` > `Language` > `GetUserDefaultUILanguage`」决定语言（中文系统中文，其余英文） |
| `steam.rs` | Steam 路径发现（注册表 / 运行中进程 / 常见目录）、`-shutdown` 重启、`steam.cfg` 读写、开机自启（HKCU Run）、`ensure_registry_state` |
| `sys.rs` | 进程快照、PEB 模块枚举、`process_create_time`、路径归一化、管理员判断 |
| `logger.rs` | 内存环形日志（供 UI 拉取）+ 文件追加；`log!` 宏同时刷新 UI |
| `ui.rs` | cpui 即时模式界面：状态条、三个开关卡片、日志面板、「重启 Steam / 打开日志」按钮 |
| `tray.rs` | 原生托盘图标与菜单（显示主界面 / 打开日志 / 退出） |
| `icon.rs` | ICO 解码：窗口图标（`cpui::Bitmap::from_png`）与托盘图标（`LoadImageW`） |
| `app.rs` | 全局 `App` 单例、`HookState` 状态枚举及本地化标签（`tr!` / `trf!`） |

---

## 4. 构建脚本（`crates/loader/build.rs`）

1. **载荷解析** `resolve_payload`：
   - 依次尝试 `FAMILYNEXT_PAYLOAD_DLL` 环境变量 → `crates/loader/payload/FamilyNext.dll` → `target/<profile>/FamilyNext.dll`；
   - 用 mtime 与 `crates/payload/src/**/*.rs`、`crates/payload/Cargo.toml`、根 `Cargo.toml`、`Cargo.lock` 比较，过期同样视为不可用；
   - 都不可用时用 `cargo build --release -p familynext-payload --target-dir target/embed` 编译（独立 target 目录避免与当前构建抢锁）；
   - 输出 `cargo:rustc-env=FAMILYNEXT_PAYLOAD_DLL=<绝对路径>` 并登记 `rerun-if-changed`。
2. **图标 / 资源**：解码 `assets/app.ico.b64`（或复制本地 `assets/app.ico`）到 `OUT_DIR/app.ico`；查找资源编译器（`WINDRES`/windres、`RC`/rc.exe、`ZIG`/zig rc、python `ziglang`）；GNU 目标用 windres 生成 COFF 目标，MSVC 目标用 rc 生成 `.res`；通过 `cargo:rustc-link-arg` 链接。

---

## 5. 扩展指南

- **适配新版 Steam 特征码**：只改 `crates/payload/src/hooks/*` 里的 `*_PATTERNS` / `locate_setl_pair`；运行 `cargo test --release real_steamclient_patterns -- --nocapture` 立即验证唯一命中与定位结果（可设 `FAMILYNEXT_STEAMCLIENT` 指向任意 `steamclient64.dll`）。
- **新增钩子**：在 `hooks/` 下新建模块 → `detour::install` → `hooks::set_*_target` 登记 → 加入 `install_all` 与 `report_fields`；若需回显到 `GET_HOOKS`，同步更新 `docs/PROTOCOL.md`。
- **新增协议命令**：`pipe.rs` 的 `Command` / `parse_command` / `execute` 三处 + 单测；保持既有命令响应格式不变。
- **新增 `config.ini` 键**：`crates/loader/src/config.rs` 的 `Config` 字段、`Default`、`DEFAULT_TEMPLATE`、`load` 匹配分支，并更新 `PROTOCOL.md` 表格。
