<p align="center">
  <img src="docs/logo.svg" alt="Family Next logo" width="140" />
</p>

<h1 align="center">Family Next</h1>

<p align="center"><strong>Steam 家庭库共享解锁工具 · Windows x64 · 纯 Rust 实现</strong></p>

<p align="center">
  <a href="https://github.com/Auk1sa/FamilyNext/releases/latest"><img src="https://img.shields.io/github/v/release/Auk1sa/FamilyNext?style=flat-square" alt="Release" /></a>
  <img src="https://img.shields.io/badge/Platform-Windows%20x64-0078d4?style=flat-square" alt="Platform: Windows x64" />
  <img src="https://img.shields.io/badge/Rust-2021-orange?style=flat-square&logo=rust" alt="Rust 2021" />
  <img src="https://img.shields.io/badge/License-MIT-green?style=flat-square" alt="License: MIT" />
</p>

<p align="center">
  <strong>简体中文</strong> ·
  <a href="README.en.md">English</a> ·
  <a href="README.zh-TW.md">繁體中文</a> ·
  <a href="README.ja.md">日本語</a> ·
  <a href="README.ko.md">한국어</a> ·
  <a href="README.ru.md">Русский</a>
</p>

**让家庭成员可以同时在线玩同一个共享游戏。** 单个 `FamilyNext.exe` 双击即用：自动把解锁内核注入 Steam 进程，从「授权判定、网络报文、传输层」三个层面协同解除家庭共享限制；托盘常驻、状态自检、一键重启 Steam，不需要安装 Python、VC 运行库或任何其他组件。

> **完全开源（MIT）**：加载器（`crates/loader`）与解锁内核（`crates/payload`，即 `FamilyNext.dll` 的全部源码）都在本仓库中，采用同一 MIT 许可证，不依赖任何闭源二进制组件。
>
> 本项目仅供学习与逆向研究，修改 Steam 客户端行为可能违反 Steam 用户协议，请自行评估风险并支持正版。

---

## 目录

- [✨ 功能特性](#-功能特性)
- [🚀 快速开始](#-快速开始)
- [🧠 工作原理](#-工作原理)
  - [总体架构](#1-总体架构)
  - [注入与初始化时序](#2-注入与初始化时序)
  - [授权层：两个 package 钩子](#3-授权层两个-package-钩子)
  - [网络报文层：四个 netpacket 钩子](#4-网络报文层四个-netpacket-钩子)
  - [杂项层：SpawnProcess](#5-杂项层spawnprocess)
  - [传输层：SETL 补丁](#6-传输层setl-补丁)
  - [内联 Hook 引擎](#7-内联-hook-引擎)
  - [控制面与配置](#8-控制面与配置)
  - [加载器设计](#9-加载器设计)
  - [与 OpenSteamTool 内核完美兼容](#10-与-opensteamtool-内核完美兼容)
- [📁 项目结构](#-项目结构)
- [🔨 从源码构建](#-从源码构建)
- [✅ 测试与验证](#-测试与验证)
- [🩺 日志与排错](#-日志与排错)
- [📄 许可证](#-许可证)

---

## ✨ 功能特性

- 👥 **家庭成员同时游玩**：解除家庭共享「同一时间只能一人游玩」的限制，多个账号可同时运行同一个共享库游戏
- 🧠 **三层协同解锁**：授权判定（`CheckAppOwnership` / `BIsSubscribedFromFamilySharing`）+ 网络报文（收发四个 netpacket 钩子）+ 传输层补丁，单靠任意一层都不够，三层一起才稳定
- 🤝 **完美兼容 OpenSteamTool 内核**：自研 5 字节 `E9` 分层 Hook 引擎与 Detours 风格的 [OpenSteamTool](https://github.com/OpenSteam001/OpenSteamTool/releases) 双向串链，可同时启用、无需禁用任意一方；`check=2` 表示其接管入口，本工具逻辑仍在内层生效并叠加工作
- 🩺 **状态诚实可查**：新增只读 `GET_HOOKS` 协议，加载器按**钩子实时状态**判定「已解锁」，而不是只看注入成功；六个钩子逐项上报
- 🚀 **抢在登录前注入**：监视 `steam.exe`，`steamclient64.dll` 一加载立刻注入（实测 9–12 ms）
- 🔔 **迟到注入会提醒**：对已运行较久的 Steam 注入时，状态条明确提示「需重启 Steam」，不再假装成功；可选自动重启
- 🖥️ **原生小界面 + 托盘常驻**：cpui 即时模式暗色 UI、三个开关卡片、实时日志面板、一键重启 Steam
- 🌐 **中英双语界面与日志**：界面与日志文案内置中文 / 英文两套，启动时跟随系统 UI 语言自动切换（中文系统用中文，其余用英文）；可用环境变量 `FAMILYNEXT_LANG=zh|en` 或 `config.ini` 的 `Language=` 手动覆盖
- 🚫 **禁止 Steam 更新**：写入 `steam.cfg`（正确处理只读文件与提权），防止客户端更新导致特征码失效
- 🧩 **单文件自包含**：解锁载荷、图标、版本信息全部内嵌进 `FamilyNext.exe`；同时提供独立 `FamilyNext.dll` 构建产物
- 📖 **完全开源（MIT）**：加载器与解锁内核（`FamilyNext.dll`）全部源码公开，同一许可证、同一仓库，可自由审计、修改与分发
- 🛠️ **工程化**：Cargo workspace、32 + 11 项单元测试、真实 `steamclient64.dll` 特征码回归测试、GitHub Actions（fmt / clippy / test / 校验 / 发布）

---

## 🚀 快速开始

1. 前往 [Releases](https://github.com/Auk1sa/FamilyNext/releases/latest) 下载（二选一或都下）：
   - `FamilyNext.exe`（约 5 MB，单文件自包含，已内嵌 DLL）——放到任意目录双击运行
   - `FamilyNext.dll`（约 0.65 MB，同一份开源载荷的独立构建产物）——供调试或二次开发；单独使用需自行注入到 Steam 进程
2. 保持「**解锁家庭库**」开启，点击「**重启 Steam**」（或先开本工具再启动 Steam）
3. 日志出现下面这行即完成：

```text
已解锁 Steam · PID 12345 · 注入延迟 10 ms · 钩子 check=1 family=1 spawn=0
```

> 需要 **Windows 10 / 11（64 位）**。Steam 以管理员权限运行时，本工具也需要管理员权限。
> 首次运行 SmartScreen 可能提示「已保护你的电脑」，点「更多信息 → 仍要运行」即可（未做代码签名）。

**界面开关**

| 开关 | 作用 |
|---|---|
| 解锁家庭库 | 注入内置载荷的总开关 |
| 随 Steam 启动解锁 | 开机自启（`--startup` 隐藏窗口，只驻留托盘） |
| 禁止 Steam 更新 | 写入 `steam.cfg`，重启 Steam 生效 |

**托盘菜单**：显示主界面 / 打开日志 / 退出。

---

## 🧠 工作原理

### 1. 总体架构

```mermaid
flowchart TB
    subgraph Loader["FamilyNext.exe（加载器 / 管理端）"]
        W["Watcher<br/>监视 steam.exe"] --> I["Injector<br/>CreateRemoteThread + LoadLibraryW"]
        UI["cpui 界面 / 托盘 / 日志"]
        PC["管道客户端<br/>GET_HOOKS / GET_STATUS / SET_*"]
    end

    subgraph Steam["steam.exe（Steam 客户端进程）"]
        SC["steamclient64.dll"]
        subgraph Payload["FamilyNext.dll（解锁内核）"]
            INIT["fn-init 初始化线程<br/>配置 → 特征码 → Hook → 传输补丁 → 管道"]
            PIPE["命名管道服务<br/>\\.\pipe\FamilyNextUnlocker"]
            subgraph Hooks["六处内联 Hook"]
                H1["CheckAppOwnership"]
                H2["BIsSubscribedFromFamilySharing"]
                H3["SpawnProcess"]
                H4["BBuildAndAsyncSendFrame"]
                H5["UdpQueueEncrypt"]
                H6["RecvPkt"]
            end
            TP["SETL 传输补丁"]
        end
    end

    I -->|"注入 LoadLibraryW"| SC
    SC --- Payload
    PC -->|"查询状态 / 开关"| PIPE
    INIT --> Hooks
    INIT --> TP
```

整个项目由两个 crate 组成：

- **`crates/loader`（`familynext` → `FamilyNext.exe`）**：用户交互层。负责发现 Steam、注入 DLL、等待并校验钩子就绪、展示界面与托盘、写 `steam.cfg`、开机自启。
- **`crates/payload`（`familynext-payload` → `FamilyNext.dll`）**：注入到 Steam 进程内的内核。负责特征码定位、内联 Hook、报文改写、传输补丁与命名管道控制面。

### 2. 注入与初始化时序

```mermaid
sequenceDiagram
    participant L as FamilyNext.exe
    participant S as steam.exe
    participant D as FamilyNext.dll

    L->>L: 启动：释放内嵌 DLL 到 %LOCALAPPDATA%\FamilyNext
    loop 每 30ms 枚举进程
        L->>S: 发现新的 steam.exe（PID + 创建时间）
    end
    L->>S: 等待 steamclient64.dll 加载（1ms 自旋，PEB 直读）
    L->>S: OpenProcess → VirtualAllocEx → CreateRemoteThread(LoadLibraryW)
    S->>D: DllMain：禁用线程回调，启动 fn-init 线程
    D->>D: 读注册表配置 → 定位 steamclient64.dll
    D->>D: 特征码扫描 → 装 package / netpacket 钩子 → SETL 传输补丁
    D->>D: 最后启动命名管道服务
    L->>D: 等管道就绪 → GET_HOOKS（未就绪每 120ms 重试，最多 2.5s）
    D-->>L: OK version=2.0.0 check=1 family=1 spawn=0 bbuild=1 udpq=1 recv=1 transport=0
    L-->>L: check 与 family 非 0 → 判定「已解锁 Steam」，GET_STATUS / SET_* 同步开关
```

几个关键点：

- **DllMain 不做重活**：加载器锁内只禁用线程回调并起 `fn-init` 线程，避免死锁；
- **初始化顺序**：配置 → 特征码 → Hook → 传输补丁 → **最后**才启动管道。这样管道一旦可连接，就代表钩子安装已结束；管理器再查询 `GET_HOOKS` 不会读到「装了一半」的状态；
- **`SpawnProcess` 延迟安装**：注入时只做入口 5 字节快照，2.5 秒后再比对入口是否被其它工具改写，没人占用才安装（详见 [杂项层](#5-杂项层spawnprocess)）；
- **管道就绪 ≠ 解锁成功**：加载器只认 `GET_HOOKS` 里 `check` 与 `family` 非 0；`check=2` 表示该入口由其它模块的跳转接管，同样判定成功并写日志备注。

### 3. 授权层：两个 package 钩子

Steam 判断「当前账号能否运行某个 App」时依赖 `steamclient64.dll` 中的授权查询。载荷装上两个内联 Hook：

#### 3.1 `CheckAppOwnership(self, appId, info: *mut AppOwnershipInfo, arg4) -> bool`

1. 先调用原函数，把原始结果存入 `dil`（原函数可能已填好结构体）
2. 若 `info` 非空、`ProtectionEnabled` 为真，检查是否满足解锁条件：

```text
(info[0x35] != 0 || info[0x31] != 0)
    && *(u32 *)(info + 0x14) >= 1
    && info[0x25] == 0
```

3. 命中则**原地改写** `info` 结构体并强制返回 `1`：

| 偏移 | 大小 | 写入值 |
|---|---|---|
| `+0x2B` | `u16` | `0` |
| `+0x31` | `u8` | `0` |
| `+0x24` | `u8` | `1` |
| `+0x04` | `u32` | `4` |

含义：把「家庭共享借阅 / 受限许可」结果改写成「账号已拥有且可用」的状态，Steam 后续读取该结构体时得到的是有效许可。`ProtectionEnabled=0` 时原样返回原函数结果。

#### 3.2 `BIsSubscribedFromFamilySharing(a, b, c, d) -> bool`

```text
if b != 0: return 0        // 短路返回 false，不调用原函数
else:      return 原函数(a, 0, c, d)
```

Steam 用它判断某 App 是否以「家庭共享借用」身份运行。当 `b` 非 0（处于共享借用检查上下文）时直接返回 `false`，后续流程不再把它当作受限的借阅副本；`b == 0` 时行为与原函数一致。

> 两个钩子共同作用：前者让客户端认为许可有效，后者切断「这是借用的」这一分支，缺一不可。

### 4. 网络报文层：四个 netpacket 钩子

即使本地授权判定通过，Steam 后端仍会按「共享库并发」规则下发锁库 / 停止游玩指令：**另一名家庭成员正在运行你的共享游戏时，服务端会通知你「正在被占用」或要求你停止**。载荷在 `steamclient64.dll` 的报文收发路径上做应用层改写。

报文统一格式（Steam 内部 netpacket）：

```text
[ u32 头：最高位=1 表示带 proto header，低 31 位为 msgtype ]
[ u32 proto header 长度 ]
[ proto header（CMsgProtoBufHeader） ]
[ protobuf 负载 ]
```

#### 4.1 发送方向（出站）

钩住两个发送入口：

| 被钩函数 | 回调 | 说明 |
|---|---|---|
| `BBuildAndAsyncSendFrame` | `bbuild_hook` | 只处理第 2 参数 `dl == 2` 的通道 |
| `UdpQueueEncrypt` | `udpq_hook` | UDP 发送路径 |

命中 msgtype 时改写：

| msgtype | 消息 | 处理 |
|---|---|---|
| `0x2E6` (742) | `ClientGamesPlayed` | 解析 `CMsgClientGamesPlayed`（`games_played` 为 field 1，repeated） |
| `0x1522` (5410) | `ClientGamesPlayedWithDataBlob` | 同上（带数据块版本） |

对每条 `GamePlayed`，把 **`owner_id`（field 12）** 从 `> 1` 的 SteamID 改写为 `1`：

- Steam 上报「正在玩某个共享游戏」时，`owner_id` 填的是**出借人 / 所有者 SteamID**，后端据此判定这是「借用」并计算并发；
- 改成 `1`（视为自有）后，后端不再把这局游戏计入家庭共享借用并发；
- 其余字段逐字节保留，解析失败直接透传原包。

#### 4.2 接收方向（入站）

钩住 `RecvPkt`（回调 `recv_hook`），拿到的不是裸缓冲，而是 Steam 的报文对象。按 msgtype 分三类改写：

| msgtype | 消息 | 处理 |
|---|---|---|
| `0x24BD` (9405) | `ClientSharedLibraryLockStatus` | 清空负载（保留 msgtype 与 proto header）→ 客户端不再显示「共享库被占用 / 锁定」 |
| `0x24BE` (9406) | `ClientSharedLibraryStopPlaying` | 清空负载 → 客户端收不到「停止游玩」指令，不会被踢下线 |
| `0x92 / 0x93 / 0x98` | `ServiceMethod` / `Response` / `SendToClient` | 若 proto header 的 `target_job_name`（field 12）含 `NotifyRunningApps`，就把 `CFamilyGroupsClient_NotifyRunningApps_Notification` 的 `running_apps`（field 2，repeated）整段剥掉 |

`NotifyRunningApps` 是家庭组客户端互相上报「正在运行哪些共享游戏」的通知。把 `running_apps` 剥空后，其它家庭成员（含出借者）看不到你在跑这款游戏，也就不会触发「出借者被锁机 / 借阅者被拦截」；效果是让客户端「以为没有任何共享规则正在生效」。

#### 4.3 实现要点

- **开关语义**：发送方向改写受 `ProtectionEnabled` 控制；接收方向改写受 `ProtectionEnabled || SilentMode` 控制；
- **环形缓冲防 UAF**：改写后的整包写入 8 槽环形缓冲（每槽 ≤ `0x100400` 字节，收发各一组），保证异步发送 / 后续处理期间新缓冲始终有效；
- **报文对象布局运行时探测**：`RecvPkt` 的报文对象中 `(缓冲指针, 长度)` 的偏移随 Steam 版本可能变化，`recv_layout` 按一组保守校验（已提交可读、msgtype 范围、proto header 长度合法等）在 `{0x10, 8, 0x18, 0x20, 0x28}` 中探测并缓存；
- **自写 protobuf 线格式**：不引入 protobuf 运行时，手写 varint / length-delimited 的解析与重编码，保证只改目标字段、其余字节原样保留。

### 5. 杂项层：`SpawnProcess`

拦截名称包含 `gameoverlayui.exe`（Steam 覆盖层界面）或 `steamerrorreporter`（错误报告器）的进程启动，命中即返回 `0` 不启动；其余请求转发原函数。

这个钩子有三个容易踩坑的细节：

1. **栈上传参**：`SpawnProcess` 除 4 个寄存器参数外还有 7 个栈参数（`[入口 rsp+0x28]` 起）。若在 Rust 钩子里 `call trampoline`，原函数看到的 RSP 已被钩子栈帧垫高，栈参数全部错位。因此入口指向一段**汇编尾跳跳板**：

   ```text
   push rcx / rdx / r8 / r9
   sub rsp, 0x28 ; 16 字节对齐 + 0x20 shadow
   call fn_spawn_decide
   add rsp, 0x28
   pop r9 / r8 / rdx / rcx
   test al, al
   jne  block
   jmp qword ptr [SPAWN_ORIG_TRAMP]   ; 放行：栈与 home space 原封不动
   block: xor eax, eax; ret           ; 拦截
   ```

2. **保守判别**：不依赖内部参数结构体布局，只对 4 个寄存器参数各做 `VirtualQuery` 可读性校验（已提交、无 `PAGE_GUARD`）后查看最多 512 字节，ASCII 大小写不敏感匹配进程名；
3. **延迟 + 冲突检测**：注入时只快照入口 5 字节，2.5 秒后比对；入口未变才安装，已被其它工具改写则跳过并写日志，避免两套 Hook 引擎在这个带栈参数的函数上互踩。

### 6. 传输层：SETL 补丁

`steamclient64.dll` 中有两处 `SETL` 决定连接传输方式。传输模式非 0 时，载荷按模式改写这两处指令（同函数内配对定位：恰好各一处 `0F 9C C1` 与 `0F 9C C0` 且全模块唯一）：

| 目标 | 模式 2（UDP） | 其它模式（WebSocket） |
|---|---|---|
| `0F 9C C1`（`setl cl`） | `B1 01 90`（`mov cl, 1; nop`） | `31 C9 90`（`xor ecx, ecx; nop`） |
| `0F 9C C0`（`setl al`） | `B0 01 90`（`mov al, 1; nop`） | `31 C0 90`（`xor eax, eax; nop`） |

模式 0（默认）不改写。定位或写入失败只记日志，不影响其它 Hook。

模式解析优先级：命令行 `-udp`/`-forceudp`/`-websocket` → `FAMILYNEXT_TRANSPORT` → `FAMILYNEXT_FORCE_UDP` → 注册表 `HKCU\Software\FamilyNext\Transport\TransportMode` → 默认 0。

### 7. 内联 Hook 引擎

实现在 `crates/payload/src/detour.rs`、`module.rs`、`pattern.rs`，只依赖 `iced-x86`（解码 / 重定位编码）：

#### 特征码定位

- 扫描范围**只限 PE 可执行节**（解析内存中的节表），不盲扫整个镜像；
- 以模式中第一个非通配字节为**锚点**跳扫；支持 `?` / `??` 通配；
- 每个函数配多套特征码（兼容不同 Steam 构建），要求**恰好唯一命中**，0 处或 >1 处直接换下一套；
- 特征码可能只命中函数体中后段（如返回片段），用 `.pdata` 异常目录里的 `RUNTIME_FUNCTION` 表通过二分查找**归一到函数入口**后再挂钩。

#### 分层补丁形态

```text
函数入口:  E9 rel32  [多余字节填 90 NOP]
              │
              ▼
relay（目标 ±2GB 内）:  FF 25 00 00 00 00 <hook u64>     ← 绝对间接跳转，不破坏寄存器
trampoline（同页 +0x10）: 重定位后的原序言指令… + FF 25 00 00 00 00 <target+stolen u64>
```

- 被覆盖的序言指令（累计 ≥ 5 字节的**整条指令**）由 `iced-x86` 的 `BlockEncoder` 整体重定位到同页 trampoline；若编码器报告需要额外重定位，直接拒绝挂钩并释放内存（宁可不挂，不写坏目标函数）；
- 多覆盖的字节填 `NOP` 而非 `CC`，**这是与其它 5 字节 `E9` 钩子引擎双向串链的关键**：
  - 对方后挂钩：它把入口的 `E9` 当作一条指令搬进它的 trampoline，其「调用原函数」实际跳到我们的 relay → 我们的钩子 → 我们的 trampoline → 原函数；
  - 对方先挂钩：我们照常解析它的 `E9` 进 trampoline，入口只改前 5 字节，保留对方 `target+6` 的恢复点；
- **写补丁时线程安全**：改写入口前用 `CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD)` 挂起本进程内其它线程，写完立即恢复；
- **状态探测**：`GET_HOOKS` 不缓存安装结果，而是实时读取入口机器码：`E9 → relay 且 relay 指向本 DLL 钩子` 记为 `1`，指向别处记为 `2`，不是跳转记为 `0`（配合 `VirtualQuery` 校验可读，避免读到无效地址）。

### 8. 控制面与配置

- 命名管道：`\\.\pipe\FamilyNextUnlocker`，文本行协议
- 命令：`PING`、`GET_STATUS`、`GET_HOOKS`、`SET_PROTECTION`、`SET_SILENT`、`SET_CUSTOM_NAME <bool>`
- 配置：`HKCU\Software\FamilyNextUnlocker`（`ProtectionEnabled` / `SilentMode` / `CustomNameEnabled`，运行时镜像为原子布尔，热路径零锁零注册表访问）
- 调试环境变量：`FAMILYNEXT_LOG`、`FAMILYNEXT_LOG_DIR`、`FAMILYNEXT_TRANSPORT`、`FAMILYNEXT_FORCE_UDP`、`FAMILYNEXT_DISABLE`

完整字段、默认值、错误响应见 **[docs/PROTOCOL.md](docs/PROTOCOL.md)**。

### 9. 加载器设计

- **进程监视**：`ProcessPollMs`（默认 30ms）枚举进程，用 `(PID, 创建时间)` 去重；每个 PID 独立线程，模块自旋不阻塞其它 PID；
- **注入**：等 `RequireModule`（默认 `steamclient64.dll`）出现 → `OpenProcess` → `VirtualAllocEx` 写路径 → `CreateRemoteThread(LoadLibraryW)`；记录「模块出现 → 注入完成」延迟；
- **迟到注入判定**：首次看到进程时模块已加载且进程已运行超过 `LateInjectWarnMs`（默认 15s）→ 状态标为「需重启 Steam」，可选自动重启；
- **钩子就绪校验**：等管道 → `GET_HOOKS` → `check` / `family` 非 0 才算成功；未就绪每 120ms 重试最多 2.5s；不实现 `GET_HOOKS` 的载荷则回退为「管道就绪即成功」；
- **回退 DLL 名**：`%LOCALAPPDATA%\FamilyNext\FamilyNext.dll` 被正在运行的 Steam 进程占用时，改写为内容哈希后缀的 `FamilyNext.<16位hex>.dll` 并注入；模块检测同时识别两种名字，启动时清理不再被占用的回退文件；
- **一键重启 Steam**：`steam.exe -shutdown` → 等 `ShutdownTimeoutMs` →（可选强杀）→ 重新拉起；被自己拉起的辅助进程会加入忽略集合，不当作注入目标；
- **禁止更新**：写 / 删 `steam.cfg`，正确处理只读属性；无权限时通过 `--set-cfg 0|1` 提权辅助实例完成；
- **界面**：cpui 即时模式 UI（暗色主题）+ 原生 Win32 托盘图标；任何线程通过 Waker 唤醒重绘；
- **界面语言**：启动时按系统 UI 语言在中文 / 英文间自动切换；`FAMILYNEXT_LANG`（`zh` / `en`）优先于 `config.ini` 的 `Language=auto|zh|en`，最后才回落到系统语言。

### 10. 与 OpenSteamTool 内核完美兼容

FamilyNext 与 [OpenSteamTool](https://github.com/OpenSteam001/OpenSteamTool/releases) 内核**完美兼容，可同时启用，无需关闭、替换或改名任何一方**：

- **入口共享、逻辑叠加**：OpenSteamTool 使用 Detours 风格 5 字节 `E9` 跳转；FamilyNext 的 `detour` 引擎同样写 5 字节 `E9` → relay，并把多余字节填 `NOP`。两边 trampoline 会**双向自动串成钩子链**：
  - OpenSteamTool 后挂钩：它把入口的 `E9` 当作一条指令搬进自己的 trampoline，其「调用原函数」实际进入 FamilyNext 的 relay → FamilyNext 钩子 → trampoline → 原生函数；
  - OpenSteamTool 先挂钩：FamilyNext 把它的 `E9` 解析进自己的 trampoline（等价于调用它的钩子），入口只改写前 5 字节、保留它的恢复点。
- **状态自检不误报**：`GET_HOOKS` 返回 `check=2` / `bbuild=2` / `recv=2` 表示入口当前由 OpenSteamTool 的跳转占用，FamilyNext 的逻辑仍在内层执行；加载器对 `check=2` 照常判定「已解锁」并在日志备注「由其它模块接管」。
- **敏感函数不互踩**：若 OpenSteamTool 已先挂钩 `SpawnProcess`，FamilyNext 的延迟冲突检测会比对入口字节并自动跳过安装（`spawn=0`），避免两套引擎在该函数上互相覆盖。
- **无需附加配置**：不用修改 Steam 目录下的代理 DLL，也不用调整 OpenSteamTool 的设置；两者叠加时解锁逻辑照常工作。单独运行 FamilyNext 时六个钩子状态均为 `1`。

---

## 📁 项目结构

```text
FamilyNext/
├── .github/workflows/build.yml     # CI：fmt → 构建载荷 → clippy → 测试 → 构建加载器 → 校验 → 发布
├── Cargo.toml                      # Cargo workspace（统一版本 2.0.0 与 release profile）
├── Cargo.lock
├── LICENSE
├── CHANGELOG.md
├── build.bat                       # 本地一键构建：载荷 → 复制 DLL → 加载器 → dist
├── docs/
│   ├── logo.svg                    # 项目 logo（README 顶部居中展示）
│   ├── PROTOCOL.md                 # 管道协议 / 注册表 / 环境变量 / config.ini 参考
│   └── ARCHITECTURE.md             # 模块级架构与关键数据结构说明
├── scripts/
│   └── verify.ps1                  # 产物校验：PE / x64 / .rsrc / 内嵌载荷 / 旧字符串检查 / SHA256
└── crates/
    ├── payload/                    # familynext-payload → FamilyNext.dll（cdylib）
    │   ├── Cargo.toml
    │   ├── README.md               # 载荷模块地图（全部源码公开，MIT）
    │   └── src/
    │       ├── lib.rs              # DllMain、初始化顺序、版本与作者常量
    │       ├── config.rs           # HKCU\Software\FamilyNextUnlocker 读写 + 原子缓存
    │       ├── pipe.rs             # 命名管道控制面（PING / GET_STATUS / GET_HOOKS / SET_*）
    │       ├── module.rs           # PE 可执行节扫描、.pdata 函数入口归一、多套特征码定位
    │       ├── pattern.rs          # 通配特征码解析与锚点扫描
    │       ├── detour.rs           # 5 字节 E9 + relay + iced-x86 trampoline 内联 Hook 引擎
    │       ├── transport.rs        # 传输模式解析与 SETL 补丁
    │       ├── log.rs              # 按需文件日志（默认静默）
    │       └── hooks/
    │           ├── mod.rs          # Hook 组装、实时状态探测、FAMILYNEXT_DISABLE 分组
    │           ├── ownership.rs    # CheckAppOwnership / BIsSubscribedFromFamilySharing
    │           ├── netpacket.rs    # 收发报文改写（protobuf 线格式 + 环形缓冲 + 布局探测）
    │           └── spawn.rs        # SpawnProcess（汇编尾跳跳板 + 延迟冲突检测）
    └── loader/                     # familynext → FamilyNext.exe
        ├── Cargo.toml
        ├── build.rs                # 内嵌载荷解析、图标 / 版本资源编译
        ├── assets/                 # app.ico.b64（文本图标）/ app.rc
        ├── tools/                  # make_icon.py（生成图标）、rcpp.rs（极简 RC 预处理器）
        └── src/
            ├── main.rs             # 入口、单实例、数据目录、DLL 释放与回退命名
            ├── app.rs              # 全局状态、HookState、日志宏
            ├── config.rs           # config.ini 读写与默认模板
            ├── watcher.rs          # 进程监视、注入时机、GET_HOOKS 判定与重试
            ├── inject.rs           # 注入、管道通信、状态确认
            ├── steam.rs            # 定位 / 重启 Steam、steam.cfg、开机自启、注册表初始化
            ├── sys.rs              # 进程 / 模块 / PEB 读取、路径工具
            ├── ui.rs               # cpui 界面
            ├── tray.rs             # Win32 托盘图标与菜单
            ├── i18n.rs             # 中英双语：语言选择（环境变量 / config.ini / 系统 UI 语言）与 tr!/trf! 宏
            ├── logger.rs           # 线程安全日志（内存 + 文件）
            └── icon.rs             # 窗口 / 托盘图标加载
```

数据目录：`%LOCALAPPDATA%\FamilyNext\`（`config.ini`、`FamilyNext.log`、`FamilyNext.dll`、`app.ico`）。

---

## 🔨 从源码构建

**要求**：Windows x64、Rust stable（2021 edition）。推荐 MSVC 工具链（`rustup default stable-x86_64-pc-windows-msvc`），`rc.exe` 会自动用于编译图标 / 版本资源；GNU 工具链需要 `windres.exe` 在 `PATH` 中。

**一键构建**：

```bat
build.bat
:: 产物：dist\FamilyNext.exe、dist\FamilyNext.dll
```

`build.bat` 依次执行：

1. `cargo build --release -p familynext-payload` → `target\release\FamilyNext.dll`
2. 复制到 `crates\loader\payload\FamilyNext.dll`（供加载器内嵌）
3. `cargo build --release -p familynext` → `target\release\FamilyNext.exe`
4. 复制到 `dist\FamilyNext.exe`、`dist\FamilyNext.dll`

也可以手动分步执行：

```powershell
cargo build --release -p familynext-payload
New-Item -ItemType Directory -Force crates\loader\payload | Out-Null
Copy-Item target\release\FamilyNext.dll crates\loader\payload\FamilyNext.dll
cargo test --workspace --release
cargo build --release -p familynext
.\scripts\verify.ps1 -Exe target\release\FamilyNext.exe -Dll crates\loader\payload\FamilyNext.dll
```

说明：

- 加载器 `build.rs` 按「`FAMILYNEXT_PAYLOAD_DLL` 环境变量 → `crates/loader/payload/FamilyNext.dll` → `target\<profile>\FamilyNext.dll`」查找载荷，若缺失或比载荷源码旧，会自动调用 `cargo build --release -p familynext-payload`（独立 `target/embed` 目录）再内嵌，所以只跑 `cargo build -p familynext` 也能出完整 exe；
- 国内网络可复制 `.cargo/config.toml.example` 为 `.cargo/config.toml` 使用 crates.io 镜像（本地 `.cargo/config.toml` 已被 `.gitignore` 忽略，不会提交）；
- 图标以文本资源 `crates/loader/assets/app.ico.b64` 提交（构建时由 `build.rs` 解码到 `OUT_DIR/app.ico`），仓库不存二进制；如需重新生成：`python crates\loader\tools\make_icon.py --output crates\loader\assets\app.ico`（需要 Pillow），再 base64 写入 `app.ico.b64`；
- GNU 工具链下若没有 `windres.exe`，`build.rs` 会告警并生成无图标的 exe（功能不受影响）。

---

## ✅ 测试与验证

| 命令 | 说明 |
|---|---|
| `cargo fmt --all -- --check` | 格式检查 |
| `cargo clippy --workspace --all-targets --release -- -D warnings` | 全工作区 lint，零告警 |
| `cargo test --workspace --release` | **43 项**测试：载荷 32 项 + 加载器 11 项 |

载荷测试覆盖：

- 特征码解析 / 通配 / 锚点扫描；
- Hook 引擎：序言偷取长度、`E9 → relay` 状态探测识别（本 DLL / 外部跳转 / 未挂钩）；
- `CheckAppOwnership` 候选条件与四个字段改写；
- `SpawnProcess` 汇编跳板：假目标读取两个栈参数求和，经跳板与拦截路径往返验证栈不被破坏；
- netpacket：`owner_id` 改写 / 0 与 1 不改写 / 混合条目 / 乱码拒绝 / 整包 `0x2E6` 与 `0x1522` 路径 / 非法长度拒绝、`target_job_name` 提取、`running_apps` 剥离、`0x24BD`/`0x24BE` 空负载重建、环槽轮转；
- 传输模式字符串与命令行优先级；
- 管道命令解析 / 状态与错误应答；
- **真实 `steamclient64.dll` 回归**（`real_steamclient_patterns`）：自动读取 `C:\Program Files (x86)\Steam\steamclient64.dll`（不存在则跳过；也可用 `FAMILYNEXT_STEAMCLIENT` 指定路径），验证六个钩子目标与 SETL 配对全部唯一定位。

加载器测试覆盖：管道路径归一化、`GET_HOOKS` 应答解析与 `HookVerdict` 判定（含 `check=2` 兼容与 `check=1 family=0` 中间态）、`ReadyPipe` 非法值迁移并回写、合法值不改写、默认模板往返、中英语言选择（标签解析、系统语言映射、环境变量 / 配置 / 系统优先级、`tr!` / `trf!` 随语言切换）与 `Language` 键解析。

`scripts/verify.ps1` 校验：DOS/PE 头、x64 架构、`.rsrc` 资源段存在、内嵌 DLL 字节完整、二进制中不含历史遗留名称、输出大小与 SHA256。

> 钩子定位依赖当前 Steam 构建的特征码。Steam 更新后若某个模式失配，对应钩子状态为 `0` 并在日志写明原因，其余钩子与控制面不受影响——届时按新版本 `steamclient64.dll` 更新 `crates/payload/src/hooks/*` 里的特征码即可。

---

## 🩺 日志与排错

加载器日志位于 `%LOCALAPPDATA%\FamilyNext\FamilyNext.log`（界面「打开日志」可直接打开）。

| 日志 / 状态 | 含义 |
|---|---|
| `已解锁 Steam · PID x · 注入延迟 N ms · 钩子 check=1 family=1 spawn=0 …` | 正常完成注入；`spawn=0` 常见（延迟安装未到或被其它工具占用） |
| `CheckAppOwnership 由其它模块接管`（`check=2`） | OpenSteamTool 等工具先占了入口，两层钩子已串链，仍判定成功 |
| `PID x 已解锁，跳过` | 该 Steam 进程里已有载荷 |
| `⚠ PID x 注入偏晚（已运行 N s）…` | 注入偏晚可能未生效 → 点「重启 Steam」 |
| `PID x 钩子未就位（check=a family=b）` | 管道已就绪但核心钩子未安装 → 查看载荷日志中的特征码提示 |
| `PID x 注入失败：…` | 检查是否与 Steam 同权限运行（管理员） |
| `PID x 注入后未找到模块` | 载荷未成功加载；检查杀毒软件拦截或 DLL 释放失败 |

**打开载荷日志**（排错用）：设置用户环境变量 `FAMILYNEXT_LOG=%LOCALAPPDATA%\FamilyNext\payload.log`，重启 FamilyNext 与 Steam。日志会列出：版本、配置、每个特征码的定位地址、每个 Hook 的安装/跳过原因、`钩子状态: check=… family=… spawn=… bbuild=… udpq=… recv=…`、传输模式与补丁结果、`RecvPkt 报文对象布局探测成功: buf=+0x10, len=+0x18` 等。

**`GET_HOOKS` 各字段怎么读**

| 字段 | 0 | 1 | 2 |
|---|---|---|---|
| `check` / `family` | 未挂钩（解锁核心缺失） | 本 DLL 生效 | 其它模块接管（仍可解锁） |
| `spawn` | 未挂钩 / 延迟安装尚未成功 / 被跳过 | 本 DLL 生效 | 其它模块接管 |
| `bbuild` / `udpq` / `recv` | 出站 / 入站报文改写未生效 | 本 DLL 生效 | 其它模块接管 |
| `transport` | 默认（不改写） | WebSocket（SETL 强制假） | UDP（SETL 强制真） |

**常见问题**

- **被另一名家庭成员占用 / 要求停止游玩？** 确认 `bbuild`、`udpq`、`recv` 至少不全为 0；若三者全是 0，说明 netpacket 特征码失配或 `FAMILYNEXT_DISABLE` 包含 `netpacket`；
- **与 OpenSteamTool 同时使用？** 完美兼容、无需关闭任意一方：OpenSteamTool 接管入口时 `check=2` 属正常，两层钩子自动串链叠加生效；`spawn=0` 是冲突检测主动避让，也属正常；
- **Steam 更新后失效？** 点「禁止 Steam 更新」写入 `steam.cfg` 可阻止自动更新；已更新则需等待特征码适配；
- **点击开始游戏闪退？** 确认使用的是新版 `FamilyNext.exe`（`SpawnProcess` 已改为汇编跳板 + 延迟冲突检测）；
- **文件残留**：历史遗留的 `FamilyNext.<hash>.dll` 回退文件会在下次启动自动清理；`%LOCALAPPDATA%\FamilyNext\` 整个删除也不影响，重新运行会重建。

---

## 📄 许可证

本项目以 [MIT License](LICENSE) 完全开源：加载器（`crates/loader`）与解锁内核（`crates/payload`，`FamilyNext.dll` 的全部源码）采用同一许可证，可自由使用、修改、分发与商用，仅需保留版权与许可声明。

- 界面库：[cpui](https://github.com/DEEIX-AI/cpui)（Apache-2.0）。
- 反汇编 / 重定位：[iced-x86](https://github.com/icedland/iced-x86)（MIT）。
- Windows API 绑定：[windows-rs](https://github.com/microsoft/windows-rs)（MIT / Apache-2.0）。

---

**Family Next** · 纯 Rust 实现 · 让家庭共享更简单
