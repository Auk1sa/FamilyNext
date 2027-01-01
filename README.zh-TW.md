<p align="center">
  <img src="docs/logo.svg" alt="Family Next logo" width="140" />
</p>

<h1 align="center">Family Next</h1>

<p align="center"><strong>Steam 家庭媒體庫共享解鎖工具 · Windows x64 · 純 Rust 實作</strong></p>

<p align="center">
  <a href="https://github.com/Auk1sa/FamilyNext/releases/latest"><img src="https://img.shields.io/github/v/release/Auk1sa/FamilyNext?style=flat-square" alt="Release" /></a>
  <img src="https://img.shields.io/badge/Platform-Windows%20x64-0078d4?style=flat-square" alt="Platform: Windows x64" />
  <img src="https://img.shields.io/badge/Rust-2021-orange?style=flat-square&logo=rust" alt="Rust 2021" />
  <img src="https://img.shields.io/badge/License-MIT-green?style=flat-square" alt="License: MIT" />
</p>

<p align="center">
  <a href="README.md">简体中文</a> ·
  <a href="README.en.md">English</a> ·
  <strong>繁體中文</strong> ·
  <a href="README.ja.md">日本語</a> ·
  <a href="README.ko.md">한국어</a> ·
  <a href="README.ru.md">Русский</a>
</p>

**讓家庭成員可以同時線上遊玩同一個共享遊戲。** 單一 `FamilyNext.exe` 雙擊即用：自動將解鎖核心注入 Steam 行程，從「授權判定、網路封包、傳輸層」三個層面協同解除家庭共享限制；常駐系統匣、狀態自我檢查、一鍵重啟 Steam，不需要安裝 Python、VC 執行階段或任何其他元件。

> **完全開源（MIT）**：載入器（`crates/loader`）與解鎖核心（`crates/payload`，即 `FamilyNext.dll` 的全部原始碼）都在本倉庫中，採用同一 MIT 授權，不依賴任何閉源二進位元件。
>
> 本專案僅供學習與逆向研究，修改 Steam 用戶端行為可能違反 Steam 用戶協議，請自行評估風險並支持正版。

> 繁體中文版由翻譯提供，如有出入以簡體中文版為準；`docs/PROTOCOL.md` 與 `docs/ARCHITECTURE.md` 目前僅提供中文版。

---

## 目錄

- [✨ 功能特色](#-功能特色)
- [🚀 快速開始](#-快速開始)
- [🧠 工作原理](#-工作原理)
  - [總體架構](#1-總體架構)
  - [注入與初始化時序](#2-注入與初始化時序)
  - [授權層：兩個 package 鉤子](#3-授權層兩個-package-鉤子)
  - [網路封包層：四個 netpacket 鉤子](#4-網路封包層四個-netpacket-鉤子)
  - [雜項層：SpawnProcess](#5-雜項層spawnprocess)
  - [傳輸層：SETL 補丁](#6-傳輸層setl-補丁)
  - [內聯 Hook 引擎](#7-內聯-hook-引擎)
  - [控制面與設定](#8-控制面與設定)
  - [載入器設計](#9-載入器設計)
  - [與 OpenSteamTool 核心完美相容](#10-與-opensteamtool-核心完美相容)
- [📁 專案結構](#-專案結構)
- [🔨 從原始碼建置](#-從原始碼建置)
- [✅ 測試與驗證](#-測試與驗證)
- [🩺 日誌與排錯](#-日誌與排錯)
- [📄 授權條款](#-授權條款)

---

## ✨ 功能特色

- 👥 **家庭成員同時遊玩**：解除家庭共享「同一時間只能一人遊玩」的限制，多個帳號可同時執行同一個共享媒體庫遊戲
- 🧠 **三層協同解鎖**：授權判定（`CheckAppOwnership` / `BIsSubscribedFromFamilySharing`）+ 網路封包（收發四個 netpacket 鉤子）+ 傳輸層補丁，單靠任意一層都不夠，三層一起才穩定
- 🤝 **完美相容 OpenSteamTool 核心**：自研 5 位元組 `E9` 分層 Hook 引擎與 Detours 風格的 [OpenSteamTool](https://github.com/OpenSteam001/OpenSteamTool/releases) 雙向串鏈，可同時啟用、無需停用任意一方；`check=2` 表示其接管入口，本工具邏輯仍在內層生效並疊加運作
- 🩺 **狀態誠實可查**：新增唯讀 `GET_HOOKS` 協定，載入器按**鉤子即時狀態**判定「已解鎖」，而不是只看注入成功；六個鉤子逐項上報
- 🚀 **搶在登入前注入**：監視 `steam.exe`，`steamclient64.dll` 一載入立刻注入（實測 9–12 ms）
- 🔔 **延遲注入會提醒**：對已執行較久的 Steam 注入時，狀態列明確提示「需重啟 Steam」，不再假裝成功；可選自動重啟
- 🖥️ **原生小介面 + 系統匣常駐**：cpui 即時模式深色 UI、三個開關卡片、即時日誌面板、一鍵重啟 Steam
- 🌐 **中英雙語介面與日誌**：介面與日誌文案內建中文 / 英文兩套，啟動時跟隨系統 UI 語系自動切換（中文系統用中文，其餘用英文）；可用環境變數 `FAMILYNEXT_LANG=zh|en` 或 `config.ini` 的 `Language=` 手動覆寫
- 🚫 **禁止 Steam 更新**：寫入 `steam.cfg`（正確處理唯讀檔與提權），防止用戶端更新導致特徵碼失效
- 🧩 **單一檔案自包含**：解鎖酬載、圖示、版本資訊全部內嵌進 `FamilyNext.exe`；同時提供獨立 `FamilyNext.dll` 建置產物
- 📖 **完全開源（MIT）**：載入器與解鎖核心（`FamilyNext.dll`）全部原始碼公開，同一授權、同一倉庫，可自由稽核、修改與散布
- 🛠️ **工程化**：Cargo workspace、32 + 11 項單元測試、真實 `steamclient64.dll` 特徵碼回歸測試、GitHub Actions（fmt / clippy / test / 驗證 / 發布）

---

## 🚀 快速開始

1. 前往 [Releases](https://github.com/Auk1sa/FamilyNext/releases/latest) 下載（二選一或都下）：
   - `FamilyNext.exe`（約 5 MB，單一檔案自包含，已內嵌 DLL）——放到任意目錄雙擊執行
   - `FamilyNext.dll`（約 0.65 MB，同一份開源酬載的獨立建置產物）——供除錯或二次開發；單獨使用需自行注入到 Steam 行程
2. 保持「**解鎖家庭媒體庫**」開啟，點擊「**重啟 Steam**」（或先開本工具再啟動 Steam）
3. 日誌出現下面這行即完成：

```text
已解锁 Steam · PID 12345 · 注入延迟 10 ms · 钩子 check=1 family=1 spawn=0
```

> 需要 **Windows 10 / 11（64 位元）**。Steam 以管理員權限執行時，本工具也需要管理員權限。
> 首次執行 SmartScreen 可能提示「已保護您的電腦」，點「更多資訊 → 仍要執行」即可（未做程式碼簽章）。
> 介面與日誌支援中文 / 英文兩套語系，啟動時跟隨系統 UI 語系自動切換（可用 `FAMILYNEXT_LANG` 或 `config.ini` 的 `Language=` 覆寫）。

**介面開關**

| 開關 | 作用 |
|---|---|
| 解鎖家庭媒體庫 | 注入內建酬載的總開關 |
| 隨 Steam 啟動解鎖 | 開機自啟（`--startup` 隱藏視窗，只常駐系統匣） |
| 禁止 Steam 更新 | 寫入 `steam.cfg`，重啟 Steam 後生效 |

**系統匣選單**：顯示主介面 / 開啟日誌 / 結束。

---

## 🧠 工作原理

### 1. 總體架構

```mermaid
flowchart TB
    subgraph Loader["FamilyNext.exe（載入器 / 管理端）"]
        W["Watcher<br/>監視 steam.exe"] --> I["Injector<br/>CreateRemoteThread + LoadLibraryW"]
        UI["cpui 介面 / 系統匣 / 日誌"]
        PC["管線用戶端<br/>GET_HOOKS / GET_STATUS / SET_*"]
    end

    subgraph Steam["steam.exe（Steam 用戶端行程）"]
        SC["steamclient64.dll"]
        subgraph Payload["FamilyNext.dll（解鎖核心）"]
            INIT["fn-init 初始化執行緒<br/>設定 → 特徵碼 → Hook → 傳輸補丁 → 管線"]
            PIPE["具名管線服務<br/>\\.\pipe\FamilyNextUnlocker"]
            subgraph Hooks["六處內聯 Hook"]
                H1["CheckAppOwnership"]
                H2["BIsSubscribedFromFamilySharing"]
                H3["SpawnProcess"]
                H4["BBuildAndAsyncSendFrame"]
                H5["UdpQueueEncrypt"]
                H6["RecvPkt"]
            end
            TP["SETL 傳輸補丁"]
        end
    end

    I -->|"注入 LoadLibraryW"| SC
    SC --- Payload
    PC -->|"查詢狀態 / 開關"| PIPE
    INIT --> Hooks
    INIT --> TP
```

整個專案由兩個 crate 組成：

- **`crates/loader`（`familynext` → `FamilyNext.exe`）**：使用者互動層。負責尋找 Steam、注入 DLL、等待並驗證鉤子就緒、顯示介面與系統匣、寫入 `steam.cfg`、開機自啟。
- **`crates/payload`（`familynext-payload` → `FamilyNext.dll`）**：注入到 Steam 行程內的內核。負責特徵碼定位、內聯 Hook、封包改寫、傳輸補丁與具名管線控制面。

### 2. 注入與初始化時序

```mermaid
sequenceDiagram
    participant L as FamilyNext.exe
    participant S as steam.exe
    participant D as FamilyNext.dll

    L->>L: 啟動：釋放內嵌 DLL 到 %LOCALAPPDATA%\FamilyNext
    loop 每 30ms 列舉行程
        L->>S: 發現新的 steam.exe（PID + 建立時間）
    end
    L->>S: 等待 steamclient64.dll 載入（1ms 自旋，PEB 直讀）
    L->>S: OpenProcess → VirtualAllocEx → CreateRemoteThread(LoadLibraryW)
    S->>D: DllMain：停用執行緒回呼，啟動 fn-init 執行緒
    D->>D: 讀取登錄表設定 → 定位 steamclient64.dll
    D->>D: 特徵碼掃描 → 安裝 package / netpacket 鉤子 → SETL 傳輸補丁
    D->>D: 最後啟動具名管線服務
    L->>D: 等管線就緒 → GET_HOOKS（未就緒每 120ms 重試，最多 2.5s）
    D-->>L: OK version=2.0.0 check=1 family=1 spawn=0 bbuild=1 udpq=1 recv=1 transport=0
    L-->>L: check 與 family 非 0 → 判定「已解鎖 Steam」，GET_STATUS / SET_* 同步開關
```

幾個關鍵點：

- **DllMain 不做繁重工作**：載入器鎖內只停用執行緒回呼並啟動 `fn-init` 執行緒，避免死結；
- **初始化順序**：設定 → 特徵碼 → Hook → 傳輸補丁 → **最後**才啟動管線。這樣管線一旦可連線，就代表鉤子安裝已結束；管理器再查詢 `GET_HOOKS` 不會讀到「裝了一半」的狀態；
- **`SpawnProcess` 延遲安裝**：注入時只做入口 5 位元組快照，2.5 秒後再比對入口是否被其他工具改寫，沒人佔用才安裝（詳見 [雜項層](#5-雜項層spawnprocess)）；
- **管線就緒 ≠ 解鎖成功**：載入器只認 `GET_HOOKS` 裡 `check` 與 `family` 非 0；`check=2` 表示該入口由其他模組的跳轉接管，同樣判定成功並寫日誌備註。

### 3. 授權層：兩個 package 鉤子

Steam 判斷「目前帳號能否執行某個 App」時依賴 `steamclient64.dll` 中的授權查詢。酬載裝上兩個內聯 Hook：

#### 3.1 `CheckAppOwnership(self, appId, info: *mut AppOwnershipInfo, arg4) -> bool`

1. 先呼叫原函式，把原始結果存入 `dil`（原函式可能已填好結構體）
2. 若 `info` 非空、`ProtectionEnabled` 為真，檢查是否滿足解鎖條件：

```text
(info[0x35] != 0 || info[0x31] != 0)
    && *(u32 *)(info + 0x14) >= 1
    && info[0x25] == 0
```

3. 命中則**原地改寫** `info` 結構體並強制回傳 `1`：

| 偏移 | 大小 | 寫入值 |
|---|---|---|
| `+0x2B` | `u16` | `0` |
| `+0x31` | `u8` | `0` |
| `+0x24` | `u8` | `1` |
| `+0x04` | `u32` | `4` |

含義：把「家庭共享借閱 / 受限授權」結果改寫成「帳號已擁有且可用」的狀態，Steam 後續讀取該結構體時得到的是有效授權。`ProtectionEnabled=0` 時原樣回傳原函式結果。

#### 3.2 `BIsSubscribedFromFamilySharing(a, b, c, d) -> bool`

```text
if b != 0: return 0        // 短路回傳 false，不呼叫原函式
else:      return 原函式(a, 0, c, d)
```

Steam 用它判斷某 App 是否以「家庭共享借閱」身分執行。當 `b` 非 0（處於共享借閱檢查上下文）時直接回傳 `false`，後續流程不再把它當作受限的借閱副本；`b == 0` 時行為與原函式一致。

> 兩個鉤子共同作用：前者讓用戶端認為授權有效，後者切斷「這是借用的」這一分支，缺一不可。

### 4. 網路封包層：四個 netpacket 鉤子

即使本機授權判定通過，Steam 後端仍會按「共享媒體庫並行」規則下發鎖庫 / 停止遊玩指令：**另一名家庭成員正在執行你的共享遊戲時，伺服器會通知你「正在被佔用」或要求你停止**。酬載在 `steamclient64.dll` 的封包收發路徑上做應用層改寫。

封包統一格式（Steam 內部 netpacket）：

```text
[ u32 標頭：最高位=1 表示帶 proto header，低 31 位為 msgtype ]
[ u32 proto header 長度 ]
[ proto header（CMsgProtoBufHeader） ]
[ protobuf 酬載 ]
```

#### 4.1 發送方向（出站）

鉤住兩個發送入口：

| 被鉤函式 | 回呼 | 說明 |
|---|---|---|
| `BBuildAndAsyncSendFrame` | `bbuild_hook` | 只處理第 2 個參數 `dl == 2` 的通道 |
| `UdpQueueEncrypt` | `udpq_hook` | UDP 發送路徑 |

命中 msgtype 時改寫：

| msgtype | 訊息 | 處理 |
|---|---|---|
| `0x2E6` (742) | `ClientGamesPlayed` | 解析 `CMsgClientGamesPlayed`（`games_played` 為 field 1，repeated） |
| `0x1522` (5410) | `ClientGamesPlayedWithDataBlob` | 同上（帶資料區塊版本） |

對每筆 `GamePlayed`，把 **`owner_id`（field 12）** 從 `> 1` 的 SteamID 改寫為 `1`：

- Steam 上報「正在玩某個共享遊戲」時，`owner_id` 填的是**出借人 / 擁有者 SteamID**，後端據此判定這是「借用」並計算並行數；
- 改成 `1`（視為自有）後，後端不再把這局遊戲計入家庭共享借用並行；
- 其餘欄位逐位元組保留，解析失敗直接透傳原封包。

#### 4.2 接收方向（入站）

鉤住 `RecvPkt`（回呼 `recv_hook`），拿到的不是裸緩衝區，而是 Steam 的封包物件。按 msgtype 分三類改寫：

| msgtype | 訊息 | 處理 |
|---|---|---|
| `0x24BD` (9405) | `ClientSharedLibraryLockStatus` | 清空酬載（保留 msgtype 與 proto header）→ 用戶端不再顯示「共享媒體庫被佔用 / 鎖定」 |
| `0x24BE` (9406) | `ClientSharedLibraryStopPlaying` | 清空酬載 → 用戶端收不到「停止遊玩」指令，不會被踢下線 |
| `0x92 / 0x93 / 0x98` | `ServiceMethod` / `Response` / `SendToClient` | 若 proto header 的 `target_job_name`（field 12）含 `NotifyRunningApps`，就把 `CFamilyGroupsClient_NotifyRunningApps_Notification` 的 `running_apps`（field 2，repeated）整段剝掉 |

`NotifyRunningApps` 是家庭群組用戶端互相上報「正在執行哪些共享遊戲」的通知。把 `running_apps` 剝空後，其他家庭成員（含出借者）看不到你在跑這款遊戲，也就不會觸發「出借者被鎖機 / 借閱者被攔截」；效果是讓用戶端「以為沒有任何共享規則正在生效」。

#### 4.3 實作要點

- **開關語義**：發送方向改寫受 `ProtectionEnabled` 控制；接收方向改寫受 `ProtectionEnabled || SilentMode` 控制；
- **環形緩衝防 UAF**：改寫後的整包寫入 8 槽環形緩衝（每槽 ≤ `0x100400` 位元組，收發各一組），保證非同步發送 / 後續處理期間新緩衝始終有效；
- **封包物件版面執行時探測**：`RecvPkt` 的封包物件中 `(緩衝指標, 長度)` 的偏移隨 Steam 版本可能變化，`recv_layout` 按一組保守校驗（已提交可讀、msgtype 範圍、proto header 長度合法等）在 `{0x10, 8, 0x18, 0x20, 0x28}` 中探測並快取；
- **自寫 protobuf 線格式**：不引入 protobuf 執行階段，手寫 varint / length-delimited 的解析與重編碼，保證只改目標欄位、其餘位元組原樣保留。

### 5. 雜項層：`SpawnProcess`

攔截名稱包含 `gameoverlayui.exe`（Steam 覆蓋層介面）或 `steamerrorreporter`（錯誤回報器）的行程啟動，命中即回傳 `0` 不啟動；其餘請求轉發原函式。

這個鉤子有三個容易踩坑的細節：

1. **堆疊傳參**：`SpawnProcess` 除 4 個暫存器參數外還有 7 個堆疊參數（`[入口 rsp+0x28]` 起）。若在 Rust 鉤子裡 `call trampoline`，原函式看到的 RSP 已被鉤子堆疊框架墊高，堆疊參數全部錯位。因此入口指向一段**組合語言尾跳跳板**：

   ```text
   push rcx / rdx / r8 / r9
   sub rsp, 0x28 ; 16 位元組對齊 + 0x20 shadow
   call fn_spawn_decide
   add rsp, 0x28
   pop r9 / r8 / rdx / rcx
   test al, al
   jne  block
   jmp qword ptr [SPAWN_ORIG_TRAMP]   ; 放行：堆疊與 home space 原封不動
   block: xor eax, eax; ret           ; 攔截
   ```

2. **保守判別**：不依賴內部參數結構體版面，只對 4 個暫存器參數各做 `VirtualQuery` 可讀性校驗（已提交、無 `PAGE_GUARD`）後查看最多 512 位元組，ASCII 大小寫不敏感比對行程名稱；
3. **延遲 + 衝突偵測**：注入時只快照入口 5 位元組，2.5 秒後比對；入口未變才安裝，已被其他工具改寫則跳過並寫日誌，避免兩套 Hook 引擎在這個帶堆疊參數的函式上互踩。

### 6. 傳輸層：SETL 補丁

`steamclient64.dll` 中有兩處 `SETL` 決定連線傳輸方式。傳輸模式非 0 時，酬載按模式改寫這兩處指令（同函式內配對定位：恰好各一處 `0F 9C C1` 與 `0F 9C C0` 且全模組唯一）：

| 目標 | 模式 2（UDP） | 其他模式（WebSocket） |
|---|---|---|
| `0F 9C C1`（`setl cl`） | `B1 01 90`（`mov cl, 1; nop`） | `31 C9 90`（`xor ecx, ecx; nop`） |
| `0F 9C C0`（`setl al`） | `B0 01 90`（`mov al, 1; nop`） | `31 C0 90`（`xor eax, eax; nop`） |

模式 0（預設）不改寫。定位或寫入失敗只記日誌，不影響其他 Hook。

模式解析優先順序：命令列 `-udp`/`-forceudp`/`-websocket` → `FAMILYNEXT_TRANSPORT` → `FAMILYNEXT_FORCE_UDP` → 登錄表 `HKCU\Software\FamilyNext\Transport\TransportMode` → 預設 0。

### 7. 內聯 Hook 引擎

實作在 `crates/payload/src/detour.rs`、`module.rs`、`pattern.rs`，只依賴 `iced-x86`（解碼 / 重定位 / 編碼）：

#### 特徵碼定位

- 掃描範圍**只限 PE 可執行節**（解析記憶體中的節表），不盲掃整個映像；
- 以模式中第一個非萬用位元組為**錨點**跳掃；支援 `?` / `??` 萬用字元；
- 每個函式配多套特徵碼（相容不同 Steam 組建），要求**恰好唯一命中**，0 處或 >1 處直接換下一套；
- 特徵碼可能只命中函式體中後段（如回傳片段），用 `.pdata` 異常目錄裡的 `RUNTIME_FUNCTION` 表透過二分搜尋**歸一到函式入口**後再掛鉤。

#### 分層補丁形態

```text
函式入口:  E9 rel32  [多餘位元組填 90 NOP]
              │
              ▼
relay（目標 ±2GB 內）:  FF 25 00 00 00 00 <hook u64>     ← 絕對間接跳轉，不破壞暫存器
trampoline（同頁 +0x10）: 重定位後的原序言指令… + FF 25 00 00 00 00 <target+stolen u64>
```

- 被覆寫的序言指令（累計 ≥ 5 位元組的**整條指令**）由 `iced-x86` 的 `BlockEncoder` 整體重定位到同頁 trampoline；若編碼器回報需要額外重定位，直接拒絕掛鉤並釋放記憶體（寧可不掛，不寫壞目標函式）；
- 多覆寫的位元組填 `NOP` 而非 `CC`，**這是與其他 5 位元組 `E9` 鉤子引擎雙向串鏈的關鍵**：
  - 對方後掛鉤：它把入口的 `E9` 當作一條指令搬進它的 trampoline，其「呼叫原函式」實際跳到我們的 relay → 我們的鉤子 → 我們的 trampoline → 原函式；
  - 對方先掛鉤：我們照常解析它的 `E9` 進 trampoline，入口只改前 5 位元組，保留對方 `target+6` 的恢復點；
- **寫補丁時執行緒安全**：改寫入口前用 `CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD)` 暫停本行程內其他執行緒，寫完立即恢復；
- **狀態探測**：`GET_HOOKS` 不快取安裝結果，而是即時讀取入口機器碼：`E9 → relay 且 relay 指向本 DLL 鉤子` 記為 `1`，指向別處記為 `2`，不是跳轉記為 `0`（配合 `VirtualQuery` 校驗可讀，避免讀到無效位址）。

### 8. 控制面與設定

- 具名管線：`\\.\pipe\FamilyNextUnlocker`，文字行協定
- 命令：`PING`、`GET_STATUS`、`GET_HOOKS`、`SET_PROTECTION`、`SET_SILENT`、`SET_CUSTOM_NAME <bool>`
- 設定：`HKCU\Software\FamilyNextUnlocker`（`ProtectionEnabled` / `SilentMode` / `CustomNameEnabled`，執行時映像為原子布林，熱路徑零鎖零登錄表存取）
- 除錯環境變數：`FAMILYNEXT_LOG`、`FAMILYNEXT_LOG_DIR`、`FAMILYNEXT_TRANSPORT`、`FAMILYNEXT_FORCE_UDP`、`FAMILYNEXT_DISABLE`

完整欄位、預設值、錯誤回應見 **[docs/PROTOCOL.md](docs/PROTOCOL.md)**（中文）。

### 9. 載入器設計

- **行程監視**：`ProcessPollMs`（預設 30ms）列舉行程，用 `(PID, 建立時間)` 去重；每個 PID 獨立執行緒，模組自旋不阻塞其他 PID；
- **注入**：等 `RequireModule`（預設 `steamclient64.dll`）出現 → `OpenProcess` → `VirtualAllocEx` 寫路徑 → `CreateRemoteThread(LoadLibraryW)`；記錄「模組出現 → 注入完成」延遲；
- **延遲注入判定**：首次看到行程時模組已載入且行程已執行超過 `LateInjectWarnMs`（預設 15s）→ 狀態標為「需重啟 Steam」，可選自動重啟；
- **鉤子就緒校驗**：等管線 → `GET_HOOKS` → `check` / `family` 非 0 才算成功；未就緒每 120ms 重試最多 2.5s；未實作 `GET_HOOKS` 的酬載則退回「管線就緒即成功」；
- **備援 DLL 名稱**：`%LOCALAPPDATA%\FamilyNext\FamilyNext.dll` 被執行中的 Steam 行程佔用時，改寫為內容雜湊後綴的 `FamilyNext.<16位hex>.dll` 並注入；模組偵測同時識別兩種名稱，啟動時清理不再被佔用的備援檔案；
- **一鍵重啟 Steam**：`steam.exe -shutdown` → 等 `ShutdownTimeoutMs` →（可選強制終止）→ 重新拉起；被自己拉起的輔助行程會加入忽略集合，不當作注入目標；
- **禁止更新**：寫 / 刪 `steam.cfg`，正確處理唯讀屬性；無權限時透過 `--set-cfg 0|1` 提權輔助實例完成；
- **介面**：cpui 即時模式 UI（深色主題）+ 原生 Win32 系統匣圖示；任何執行緒透過 Waker 喚醒重繪；
- **介面語系**：啟動時按系統 UI 語系在中文 / 英文間自動切換；`FAMILYNEXT_LANG`（`zh` / `en`）優先於 `config.ini` 的 `Language=auto|zh|en`，最後才回落到系統語系。

### 10. 與 OpenSteamTool 核心完美相容

FamilyNext 與 [OpenSteamTool](https://github.com/OpenSteam001/OpenSteamTool/releases) 核心**完美相容，可同時啟用，無需關閉、替換或改名任何一方**：

- **入口共享、邏輯疊加**：OpenSteamTool 使用 Detours 風格 5 位元組 `E9` 跳轉；FamilyNext 的 `detour` 引擎同樣寫 5 位元組 `E9` → relay，並把多餘位元組填 `NOP`。兩邊 trampoline 會**雙向自動串成鉤子鏈**：
  - OpenSteamTool 後掛鉤：它把入口的 `E9` 當作一條指令搬進自己的 trampoline，其「呼叫原函式」實際進入 FamilyNext 的 relay → FamilyNext 鉤子 → trampoline → 原生函式；
  - OpenSteamTool 先掛鉤：FamilyNext 把它的 `E9` 解析進自己的 trampoline（等價於呼叫它的鉤子），入口只改寫前 5 位元組、保留它的恢復點。
- **狀態自我檢查不誤報**：`GET_HOOKS` 回傳 `check=2` / `bbuild=2` / `recv=2` 表示入口目前由 OpenSteamTool 的跳轉佔用，FamilyNext 的邏輯仍在內層執行；載入器對 `check=2` 照常判定「已解鎖」並在日誌備註「由其他模組接管」。
- **敏感函式不互踩**：若 OpenSteamTool 已先掛鉤 `SpawnProcess`，FamilyNext 的延遲衝突偵測會比對入口位元組並自動跳過安裝（`spawn=0`），避免兩套引擎在該函式上互相覆寫。
- **無需附加設定**：不用修改 Steam 目錄下的代理 DLL，也不用調整 OpenSteamTool 的設定；兩者疊加時解鎖邏輯照常運作。單獨執行 FamilyNext 時六個鉤子狀態均為 `1`。

---

## 📁 專案結構

```text
FamilyNext/
├── .github/workflows/build.yml     # CI：fmt → 建置酬載 → clippy → 測試 → 建置載入器 → 驗證 → 發布
├── Cargo.toml                      # Cargo workspace（統一版本 2.0.0 與 release profile）
├── Cargo.lock
├── LICENSE
├── CHANGELOG.md
├── build.bat                       # 本機一鍵建置：酬載 → 複製 DLL → 載入器 → dist
├── docs/
│   ├── logo.svg                    # 專案 logo（README 頂部居中展示）
│   ├── PROTOCOL.md                 # 管線協定 / 登錄表 / 環境變數 / config.ini 參考
│   └── ARCHITECTURE.md             # 模組級架構與關鍵資料結構說明
├── scripts/
│   └── verify.ps1                  # 產物校驗：PE / x64 / .rsrc / 內嵌酬載 / 舊字串檢查 / SHA256
└── crates/
    ├── payload/                    # familynext-payload → FamilyNext.dll（cdylib）
    │   ├── Cargo.toml
    │   ├── README.md               # 酬載模組地圖（全部原始碼公開，MIT）
    │   └── src/
    │       ├── lib.rs              # DllMain、初始化順序、版本與作者常數
    │       ├── config.rs           # HKCU\Software\FamilyNextUnlocker 讀寫 + 原子快取
    │       ├── pipe.rs             # 具名管線控制面（PING / GET_STATUS / GET_HOOKS / SET_*）
    │       ├── module.rs           # PE 可執行節掃描、.pdata 函式入口歸一、多套特徵碼定位
    │       ├── pattern.rs          # 萬用特徵碼解析與錨點掃描
    │       ├── detour.rs           # 5 位元組 E9 + relay + iced-x86 trampoline 內聯 Hook 引擎
    │       ├── transport.rs        # 傳輸模式解析與 SETL 補丁
    │       ├── log.rs              # 按需檔案日誌（預設靜默）
    │       └── hooks/
    │           ├── mod.rs          # Hook 組裝、即時狀態探測、FAMILYNEXT_DISABLE 分組
    │           ├── ownership.rs    # CheckAppOwnership / BIsSubscribedFromFamilySharing
    │           ├── netpacket.rs    # 收發封包改寫（protobuf 線格式 + 環形緩衝 + 版面探測）
    │           └── spawn.rs        # SpawnProcess（組合語言尾跳跳板 + 延遲衝突偵測）
    └── loader/                     # familynext → FamilyNext.exe
        ├── Cargo.toml
        ├── build.rs                # 內嵌酬載解析、圖示 / 版本資源編譯
        ├── assets/                 # app.ico.b64（文字圖示）/ app.rc
        ├── tools/                  # make_icon.py（產生圖示）、rcpp.rs（極簡 RC 預處理器）
        └── src/
            ├── main.rs             # 入口、單一實例、資料目錄、DLL 釋放與備援命名
            ├── app.rs              # 全域狀態、HookState、日誌巨集
            ├── config.rs           # config.ini 讀寫與預設範本
            ├── watcher.rs          # 行程監視、注入時機、GET_HOOKS 判定與重試
            ├── inject.rs           # 注入、管線通訊、狀態確認
            ├── steam.rs            # 定位 / 重啟 Steam、steam.cfg、開機自啟、登錄表初始化
            ├── sys.rs              # 行程 / 模組 / PEB 讀取、路徑工具
            ├── ui.rs               # cpui 介面
            ├── tray.rs             # Win32 系統匣圖示與選單
            ├── i18n.rs             # 中英雙語：語系選擇（環境變數 / config.ini / 系統 UI 語系）與 tr!/trf! 巨集
            ├── logger.rs           # 執行緒安全日誌（記憶體 + 檔案）
            └── icon.rs             # 視窗 / 系統匣圖示載入
```

資料目錄：`%LOCALAPPDATA%\FamilyNext\`（`config.ini`、`FamilyNext.log`、`FamilyNext.dll`、`app.ico`）。

---

## 🔨 從原始碼建置

**需求**：Windows x64、Rust stable（2021 edition）。推薦 MSVC 工具鏈（`rustup default stable-x86_64-pc-windows-msvc`），`rc.exe` 會自動用於編譯圖示 / 版本資源；GNU 工具鏈需要 `windres.exe` 在 `PATH` 中。

**一鍵建置**：

```bat
build.bat
:: 產物：dist\FamilyNext.exe、dist\FamilyNext.dll
```

`build.bat` 依次執行：

1. `cargo build --release -p familynext-payload` → `target\release\FamilyNext.dll`
2. 複製到 `crates\loader\payload\FamilyNext.dll`（供載入器內嵌）
3. `cargo build --release -p familynext` → `target\release\FamilyNext.exe`
4. 複製到 `dist\FamilyNext.exe`、`dist\FamilyNext.dll`

也可以手動分步執行：

```powershell
cargo build --release -p familynext-payload
New-Item -ItemType Directory -Force crates\loader\payload | Out-Null
Copy-Item target\release\FamilyNext.dll crates\loader\payload\FamilyNext.dll
cargo test --workspace --release
cargo build --release -p familynext
.\scripts\verify.ps1 -Exe target\release\FamilyNext.exe -Dll crates\loader\payload\FamilyNext.dll
```

說明：

- 載入器 `build.rs` 按「`FAMILYNEXT_PAYLOAD_DLL` 環境變數 → `crates/loader/payload/FamilyNext.dll` → `target\<profile>\FamilyNext.dll`」尋找酬載，若缺失或比酬載原始碼舊，會自動呼叫 `cargo build --release -p familynext-payload`（獨立 `target/embed` 目錄）再內嵌，所以只跑 `cargo build -p familynext` 也能產出完整 exe；
- 中國大陸網路可複製 `.cargo/config.toml.example` 為 `.cargo/config.toml` 使用 crates.io 鏡像（本機 `.cargo/config.toml` 已被 `.gitignore` 忽略，不會提交）；
- 圖示以文字資源 `crates/loader/assets/app.ico.b64` 提交（建置時由 `build.rs` 解碼到 `OUT_DIR/app.ico`），倉庫不存二進位檔；如需重新產生：`python crates\loader\tools\make_icon.py --output crates\loader\assets\app.ico`（需要 Pillow），再 base64 寫入 `app.ico.b64`；
- GNU 工具鏈下若沒有 `windres.exe`，`build.rs` 會警告並產生無圖示的 exe（功能不受影響）。

---

## ✅ 測試與驗證

| 命令 | 說明 |
|---|---|
| `cargo fmt --all -- --check` | 格式檢查 |
| `cargo clippy --workspace --all-targets --release -- -D warnings` | 全工作區 lint，零警告 |
| `cargo test --workspace --release` | **43 項**測試：酬載 32 項 + 載入器 11 項 |

酬載測試涵蓋：

- 特徵碼解析 / 萬用字元 / 錨點掃描；
- Hook 引擎：序言偷取長度、`E9 → relay` 狀態探測識別（本 DLL / 外部跳轉 / 未掛鉤）；
- `CheckAppOwnership` 候選條件與四個欄位改寫；
- `SpawnProcess` 組合語言跳板：假目標讀取兩個堆疊參數求和，經跳板與攔截路徑往返驗證堆疊不被破壞；
- netpacket：`owner_id` 改寫 / 0 與 1 不改寫 / 混合條目 / 亂碼拒絕 / 整包 `0x2E6` 與 `0x1522` 路徑 / 非法長度拒絕、`target_job_name` 擷取、`running_apps` 剝離、`0x24BD`/`0x24BE` 空酬載重建、環槽輪轉；
- 傳輸模式字串與命令列優先順序；
- 管線命令解析 / 狀態與錯誤應答；
- **真實 `steamclient64.dll` 回歸**（`real_steamclient_patterns`）：自動讀取 `C:\Program Files (x86)\Steam\steamclient64.dll`（不存在則略過；也可用 `FAMILYNEXT_STEAMCLIENT` 指定路徑），驗證六個鉤子目標與 SETL 配對全部唯一定位。

載入器測試涵蓋：管線路徑歸一化、`GET_HOOKS` 應答解析與 `HookVerdict` 判定（含 `check=2` 相容與 `check=1 family=0` 中間態）、`ReadyPipe` 非法值遷移並回寫、合法值不改寫、預設範本往返、中英語系選擇（標籤解析、系統語系映射、環境變數 / 設定 / 系統優先順序、`tr!` / `trf!` 隨語系切換）與 `Language` 鍵解析。

`scripts/verify.ps1` 校驗：DOS/PE 標頭、x64 架構、`.rsrc` 資源節存在、內嵌 DLL 位元組完整、二進位中不含歷史遺留名稱、輸出大小與 SHA256。

> 鉤子定位依賴目前 Steam 組建的特徵碼。Steam 更新後若某個模式失配，對應鉤子狀態為 `0` 並在日誌寫明原因，其餘鉤子與控制面不受影響——屆時按新版本 `steamclient64.dll` 更新 `crates/payload/src/hooks/*` 裡的特徵碼即可。

---

## 🩺 日誌與排錯

載入器日誌位於 `%LOCALAPPDATA%\FamilyNext\FamilyNext.log`（介面「開啟日誌」可直接開啟）。介面與日誌文字跟隨系統語系（中文 / 英文）；下表以中文介面為例。

| 日誌 / 狀態 | 含義 |
|---|---|
| `已解锁 Steam · PID x · 注入延迟 N ms · 钩子 check=1 family=1 spawn=0 …` | 正常完成注入；`spawn=0` 常見（延遲安裝未到或被其他工具佔用） |
| `CheckAppOwnership 由其它模块接管`（`check=2`） | OpenSteamTool 等工具先佔了入口，兩層鉤子已串鏈，仍判定成功 |
| `PID x 已解锁，跳过` | 該 Steam 行程裡已有酬載 |
| `⚠ PID x 注入偏晚（已运行 N s）…` | 注入偏晚可能未生效 → 點「重啟 Steam」 |
| `PID x 钩子未就位（check=a family=b）` | 管線已就緒但核心鉤子未安裝 → 查看酬載日誌中的特徵碼提示 |
| `PID x 注入失败：…` | 檢查是否與 Steam 同權限執行（管理員） |
| `PID x 注入后未找到模块` | 酬載未成功載入；檢查防毒軟體攔截或 DLL 釋放失敗 |

**開啟酬載日誌**（排錯用）：設定使用者環境變數 `FAMILYNEXT_LOG=%LOCALAPPDATA%\FamilyNext\payload.log`，重啟 FamilyNext 與 Steam。日誌會列出：版本、設定、每個特徵碼的定位位址、每個 Hook 的安裝 / 跳過原因、`钩子状态: check=… family=… spawn=… bbuild=… udpq=… recv=…`、傳輸模式與補丁結果、`RecvPkt 报文对象布局探测成功: buf=+0x10, len=+0x18` 等。

**`GET_HOOKS` 各欄位怎麼讀**

| 欄位 | 0 | 1 | 2 |
|---|---|---|---|
| `check` / `family` | 未掛鉤（解鎖核心缺失） | 本 DLL 生效 | 其他模組接管（仍可解鎖） |
| `spawn` | 未掛鉤 / 延遲安裝尚未成功 / 被跳過 | 本 DLL 生效 | 其他模組接管 |
| `bbuild` / `udpq` / `recv` | 出站 / 入站封包改寫未生效 | 本 DLL 生效 | 其他模組接管 |
| `transport` | 預設（不改寫） | WebSocket（SETL 強制假） | UDP（SETL 強制真） |

**常見問題**

- **被另一名家庭成員佔用要求停止遊玩？** 確認 `bbuild`、`udpq`、`recv` 至少不全為 0；若三者全是 0，說明 netpacket 特徵碼失配或 `FAMILYNEXT_DISABLE` 包含 `netpacket`；
- **與 OpenSteamTool 同時使用？** 完美相容、無需關閉任意一方：OpenSteamTool 接管入口時 `check=2` 屬正常，兩層鉤子自動串鏈疊加生效；`spawn=0` 是衝突偵測主動避讓，也屬正常；
- **Steam 更新後失效？** 點「禁止 Steam 更新」寫入 `steam.cfg` 可阻止自動更新；已更新則需等待特徵碼適配；
- **點擊開始遊戲閃退？** 確認使用的是新版 `FamilyNext.exe`（`SpawnProcess` 已改為組合語言跳板 + 延遲衝突偵測）；
- **檔案殘留**：歷史遺留的 `FamilyNext.<hash>.dll` 備援檔案會在下次啟動自動清理；`%LOCALAPPDATA%\FamilyNext\` 整個刪除也不影響，重新執行會重建。

---

## 📄 授權條款

本專案以 [MIT License](LICENSE) 完全開源：載入器（`crates/loader`）與解鎖核心（`crates/payload`，`FamilyNext.dll` 的全部原始碼）採用同一授權，可自由使用、修改、散布與商用，僅需保留著作權與授權聲明。

- 介面程式庫：[cpui](https://github.com/DEEIX-AI/cpui)（Apache-2.0）。
- 反組譯 / 重定位：[iced-x86](https://github.com/icedland/iced-x86)（MIT）。
- Windows API 繫結：[windows-rs](https://github.com/microsoft/windows-rs)（MIT / Apache-2.0）。

---

**Family Next** · 純 Rust 實作 · 讓家庭共享更簡單
