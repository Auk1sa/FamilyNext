# FamilyNext 控制协议与配置参考

本文档描述加载器（`FamilyNext.exe`）与载荷（`FamilyNext.dll`）之间、以及外部工具与载荷之间的全部接口。

---

## 1. 命名管道

- 管道名：`\\.\pipe\FamilyNextUnlocker`（字节模式、双向、单实例串行服务）
- 请求：一行文本，命令与参数以**单个空格**分隔；尾部的 `\r`、`\n` 与空格会被剥掉
- 命令**大小写敏感**
- 响应：一行文本 + `\r\n`
- 客户端写完请求后可以不带换行；载荷收到首块数据后会再等 2ms 合并紧邻的数据，然后立即处理

### 命令表

| 请求 | 响应 | 说明 |
|---|---|---|
| `PING` | `PING` | 存活探测 |
| `GET_STATUS` | `OK protection=<0\|1> silent=<0\|1> custom_name=<0\|1>` | 三个开关的当前值 |
| `GET_HOOKS` | `OK version=<x.y.z> check=<0\|1\|2> family=<0\|1\|2> spawn=<0\|1\|2> bbuild=<0\|1\|2> udpq=<0\|1\|2> recv=<0\|1\|2> transport=<0\|1\|2>` | 版本、六个钩子的实时占用状态、传输模式 |
| `SET_PROTECTION <bool>` | 同 `GET_STATUS` | 更新 `ProtectionEnabled`（内存 + 注册表） |
| `SET_SILENT <bool>` | 同 `GET_STATUS` | 更新 `SilentMode` |
| `SET_CUSTOM_NAME <bool>` | 同 `GET_STATUS` | 更新 `CustomNameEnabled` |
| 其它 | `ERR unknown-command` | 未知命令 |
| `SET_*` 参数非法 | `ERR invalid-argument` | 参数不是合法布尔值 |

布尔值：`1` / `true` / `on` 为真，`0` / `false` / `off` 为假。

### `GET_HOOKS` 状态含义

| 值 | 含义 |
|---|---|
| `0` | 未挂钩：该组被 `FAMILYNEXT_DISABLE` 禁用、特征码未唯一命中、安装失败，或 `SpawnProcess` 的延迟安装尚未到点/被跳过 |
| `1` | 入口仍是本 DLL 的跳转：`E9 rel32` → relay（`FF 25 00 00 00 00 <hook>`） |
| `2` | 入口是其它模块的跳转（例如另一个 5 字节 `E9` 钩子引擎盖在上层）；两层钩子通过 trampoline 串成链时，本 DLL 的逻辑仍在内层执行 |

字段对应关系：

| 字段 | 目标函数 | 所属组 |
|---|---|---|
| `check` | `CheckAppOwnership` | package |
| `family` | `BIsSubscribedFromFamilySharing` | package |
| `spawn` | `SpawnProcess` | misc |
| `bbuild` | `BBuildAndAsyncSendFrame` | netpacket |
| `udpq` | `UdpQueueEncrypt` | netpacket |
| `recv` | `RecvPkt` | netpacket |
| `transport` | 不是钩子：`0` 关闭 / `1` WebSocket / `2` UDP | — |

判读建议：**加载器只以 `check` 与 `family` 是否非 0 判定解锁就绪**；`check=2` 表示 `CheckAppOwnership` 由其它模块接管，属兼容共存状态。

---

## 2. 注册表

### 2.1 载荷开关：`HKCU\Software\FamilyNextUnlocker`（REG_DWORD）

| 值名 | 默认 | 作用 |
|---|---|---|
| `ProtectionEnabled` | `1` | 解锁总开关；关闭后 `CheckAppOwnership` 不再改写结构体，出站报文不再改写 |
| `SilentMode` | `0` | 静默模式；与 `ProtectionEnabled` 取或后控制入站报文改写 |
| `CustomNameEnabled` | `1`（注册表不存在时）/ 加载器首次写入 `0` | 自定义名称开关（保留位，当前版本仅存取不参与逻辑） |

加载器首次运行时会补全 `SchemaVersion=2`、`LegacyImported=1`、`MinimizeToTray=1`、`WindowScale=1000` 等界面状态值。

### 2.2 传输模式：`HKCU\Software\FamilyNext\Transport`（REG_SZ）

| 值名 | 取值 |
|---|---|
| `TransportMode` | `websocket` / `ws` / `1` → 模式 1；`udp` / `2` → 模式 2；其它 → 模式 0 |

---

## 3. 环境变量（注入到 Steam 进程后由载荷读取）

| 变量 | 说明 |
|---|---|
| `FAMILYNEXT_TRANSPORT` | 传输模式（非空且长度 < 32 字节才生效）：`websocket` / `ws` / `1` → 1，`udp` / `2` → 2，其它 → 0 |
| `FAMILYNEXT_FORCE_UDP` | 为 `1` 或忽略大小写的 `true` 时强制模式 2 |
| `FAMILYNEXT_DISABLE` | 逗号分隔的 Hook 组名：`misc` / `netpacket` / `package`，命中即跳过该组 |
| `FAMILYNEXT_LOG` | 日志文件路径；设置后载荷才写日志 |
| `FAMILYNEXT_LOG_DIR` | 日志目录；写 `<dir>\FamilyNext-payload.log`（`FAMILYNEXT_LOG` 未设置时生效） |

传输模式完整优先级：
1. 命令行 `-udp` / `-forceudp` → 2，`-websocket` → 1（读取的是 Steam 进程自身的命令行）
2. `FAMILYNEXT_TRANSPORT`
3. `FAMILYNEXT_FORCE_UDP`
4. 注册表 `HKCU\Software\FamilyNext\Transport\TransportMode`
5. 默认 `0`

---

## 4. 加载器配置文件 `%LOCALAPPDATA%\FamilyNext\config.ini`

首次运行自动生成；缺失的键一律取默认值；`;` 或 `#` 开头为注释。

| 键 | 默认 | 说明 |
|---|---|---|
| `Targets` | `steam.exe` | 注入目标进程名（`,` 或 `;` 分隔） |
| `DelayMs` | `2000` | 进程启动后至少等待的毫秒数；配置了 `RequireModule` 时忽略 |
| `PollMs` | `300` | 解锁关闭时的休眠间隔（毫秒） |
| `InjectEnabled` | `true` | 解锁总开关（界面「解锁家庭库」） |
| `InjectExisting` | `true` | 启动时对已运行的 Steam 注入 |
| `LaunchSteamOnStart` | `false` | 启动时若 Steam 未运行则拉起 |
| `SteamPath` | 空 | 手动指定 Steam 目录 |
| `RequireModule` | `steamclient64.dll` | 注入前要求目标进程已加载的模块（逗号分隔；留空 = 不等待） |
| `ReadyPipe` | `\\.\pipe\FamilyNextUnlocker` | 就绪信号管道；值不以 `familynextunlocker` 结尾时自动回落默认并回写配置文件 |
| `ReadyTimeoutMs` | `8000` | 等待管道就绪的超时 |
| `AutoEnableProtection` | `true` | 注入成功后若 `ProtectionEnabled=0` 则自动打开并回读确认 |
| `ShutdownTimeoutMs` | `20000` | 重启 Steam 时等待退出的超时 |
| `ForceKillSteam` | `false` | 超时后强制结束 Steam |
| `DllOverride` | 空 | 释放失败时使用的备用 DLL 路径 |
| `ProcessPollMs` | `30` | 发现新 `steam.exe` 的轮询间隔（毫秒） |
| `ModulePollMs` | `1` | 等待 `RequireModule` 出现的自旋间隔（毫秒） |
| `LateInjectWarnMs` | `15000` | 首次看到进程时模块已在，且进程已运行超过该值 → 判定「迟到注入」 |
| `AutoRestartOnLateInject` | `false` | 迟到注入后自动重启 Steam |
| `Language` | `auto` | 加载器界面与日志语言：`auto` 跟随系统 UI 语言（中文系统用中文，其余用英文）；`zh` / `en` 强制指定。优先级低于环境变量 `FAMILYNEXT_LANG` |

加载器环境变量（只影响加载器自身，不会传给 Steam 进程）：

| 变量 | 说明 |
|---|---|
| `FAMILYNEXT_LANG` | 界面与日志语言覆盖：`zh` / `zh-CN` / `en` / `en-US`（`auto` 视为不覆盖）；优先级高于 `config.ini` 的 `Language` 与系统 UI 语言 |

命令行参数：

| 参数 | 说明 |
|---|---|
| `--startup` | 静默启动（不显示主窗口，只驻留托盘；用于开机自启） |
| `--set-cfg 0\|1` | 提权辅助：只删除 / 写入 `steam.cfg` 后退出 |

---

## 5. 数据目录 `%LOCALAPPDATA%\FamilyNext\`

| 文件 | 说明 |
|---|---|
| `config.ini` | 加载器配置 |
| `FamilyNext.log` | 加载器日志（`YYYY-MM-DD HH:MM:SS  消息`，UTF-8） |
| `FamilyNext.dll` | 从 exe 内嵌资源释放的载荷；内容一致时不重写 |
| `FamilyNext.<16位十六进制>.dll` | 目标文件被占用且内容不一致时的回退文件名；启动时自动清理不再被占用的旧回退文件 |
| `app.ico` | 从内嵌资源释放的图标（托盘 / 窗口） |
