<p align="center">
  <img src="docs/logo.svg" alt="Family Next logo" width="140" />
</p>

<h1 align="center">Family Next</h1>

<p align="center"><strong>Steam 가족 라이브러리 공유 잠금 해제 도구 · Windows x64 · 순수 Rust 구현</strong></p>

<p align="center">
  <a href="https://github.com/Auk1sa/FamilyNext/releases/latest"><img src="https://img.shields.io/github/v/release/Auk1sa/FamilyNext?style=flat-square" alt="Release" /></a>
  <img src="https://img.shields.io/badge/Platform-Windows%20x64-0078d4?style=flat-square" alt="Platform: Windows x64" />
  <img src="https://img.shields.io/badge/Rust-2021-orange?style=flat-square&logo=rust" alt="Rust 2021" />
  <img src="https://img.shields.io/badge/License-MIT-green?style=flat-square" alt="License: MIT" />
</p>

<p align="center">
  <a href="README.md">简体中文</a> ·
  <a href="README.en.md">English</a> ·
  <a href="README.zh-TW.md">繁體中文</a> ·
  <a href="README.ja.md">日本語</a> ·
  <strong>한국어</strong> ·
  <a href="README.ru.md">Русский</a>
</p>

**가족 구성원이 같은 공유 게임을 동시에 플레이할 수 있게 합니다.** `FamilyNext.exe` 하나만 더블 클릭하면 끝: 잠금 해제 코어를 Steam 프로세스에 자동으로 주입하고 「권한 판정 · 네트워크 패킷 · 전송 계층」 세 계층이 협력하여 가족 공유 제한을 해제합니다. 트레이 상주, 상태 자가 점검, 원클릭 Steam 재시작을 제공하며 Python, VC 런타임 또는 기타 구성 요소를 설치할 필요가 없습니다.

> **완전 오픈 소스(MIT)**: 로더(`crates/loader`)와 잠금 해제 코어(`crates/payload`, 즉 `FamilyNext.dll`의 전체 소스 코드)는 동일한 MIT 라이선스로 이 저장소에 포함되어 있으며, 어떤 폐쇄 소스 바이너리 구성 요소에도 의존하지 않습니다.
>
> 이 프로젝트는 학습 및 리버스 엔지니어링 연구용입니다. Steam 클라이언트 동작을 수정하는 것은 Steam 이용 약관에 위배될 수 있으므로 위험을 스스로 평가하고 정품을 지원하십시오.

> 한국어 버전은 편의를 위해 번역되었습니다. 중국어 원문과 차이가 있으면 중국어 버전을 기준으로 합니다. `docs/PROTOCOL.md`와 `docs/ARCHITECTURE.md`는 현재 중국어만 제공됩니다.

---

## 목차

- [✨ 주요 기능](#-주요-기능)
- [🚀 빠른 시작](#-빠른-시작)
- [🧠 동작 원리](#-동작-원리)
  - [전체 아키텍처](#1-전체-아키텍처)
  - [주입 및 초기화 흐름](#2-주입-및-초기화-흐름)
  - [권한 부여 계층: 두 개의 package 후크](#3-권한-부여-계층-두-개의-package-후크)
  - [네트워크 패킷 계층: 네 개의 netpacket 후크](#4-네트워크-패킷-계층-네-개의-netpacket-후크)
  - [기타 계층: SpawnProcess](#5-기타-계층-spawnprocess)
  - [전송 계층: SETL 패치](#6-전송-계층-setl-패치)
  - [인라인 Hook 엔진](#7-인라인-hook-엔진)
  - [제어 평면과 설정](#8-제어-평면과-설정)
  - [로더 설계](#9-로더-설계)
  - [OpenSteamTool 코어와의 완벽한 호환](#10-opensteamtool-코어와의-완벽한-호환)
- [📁 프로젝트 구조](#-프로젝트-구조)
- [🔨 소스에서 빌드](#-소스에서-빌드)
- [✅ 테스트와 검증](#-테스트와-검증)
- [🩺 로그와 문제 해결](#-로그와-문제-해결)
- [📄 라이선스](#-라이선스)

---

## ✨ 주요 기능

- 👥 **가족 구성원 동시 플레이**: 가족 공유의 「한 번에 한 사람만 플레이」 제한을 해제하여 여러 계정이 같은 공유 라이브러리 게임을 동시에 실행
- 🧠 **3계층 협력 잠금 해제**: 권한 판정(`CheckAppOwnership` / `BIsSubscribedFromFamilySharing`) + 네트워크 패킷(송수신 네 개의 netpacket 후크) + 전송 계층 패치. 어느 한 계층만으로는 부족하며 세 계층이 함께해야 안정적
- 🤝 **OpenSteamTool 코어와 완벽 호환**: 자체 개발한 5바이트 `E9` 계층형 Hook 엔진이 Detours 스타일의 [OpenSteamTool](https://github.com/OpenSteam001/OpenSteamTool/releases)과 양방향으로 연결되어 어느 한쪽도 비활성화하지 않고 동시에 사용 가능. `check=2`는 해당 진입점을 상대가 점유했다는 뜻이며 본 도구의 논리는 내부 계층에서 계속 동작하며 중첩됨
- 🩺 **정직하고 조회 가능한 상태**: 읽기 전용 `GET_HOOKS` 프로토콜 추가. 로더는 주입 성공 여부만이 아니라 **후크의 실시간 상태**로 「잠금 해제됨」을 판정하며 여섯 개 후크를 개별 보고
- 🚀 **로그인 전 주입**: `steam.exe`를 감시하다가 `steamclient64.dll`이 로드되는 즉시 주입(실측 9–12 ms)
- 🔔 **지연 주입 알림**: 오래 실행 중인 Steam에 주입할 때는 성공한 척하지 않고 상태 표시줄에 「Steam 재시작 필요」를 명확히 안내하며 자동 재시작 선택 가능
- 🖥️ **네이티브 소형 UI + 트레이 상주**: cpui 즉시 모드 다크 UI, 세 개의 토글 카드, 실시간 로그 패널, 원클릭 Steam 재시작
- 🌐 **중국어 / 영어 이중 언어 UI 및 로그**: UI와 로그 문구에 중국어 · 영어 두 세트가 내장되어 시작 시 시스템 UI 언어를 자동으로 따릅니다(중국어 시스템은 중국어, 그 외는 영어). `FAMILYNEXT_LANG=zh|en` 또는 `config.ini`의 `Language=`로 재정의 가능
- 🚫 **Steam 업데이트 차단**: `steam.cfg` 기록(읽기 전용 파일과 권한 상승을 올바르게 처리)으로 클라이언트 업데이트가 시그니처를 무효화하는 것을 방지
- 🧩 **단일 파일 자체 완결**: 잠금 해제 페이로드, 아이콘, 버전 정보가 모두 `FamilyNext.exe`에 내장되며 독립 `FamilyNext.dll` 빌드 산출물도 제공
- 📖 **완전 오픈 소스(MIT)**: 로더와 잠금 해제 코어(`FamilyNext.dll`)의 전체 소스가 같은 저장소, 같은 라이선스로 공개되어 감사·수정·재배포 가능
- 🛠️ **엔지니어링**: Cargo workspace, 32 + 11개 단위 테스트, 실제 `steamclient64.dll` 시그니처 회귀 테스트, GitHub Actions(fmt / clippy / test / 검증 / 릴리스)

---

## 🚀 빠른 시작

1. [Releases](https://github.com/Auk1sa/FamilyNext/releases/latest)에서 다운로드(하나만 또는 둘 다):
   - `FamilyNext.exe`(약 5 MB, DLL이 내장된 단일 자체 완결 파일) — 아무 폴더에 두고 더블 클릭
   - `FamilyNext.dll`(약 0.65 MB, 같은 오픈 소스 페이로드의 독립 빌드) — 디버깅 또는 2차 개발용. 단독 사용 시 Steam 프로세스에 직접 주입해야 함
2. 「**가족 라이브러리 잠금 해제**」를 켠 상태에서 「**Steam 재시작**」 클릭(또는 이 도구를 먼저 실행한 뒤 Steam 시작)
3. 로그에 다음 줄이 나오면 완료:

```text
已解锁 Steam · PID 12345 · 注入延迟 10 ms · 钩子 check=1 family=1 spawn=0
```

> **Windows 10 / 11(64비트)** 필요. Steam이 관리자 권한으로 실행 중이라면 이 도구도 관리자 권한이 필요합니다.
> 첫 실행 시 SmartScreen이 「Windows에서 PC를 보호했습니다」라고 표시할 수 있으며 「추가 정보 → 실행」을 클릭하면 됩니다(코드 서명 없음).
> UI와 로그는 중국어 / 영어를 지원하며 시작 시 시스템 UI 언어를 자동으로 따릅니다(`FAMILYNEXT_LANG` 또는 `config.ini`의 `Language=`로 재정의 가능).

**UI 토글**

| 토글 | 효과 |
|---|---|
| 가족 라이브러리 잠금 해제 | 내장 페이로드 주입의 마스터 스위치 |
| Steam 시작 시 잠금 해제 | 로그인 시 자동 실행(`--startup`은 창을 숨기고 트레이에만 상주) |
| Steam 업데이트 차단 | `steam.cfg`를 기록하며 Steam 재시작 후 적용 |

**트레이 메뉴**: 메인 화면 표시 / 로그 열기 / 종료.

---

## 🧠 동작 원리

### 1. 전체 아키텍처

```mermaid
flowchart TB
    subgraph Loader["FamilyNext.exe (로더 / 관리자)"]
        W["Watcher<br/>steam.exe 감시"] --> I["Injector<br/>CreateRemoteThread + LoadLibraryW"]
        UI["cpui UI / 트레이 / 로그"]
        PC["파이프 클라이언트<br/>GET_HOOKS / GET_STATUS / SET_*"]
    end

    subgraph Steam["steam.exe (Steam 클라이언트 프로세스)"]
        SC["steamclient64.dll"]
        subgraph Payload["FamilyNext.dll (잠금 해제 코어)"]
            INIT["fn-init 스레드<br/>설정 → 시그니처 → 후크 → 전송 패치 → 파이프"]
            PIPE["명명된 파이프 서버<br/>\\.\pipe\FamilyNextUnlocker"]
            subgraph Hooks["여섯 개 인라인 후크"]
                H1["CheckAppOwnership"]
                H2["BIsSubscribedFromFamilySharing"]
                H3["SpawnProcess"]
                H4["BBuildAndAsyncSendFrame"]
                H5["UdpQueueEncrypt"]
                H6["RecvPkt"]
            end
            TP["SETL 전송 패치"]
        end
    end

    I -->|"LoadLibraryW 주입"| SC
    SC --- Payload
    PC -->|"상태 조회 / 토글"| PIPE
    INIT --> Hooks
    INIT --> TP
```

프로젝트는 두 개의 크레이트로 구성됩니다:

- **`crates/loader`(`familynext` → `FamilyNext.exe`)**: 사용자 인터페이스 계층. Steam 탐색, DLL 주입, 후크 준비 완료 대기 및 검증, UI와 트레이 표시, `steam.cfg` 기록, 자동 시작을 담당.
- **`crates/payload`(`familynext-payload` → `FamilyNext.dll`)**: Steam 프로세스에 주입되는 코어. 시그니처 탐색, 인라인 Hook, 패킷 재작성, 전송 패치, 명명된 파이프 제어 평면을 담당.

### 2. 주입 및 초기화 흐름

```mermaid
sequenceDiagram
    participant L as FamilyNext.exe
    participant S as steam.exe
    participant D as FamilyNext.dll

    L->>L: 시작: 내장 DLL을 %LOCALAPPDATA%\FamilyNext에 추출
    loop 30ms마다 프로세스 열거
        L->>S: 새 steam.exe 발견(PID + 생성 시간)
    end
    L->>S: steamclient64.dll 로드 대기(1ms 스핀, PEB 직접 읽기)
    L->>S: OpenProcess → VirtualAllocEx → CreateRemoteThread(LoadLibraryW)
    S->>D: DllMain: 스레드 콜백 비활성화, fn-init 스레드 시작
    D->>D: 레지스트리 설정 읽기 → steamclient64.dll 찾기
    D->>D: 시그니처 스캔 → package / netpacket 후크 설치 → SETL 전송 패치
    D->>D: 마지막으로 명명된 파이프 서버 시작
    L->>D: 파이프 대기 → GET_HOOKS(미완료 시 120ms마다 재시도, 최대 2.5s)
    D-->>L: OK version=2.0.0 check=1 family=1 spawn=0 bbuild=1 udpq=1 recv=1 transport=0
    L-->>L: check와 family가 0이 아니면 "Steam 잠금 해제됨" 판정, GET_STATUS / SET_*로 토글 동기화
```

몇 가지 핵심 사항:

- **DllMain은 무거운 작업을 하지 않음**: 로더 락 안에서는 스레드 콜백을 비활성화하고 `fn-init` 스레드만 시작하여 교착 상태를 피함;
- **초기화 순서**: 설정 → 시그니처 → 후크 → 전송 패치 → **마지막으로** 파이프. 파이프가 연결 가능해지면 후크 설치가 끝났다는 뜻이므로, 관리자가 `GET_HOOKS`를 조회해도 「절반만 설치된」 상태를 읽지 않음;
- **`SpawnProcess` 지연 설치**: 주입 시 진입점 5바이트 스냅샷만 찍고 2.5초 후 다른 도구가 진입점을 덮어썼는지 비교하여 점유되지 않은 경우에만 설치([기타 계층](#5-기타-계층-spawnprocess) 참고);
- **파이프 준비 완료 ≠ 잠금 해제 성공**: 로더는 `GET_HOOKS`의 `check`와 `family`가 0이 아닌 것만 신뢰. `check=2`는 해당 진입점을 다른 모듈의 점프가 점유 중이라는 뜻이며 역시 성공으로 판정하고 로그에 비고를 남김.

### 3. 권한 부여 계층: 두 개의 package 후크

Steam이 「현재 계정이 해당 App을 실행할 수 있는가」를 판단할 때 `steamclient64.dll`의 권한 조회에 의존합니다. 페이로드는 두 개의 인라인 Hook을 설치합니다:

#### 3.1 `CheckAppOwnership(self, appId, info: *mut AppOwnershipInfo, arg4) -> bool`

1. 먼저 원본 함수를 호출하고 원래 결과를 `dil`에 저장(원본 함수가 이미 구조체를 채워 두었을 수 있음)
2. `info`가 비어 있지 않고 `ProtectionEnabled`가 참이면 잠금 해제 조건을 확인:

```text
(info[0x35] != 0 || info[0x31] != 0)
    && *(u32 *)(info + 0x14) >= 1
    && info[0x25] == 0
```

3. 조건에 맞으면 `info` 구조체를 **제자리에서 재작성**하고 반환값을 강제로 `1`로 만듦:

| 오프셋 | 크기 | 기록 값 |
|---|---|---|
| `+0x2B` | `u16` | `0` |
| `+0x31` | `u8` | `0` |
| `+0x24` | `u8` | `1` |
| `+0x04` | `u32` | `4` |

의미: 「가족 공유 차용 / 제한 라이선스」 결과를 「계정이 소유하고 사용 가능」 상태로 재작성하여 Steam이 이후 구조체를 읽을 때 유효한 라이선스를 얻게 함. `ProtectionEnabled=0`이면 원본 결과를 그대로 반환.

#### 3.2 `BIsSubscribedFromFamilySharing(a, b, c, d) -> bool`

```text
if b != 0: return 0        // 단락 반환 false, 원본 함수 호출 안 함
else:      return 원본 함수(a, 0, c, d)
```

Steam이 어떤 App이 「가족 공유 차용」 신분으로 실행되는지 판단할 때 사용합니다. `b`가 0이 아니면(공유 차용 검사 문맥) 바로 `false`를 반환하여 이후 흐름에서 제한된 차용 사본으로 취급하지 않게 하며, `b == 0`일 때는 원본 함수와 동일하게 동작합니다.

> 두 후크는 함께 작동합니다: 전자는 클라이언트가 라이선스가 유효하다고 믿게 하고, 후자는 「이것은 차용이다」라는 분기를 끊습니다. 어느 하나만으로는 부족합니다.

### 4. 네트워크 패킷 계층: 네 개의 netpacket 후크

로컬 권한 판정을 통과하더라도 Steam 백엔드는 「공유 라이브러리 동시 사용」 규칙에 따라 라이브러리 잠금 / 플레이 중지 명령을 내립니다: **다른 가족 구성원이 내 공유 게임을 실행 중이면 서버가 「사용 중」이라고 알리거나 중지를 요구합니다**. 페이로드는 `steamclient64.dll`의 패킷 송수신 경로에서 애플리케이션 계층 재작성을 수행합니다.

패킷 공통 형식(Steam 내부 netpacket):

```text
[ u32 헤더: 최상위 비트=1이면 proto header 포함, 하위 31비트는 msgtype ]
[ u32 proto header 길이 ]
[ proto header(CMsgProtoBufHeader) ]
[ protobuf 페이로드 ]
```

#### 4.1 송신 방향(아웃바운드)

두 개의 송신 진입점을 후킹합니다:

| 후킹 대상 함수 | 콜백 | 설명 |
|---|---|---|
| `BBuildAndAsyncSendFrame` | `bbuild_hook` | 두 번째 인자 `dl == 2`인 채널만 처리 |
| `UdpQueueEncrypt` | `udpq_hook` | UDP 송신 경로 |

msgtype이 일치하면 재작성:

| msgtype | 메시지 | 처리 |
|---|---|---|
| `0x2E6` (742) | `ClientGamesPlayed` | `CMsgClientGamesPlayed` 파싱(`games_played`는 field 1, repeated) |
| `0x1522` (5410) | `ClientGamesPlayedWithDataBlob` | 동일(데이터 블롭 버전) |

각 `GamePlayed` 항목에서 **`owner_id`(field 12)** 를 `> 1`인 SteamID에서 `1`로 재작성:

- Steam이 「공유 게임 플레이 중」을 보고할 때 `owner_id`에는 **대여자 / 소유자 SteamID**가 들어가며, 백엔드는 이를 근거로 「차용」으로 판정하고 동시 사용 수를 계산;
- `1`(자체 소유로 간주)로 바꾸면 백엔드가 이 플레이를 가족 공유 차용 동시 사용에 포함하지 않음;
- 나머지 필드는 바이트 단위로 보존하며, 파싱에 실패하면 원본 패킷을 그대로 통과.

#### 4.2 수신 방향(인바운드)

`RecvPkt`(콜백 `recv_hook`)를 후킹하며, 받는 것은 원시 버퍼가 아니라 Steam의 패킷 객체입니다. msgtype에 따라 세 가지로 재작성:

| msgtype | 메시지 | 처리 |
|---|---|---|
| `0x24BD` (9405) | `ClientSharedLibraryLockStatus` | 페이로드를 비움(msgtype과 proto header 유지) → 클라이언트가 「공유 라이브러리 사용 중 / 잠김」을 더 이상 표시하지 않음 |
| `0x24BE` (9406) | `ClientSharedLibraryStopPlaying` | 페이로드를 비움 → 클라이언트가 「플레이 중지」 명령을 받지 않아 강제 종료되지 않음 |
| `0x92 / 0x93 / 0x98` | `ServiceMethod` / `Response` / `SendToClient` | proto header의 `target_job_name`(field 12)에 `NotifyRunningApps`가 있으면 `CFamilyGroupsClient_NotifyRunningApps_Notification`의 `running_apps`(field 2, repeated)를 통째로 제거 |

`NotifyRunningApps`는 가족 그룹 클라이언트끼리 「어떤 공유 게임을 실행 중인지」 서로 보고하는 알림입니다. `running_apps`를 비우면 다른 가족 구성원(대여자 포함)이 내가 이 게임을 실행 중임을 볼 수 없어 「대여자 잠김 / 차용자 차단」이 발생하지 않으며, 결과적으로 클라이언트가 「어떤 공유 규칙도 적용 중이지 않다」고 인식하게 됩니다.

#### 4.3 구현 요점

- **토글 의미**: 송신 방향 재작성은 `ProtectionEnabled`로 제어; 수신 방향 재작성은 `ProtectionEnabled || SilentMode`로 제어;
- **링 버퍼로 UAF 방지**: 재작성된 전체 패킷을 8슬롯 링 버퍼(슬롯당 ≤ `0x100400` 바이트, 송수신 각 1조)에 기록하여 비동기 송신과 후속 처리 동안 새 버퍼가 항상 유효하도록 보장;
- **패킷 객체 레이아웃 런타임 탐지**: `RecvPkt` 패킷 객체의 `(버퍼 포인터, 길이)` 오프셋은 Steam 버전에 따라 달라질 수 있으므로 `recv_layout`이 보수적 검증(커밋되어 읽기 가능, msgtype 범위, proto header 길이 유효성 등)을 거쳐 `{0x10, 8, 0x18, 0x20, 0x28}`에서 탐지하고 캐시;
- **protobuf 와이어 포맷 직접 구현**: protobuf 런타임을 도입하지 않고 varint / length-delimited 파싱과 재인코딩을 직접 작성하여 대상 필드만 바꾸고 나머지 바이트는 그대로 보존.

### 5. 기타 계층: `SpawnProcess`

이름에 `gameoverlayui.exe`(Steam 오버레이 UI) 또는 `steamerrorreporter`(오류 보고기)가 포함된 프로세스 실행을 가로채며, 일치하면 `0`을 반환하여 실행하지 않고 나머지 요청은 원본 함수로 전달합니다.

이 후크에는 실수하기 쉬운 세 가지 세부 사항이 있습니다:

1. **스택 인자 전달**: `SpawnProcess`는 4개의 레지스터 인자 외에 7개의 스택 인자(`[진입점 rsp+0x28]`부터)를 가집니다. Rust 후크 안에서 단순히 `call trampoline`하면 원본 함수가 보는 RSP는 후크 스택 프레임만큼 올라가 스택 인자가 모두 어긋납니다. 그래서 진입점은 **어셈블리 테일 점프 썽크**를 가리킵니다:

   ```text
   push rcx / rdx / r8 / r9
   sub rsp, 0x28 ; 16바이트 정렬 + 0x20 shadow 공간
   call fn_spawn_decide
   add rsp, 0x28
   pop r9 / r8 / rdx / rcx
   test al, al
   jne  block
   jmp qword ptr [SPAWN_ORIG_TRAMP]   ; 허용: 스택과 home space 그대로
   block: xor eax, eax; ret           ; 차단
   ```

2. **보수적 판별**: 내부 인자 구조체 레이아웃에 의존하지 않고 4개의 레지스터 인자 각각에 대해 `VirtualQuery` 읽기 가능 검증(커밋됨, `PAGE_GUARD` 없음) 후 최대 512바이트를 조사하여 ASCII 대소문자 무시 프로세스 이름 매칭;
3. **지연 + 충돌 감지**: 주입 시 진입점 5바이트 스냅샷만 찍고 2.5초 후 비교; 진입점이 변하지 않았을 때만 설치하고 다른 도구가 덮어썼다면 건너뛰고 로그를 기록하여 두 Hook 엔진이 이 스택 인자 함수에서 서로를 밟지 않도록 함.

### 6. 전송 계층: SETL 패치

`steamclient64.dll`에는 연결 전송 방식을 결정하는 `SETL`이 두 곳 있습니다. 전송 모드가 0이 아니면 페이로드가 모드에 따라 두 명령을 재작성합니다(같은 함수 내 쌍으로 위치: `0F 9C C1`과 `0F 9C C0`가 정확히 하나씩, 모듈 전체에서 유일):

| 대상 | 모드 2(UDP) | 기타 모드(WebSocket) |
|---|---|---|
| `0F 9C C1`(`setl cl`) | `B1 01 90`(`mov cl, 1; nop`) | `31 C9 90`(`xor ecx, ecx; nop`) |
| `0F 9C C0`(`setl al`) | `B0 01 90`(`mov al, 1; nop`) | `31 C0 90`(`xor eax, eax; nop`) |

모드 0(기본)은 재작성하지 않습니다. 위치 탐색 또는 기록 실패는 로그만 남기고 다른 Hook에 영향을 주지 않습니다.

모드 해석 우선순위: 명령줄 `-udp`/`-forceudp`/`-websocket` → `FAMILYNEXT_TRANSPORT` → `FAMILYNEXT_FORCE_UDP` → 레지스트리 `HKCU\Software\FamilyNext\Transport\TransportMode` → 기본 0.

### 7. 인라인 Hook 엔진

`crates/payload/src/detour.rs`, `module.rs`, `pattern.rs`에 구현; 의존성은 `iced-x86`(디코드 / 재배치 / 인코드)뿐입니다:

#### 시그니처 탐색

- 스캔 범위는 **PE 실행 가능 섹션으로 한정**(메모리의 섹션 테이블 파싱), 이미지 전체를 무작정 스캔하지 않음;
- 패턴에서 첫 번째 비와일드카드 바이트를 **앵커**로 스캔; `?` / `??` 와일드카드 지원;
- 각 함수에 여러 시그니처(서로 다른 Steam 빌드 호환)를 두며 **정확히 하나만 일치**해야 함. 0건 또는 2건 이상이면 다음 시그니처로 넘어감;
- 시그니처가 함수 본문 중후반(반환 조각 등)에만 일치할 수 있으므로 `.pdata` 예외 디렉터리의 `RUNTIME_FUNCTION` 테이블을 이진 검색하여 **함수 진입점으로 정규화**한 뒤 후킹.

#### 계층형 패치 형태

```text
함수 진입점:  E9 rel32  [남는 바이트는 90 NOP으로 채움]
              │
              ▼
relay(대상 ±2GB 이내):  FF 25 00 00 00 00 <hook u64>     ← 레지스터를 보존하는 절대 간접 점프
trampoline(같은 페이지 +0x10): 재배치된 원본 프롤로그 명령… + FF 25 00 00 00 00 <target+stolen u64>
```

- 덮어쓴 프롤로그 명령(누적 ≥ 5바이트의 **명령 단위**)은 `iced-x86`의 `BlockEncoder`가 통째로 같은 페이지의 trampoline으로 재배치; 인코더가 추가 재배치가 필요하다고 보고하면 후킹을 거부하고 메모리를 해제(후킹하지 않는 편이 대상 함수를 망가뜨리는 것보다 나음);
- 남는 덮어쓴 바이트는 `CC`가 아닌 `NOP`으로 채움 — **이것이 다른 5바이트 `E9` 후크 엔진과 양방향으로 연결되는 핵심**:
  - 상대가 나중에 후킹: 상대는 진입점의 `E9`을 한 명령으로 자기 trampoline에 옮기며, 그 「원본 함수 호출」은 실제로 우리 relay → 우리 후크 → 우리 trampoline → 원본 함수로 점프;
  - 상대가 먼저 후킹: 우리는 상대의 `E9`을 평소처럼 trampoline으로 디코드하고 진입점의 앞 5바이트만 고쳐 상대의 `target+6` 복귀 지점을 보존;
- **패치 시 스레드 안전**: 진입점을 고치기 전에 `CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD)`로 프로세스 내 다른 스레드를 일시 중지하고 기록 후 즉시 재개;
- **상태 탐지**: `GET_HOOKS`는 설치 결과를 캐시하지 않고 진입점 기계어를 실시간으로 읽음: `E9 → relay이고 relay가 이 DLL의 후크를 가리킴`은 `1`, 다른 곳을 가리킴은 `2`, 점프가 아니면 `0`(`VirtualQuery`로 읽기 가능 여부도 검증하여 무효 주소를 읽지 않음).

### 8. 제어 평면과 설정

- 명명된 파이프: `\\.\pipe\FamilyNextUnlocker`, 줄 단위 텍스트 프로토콜
- 명령: `PING`, `GET_STATUS`, `GET_HOOKS`, `SET_PROTECTION`, `SET_SILENT`, `SET_CUSTOM_NAME <bool>`
- 설정: `HKCU\Software\FamilyNextUnlocker`(`ProtectionEnabled` / `SilentMode` / `CustomNameEnabled`, 런타임에는 원자적 불리언으로 미러링되어 핫 패스에서 락도 레지스트리 접근도 없음)
- 디버그 환경 변수: `FAMILYNEXT_LOG`, `FAMILYNEXT_LOG_DIR`, `FAMILYNEXT_TRANSPORT`, `FAMILYNEXT_FORCE_UDP`, `FAMILYNEXT_DISABLE`

전체 필드, 기본값, 오류 응답은 **[docs/PROTOCOL.md](docs/PROTOCOL.md)**(중국어) 참고.

### 9. 로더 설계

- **프로세스 감시**: `ProcessPollMs`(기본 30ms)로 프로세스를 열거하고 `(PID, 생성 시간)`으로 중복 제거; PID마다 전용 스레드를 두어 모듈 스핀이 다른 PID를 막지 않음;
- **주입**: `RequireModule`(기본 `steamclient64.dll`) 출현 대기 → `OpenProcess` → `VirtualAllocEx`로 경로 기록 → `CreateRemoteThread(LoadLibraryW)`; 「모듈 출현 → 주입 완료」 지연 기록;
- **지연 주입 판정**: 프로세스를 처음 발견했을 때 모듈이 이미 로드되어 있고 프로세스가 `LateInjectWarnMs`(기본 15s) 이상 실행 중이면 → 상태를 「Steam 재시작 필요」로 표시하고 선택적으로 자동 재시작;
- **후크 준비 완료 검증**: 파이프 대기 → `GET_HOOKS` → `check` / `family`가 0이 아니어야 성공; 미완료 시 120ms마다 최대 2.5s 재시도; `GET_HOOKS`를 구현하지 않은 페이로드는 「파이프 준비 완료 = 성공」으로 폴백;
- **대체 DLL 이름**: `%LOCALAPPDATA%\FamilyNext\FamilyNext.dll`이 실행 중인 Steam 프로세스에 잠겨 있으면 내용 해시 접미사가 붙은 `FamilyNext.<16자리hex>.dll`로 기록하여 주입; 모듈 감지는 두 이름을 모두 인식하고, 시작 시 더 이상 잠겨 있지 않은 대체 파일을 정리;
- **원클릭 Steam 재시작**: `steam.exe -shutdown` → `ShutdownTimeoutMs` 대기 → (선택적 강제 종료) → 다시 실행; 자신이 실행한 보조 프로세스는 무시 집합에 넣어 주입 대상으로 삼지 않음;
- **업데이트 차단**: `steam.cfg` 기록 / 삭제(읽기 전용 속성 올바르게 처리); 권한이 없으면 `--set-cfg 0|1` 권한 상승 보조 인스턴스가 수행;
- **UI**: cpui 즉시 모드 UI(다크 테마) + 네이티브 Win32 트레이 아이콘; 어느 스레드든 Waker로 다시 그리기를 깨움;
- **UI 언어**: 시작 시 시스템 UI 언어에 따라 중국어 / 영어를 자동 선택; `FAMILYNEXT_LANG`(`zh` / `en`) > `config.ini`의 `Language=auto|zh|en` > 시스템 언어 순.

### 10. OpenSteamTool 코어와의 완벽한 호환

FamilyNext와 [OpenSteamTool](https://github.com/OpenSteam001/OpenSteamTool/releases) 코어는 **완벽하게 호환되며 동시에 활성화할 수 있고, 어느 쪽도 비활성화·교체·이름 변경할 필요가 없습니다**:

- **진입점 공유, 논리 중첩**: OpenSteamTool은 Detours 스타일의 5바이트 `E9` 점프를 사용; FamilyNext의 `detour` 엔진도 5바이트 `E9` → relay를 쓰고 남는 바이트를 `NOP`으로 채웁니다. 양쪽 trampoline은 **자동으로 양방향 후크 체인을 형성**합니다:
  - OpenSteamTool이 나중에 후킹: 진입점의 `E9`을 한 명령으로 자기 trampoline에 옮기므로 그 「원본 함수 호출」은 실제로 FamilyNext의 relay → FamilyNext 후크 → trampoline → 원본 함수로 들어감;
  - OpenSteamTool이 먼저 후킹: FamilyNext는 그 `E9`을 자기 trampoline으로 디코드하고(그 후크를 호출하는 것과 동등) 진입점의 앞 5바이트만 고쳐 상대의 복귀 지점을 보존.
- **상태 자가 점검이 오보하지 않음**: `GET_HOOKS`가 `check=2` / `bbuild=2` / `recv=2`를 반환하면 진입점이 현재 OpenSteamTool의 점프에 점유되어 있고 FamilyNext의 논리는 내부 계층에서 계속 실행 중이라는 뜻; 로더는 `check=2`도 「잠금 해제됨」으로 판정하고 로그에 「다른 모듈이 인수함」이라고 기록.
- **민감한 함수에서 충돌하지 않음**: OpenSteamTool이 먼저 `SpawnProcess`를 후킹했다면 FamilyNext의 지연 충돌 감지가 진입점 바이트를 비교하여 설치를 자동으로 건너뜀(`spawn=0`)으로써 두 엔진이 그 함수에서 서로를 덮어쓰지 않음.
- **추가 설정 불필요**: Steam 디렉터리의 프록시 DLL을 수정하거나 OpenSteamTool 설정을 조정할 필요 없음; 둘을 함께 로드해도 잠금 해제가 정상 동작. FamilyNext 단독 실행 시 여섯 후크 모두 `1`.

---

## 📁 프로젝트 구조

```text
FamilyNext/
├── .github/workflows/build.yml     # CI: fmt → 페이로드 빌드 → clippy → 테스트 → 로더 빌드 → 검증 → 릴리스
├── Cargo.toml                      # Cargo workspace(버전 2.0.0 및 release profile 통일)
├── Cargo.lock
├── LICENSE
├── CHANGELOG.md
├── build.bat                       # 로컬 원클릭 빌드: 페이로드 → DLL 복사 → 로더 → dist
├── docs/
│   ├── logo.svg                    # 프로젝트 로고(README 상단 중앙 표시)
│   ├── PROTOCOL.md                 # 파이프 프로토콜 / 레지스트리 / 환경 변수 / config.ini 참고
│   └── ARCHITECTURE.md             # 모듈 단위 아키텍처와 주요 데이터 구조
├── scripts/
│   └── verify.ps1                  # 산출물 검증: PE / x64 / .rsrc / 내장 페이로드 / 구 명칭 검사 / SHA256
└── crates/
    ├── payload/                    # familynext-payload → FamilyNext.dll(cdylib)
    │   ├── Cargo.toml
    │   ├── README.md               # 페이로드 모듈 맵(전체 소스 공개, MIT)
    │   └── src/
    │       ├── lib.rs              # DllMain, 초기화 순서, 버전 및 작성자 상수
    │       ├── config.rs           # HKCU\Software\FamilyNextUnlocker 읽기/쓰기 + 원자적 캐시
    │       ├── pipe.rs             # 명명된 파이프 제어 평면(PING / GET_STATUS / GET_HOOKS / SET_*)
    │       ├── module.rs           # PE 실행 섹션 스캔, .pdata 함수 진입점 정규화, 다중 시그니처 탐색
    │       ├── pattern.rs          # 와일드카드 시그니처 파싱과 앵커 스캔
    │       ├── detour.rs           # 5바이트 E9 + relay + iced-x86 trampoline 인라인 Hook 엔진
    │       ├── transport.rs        # 전송 모드 해석과 SETL 패치
    │       ├── log.rs              # 필요 시 파일 로그(기본 무음)
    │       └── hooks/
    │           ├── mod.rs          # Hook 조립, 실시간 상태 탐지, FAMILYNEXT_DISABLE 그룹
    │           ├── ownership.rs    # CheckAppOwnership / BIsSubscribedFromFamilySharing
    │           ├── netpacket.rs    # 송수신 패킷 재작성(protobuf 와이어 포맷 + 링 버퍼 + 레이아웃 탐지)
    │           └── spawn.rs        # SpawnProcess(어셈블리 테일 점프 썽크 + 지연 충돌 감지)
    └── loader/                     # familynext → FamilyNext.exe
        ├── Cargo.toml
        ├── build.rs                # 내장 페이로드 해석, 아이콘 / 버전 리소스 컴파일
        ├── assets/                 # app.ico.b64(텍스트 아이콘) / app.rc
        ├── tools/                  # make_icon.py(아이콘 생성), rcpp.rs(초소형 RC 전처리기)
        └── src/
            ├── main.rs             # 진입점, 단일 인스턴스, 데이터 디렉터리, DLL 추출 및 대체 이름
            ├── app.rs              # 전역 상태, HookState, 로그 매크로
            ├── config.rs           # config.ini 읽기/쓰기 및 기본 템플릿
            ├── watcher.rs          # 프로세스 감시, 주입 시점, GET_HOOKS 판정과 재시도
            ├── inject.rs           # 주입, 파이프 통신, 상태 확인
            ├── steam.rs            # Steam 찾기 / 재시작, steam.cfg, 자동 시작, 레지스트리 초기화
            ├── sys.rs              # 프로세스 / 모듈 / PEB 읽기, 경로 유틸리티
            ├── ui.rs               # cpui UI
            ├── tray.rs             # Win32 트레이 아이콘과 메뉴
            ├── i18n.rs             # 이중 언어 UI: 언어 선택(환경 변수 / config.ini / 시스템 UI 언어)과 tr!/trf! 매크로
            ├── logger.rs           # 스레드 안전 로그(메모리 + 파일)
            └── icon.rs             # 창 / 트레이 아이콘 로드
```

데이터 디렉터리: `%LOCALAPPDATA%\FamilyNext\`(`config.ini`, `FamilyNext.log`, `FamilyNext.dll`, `app.ico`).

---

## 🔨 소스에서 빌드

**요구 사항**: Windows x64, Rust stable(2021 edition). MSVC 툴체인 권장(`rustup default stable-x86_64-pc-windows-msvc`), `rc.exe`가 아이콘 / 버전 리소스 컴파일에 자동 사용됨; GNU 툴체인은 `PATH`에 `windres.exe`가 필요합니다.

**원클릭 빌드**:

```bat
build.bat
:: 산출물: dist\FamilyNext.exe, dist\FamilyNext.dll
```

`build.bat`은 다음 순서로 실행합니다:

1. `cargo build --release -p familynext-payload` → `target\release\FamilyNext.dll`
2. `crates\loader\payload\FamilyNext.dll`로 복사(로더 내장용)
3. `cargo build --release -p familynext` → `target\release\FamilyNext.exe`
4. `dist\FamilyNext.exe`, `dist\FamilyNext.dll`로 복사

수동으로 단계별 실행도 가능합니다:

```powershell
cargo build --release -p familynext-payload
New-Item -ItemType Directory -Force crates\loader\payload | Out-Null
Copy-Item target\release\FamilyNext.dll crates\loader\payload\FamilyNext.dll
cargo test --workspace --release
cargo build --release -p familynext
.\scripts\verify.ps1 -Exe target\release\FamilyNext.exe -Dll crates\loader\payload\FamilyNext.dll
```

설명:

- 로더의 `build.rs`는 「`FAMILYNEXT_PAYLOAD_DLL` 환경 변수 → `crates/loader/payload/FamilyNext.dll` → `target\<profile>\FamilyNext.dll`」 순서로 페이로드를 찾으며, 없거나 페이로드 소스보다 오래되었으면 자동으로 `cargo build --release -p familynext-payload`(별도 `target/embed` 디렉터리)를 실행해 내장하므로 `cargo build -p familynext`만으로도 완전한 exe가 만들어집니다;
- 중국 본토 네트워크에서는 `.cargo/config.toml.example`을 `.cargo/config.toml`로 복사하여 crates.io 미러를 사용할 수 있습니다(로컬 `.cargo/config.toml`은 `.gitignore`에 의해 무시되어 커밋되지 않음);
- 아이콘은 텍스트 리소스 `crates/loader/assets/app.ico.b64`로 커밋됩니다(빌드 시 `build.rs`가 `OUT_DIR/app.ico`로 디코드). 저장소에는 바이너리를 두지 않습니다. 재생성 방법: `python crates\loader\tools\make_icon.py --output crates\loader\assets\app.ico`(Pillow 필요) 실행 후 base64로 `app.ico.b64`에 기록;
- GNU 툴체인에서 `windres.exe`가 없으면 `build.rs`가 경고하고 아이콘 없는 exe를 생성합니다(기능에는 영향 없음).

---

## ✅ 테스트와 검증

| 명령 | 설명 |
|---|---|
| `cargo fmt --all -- --check` | 포맷 검사 |
| `cargo clippy --workspace --all-targets --release -- -D warnings` | 워크스페이스 전체 lint, 경고 0 |
| `cargo test --workspace --release` | **43개** 테스트: 페이로드 32개 + 로더 11개 |

페이로드 테스트 범위:

- 시그니처 파싱 / 와일드카드 / 앵커 스캔;
- Hook 엔진: 프롤로그 훔친 길이, `E9 → relay` 상태 탐지(이 DLL / 외부 점프 / 미후킹);
- `CheckAppOwnership` 후보 조건과 4개 필드 재작성;
- `SpawnProcess` 어셈블리 썽크: 가짜 대상이 두 스택 인자를 읽어 합산; 썽크와 차단 경로를 왕복하며 스택이 깨지지 않음을 검증;
- netpacket: `owner_id` 재작성 / 0과 1은 변경 안 함 / 혼합 항목 / 깨진 데이터 거부 / 전체 패킷 `0x2E6`과 `0x1522` 경로 / 잘못된 길이 거부, `target_job_name` 추출, `running_apps` 제거, `0x24BD`/`0x24BE` 빈 페이로드 재구성, 링 슬롯 회전;
- 전송 모드 문자열과 명령줄 우선순위;
- 파이프 명령 파싱 / 상태 및 오류 응답;
- **실제 `steamclient64.dll` 회귀**(`real_steamclient_patterns`): `C:\Program Files (x86)\Steam\steamclient64.dll`을 자동으로 읽어(없으면 건너뜀; `FAMILYNEXT_STEAMCLIENT`로 경로 지정 가능) 여섯 후크 대상과 SETL 쌍이 모두 유일하게 탐색되는지 검증.

로더 테스트 범위: 파이프 경로 정규화, `GET_HOOKS` 응답 파싱과 `HookVerdict` 판정(`check=2` 호환 및 `check=1 family=0` 중간 상태 포함), `ReadyPipe` 잘못된 값 마이그레이션과 되돌려 쓰기, 올바른 값은 변경하지 않음, 기본 템플릿 왕복, 언어 선택(태그 파싱, 시스템 언어 매핑, 환경 변수 / 설정 / 시스템 우선순위, `tr!` / `trf!` 전환)과 `Language` 키.

`scripts/verify.ps1` 검증: DOS/PE 헤더, x64 아키텍처, `.rsrc` 리소스 섹션 존재, 내장 DLL 바이트 무결성, 바이너리에 과거 레거시 명칭 미포함, 출력 크기와 SHA256.

> 후크 탐색은 현재 Steam 빌드의 시그니처에 의존합니다. Steam 업데이트 후 패턴이 일치하지 않으면 해당 후크 상태는 `0`이 되고 이유가 로그에 기록되며, 다른 후크와 제어 평면은 영향받지 않습니다. 새 `steamclient64.dll`에 맞춰 `crates/payload/src/hooks/*`의 시그니처를 갱신하면 됩니다.

---

## 🩺 로그와 문제 해결

로더 로그는 `%LOCALAPPDATA%\FamilyNext\FamilyNext.log`에 있습니다(UI의 「로그 열기」로 바로 열 수 있음). UI와 로그 문구는 시스템 언어(중국어 / 영어)를 따릅니다. 아래 표는 중국어 UI 기준 예시입니다.

| 로그 / 상태 | 의미 |
|---|---|
| `已解锁 Steam · PID x · 注入延迟 N ms · 钩子 check=1 family=1 spawn=0 …` | 주입 정상 완료; `spawn=0`은 흔함(지연 설치 미도래 또는 다른 도구가 점유) |
| `CheckAppOwnership 由其它模块接管`(`check=2`) | OpenSteamTool 등의 도구가 먼저 진입점을 점유, 두 후크 계층이 연결됨, 성공으로 판정 |
| `PID x 已解锁，跳过` | 해당 Steam 프로세스에 이미 페이로드가 있음 |
| `⚠ PID x 注入偏晚（已运行 N s）…` | 주입이 늦어 효과가 없을 수 있음 → 「Steam 재시작」 클릭 |
| `PID x 钩子未就位（check=a family=b）` | 파이프는 준비됐지만 핵심 후크 미설치 → 페이로드 로그의 시그니처 힌트 확인 |
| `PID x 注入失败：…` | Steam과 같은 권한(관리자)으로 실행 중인지 확인 |
| `PID x 注入后未找到模块` | 페이로드 로드 실패; 백신 차단 또는 DLL 추출 실패 확인 |

**페이로드 로그 활성화**(디버깅용): 사용자 환경 변수 `FAMILYNEXT_LOG=%LOCALAPPDATA%\FamilyNext\payload.log`를 설정하고 FamilyNext와 Steam을 재시작합니다. 로그에는 버전, 설정, 각 시그니처의 탐색 주소, 각 Hook의 설치 / 건너뛰기 사유, `钩子状态: check=… family=… spawn=… bbuild=… udpq=… recv=…`, 전송 모드와 패치 결과, `RecvPkt 报文对象布局探测成功: buf=+0x10, len=+0x18` 등이 출력됩니다.

**`GET_HOOKS` 필드 읽는 법**

| 필드 | 0 | 1 | 2 |
|---|---|---|---|
| `check` / `family` | 미후킹(잠금 해제 코어 누락) | 이 DLL 활성 | 다른 모듈 인수(여전히 잠금 해제 가능) |
| `spawn` | 미후킹 / 지연 설치 미완료 / 건너뜀 | 이 DLL 활성 | 다른 모듈 인수 |
| `bbuild` / `udpq` / `recv` | 송신 / 수신 패킷 재작성 비활성 | 이 DLL 활성 | 다른 모듈 인수 |
| `transport` | 기본(재작성 없음) | WebSocket(SETL 강제 거짓) | UDP(SETL 강제 참) |

**자주 묻는 질문**

- **다른 가족 구성원이 사용 중이라 플레이 중지를 요구받나요?** `bbuild`, `udpq`, `recv`가 모두 0은 아닌지 확인하세요. 셋 다 0이면 netpacket 시그니처가 일치하지 않거나 `FAMILYNEXT_DISABLE`에 `netpacket`이 포함된 것입니다;
- **OpenSteamTool과 함께 사용하나요?** 완벽 호환, 어느 쪽도 비활성화할 필요 없음: OpenSteamTool이 진입점을 점유할 때 `check=2`는 정상이며 두 후크 계층이 자동 연결되어 중첩 동작; `spawn=0`은 충돌 감지가 의도적으로 양보한 결과로 이것도 정상;
- **Steam 업데이트 후 작동하지 않나요?** 「Steam 업데이트 차단」으로 `steam.cfg`를 기록하면 자동 업데이트를 막을 수 있으며, 이미 업데이트되었다면 시그니처 적응을 기다려야 합니다;
- **플레이 클릭 시 Steam이 크래시하나요?** 새 `FamilyNext.exe`(`SpawnProcess`가 어셈블리 썽크 + 지연 충돌 감지로 변경됨)를 사용 중인지 확인하세요;
- **파일 잔여물**: 과거 `FamilyNext.<hash>.dll` 대체 파일은 다음 시작 시 자동 정리됨; `%LOCALAPPDATA%\FamilyNext\` 전체를 삭제해도 문제없으며 다시 실행하면 재생성됩니다.

---

## 📄 라이선스

이 프로젝트는 [MIT License](LICENSE)로 완전 오픈 소스입니다: 로더(`crates/loader`)와 잠금 해제 코어(`crates/payload`, `FamilyNext.dll`의 전체 소스)는 같은 라이선스를 사용하며 저작권 및 라이선스 고지를 유지하는 조건으로 자유롭게 사용·수정·배포·상업적 이용할 수 있습니다.

- UI 라이브러리: [cpui](https://github.com/DEEIX-AI/cpui)(Apache-2.0).
- 디스어셈블 / 재배치: [iced-x86](https://github.com/icedland/iced-x86)(MIT).
- Windows API 바인딩: [windows-rs](https://github.com/microsoft/windows-rs)(MIT / Apache-2.0).

---

**Family Next** · 순수 Rust 구현 · 가족 공유를 더 간단하게
