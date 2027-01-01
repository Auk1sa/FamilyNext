# familynext-payload（`FamilyNext.dll`）

注入到 `steam.exe` 进程内的解锁内核，**全部源码公开**，与加载器同仓库、同 [MIT 许可证](../../LICENSE)。

- 构建产物：`FamilyNext.dll`（x64，`cdylib`，唯一导出 `DllMain`）
- 作者：Auk1sa
- 版本：2.0.0

## 模块

| 文件 | 说明 |
|---|---|
| `src/lib.rs` | `DllMain` 与初始化顺序（配置 → 特征码 → Hook → 传输补丁 → 最后启动管道） |
| `src/config.rs` | `HKCU\Software\FamilyNextUnlocker` 三开关 + `AtomicBool` 缓存 |
| `src/pipe.rs` | 控制管道 `\\.\pipe\FamilyNextUnlocker`（`PING` / `GET_STATUS` / `GET_HOOKS` / `SET_*`） |
| `src/module.rs` | 内存 PE 解析、`.pdata` 函数入口归一、多套特征码唯一定位 |
| `src/pattern.rs` | 通配特征码解析与锚点扫描 |
| `src/detour.rs` | 5 字节 `E9` + relay + `iced-x86` trampoline 内联 Hook 引擎（可与其它 5 字节钩子串链） |
| `src/transport.rs` | 传输模式解析与 `SETL` 配对补丁 |
| `src/log.rs` | 按需文件日志（`FAMILYNEXT_LOG` / `FAMILYNEXT_LOG_DIR`） |
| `src/hooks/mod.rs` | 三组 Hook 装配与实时状态探测（`0/1/2`） |
| `src/hooks/ownership.rs` | `CheckAppOwnership` 结构体改写 + `BIsSubscribedFromFamilySharing` 短路 |
| `src/hooks/netpacket.rs` | 出站 `0x2E6/0x1522` `owner_id` 改写；入站 `0x24BD/0x24BE` 空负载、`NotifyRunningApps` 剥 `running_apps` |
| `src/hooks/spawn.rs` | `SpawnProcess` 拦截（汇编尾跳跳板 + 延迟冲突检测） |

## 构建与测试

在仓库根目录执行：

```powershell
cargo build --release -p familynext-payload
cargo test --release -p familynext-payload
```

产物位于 `target\release\FamilyNext.dll`。更详细的行为、协议与原理见根目录 [README](../../README.md)、[docs/PROTOCOL.md](../../docs/PROTOCOL.md) 与 [docs/ARCHITECTURE.md](../../docs/ARCHITECTURE.md)。
