<p align="center">
  <img src="docs/logo.svg" alt="Family Next logo" width="140" />
</p>

<h1 align="center">Family Next</h1>

<p align="center"><strong>Steam Family Library Sharing unlocker · Windows x64 · Pure Rust</strong></p>

<p align="center">
  <a href="https://github.com/Auk1sa/FamilyNext/releases/latest"><img src="https://img.shields.io/github/v/release/Auk1sa/FamilyNext?style=flat-square" alt="Release" /></a>
  <img src="https://img.shields.io/badge/Platform-Windows%20x64-0078d4?style=flat-square" alt="Platform: Windows x64" />
  <img src="https://img.shields.io/badge/Rust-2021-orange?style=flat-square&logo=rust" alt="Rust 2021" />
  <img src="https://img.shields.io/badge/License-MIT-green?style=flat-square" alt="License: MIT" />
</p>

<p align="center">
  <a href="README.md">简体中文</a> ·
  <strong>English</strong> ·
  <a href="README.zh-TW.md">繁體中文</a> ·
  <a href="README.ja.md">日本語</a> ·
  <a href="README.ko.md">한국어</a> ·
  <a href="README.ru.md">Русский</a>
</p>

**Play the same shared game with your family at the same time.** A single `FamilyNext.exe`, double-click and go: it injects the unlock core into the Steam process and lifts Family Sharing restrictions with three layers working together — authorization checks, network packets, and the transport layer. It lives in the tray, verifies its own status, and restarts Steam with one click — no Python, no VC runtime, no other components to install.

> **Fully open source (MIT)**: both the loader (`crates/loader`) and the unlock core (`crates/payload`, i.e. the complete source of `FamilyNext.dll`) live in this repository under the same MIT license, with no closed-source binary components.
>
> This project is for study and reverse-engineering research only. Modifying Steam client behavior may violate the Steam Subscriber Agreement; evaluate the risks yourself and support genuine copies.

> This English version is provided for convenience. If anything differs from the Chinese original, the Chinese [README](README.md) prevails. `docs/PROTOCOL.md` and `docs/ARCHITECTURE.md` are currently available in Chinese only.

---

## Contents

- [✨ Features](#-features)
- [🚀 Quick Start](#-quick-start)
- [🧠 How It Works](#-how-it-works)
  - [Overall Architecture](#1-overall-architecture)
  - [Injection and Initialization Timeline](#2-injection-and-initialization-timeline)
  - [Authorization Layer: Two package Hooks](#3-authorization-layer-two-package-hooks)
  - [Network Packet Layer: Four netpacket Hooks](#4-network-packet-layer-four-netpacket-hooks)
  - [Misc Layer: SpawnProcess](#5-misc-layer-spawnprocess)
  - [Transport Layer: SETL Patches](#6-transport-layer-setl-patches)
  - [Inline Hook Engine](#7-inline-hook-engine)
  - [Control Plane and Configuration](#8-control-plane-and-configuration)
  - [Loader Design](#9-loader-design)
  - [Full Compatibility with the OpenSteamTool Core](#10-full-compatibility-with-the-opensteamtool-core)
- [📁 Project Structure](#-project-structure)
- [🔨 Building from Source](#-building-from-source)
- [✅ Testing and Verification](#-testing-and-verification)
- [🩺 Logs and Troubleshooting](#-logs-and-troubleshooting)
- [📄 License](#-license)

---

## ✨ Features

- 👥 **Family members play simultaneously**: lifts the "one player at a time" limit of Family Sharing so multiple accounts can run the same shared-library game at once
- 🧠 **Three-layer coordinated unlock**: authorization checks (`CheckAppOwnership` / `BIsSubscribedFromFamilySharing`) + network packets (four send/receive netpacket hooks) + transport-layer patches. Any single layer is not enough; all three together are stable
- 🤝 **Fully compatible with the OpenSteamTool core**: the custom 5-byte `E9` layered hook engine chains bidirectionally with Detours-style [OpenSteamTool](https://github.com/OpenSteam001/OpenSteamTool/releases); both can be enabled at the same time without disabling either side. `check=2` means its jump owns the entry — this tool's logic still runs in the inner layer and stacks on top
- 🩺 **Honest, queryable status**: a new read-only `GET_HOOKS` protocol; the loader decides "unlocked" from the **live hook state** rather than injection alone; all six hooks are reported individually
- 🚀 **Inject before sign-in**: watches `steam.exe` and injects the moment `steamclient64.dll` loads (measured 9–12 ms)
- 🔔 **Late-injection warning**: when injecting into a Steam that has been running for a while, the status bar says "restart Steam required" instead of pretending success; optional auto-restart
- 🖥️ **Native mini UI + tray residency**: cpui immediate-mode dark UI, three toggle cards, live log panel, one-click Steam restart
- 🌐 **Bilingual UI and logs (Chinese / English)**: interface and log texts ship in Chinese and English and switch automatically at startup to follow the system UI language (Chinese systems get Chinese, everything else English); override with `FAMILYNEXT_LANG=zh|en` or `Language=` in `config.ini`
- 🚫 **Block Steam updates**: writes `steam.cfg` (handles read-only files and elevation properly) so client updates don't invalidate the signatures
- 🧩 **Single self-contained file**: payload, icon, and version info are all embedded in `FamilyNext.exe`; a standalone `FamilyNext.dll` build is also provided
- 📖 **Fully open source (MIT)**: loader and unlock core (`FamilyNext.dll`) are completely public in one repository under one license — audit, modify, and redistribute freely
- 🛠️ **Engineering**: Cargo workspace, 32 + 11 unit tests, regression tests against real `steamclient64.dll` signatures, GitHub Actions (fmt / clippy / test / verify / release)

---

## 🚀 Quick Start

1. Go to [Releases](https://github.com/Auk1sa/FamilyNext/releases/latest) and download (pick one or both):
   - `FamilyNext.exe` (~5 MB, single self-contained file with the DLL embedded) — drop it anywhere and double-click
   - `FamilyNext.dll` (~0.65 MB, standalone build of the same open-source payload) — for debugging or further development; using it alone requires injecting it into the Steam process yourself
2. Keep **Unlock Family Library** enabled and click **Restart Steam** (or start this tool before Steam)
3. Done when the log shows this line:

```text
已解锁 Steam · PID 12345 · 注入延迟 10 ms · 钩子 check=1 family=1 spawn=0
```

> Requires **Windows 10 / 11 (64-bit)**. If Steam runs as administrator, this tool needs administrator rights too.
> On first run SmartScreen may say "Windows protected your PC" — click "More info → Run anyway" (the binary is not code-signed).
> The UI and logs follow the system UI language (Chinese / English; other system languages fall back to English).

**UI toggles**

| Toggle | Effect |
|---|---|
| Unlock Family Library | Master switch for injecting the embedded payload |
| Unlock with Steam startup | Launch at login (`--startup` hides the window, tray only) |
| Block Steam updates | Writes `steam.cfg`, effective after restarting Steam |

**Tray menu**: Show main window / Open logs / Exit.

---

## 🧠 How It Works

### 1. Overall Architecture

```mermaid
flowchart TB
    subgraph Loader["FamilyNext.exe (loader / manager)"]
        W["Watcher<br/>watch steam.exe"] --> I["Injector<br/>CreateRemoteThread + LoadLibraryW"]
        UI["cpui UI / tray / logs"]
        PC["Pipe client<br/>GET_HOOKS / GET_STATUS / SET_*"]
    end

    subgraph Steam["steam.exe (Steam client process)"]
        SC["steamclient64.dll"]
        subgraph Payload["FamilyNext.dll (unlock core)"]
            INIT["fn-init thread<br/>config → signatures → hooks → transport patch → pipe"]
            PIPE["Named pipe server<br/>\\.\pipe\FamilyNextUnlocker"]
            subgraph Hooks["Six inline hooks"]
                H1["CheckAppOwnership"]
                H2["BIsSubscribedFromFamilySharing"]
                H3["SpawnProcess"]
                H4["BBuildAndAsyncSendFrame"]
                H5["UdpQueueEncrypt"]
                H6["RecvPkt"]
            end
            TP["SETL transport patches"]
        end
    end

    I -->|"inject LoadLibraryW"| SC
    SC --- Payload
    PC -->|"query status / toggles"| PIPE
    INIT --> Hooks
    INIT --> TP
```

The project consists of two crates:

- **`crates/loader` (`familynext` → `FamilyNext.exe`)**: the user-facing layer. Finds Steam, injects the DLL, waits for and verifies hook readiness, renders the UI and tray, writes `steam.cfg`, manages launch at login.
- **`crates/payload` (`familynext-payload` → `FamilyNext.dll`)**: the core injected into the Steam process. Signature location, inline hooks, packet rewriting, transport patches, and the named-pipe control plane.

### 2. Injection and Initialization Timeline

```mermaid
sequenceDiagram
    participant L as FamilyNext.exe
    participant S as steam.exe
    participant D as FamilyNext.dll

    L->>L: Start: extract embedded DLL to %LOCALAPPDATA%\FamilyNext
    loop enumerate processes every 30ms
        L->>S: discover new steam.exe (PID + creation time)
    end
    L->>S: wait for steamclient64.dll to load (1ms spin, direct PEB read)
    L->>S: OpenProcess → VirtualAllocEx → CreateRemoteThread(LoadLibraryW)
    S->>D: DllMain: disable thread callbacks, start fn-init thread
    D->>D: read registry config → locate steamclient64.dll
    D->>D: signature scan → install package / netpacket hooks → SETL transport patches
    D->>D: start the named pipe server last
    L->>D: wait for pipe → GET_HOOKS (retry every 120ms, up to 2.5s)
    D-->>L: OK version=2.0.0 check=1 family=1 spawn=0 bbuild=1 udpq=1 recv=1 transport=0
    L-->>L: check and family non-zero → "Steam unlocked", GET_STATUS / SET_* sync toggles
```

A few key points:

- **DllMain does no heavy lifting**: inside the loader lock it only disables thread callbacks and starts the `fn-init` thread, avoiding deadlocks;
- **Initialization order**: config → signatures → hooks → transport patch → **finally** the pipe. Once the pipe accepts connections, hook installation is complete; a `GET_HOOKS` query never sees a half-installed state;
- **Delayed `SpawnProcess` install**: injection only snapshots the first 5 entry bytes; 2.5 seconds later it checks whether another tool rewrote the entry, and installs only if it is untouched (see [Misc Layer](#5-misc-layer-spawnprocess));
- **Pipe ready ≠ unlocked**: the loader only trusts non-zero `check` and `family` in `GET_HOOKS`; `check=2` means the entry is owned by another module's jump — also treated as success, with a note in the log.

### 3. Authorization Layer: Two package Hooks

Steam decides "can the current account run this app" via authorization queries in `steamclient64.dll`. The payload installs two inline hooks:

#### 3.1 `CheckAppOwnership(self, appId, info: *mut AppOwnershipInfo, arg4) -> bool`

1. Call the original function first and store its result in `dil` (it may already have filled the struct)
2. If `info` is non-null and `ProtectionEnabled` is true, check the unlock condition:

```text
(info[0x35] != 0 || info[0x31] != 0)
    && *(u32 *)(info + 0x14) >= 1
    && info[0x25] == 0
```

3. On a hit, **rewrite `info` in place** and force the return value to `1`:

| Offset | Size | Written value |
|---|---|---|
| `+0x2B` | `u16` | `0` |
| `+0x31` | `u8` | `0` |
| `+0x24` | `u8` | `1` |
| `+0x04` | `u32` | `4` |

Meaning: rewrite the "family-sharing loan / restricted license" result into "owned by this account and usable", so whatever Steam reads from the struct afterwards is a valid license. With `ProtectionEnabled=0` the original result is returned unchanged.

#### 3.2 `BIsSubscribedFromFamilySharing(a, b, c, d) -> bool`

```text
if b != 0: return 0        // short-circuit to false without calling the original
else:      return original(a, 0, c, d)
```

Steam uses this to tell whether an app is running as a "family-sharing loan". When `b` is non-zero (we are in a shared-loan check context) it returns `false` directly, so later stages no longer treat it as a restricted borrowed copy; with `b == 0` behavior matches the original.

> Both hooks work together: the first makes the client believe the license is valid, the second cuts off the "this is borrowed" branch. Neither alone is enough.

### 4. Network Packet Layer: Four netpacket Hooks

Even if local authorization passes, the Steam backend still enforces "shared library concurrency" by sending lock / stop-playing instructions: **while another family member is running your shared game, the server tells you it is "in use" or asks you to stop**. The payload rewrites packets at the application layer along the send/receive paths of `steamclient64.dll`.

Common packet format (Steam internal netpacket):

```text
[ u32 header: top bit = 1 means a proto header follows; low 31 bits = msgtype ]
[ u32 proto header length ]
[ proto header (CMsgProtoBufHeader) ]
[ protobuf payload ]
```

#### 4.1 Send Direction (outbound)

Two send entry points are hooked:

| Hooked function | Callback | Notes |
|---|---|---|
| `BBuildAndAsyncSendFrame` | `bbuild_hook` | only handles the channel where the 2nd argument `dl == 2` |
| `UdpQueueEncrypt` | `udpq_hook` | UDP send path |

On a matching msgtype, rewrite:

| msgtype | Message | Handling |
|---|---|---|
| `0x2E6` (742) | `ClientGamesPlayed` | parse `CMsgClientGamesPlayed` (`games_played` is field 1, repeated) |
| `0x1522` (5410) | `ClientGamesPlayedWithDataBlob` | same (data-blob variant) |

For each `GamePlayed`, rewrite **`owner_id` (field 12)** from a SteamID `> 1` to `1`:

- When Steam reports "playing a shared game", `owner_id` carries the **lender / owner SteamID**; the backend uses it to detect a "loan" and count concurrency;
- With `1` (treated as owned), the backend no longer counts this session toward Family Sharing concurrency;
- All other fields are preserved byte for byte; if parsing fails, the original packet passes through untouched.

#### 4.2 Receive Direction (inbound)

`RecvPkt` is hooked (callback `recv_hook`); what arrives is not a raw buffer but Steam's packet object. Three msgtype families are rewritten:

| msgtype | Message | Handling |
|---|---|---|
| `0x24BD` (9405) | `ClientSharedLibraryLockStatus` | empty the payload (keep msgtype and proto header) → the client no longer shows "shared library in use / locked" |
| `0x24BE` (9406) | `ClientSharedLibraryStopPlaying` | empty the payload → the client never receives the "stop playing" instruction and is not kicked offline |
| `0x92 / 0x93 / 0x98` | `ServiceMethod` / `Response` / `SendToClient` | if the proto header's `target_job_name` (field 12) contains `NotifyRunningApps`, strip the whole `running_apps` (field 2, repeated) list from `CFamilyGroupsClient_NotifyRunningApps_Notification` |

`NotifyRunningApps` is the notification family clients exchange to report "which shared games are running". With `running_apps` stripped, other family members (including the lender) cannot see that you are running this game, so neither "lender locked out" nor "borrower blocked" is triggered; the effect is that the client "believes no sharing rule is in force".

#### 4.3 Implementation Notes

- **Toggle semantics**: outbound rewriting is gated by `ProtectionEnabled`; inbound rewriting by `ProtectionEnabled || SilentMode`;
- **Ring buffer against UAF**: rewritten packets go into an 8-slot ring buffer (≤ `0x100400` bytes per slot, one ring per direction) so the new buffer stays valid throughout async sends and later processing;
- **Runtime probing of packet object layout**: the `(buffer pointer, length)` offsets inside the `RecvPkt` packet object may change between Steam builds; `recv_layout` probes and caches from `{0x10, 8, 0x18, 0x20, 0x28}` using conservative checks (committed readable memory, msgtype range, valid proto header length, etc.);
- **Hand-written protobuf wire format**: no protobuf runtime is pulled in; varint / length-delimited parsing and re-encoding are implemented by hand so only the target fields change and every other byte is preserved.

### 5. Misc Layer: `SpawnProcess`

Intercepts process launches whose name contains `gameoverlayui.exe` (Steam overlay UI) or `steamerrorreporter` (error reporter); a match returns `0` without launching, and all other requests are forwarded to the original function.

Three pitfalls this hook has to handle:

1. **Stack arguments**: besides 4 register arguments, `SpawnProcess` takes 7 stack arguments (starting at `[entry rsp+0x28]`). If a Rust hook simply `call`s the trampoline, the original function sees an RSP raised by the hook's stack frame and every stack argument is misaligned. The entry therefore points at an **assembly tail-jump thunk**:

   ```text
   push rcx / rdx / r8 / r9
   sub rsp, 0x28 ; 16-byte alignment + 0x20 shadow space
   call fn_spawn_decide
   add rsp, 0x28
   pop r9 / r8 / rdx / rcx
   test al, al
   jne  block
   jmp qword ptr [SPAWN_ORIG_TRAMP]   ; allow: stack and home space untouched
   block: xor eax, eax; ret           ; block
   ```

2. **Conservative matching**: no reliance on the internal argument struct layout; for each of the 4 register arguments do a `VirtualQuery` readability check (committed, no `PAGE_GUARD`), then inspect up to 512 bytes with ASCII case-insensitive process-name matching;
3. **Delay + conflict detection**: injection only snapshots the first 5 entry bytes and compares 2.5 s later; it installs only if the entry is unchanged and skips with a log line if another tool has rewritten it, so two hook engines never trample each other on this function with stack arguments.

### 6. Transport Layer: SETL Patches

Two `SETL` sites in `steamclient64.dll` decide the connection transport. When the transport mode is non-zero, the payload rewrites both instructions according to the mode (located as a pair within the same function: exactly one `0F 9C C1` and one `0F 9C C0` each, unique across the module):

| Target | Mode 2 (UDP) | Other modes (WebSocket) |
|---|---|---|
| `0F 9C C1` (`setl cl`) | `B1 01 90` (`mov cl, 1; nop`) | `31 C9 90` (`xor ecx, ecx; nop`) |
| `0F 9C C0` (`setl al`) | `B0 01 90` (`mov al, 1; nop`) | `31 C0 90` (`xor eax, eax; nop`) |

Mode 0 (default) leaves them untouched. Locate or write failures are only logged and do not affect other hooks.

Mode resolution priority: command line `-udp`/`-forceudp`/`-websocket` → `FAMILYNEXT_TRANSPORT` → `FAMILYNEXT_FORCE_UDP` → registry `HKCU\Software\FamilyNext\Transport\TransportMode` → default 0.

### 7. Inline Hook Engine

Implemented in `crates/payload/src/detour.rs`, `module.rs`, and `pattern.rs`; the only dependency is `iced-x86` (decode / relocate / encode):

#### Signature Location

- The scan range is **limited to PE executable sections** (section table parsed from memory); the whole image is never blind-scanned;
- Anchor scanning starts at the first non-wildcard byte of the pattern; `?` / `??` wildcards are supported;
- Each function has multiple signatures (for different Steam builds); a signature must have **exactly one match** — 0 or >1 matches moves on to the next signature;
- A signature may only match the middle or tail of a function body (e.g. a return fragment); the `RUNTIME_FUNCTION` table in the `.pdata` exception directory is binary-searched to **normalize to the function entry** before hooking.

#### Layered Patch Shape

```text
function entry:  E9 rel32  [extra bytes padded with 90 NOP]
              │
              ▼
relay (within ±2GB of target):  FF 25 00 00 00 00 <hook u64>     ← absolute indirect jump, no register clobbered
trampoline (same page +0x10): relocated original prologue… + FF 25 00 00 00 00 <target+stolen u64>
```

- Stolen prologue instructions (whole instructions totaling ≥ 5 bytes) are relocated as a block by `iced-x86`'s `BlockEncoder` into the same-page trampoline; if the encoder reports that extra relocations are needed, hooking is refused and the memory released (better no hook than a corrupted target function);
- Extra overwritten bytes are filled with `NOP`, not `CC` — **this is the key to bidirectional chaining with other 5-byte `E9` hook engines**:
  - Other tool hooks later: it moves the entry `E9` as a single instruction into its trampoline, and its "call original" actually jumps to our relay → our hook → our trampoline → original function;
  - Other tool hooks first: we decode its `E9` into our trampoline as usual and only rewrite the first 5 bytes of the entry, preserving its `target+6` resume point;
- **Thread safety while patching**: before rewriting the entry, other threads in the process are suspended via `CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD)` and resumed right after the write;
- **Status probing**: `GET_HOOKS` does not cache install results; it reads the entry machine code live: `E9 → relay where relay points at this DLL's hook` = `1`, pointing elsewhere = `2`, not a jump = `0` (with `VirtualQuery` readability validation to avoid dereferencing invalid addresses).

### 8. Control Plane and Configuration

- Named pipe: `\\.\pipe\FamilyNextUnlocker`, line-based text protocol
- Commands: `PING`, `GET_STATUS`, `GET_HOOKS`, `SET_PROTECTION`, `SET_SILENT`, `SET_CUSTOM_NAME <bool>`
- Configuration: `HKCU\Software\FamilyNextUnlocker` (`ProtectionEnabled` / `SilentMode` / `CustomNameEnabled`; mirrored at runtime as atomics — zero locks, zero registry access on hot paths)
- Debug environment variables: `FAMILYNEXT_LOG`, `FAMILYNEXT_LOG_DIR`, `FAMILYNEXT_TRANSPORT`, `FAMILYNEXT_FORCE_UDP`, `FAMILYNEXT_DISABLE`

Full fields, defaults, and error responses: **[docs/PROTOCOL.md](docs/PROTOCOL.md)** (currently in Chinese).

### 9. Loader Design

- **Process watching**: `ProcessPollMs` (default 30ms) process enumeration deduplicated by `(PID, creation time)`; a dedicated thread per PID so module spinning doesn't block other PIDs;
- **Injection**: wait for `RequireModule` (default `steamclient64.dll`) → `OpenProcess` → `VirtualAllocEx` writes the path → `CreateRemoteThread(LoadLibraryW)`; records the "module appeared → injection done" latency;
- **Late-injection detection**: if the module is already loaded when a process is first seen and the process has been running longer than `LateInjectWarnMs` (default 15s) → status becomes "Steam restart required", optional auto-restart;
- **Hook readiness check**: wait for the pipe → `GET_HOOKS` → success only when `check` / `family` are non-zero; retries every 120ms up to 2.5s; payloads without `GET_HOOKS` fall back to "pipe ready = success";
- **Fallback DLL name**: when `%LOCALAPPDATA%\FamilyNext\FamilyNext.dll` is locked by a running Steam process, it is written as `FamilyNext.<16-hex>.dll` with a content-hash suffix and injected; module detection recognizes both names, and fallback files that are no longer locked are cleaned up at startup;
- **One-click Steam restart**: `steam.exe -shutdown` → wait `ShutdownTimeoutMs` → (optional force kill) → relaunch; helper processes launched by the tool itself are added to an ignore set and not treated as injection targets;
- **Block updates**: write / delete `steam.cfg` with read-only handling; when lacking permission, a `--set-cfg 0|1` elevated helper instance performs it;
- **UI**: cpui immediate-mode UI (dark theme) + native Win32 tray icon; any thread wakes a redraw through a Waker;
- **UI language**: switches automatically between Chinese and English from the system UI language at startup; `FAMILYNEXT_LANG` (`zh` / `en`) overrides `Language=auto|zh|en` in `config.ini`, which overrides the system language.

### 10. Full Compatibility with the OpenSteamTool Core

FamilyNext and the [OpenSteamTool](https://github.com/OpenSteam001/OpenSteamTool/releases) core are **fully compatible and can run together — there is no need to disable, replace, or rename either side**:

- **Shared entry, stacked logic**: OpenSteamTool uses a Detours-style 5-byte `E9` jump; FamilyNext's `detour` engine also writes a 5-byte `E9` → relay and pads the extra bytes with `NOP`. The two trampolines **automatically chain in both directions**:
  - OpenSteamTool hooks later: it moves the entry `E9` as a single instruction into its trampoline, and its "call original" actually enters FamilyNext's relay → FamilyNext hook → trampoline → original function;
  - OpenSteamTool hooks first: FamilyNext decodes its `E9` into its own trampoline (equivalent to calling its hook), rewrites only the first 5 bytes, and preserves its recovery point.
- **Status self-check does not misreport**: `GET_HOOKS` returning `check=2` / `bbuild=2` / `recv=2` means the entry is currently owned by OpenSteamTool's jump while FamilyNext's logic still runs in the inner layer; the loader treats `check=2` as "unlocked" and notes "taken over by another module" in the log.
- **Sensitive functions don't collide**: if OpenSteamTool hooked `SpawnProcess` first, FamilyNext's delayed conflict check compares the entry bytes and skips installation (`spawn=0`), avoiding mutual overwrite on that function.
- **No extra configuration**: no proxy DLL modifications in the Steam directory, no OpenSteamTool setting changes; unlocking keeps working when both are loaded. When FamilyNext runs alone, all six hooks report `1`.

---

## 📁 Project Structure

```text
FamilyNext/
├── .github/workflows/build.yml     # CI: fmt → build payload → clippy → test → build loader → verify → release
├── Cargo.toml                      # Cargo workspace (shared version 2.0.0 and release profile)
├── Cargo.lock
├── LICENSE
├── CHANGELOG.md
├── build.bat                       # Local one-step build: payload → copy DLL → loader → dist
├── docs/
│   ├── logo.svg                    # Project logo (centered at the top of the README)
│   ├── PROTOCOL.md                 # Pipe protocol / registry / env vars / config.ini reference
│   └── ARCHITECTURE.md             # Module-level architecture and key data structures
├── scripts/
│   └── verify.ps1                  # Artifact checks: PE / x64 / .rsrc / embedded payload / legacy strings / SHA256
└── crates/
    ├── payload/                    # familynext-payload → FamilyNext.dll (cdylib)
    │   ├── Cargo.toml
    │   ├── README.md               # Payload module map (all source public, MIT)
    │   └── src/
    │       ├── lib.rs              # DllMain, init order, version and author constants
    │       ├── config.rs           # HKCU\Software\FamilyNextUnlocker read/write + atomic cache
    │       ├── pipe.rs             # Named-pipe control plane (PING / GET_STATUS / GET_HOOKS / SET_*)
    │       ├── module.rs           # PE executable section scan, .pdata function-entry normalization, signatures
    │       ├── pattern.rs          # Wildcard signature parsing and anchor scanning
    │       ├── detour.rs           # 5-byte E9 + relay + iced-x86 trampoline inline hook engine
    │       ├── transport.rs        # Transport mode resolution and SETL patches
    │       ├── log.rs              # On-demand file logging (silent by default)
    │       └── hooks/
    │           ├── mod.rs          # Hook assembly, live status probing, FAMILYNEXT_DISABLE groups
    │           ├── ownership.rs    # CheckAppOwnership / BIsSubscribedFromFamilySharing
    │           ├── netpacket.rs    # Send/receive packet rewriting (protobuf wire format + ring buffer + layout probing)
    │           └── spawn.rs        # SpawnProcess (assembly tail-jump thunk + delayed conflict detection)
    └── loader/                     # familynext → FamilyNext.exe
        ├── Cargo.toml
        ├── build.rs                # Embedded payload resolution, icon / version resource compilation
        ├── assets/                 # app.ico.b64 (text icon) / app.rc
        ├── tools/                  # make_icon.py (icon generator), rcpp.rs (minimal RC preprocessor)
        └── src/
            ├── main.rs             # Entry point, single instance, data dir, DLL extraction and fallback naming
            ├── app.rs              # Global state, HookState, logging macros
            ├── config.rs           # config.ini read/write and default template
            ├── watcher.rs          # Process watching, injection timing, GET_HOOKS verdict and retry
            ├── inject.rs           # Injection, pipe communication, status confirmation
            ├── steam.rs            # Locate / restart Steam, steam.cfg, launch at login, registry init
            ├── sys.rs              # Process / module / PEB reads, path helpers
            ├── ui.rs               # cpui UI
            ├── tray.rs             # Win32 tray icon and menu
            ├── i18n.rs             # Bilingual UI: language selection (env / config.ini / system UI language) and tr!/trf! macros
            ├── logger.rs           # Thread-safe logging (memory + file)
            └── icon.rs             # Window / tray icon loading
```

Data directory: `%LOCALAPPDATA%\FamilyNext\` (`config.ini`, `FamilyNext.log`, `FamilyNext.dll`, `app.ico`).

---

## 🔨 Building from Source

**Requirements**: Windows x64, Rust stable (2021 edition). The MSVC toolchain is recommended (`rustup default stable-x86_64-pc-windows-msvc`); `rc.exe` is used automatically to compile the icon / version resource. The GNU toolchain needs `windres.exe` on `PATH`.

**One-step build**:

```bat
build.bat
:: outputs: dist\FamilyNext.exe, dist\FamilyNext.dll
```

`build.bat` runs in order:

1. `cargo build --release -p familynext-payload` → `target\release\FamilyNext.dll`
2. copy to `crates\loader\payload\FamilyNext.dll` (for the loader to embed)
3. `cargo build --release -p familynext` → `target\release\FamilyNext.exe`
4. copy to `dist\FamilyNext.exe`, `dist\FamilyNext.dll`

Or run the steps manually:

```powershell
cargo build --release -p familynext-payload
New-Item -ItemType Directory -Force crates\loader\payload | Out-Null
Copy-Item target\release\FamilyNext.dll crates\loader\payload\FamilyNext.dll
cargo test --workspace --release
cargo build --release -p familynext
.\scripts\verify.ps1 -Exe target\release\FamilyNext.exe -Dll crates\loader\payload\FamilyNext.dll
```

Notes:

- The loader's `build.rs` looks up the payload in the order "`FAMILYNEXT_PAYLOAD_DLL` env var → `crates/loader/payload/FamilyNext.dll` → `target\<profile>\FamilyNext.dll`". If missing or older than the payload source, it automatically runs `cargo build --release -p familynext-payload` (separate `target/embed` directory) and embeds the result, so `cargo build -p familynext` alone produces a complete exe;
- In mainland China, copy `.cargo/config.toml.example` to `.cargo/config.toml` to use a crates.io mirror (the local `.cargo/config.toml` is git-ignored and never committed);
- The icon is committed as the text resource `crates/loader/assets/app.ico.b64` (`build.rs` decodes it to `OUT_DIR/app.ico` at build time); the repository stores no binaries. To regenerate: `python crates\loader\tools\make_icon.py --output crates\loader\assets\app.ico` (requires Pillow), then base64-encode it into `app.ico.b64`;
- Under the GNU toolchain without `windres.exe`, `build.rs` warns and produces an icon-less exe (functionality unaffected).

---

## ✅ Testing and Verification

| Command | Purpose |
|---|---|
| `cargo fmt --all -- --check` | Formatting check |
| `cargo clippy --workspace --all-targets --release -- -D warnings` | Workspace-wide lints, zero warnings |
| `cargo test --workspace --release` | **43 tests**: 32 payload + 11 loader |

Payload test coverage:

- Signature parsing / wildcards / anchor scanning;
- Hook engine: prologue stolen length, `E9 → relay` status detection (this DLL / foreign jump / not hooked);
- `CheckAppOwnership` candidate condition and the four field writes;
- `SpawnProcess` assembly thunk: a fake target reads two stack arguments and sums them; the round trip through the thunk and the block path verifies the stack stays intact;
- netpacket: `owner_id` rewrite / 0 and 1 left alone / mixed entries / garbage rejected / full-packet `0x2E6` and `0x1522` paths / invalid length rejected, `target_job_name` extraction, `running_apps` stripping, empty-payload rebuild for `0x24BD`/`0x24BE`, ring slot rotation;
- Transport mode strings and command-line priority;
- Pipe command parsing / status and error replies;
- **Real `steamclient64.dll` regression** (`real_steamclient_patterns`): automatically reads `C:\Program Files (x86)\Steam\steamclient64.dll` (skipped if absent; can also be pointed via `FAMILYNEXT_STEAMCLIENT`), verifying that all six hook targets and the SETL pair are uniquely located.

Loader tests cover: pipe path normalization, `GET_HOOKS` reply parsing and `HookVerdict` decisions (including `check=2` compatibility and the intermediate `check=1 family=0` state), `ReadyPipe` invalid-value migration with write-back, valid values left untouched, default template round-trip, language selection (tag parsing, system-language mapping, env / config / system precedence, `tr!` / `trf!` switching) and the `Language` key.

`scripts/verify.ps1` checks: DOS/PE headers, x64 architecture, `.rsrc` resource section present, embedded DLL bytes intact, no historical legacy names in the binary, output sizes and SHA256.

> Hook location depends on signatures of the current Steam build. If a pattern stops matching after a Steam update, that hook reports `0` and the log states why; the other hooks and the control plane are unaffected — just update the signatures in `crates/payload/src/hooks/*` for the new `steamclient64.dll`.

---

## 🩺 Logs and Troubleshooting

The loader log lives at `%LOCALAPPDATA%\FamilyNext\FamilyNext.log` (the UI's "Open logs" button opens it directly). UI and log text follow the system UI language (Chinese / English); the sample messages in the table are from the Chinese UI.

| Log / status | Meaning |
|---|---|
| `已解锁 Steam · PID x · 注入延迟 N ms · 钩子 check=1 family=1 spawn=0 …` | Injection completed normally; `spawn=0` is common (delayed install not reached yet or occupied by another tool) |
| `CheckAppOwnership 由其它模块接管` (`check=2`) | A tool such as OpenSteamTool already owned the entry; the two hook layers are chained — still treated as success |
| `PID x 已解锁，跳过` | This Steam process already has the payload |
| `⚠ PID x 注入偏晚（已运行 N s）…` | Late injection may not take effect → click "Restart Steam" |
| `PID x 钩子未就位（check=a family=b）` | The pipe is ready but core hooks are not installed → check the signature hints in the payload log |
| `PID x 注入失败：…` | Check that the tool runs at the same privilege level as Steam (administrator) |
| `PID x 注入后未找到模块` | The payload failed to load; check antivirus blocking or DLL extraction failure |

**Enabling payload logs** (for debugging): set the user environment variable `FAMILYNEXT_LOG=%LOCALAPPDATA%\FamilyNext\payload.log`, then restart FamilyNext and Steam. The log lists: version, config, located address of each signature, install/skip reason of each hook, `钩子状态: check=… family=… spawn=… bbuild=… udpq=… recv=…`, transport mode and patch results, `RecvPkt 报文对象布局探测成功: buf=+0x10, len=+0x18`, etc.

**How to read `GET_HOOKS` fields**

| Field | 0 | 1 | 2 |
|---|---|---|---|
| `check` / `family` | Not hooked (unlock core missing) | This DLL active | Taken over by another module (still unlocks) |
| `spawn` | Not hooked / delayed install not done yet / skipped | This DLL active | Taken over by another module |
| `bbuild` / `udpq` / `recv` | Outbound / inbound packet rewriting inactive | This DLL active | Taken over by another module |
| `transport` | Default (no rewrite) | WebSocket (`SETL` forced false) | UDP (`SETL` forced true) |

**FAQ**

- **Blocked because another family member is playing / asked to stop playing?** Make sure `bbuild`, `udpq`, `recv` are not all 0; if all three are 0, the netpacket signatures failed to match or `FAMILYNEXT_DISABLE` contains `netpacket`;
- **Using together with OpenSteamTool?** Fully compatible, no need to disable either side: `check=2` is normal when OpenSteamTool owns the entry, the two hook layers chain automatically; `spawn=0` is the conflict check deliberately backing off and is also normal;
- **Stopped working after a Steam update?** Click "Block Steam updates" to write `steam.cfg` and prevent auto-updates; if already updated, wait for signature adaptation;
- **Steam crashes when clicking Play?** Make sure you are using the new `FamilyNext.exe` (`SpawnProcess` now uses an assembly thunk + delayed conflict detection);
- **Leftover files**: historical `FamilyNext.<hash>.dll` fallback files are cleaned up automatically on next start; deleting `%LOCALAPPDATA%\FamilyNext\` entirely is harmless — it is recreated on the next run.

---

## 📄 License

This project is fully open source under the [MIT License](LICENSE): the loader (`crates/loader`) and the unlock core (`crates/payload`, the complete source of `FamilyNext.dll`) use the same license and may be freely used, modified, distributed, and used commercially, provided the copyright and license notices are retained.

- UI library: [cpui](https://github.com/DEEIX-AI/cpui) (Apache-2.0).
- Disassembly / relocation: [iced-x86](https://github.com/icedland/iced-x86) (MIT).
- Windows API bindings: [windows-rs](https://github.com/microsoft/windows-rs) (MIT / Apache-2.0).

---

**Family Next** · Pure Rust · Making Family Sharing simple
