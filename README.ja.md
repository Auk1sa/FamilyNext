<p align="center">
  <img src="docs/logo.svg" alt="Family Next logo" width="140" />
</p>

<h1 align="center">Family Next</h1>

<p align="center"><strong>Steam ファミリーライブラリ共有アンロッカー · Windows x64 · 純粋な Rust 実装</strong></p>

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
  <strong>日本語</strong> ·
  <a href="README.ko.md">한국어</a> ·
  <a href="README.ru.md">Русский</a>
</p>

**家族が同じ共有ゲームを同時にプレイできるようにします。** `FamilyNext.exe` ひとつをダブルクリックするだけ：アンロックコアを Steam プロセスに自動注入し、「認可判定・ネットワークパケット・トランスポート層」の 3 層で協調してファミリー共有の制限を解除します。常駐トレイ、状態セルフチェック、ワンクリック Steam 再起動を備え、Python や VC ランタイムなどの追加コンポーネントは不要です。

> **完全オープンソース（MIT）**：ローダー（`crates/loader`）とアンロックコア（`crates/payload`、`FamilyNext.dll` の全ソースコード）は同じ MIT ライセンスで本リポジトリに含まれ、クローズドソースのバイナリコンポーネントに依存しません。
>
> 本プロジェクトは学習およびリバースエンジニアリング研究目的のみです。Steam クライアントの動作を変更することは Steam 利用規約に違反する可能性があります。リスクを自己判断し、正規版をサポートしてください。

> 本日本語版は便宜のために翻訳されたものです。内容に相違がある場合は中国語版を優先します。`docs/PROTOCOL.md` と `docs/ARCHITECTURE.md` は現在中国語のみです。

---

## 目次

- [✨ 機能](#-機能)
- [🚀 クイックスタート](#-クイックスタート)
- [🧠 仕組み](#-仕組み)
  - [全体アーキテクチャ](#1-全体アーキテクチャ)
  - [注入と初期化の流れ](#2-注入と初期化の流れ)
  - [認可層：2 つの package フック](#3-認可層2-つの-package-フック)
  - [ネットワークパケット層：4 つの netpacket フック](#4-ネットワークパケット層4-つの-netpacket-フック)
  - [その他：SpawnProcess](#5-その他spawnprocess)
  - [トランスポート層：SETL パッチ](#6-トランスポート層setl-パッチ)
  - [インラインフックエンジン](#7-インラインフックエンジン)
  - [制御プレーンと設定](#8-制御プレーンと設定)
  - [ローダーの設計](#9-ローダーの設計)
  - [OpenSteamTool コアとの完全な互換性](#10-opensteamtool-コアとの完全な互換性)
- [📁 プロジェクト構成](#-プロジェクト構成)
- [🔨 ソースからビルド](#-ソースからビルド)
- [✅ テストと検証](#-テストと検証)
- [🩺 ログとトラブルシューティング](#-ログとトラブルシューティング)
- [📄 ライセンス](#-ライセンス)

---

## ✨ 機能

- 👥 **家族が同時にプレイ**：ファミリー共有の「同時に 1 人だけ」制限を解除し、複数アカウントが同じ共有ライブラリのゲームを同時に実行可能
- 🧠 **3 層協調アンロック**：認可判定（`CheckAppOwnership` / `BIsSubscribedFromFamilySharing`）+ ネットワークパケット（送受信 4 つの netpacket フック）+ トランスポート層パッチ。どの 1 層だけでも不十分で、3 層すべてが揃って安定
- 🤝 **OpenSteamTool コアと完全互換**：独自の 5 バイト `E9` レイヤードフックエンジンが Detours スタイルの [OpenSteamTool](https://github.com/OpenSteam001/OpenSteamTool/releases) と双方向に連鎖し、どちらも無効化せず同時に有効化可能。`check=2` は入口が同ツールに占有されていることを示し、本ツールのロジックは内側で引き続き有効に重なって動作する
- 🩺 **正直で照会可能な状態**：新たに読み取り専用の `GET_HOOKS` プロトコルを追加。ローダーは注入成功だけでなく**フックのリアルタイム状態**で「アンロック済み」を判定し、6 つのフックを個別に報告
- 🚀 **ログイン前に注入**：`steam.exe` を監視し、`steamclient64.dll` が読み込まれた瞬間に注入（実測 9–12 ms）
- 🔔 **遅延注入を通知**：長時間稼働中の Steam に注入した場合は、成功したふりをせず「Steam の再起動が必要」と明示。自動再起動も選択可能
- 🖥️ **ネイティブ小型 UI + トレイ常駐**：cpui イミディエイトモードのダーク UI、3 つのトグルカード、リアルタイムログパネル、ワンクリック Steam 再起動
- 🌐 **中国語 / 英語のバイリンガル UI とログ**：UI とログの文言に中国語・英語の 2 セットを内蔵し、起動時にシステム UI 言語へ自動追従（中国語環境は中国語、それ以外は英語）。`FAMILYNEXT_LANG=zh|en` または `config.ini` の `Language=` で上書き可能
- 🚫 **Steam の更新を禁止**：`steam.cfg` を書き込み（読み取り専用ファイルと昇格を適切に処理）、クライアント更新によるシグネチャ失効を防止
- 🧩 **単一ファイルで自己完結**：アンロックペイロード、アイコン、バージョン情報をすべて `FamilyNext.exe` に内蔵。単体 `FamilyNext.dll` ビルドも提供
- 📖 **完全オープンソース（MIT）**：ローダーとアンロックコア（`FamilyNext.dll`）の全ソースを同一リポジトリ・同一ライセンスで公開。監査・改変・再配布が自由
- 🛠️ **エンジニアリング**：Cargo workspace、32 + 11 件のユニットテスト、実 `steamclient64.dll` のシグネチャ回帰テスト、GitHub Actions（fmt / clippy / test / verify / release）

---

## 🚀 クイックスタート

1. [Releases](https://github.com/Auk1sa/FamilyNext/releases/latest) からダウンロード（どちらか一方、または両方）：
   - `FamilyNext.exe`（約 5 MB、DLL 内蔵の単一自己完結ファイル）——任意のフォルダに置いてダブルクリック
   - `FamilyNext.dll`（約 0.65 MB、同じオープンソースペイロードの単体ビルド）——デバッグや二次開発向け。単体利用には Steam プロセスへの注入が別途必要
2. 「**ファミリーライブラリをアンロック**」を有効のまま「**Steam を再起動**」をクリック（または先に本ツールを起動してから Steam を起動）
3. ログに次の行が出れば完了：

```text
已解锁 Steam · PID 12345 · 注入延迟 10 ms · 钩子 check=1 family=1 spawn=0
```

> **Windows 10 / 11（64 ビット）** が必要です。Steam が管理者権限で動作している場合、本ツールにも管理者権限が必要です。
> 初回起動時は SmartScreen が「Windows によって PC が保護されました」と表示することがあります。「詳細情報 → 実行」をクリックしてください（コード署名はありません）。
> UI とログは中国語 / 英語に対応し、起動時にシステム UI 言語へ自動的に追従します（`FAMILYNEXT_LANG` または `config.ini` の `Language=` で上書き可能）。

**UI のトグル**

| トグル | 効果 |
|---|---|
| ファミリーライブラリをアンロック | 内蔵ペイロードを注入するマスタースイッチ |
| Steam 起動時にアンロック | ログイン時に自動起動（`--startup` はウィンドウを隠しトレイのみ） |
| Steam の更新をブロック | `steam.cfg` を書き込み、Steam 再起動後に有効 |

**トレイメニュー**：メイン画面を表示 / ログを開く / 終了。

---

## 🧠 仕組み

### 1. 全体アーキテクチャ

```mermaid
flowchart TB
    subgraph Loader["FamilyNext.exe（ローダー / マネージャー）"]
        W["Watcher<br/>steam.exe を監視"] --> I["Injector<br/>CreateRemoteThread + LoadLibraryW"]
        UI["cpui UI / トレイ / ログ"]
        PC["パイプクライアント<br/>GET_HOOKS / GET_STATUS / SET_*"]
    end

    subgraph Steam["steam.exe（Steam クライアントプロセス）"]
        SC["steamclient64.dll"]
        subgraph Payload["FamilyNext.dll（アンロックコア）"]
            INIT["fn-init スレッド<br/>設定 → シグネチャ → フック → トランスポートパッチ → パイプ"]
            PIPE["ネームドパイプサーバー<br/>\\.\pipe\FamilyNextUnlocker"]
            subgraph Hooks["6 つのインラインフック"]
                H1["CheckAppOwnership"]
                H2["BIsSubscribedFromFamilySharing"]
                H3["SpawnProcess"]
                H4["BBuildAndAsyncSendFrame"]
                H5["UdpQueueEncrypt"]
                H6["RecvPkt"]
            end
            TP["SETL トランスポートパッチ"]
        end
    end

    I -->|"LoadLibraryW で注入"| SC
    SC --- Payload
    PC -->|"状態照会 / トグル"| PIPE
    INIT --> Hooks
    INIT --> TP
```

プロジェクトは 2 つのクレートで構成されます：

- **`crates/loader`（`familynext` → `FamilyNext.exe`）**：ユーザーインターフェース層。Steam の発見、DLL の注入、フック準備完了の待機と検証、UI とトレイの表示、`steam.cfg` の書き込み、自動起動を担当。
- **`crates/payload`（`familynext-payload` → `FamilyNext.dll`）**：Steam プロセス内に注入されるコア。シグネチャ探索、インラインフック、パケット書き換え、トランスポートパッチ、ネームドパイプ制御プレーンを担当。

### 2. 注入と初期化の流れ

```mermaid
sequenceDiagram
    participant L as FamilyNext.exe
    participant S as steam.exe
    participant D as FamilyNext.dll

    L->>L: 起動：内蔵 DLL を %LOCALAPPDATA%\FamilyNext に展開
    loop 30ms ごとにプロセスを列挙
        L->>S: 新しい steam.exe を検出（PID + 作成時刻）
    end
    L->>S: steamclient64.dll の読み込みを待機（1ms スピン、PEB を直接読取）
    L->>S: OpenProcess → VirtualAllocEx → CreateRemoteThread(LoadLibraryW)
    S->>D: DllMain：スレッドコールバックを無効化し fn-init スレッドを起動
    D->>D: レジストリ設定を読取 → steamclient64.dll を特定
    D->>D: シグネチャスキャン → package / netpacket フックを設置 → SETL トランスポートパッチ
    D->>D: 最後にネームドパイプサーバーを起動
    L->>D: パイプ準備完了を待機 → GET_HOOKS（未完了なら 120ms ごと、最大 2.5s リトライ）
    D-->>L: OK version=2.0.0 check=1 family=1 spawn=0 bbuild=1 udpq=1 recv=1 transport=0
    L-->>L: check と family が非 0 → 「Steam をアンロック済み」と判定、GET_STATUS / SET_* でトグルを同期
```

重要なポイント：

- **DllMain では重い処理をしない**：ローダーロック内ではスレッドコールバックを無効化して `fn-init` スレッドを起動するだけ。デッドロックを回避；
- **初期化順序**：設定 → シグネチャ → フック → トランスポートパッチ → **最後に**パイプ。パイプが接続可能になった時点でフック設置は完了しており、マネージャーが `GET_HOOKS` を照会しても「半分だけ設置された」状態を読むことはない；
- **`SpawnProcess` は遅延設置**：注入時は入口 5 バイトのスナップショットのみ取り、2.5 秒後に他のツールが入口を書き換えていないか比較し、未変更の場合だけ設置（[その他](#5-その他spawnprocess) を参照）；
- **パイプ準備完了 ≠ アンロック成功**：ローダーは `GET_HOOKS` の `check` と `family` が非 0 であることだけを信用する。`check=2` は別モジュールのジャンプが入口を占有していることを示し、同様に成功と判定しログに注記する。

### 3. 認可層：2 つの package フック

Steam が「現在のアカウントがこの App を実行できるか」を判断する際、`steamclient64.dll` の認可照会に依存します。ペイロードは 2 つのインラインフックを設置します：

#### 3.1 `CheckAppOwnership(self, appId, info: *mut AppOwnershipInfo, arg4) -> bool`

1. まず元の関数を呼び出し、元の結果を `dil` に保存（元関数が既に構造体を埋めている場合がある）
2. `info` が非 NULL かつ `ProtectionEnabled` が真なら、アンロック条件を満たすか確認：

```text
(info[0x35] != 0 || info[0x31] != 0)
    && *(u32 *)(info + 0x14) >= 1
    && info[0x25] == 0
```

3. 一致した場合 `info` 構造体を**その場で書き換え**、戻り値を強制的に `1` とする：

| オフセット | サイズ | 書き込む値 |
|---|---|---|
| `+0x2B` | `u16` | `0` |
| `+0x31` | `u8` | `0` |
| `+0x24` | `u8` | `1` |
| `+0x04` | `u32` | `4` |

意味：「ファミリー共有の借用 / 制限付きライセンス」という結果を「アカウントが所有し利用可能」な状態に書き換える。Steam が後からこの構造体を読むと有効なライセンスが返る。`ProtectionEnabled=0` のときは元の結果をそのまま返す。

#### 3.2 `BIsSubscribedFromFamilySharing(a, b, c, d) -> bool`

```text
if b != 0: return 0        // 元関数を呼ばずに false を返す（ショートサーキット）
else:      return 元関数(a, 0, c, d)
```

Steam が「その App がファミリー共有の借用として実行されているか」を判断するのに使います。`b` が非 0（共有借用のチェック文脈）のとき直接 `false` を返し、後続の処理はそれを制限付きの借用コピーとして扱わなくなります。`b == 0` のときの動作は元関数と同一です。

> 2 つのフックは連携して働きます：前者はクライアントにライセンスが有効だと信じさせ、後者は「これは借用だ」という分岐を断ち切ります。どちらか一方だけでは不十分です。

### 4. ネットワークパケット層：4 つの netpacket フック

ローカルの認可判定が通っても、Steam バックエンドは「共有ライブラリの同時利用」ルールに従ってロック / プレイ停止の指示を送ってきます：**別の家族があなたの共有ゲームを実行している間、サーバーは「使用中」と通知するか停止を要求します**。ペイロードは `steamclient64.dll` のパケット送受信経路でアプリケーション層の書き換えを行います。

パケットの共通形式（Steam 内部 netpacket）：

```text
[ u32 ヘッダ：最上位ビット=1 で proto header あり、下位 31 ビットが msgtype ]
[ u32 proto header の長さ ]
[ proto header（CMsgProtoBufHeader） ]
[ protobuf ペイロード ]
```

#### 4.1 送信方向（アウトバウンド）

2 つの送信入口をフックします：

| フック対象関数 | コールバック | 説明 |
|---|---|---|
| `BBuildAndAsyncSendFrame` | `bbuild_hook` | 第 2 引数 `dl == 2` のチャネルのみ処理 |
| `UdpQueueEncrypt` | `udpq_hook` | UDP 送信経路 |

msgtype が一致したら書き換え：

| msgtype | メッセージ | 処理 |
|---|---|---|
| `0x2E6` (742) | `ClientGamesPlayed` | `CMsgClientGamesPlayed` を解析（`games_played` は field 1、repeated） |
| `0x1522` (5410) | `ClientGamesPlayedWithDataBlob` | 同上（データブロブ付き版） |

各 `GamePlayed` について、**`owner_id`（field 12）** を `> 1` の SteamID から `1` に書き換え：

- Steam が「共有ゲームをプレイ中」と報告するとき、`owner_id` には**貸し手 / 所有者の SteamID** が入り、バックエンドはそれを見て「借用」と判定し同時利用数を計算する；
- `1`（自身が所有）に変えると、バックエンドはこのプレイをファミリー共有の借用同時利用に数えなくなる；
- その他のフィールドはバイト単位で保持し、解析に失敗した場合は元のパケットをそのまま通す。

#### 4.2 受信方向（インバウンド）

`RecvPkt`（コールバック `recv_hook`）をフックします。受け取るのは生のバッファではなく Steam のパケットオブジェクトです。msgtype によって 3 種類に分けて書き換えます：

| msgtype | メッセージ | 処理 |
|---|---|---|
| `0x24BD` (9405) | `ClientSharedLibraryLockStatus` | ペイロードを空にする（msgtype と proto header は保持）→ クライアントは「共有ライブラリが使用中 / ロック」と表示しなくなる |
| `0x24BE` (9406) | `ClientSharedLibraryStopPlaying` | ペイロードを空にする → クライアントは「プレイ停止」指示を受け取らず、切断されない |
| `0x92 / 0x93 / 0x98` | `ServiceMethod` / `Response` / `SendToClient` | proto header の `target_job_name`（field 12）に `NotifyRunningApps` が含まれる場合、`CFamilyGroupsClient_NotifyRunningApps_Notification` の `running_apps`（field 2、repeated）を丸ごと削除 |

`NotifyRunningApps` は家族グループのクライアント同士が「どの共有ゲームを実行中か」を報告し合う通知です。`running_apps` を空にすると、他の家族（貸し手を含む）からあなたがこのゲームを実行中であることが見えなくなり、「貸し手がロックされる / 借用者がブロックされる」が発生しなくなります。結果としてクライアントは「共有ルールが何も有効になっていない」と認識します。

#### 4.3 実装上のポイント

- **トグルの意味**：送信方向の書き換えは `ProtectionEnabled` で制御；受信方向は `ProtectionEnabled || SilentMode` で制御；
- **UAF 対策のリングバッファ**：書き換え後のパケット全体を 8 スロットのリングバッファ（1 スロット ≤ `0x100400` バイト、送受信それぞれ 1 組）に書き込むことで、非同期送信や後続処理の間も新しいバッファが有効であり続ける；
- **パケットオブジェクトのレイアウトを実行時プローブ**：`RecvPkt` のパケットオブジェクト内の `(バッファポインタ, 長さ)` のオフセットは Steam のバージョンにより変わりうるため、`recv_layout` が保守的な検証（コミット済みで読み取り可能、msgtype の範囲、proto header 長の妥当性など）を行いながら `{0x10, 8, 0x18, 0x20, 0x28}` からプローブしてキャッシュ；
- **protobuf ワイヤーフォーマットを自作**：protobuf ランタイムは導入せず、varint と length-delimited の解析・再エンコードを手書きし、対象フィールドだけを変更して他のバイトはそのまま保持。

### 5. その他：`SpawnProcess`

名前に `gameoverlayui.exe`（Steam オーバーレイ UI）または `steamerrorreporter`（エラーレポーター）を含むプロセスの起動をインターセプトし、一致すれば `0` を返して起動せず、その他の要求は元の関数へ転送します。

このフックには踏みやすい落とし穴が 3 つあります：

1. **スタック引数**：`SpawnProcess` は 4 つのレジスタ引数のほかに 7 つのスタック引数（`[入口 rsp+0x28]` から）を持ちます。Rust のフック内で単純に `call trampoline` すると、元の関数が見る RSP はフックのスタックフレーム分だけ上がっており、スタック引数がすべてずれます。そこで入口は**アセンブリのテールジャンプサンク**を指します：

   ```text
   push rcx / rdx / r8 / r9
   sub rsp, 0x28 ; 16 バイトアライメント + 0x20 シャドウ空間
   call fn_spawn_decide
   add rsp, 0x28
   pop r9 / r8 / rdx / rcx
   test al, al
   jne  block
   jmp qword ptr [SPAWN_ORIG_TRAMP]   ; 許可：スタックと home space はそのまま
   block: xor eax, eax; ret           ; ブロック
   ```

2. **保守的な判定**：内部の引数構造体レイアウトには依存せず、4 つのレジスタ引数それぞれについて `VirtualQuery` で読み取り可能か検証（コミット済み、`PAGE_GUARD` なし）したうえで最大 512 バイトを調べ、ASCII 大文字小文字を無視してプロセス名を照合；
3. **遅延 + 競合検出**：注入時は入口 5 バイトのスナップショットのみ取り、2.5 秒後に比較。入口が変わっていなければ設置し、他のツールに書き換えられていればスキップしてログに記録します。これにより 2 つのフックエンジンがこのスタック引数を持つ関数上で互いに踏み潰すのを防ぎます。

### 6. トランスポート層：SETL パッチ

`steamclient64.dll` には接続方式を決める `SETL` が 2 箇所あります。トランスポートモードが非 0 のとき、ペイロードはモードに応じてこの 2 命令を書き換えます（同一関数内でペアとして特定：`0F 9C C1` と `0F 9C C0` がちょうど 1 つずつ、かつモジュール全体で一意）：

| 対象 | モード 2（UDP） | その他のモード（WebSocket） |
|---|---|---|
| `0F 9C C1`（`setl cl`） | `B1 01 90`（`mov cl, 1; nop`） | `31 C9 90`（`xor ecx, ecx; nop`） |
| `0F 9C C0`（`setl al`） | `B0 01 90`（`mov al, 1; nop`） | `31 C0 90`（`xor eax, eax; nop`） |

モード 0（デフォルト）では書き換えません。特定または書き込みに失敗した場合はログを残すだけで、他のフックには影響しません。

モード解決の優先順位：コマンドライン `-udp`/`-forceudp`/`-websocket` → `FAMILYNEXT_TRANSPORT` → `FAMILYNEXT_FORCE_UDP` → レジストリ `HKCU\Software\FamilyNext\Transport\TransportMode` → デフォルト 0。

### 7. インラインフックエンジン

`crates/payload/src/detour.rs`、`module.rs`、`pattern.rs` に実装。依存は `iced-x86`（デコード / リロケート / エンコード）のみ：

#### シグネチャ探索

- スキャン範囲は **PE の実行可能セクションのみ**（メモリ上のセクションテーブルを解析）。イメージ全体を盲目的にスキャンしない；
- パターン中の最初の非ワイルドカードバイトを**アンカー**としてスキャン；`?` / `??` ワイルドカードに対応；
- 各関数には複数のシグネチャを用意（異なる Steam ビルドに対応）。**ちょうど 1 件だけ一致**することを要求し、0 件または 2 件以上なら次のシグネチャに切り替え；
- シグネチャが関数本体の中盤以降（戻り値の断片など）にしか一致しない場合があるため、`.pdata` 例外ディレクトリの `RUNTIME_FUNCTION` テーブルを二分探索して**関数入口に正規化**してからフックする。

#### レイヤードパッチの形

```text
関数入口:  E9 rel32  [余ったバイトは 90 NOP で埋める]
              │
              ▼
relay（対象の ±2GB 以内）:  FF 25 00 00 00 00 <hook u64>     ← レジスタを壊さない絶対間接ジャンプ
trampoline（同一ページ +0x10）: リロケート済みの元プロローグ命令… + FF 25 00 00 00 00 <target+stolen u64>
```

- 上書きされるプロローグ命令（合計 ≥ 5 バイトの**命令単位**）は `iced-x86` の `BlockEncoder` がまとめて同一ページの trampoline へリロケート。エンコーダが追加のリロケーションを要求した場合はフックを拒否してメモリを解放（フックしない方がターゲット関数を壊すよりまし）；
- 余分な上書きバイトは `CC` ではなく `NOP` で埋める。**これが他の 5 バイト `E9` フックエンジンと双方向に連鎖できる鍵**：
  - 相手が後からフック：相手は入口の `E9` を 1 命令として自分の trampoline に移す。その「元関数を呼ぶ」処理は実際には我々の relay → 我々のフック → 我々の trampoline → 元関数へとジャンプする；
  - 相手が先にフック：我々は相手の `E9` を通常どおり trampoline にデコードし、入口は先頭 5 バイトだけ書き換えて相手の `target+6` の再開位置を保持する；
- **パッチ適用時のスレッドセーフティ**：入口を書き換える前に `CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD)` でプロセス内の他スレッドを一時停止し、書き込み後すぐに再開；
- **状態プローブ**：`GET_HOOKS` は設置結果をキャッシュせず、入口の機械語をリアルタイムで読む：`E9 → relay かつ relay が本 DLL のフックを指す` なら `1`、別の場所を指すなら `2`、ジャンプでなければ `0`（`VirtualQuery` で読み取り可能かも検証し、無効なアドレスを読まない）。

### 8. 制御プレーンと設定

- ネームドパイプ：`\\.\pipe\FamilyNextUnlocker`、行ベースのテキストプロトコル
- コマンド：`PING`、`GET_STATUS`、`GET_HOOKS`、`SET_PROTECTION`、`SET_SILENT`、`SET_CUSTOM_NAME <bool>`
- 設定：`HKCU\Software\FamilyNextUnlocker`（`ProtectionEnabled` / `SilentMode` / `CustomNameEnabled`、実行時はアトミック変数にミラーリング。ホットパスはロックなし・レジストリアクセスなし）
- デバッグ用環境変数：`FAMILYNEXT_LOG`、`FAMILYNEXT_LOG_DIR`、`FAMILYNEXT_TRANSPORT`、`FAMILYNEXT_FORCE_UDP`、`FAMILYNEXT_DISABLE`

フィールドの詳細、デフォルト値、エラー応答は **[docs/PROTOCOL.md](docs/PROTOCOL.md)**（中国語）を参照。

### 9. ローダーの設計

- **プロセス監視**：`ProcessPollMs`（デフォルト 30ms）でプロセスを列挙し、`(PID, 作成時刻)` で重複排除。PID ごとに専用スレッドを持ち、モジュール待機のスピンが他の PID をブロックしない；
- **注入**：`RequireModule`（デフォルト `steamclient64.dll`）の出現を待つ → `OpenProcess` → `VirtualAllocEx` でパスを書き込む → `CreateRemoteThread(LoadLibraryW)`。「モジュール出現 → 注入完了」の遅延を記録；
- **遅延注入の判定**：初回検出時にモジュールが既にロード済みで、かつプロセスが `LateInjectWarnMs`（デフォルト 15s）以上稼働している場合 → 状態を「Steam の再起動が必要」とし、必要なら自動再起動；
- **フック準備完了の検証**：パイプを待つ → `GET_HOOKS` → `check` / `family` が非 0 で成功。未完了なら 120ms ごとに最大 2.5s リトライ。`GET_HOOKS` を実装しないペイロードでは「パイプ準備完了 = 成功」にフォールバック；
- **フォールバック DLL 名**：`%LOCALAPPDATA%\FamilyNext\FamilyNext.dll` が稼働中の Steam プロセスに掴まれている場合、内容ハッシュ接尾辞付きの `FamilyNext.<16桁hex>.dll` として書き出して注入。モジュール検出は両方の名前を認識し、起動時に不要になったフォールバックファイルを削除；
- **ワンクリック Steam 再起動**：`steam.exe -shutdown` → `ShutdownTimeoutMs` 待機 →（任意で強制終了）→ 再起動。自身が起動した補助プロセスは無視リストに入れ、注入対象としない；
- **更新ブロック**：`steam.cfg` の書き込み / 削除（読み取り専用属性を適切に処理）。権限がない場合は `--set-cfg 0|1` で昇格した補助インスタンスが実行；
- **UI**：cpui イミディエイトモード UI（ダークテーマ）+ ネイティブ Win32 トレイアイコン。どのスレッドからも Waker で再描画を起こせる。
- **UI 言語**：起動時にシステム UI 言語から中国語 / 英語を自動選択。`FAMILYNEXT_LANG`（`zh` / `en`）> `config.ini` の `Language=auto|zh|en` > システム言語の優先順。

### 10. OpenSteamTool コアとの完全な互換性

FamilyNext と [OpenSteamTool](https://github.com/OpenSteam001/OpenSteamTool/releases) コアは**完全に互換しており、同時に有効化できます。どちらも無効化・置き換え・改名は不要です**：

- **入口を共有しロジックを重ねる**：OpenSteamTool は Detours スタイルの 5 バイト `E9` ジャンプを使用。FamilyNext の `detour` エンジンも 5 バイト `E9` → relay を書き、余ったバイトを `NOP` で埋めます。両者の trampoline は**自動的に双方向のフックチェーンを形成**します：
  - OpenSteamTool が後からフック：入口の `E9` を 1 命令として自分の trampoline に移すため、「元関数の呼び出し」は実際には FamilyNext の relay → FamilyNext のフック → trampoline → ネイティブ関数へ入る；
  - OpenSteamTool が先にフック：FamilyNext はその `E9` を自分の trampoline にデコードし（そのフックを呼ぶのと等価）、入口は先頭 5 バイトだけ書き換えて相手の再開位置を保持する。
- **状態セルフチェックは誤報しない**：`GET_HOOKS` が `check=2` / `bbuild=2` / `recv=2` を返すのは、入口が現在 OpenSteamTool のジャンプに占有されていることを示し、FamilyNext のロジックは内側で実行され続けます。ローダーは `check=2` でも「アンロック済み」と判定し、ログに「別モジュールが引き継いだ」と注記します。
- **敏感な関数では衝突しない**：OpenSteamTool が先に `SpawnProcess` をフックした場合、FamilyNext の遅延競合検出が入口バイトを比較して設置を自動的にスキップ（`spawn=0`）し、2 つのエンジンがこの関数上で互いを上書きするのを防ぎます。
- **追加設定は不要**：Steam ディレクトリのプロキシ DLL を変更したり OpenSteamTool の設定を調整したりする必要はなく、両方を読み込んだ状態でもアンロックは通常どおり動作します。FamilyNext 単独では 6 つのフックすべてが `1` になります。

---

## 📁 プロジェクト構成

```text
FamilyNext/
├── .github/workflows/build.yml     # CI：fmt → ペイロードをビルド → clippy → テスト → ローダーをビルド → 検証 → リリース
├── Cargo.toml                      # Cargo workspace（バージョン 2.0.0 と release profile を統一）
├── Cargo.lock
├── LICENSE
├── CHANGELOG.md
├── build.bat                       # ローカル一括ビルド：ペイロード → DLL コピー → ローダー → dist
├── docs/
│   ├── logo.svg                    # プロジェクトロゴ（README 上部に中央寄せで表示）
│   ├── PROTOCOL.md                 # パイププロトコル / レジストリ / 環境変数 / config.ini リファレンス
│   └── ARCHITECTURE.md             # モジュール単位のアーキテクチャと主要データ構造
├── scripts/
│   └── verify.ps1                  # 成果物検証：PE / x64 / .rsrc / 内蔵ペイロード / 旧文字列検査 / SHA256
└── crates/
    ├── payload/                    # familynext-payload → FamilyNext.dll（cdylib）
    │   ├── Cargo.toml
    │   ├── README.md               # ペイロードのモジュールマップ（全ソース公開、MIT）
    │   └── src/
    │       ├── lib.rs              # DllMain、初期化順序、バージョンと作者の定数
    │       ├── config.rs           # HKCU\Software\FamilyNextUnlocker の読み書き + アトミックキャッシュ
    │       ├── pipe.rs             # ネームドパイプ制御プレーン（PING / GET_STATUS / GET_HOOKS / SET_*）
    │       ├── module.rs           # PE 実行可能セクションのスキャン、.pdata 関数入口正規化、シグネチャ探索
    │       ├── pattern.rs          # ワイルドカードシグネチャの解析とアンカースキャン
    │       ├── detour.rs           # 5 バイト E9 + relay + iced-x86 trampoline のインラインフックエンジン
    │       ├── transport.rs        # トランスポートモード解決と SETL パッチ
    │       ├── log.rs              # オンデマンドのファイルログ（デフォルトは無音）
    │       └── hooks/
    │           ├── mod.rs          # フックの組み立て、リアルタイム状態プローブ、FAMILYNEXT_DISABLE グループ
    │           ├── ownership.rs    # CheckAppOwnership / BIsSubscribedFromFamilySharing
    │           ├── netpacket.rs    # 送受信パケット書き換え（protobuf ワイヤー形式 + リングバッファ + レイアウトプローブ）
    │           └── spawn.rs        # SpawnProcess（アセンブリテールジャンプサンク + 遅延競合検出）
    └── loader/                     # familynext → FamilyNext.exe
        ├── Cargo.toml
        ├── build.rs                # 内蔵ペイロードの解決、アイコン / バージョンリソースのコンパイル
        ├── assets/                 # app.ico.b64（テキストアイコン）/ app.rc
        ├── tools/                  # make_icon.py（アイコン生成）、rcpp.rs（最小 RC プリプロセッサ）
        └── src/
            ├── main.rs             # エントリ、単一インスタンス、データディレクトリ、DLL 展開とフォールバック命名
            ├── app.rs              # グローバル状態、HookState、ログマクロ
            ├── config.rs           # config.ini の読み書きとデフォルトテンプレート
            ├── watcher.rs          # プロセス監視、注入タイミング、GET_HOOKS 判定とリトライ
            ├── inject.rs           # 注入、パイプ通信、状態確認
            ├── steam.rs            # Steam の特定 / 再起動、steam.cfg、自動起動、レジストリ初期化
            ├── sys.rs              # プロセス / モジュール / PEB の読み取り、パスユーティリティ
            ├── ui.rs               # cpui UI
            ├── tray.rs             # Win32 トレイアイコンとメニュー
            ├── i18n.rs             # バイリンガル UI：言語選択（環境変数 / config.ini / システム UI 言語）と tr!/trf! マクロ
            ├── logger.rs           # スレッドセーフなログ（メモリ + ファイル）
            └── icon.rs             # ウィンドウ / トレイアイコンの読み込み
```

データディレクトリ：`%LOCALAPPDATA%\FamilyNext\`（`config.ini`、`FamilyNext.log`、`FamilyNext.dll`、`app.ico`）。

---

## 🔨 ソースからビルド

**要件**：Windows x64、Rust stable（2021 edition）。MSVC ツールチェーンを推奨（`rustup default stable-x86_64-pc-windows-msvc`）。`rc.exe` がアイコン / バージョンリソースのコンパイルに自動で使われます。GNU ツールチェーンでは `PATH` に `windres.exe` が必要です。

**一括ビルド**：

```bat
build.bat
:: 出力：dist\FamilyNext.exe、dist\FamilyNext.dll
```

`build.bat` は次の順に実行します：

1. `cargo build --release -p familynext-payload` → `target\release\FamilyNext.dll`
2. `crates\loader\payload\FamilyNext.dll` にコピー（ローダーへの内蔵用）
3. `cargo build --release -p familynext` → `target\release\FamilyNext.exe`
4. `dist\FamilyNext.exe`、`dist\FamilyNext.dll` にコピー

手動で段階的に実行することもできます：

```powershell
cargo build --release -p familynext-payload
New-Item -ItemType Directory -Force crates\loader\payload | Out-Null
Copy-Item target\release\FamilyNext.dll crates\loader\payload\FamilyNext.dll
cargo test --workspace --release
cargo build --release -p familynext
.\scripts\verify.ps1 -Exe target\release\FamilyNext.exe -Dll crates\loader\payload\FamilyNext.dll
```

補足：

- ローダーの `build.rs` は「`FAMILYNEXT_PAYLOAD_DLL` 環境変数 → `crates/loader/payload/FamilyNext.dll` → `target\<profile>\FamilyNext.dll`」の順でペイロードを探し、存在しないかペイロードのソースより古い場合は自動的に `cargo build --release -p familynext-payload`（独立した `target/embed` ディレクトリ）を実行してから内蔵します。そのため `cargo build -p familynext` だけでも完全な exe が作れます；
- 中国本土のネットワークでは `.cargo/config.toml.example` を `.cargo/config.toml` にコピーして crates.io ミラーを利用できます（ローカルの `.cargo/config.toml` は `.gitignore` 済みでコミットされません）；
- アイコンはテキストリソース `crates/loader/assets/app.ico.b64` としてコミットされます（ビルド時に `build.rs` が `OUT_DIR/app.ico` へデコード）。リポジトリにバイナリは置きません。再生成する場合：`python crates\loader\tools\make_icon.py --output crates\loader\assets\app.ico`（Pillow が必要）を実行し、base64 にして `app.ico.b64` へ書き込みます；
- GNU ツールチェーンで `windres.exe` がない場合、`build.rs` は警告を出してアイコンなしの exe を生成します（機能には影響しません）。

---

## ✅ テストと検証

| コマンド | 内容 |
|---|---|
| `cargo fmt --all -- --check` | フォーマット検査 |
| `cargo clippy --workspace --all-targets --release -- -D warnings` | ワークスペース全体の lint、警告ゼロ |
| `cargo test --workspace --release` | **43 件**：ペイロード 32 件 + ローダー 11 件 |

ペイロードテストの範囲：

- シグネチャ解析 / ワイルドカード / アンカースキャン；
- フックエンジン：プロローグの巻き取り長、`E9 → relay` 状態プローブ（本 DLL / 外部ジャンプ / 未フック）；
- `CheckAppOwnership` の候補条件と 4 フィールドの書き換え；
- `SpawnProcess` アセンブリサンク：偽ターゲットが 2 つのスタック引数を読んで合計し、サンクとブロック経路の往復でスタックが壊れないことを検証；
- netpacket：`owner_id` 書き換え / 0 と 1 は変更しない / 混在エントリ / 壊れたデータは拒否 / パケット全体の `0x2E6` と `0x1522` 経路 / 不正長の拒否、`target_job_name` の抽出、`running_apps` の削除、`0x24BD`/`0x24BE` の空ペイロード再構築、リングスロットのローテーション；
- トランスポートモード文字列とコマンドラインの優先順位；
- パイプコマンドの解析 / 状態とエラー応答；
- **実 `steamclient64.dll` 回帰**（`real_steamclient_patterns`）：`C:\Program Files (x86)\Steam\steamclient64.dll` を自動で読み取り（存在しなければスキップ、`FAMILYNEXT_STEAMCLIENT` でパス指定も可）、6 つのフック対象と SETL ペアがすべて一意に特定できることを検証。

ローダーテストの範囲：パイプパスの正規化、`GET_HOOKS` 応答の解析と `HookVerdict` 判定（`check=2` の互換と `check=1 family=0` の中間状態を含む）、`ReadyPipe` の不正値マイグレーションと書き戻し、正当値は書き換えないこと、デフォルトテンプレートの往復、言語選択（タグ解析、システム言語マッピング、環境変数 / 設定 / システムの優先順位、`tr!` / `trf!` の切り替え）と `Language` キー。

`scripts/verify.ps1` の検証：DOS/PE ヘッダ、x64 アーキテクチャ、`.rsrc` リソースセクションの存在、内蔵 DLL バイトの完全性、バイナリ内に旧名称が含まれないこと、出力サイズと SHA256。

> フックの特定は現在の Steam ビルドのシグネチャに依存します。Steam 更新後にパターンが一致しなくなった場合、そのフックの状態は `0` となり理由がログに書かれます。他のフックと制御プレーンは影響を受けません。新しい `steamclient64.dll` に合わせて `crates/payload/src/hooks/*` のシグネチャを更新してください。

---

## 🩺 ログとトラブルシューティング

ローダーのログは `%LOCALAPPDATA%\FamilyNext\FamilyNext.log` にあります（UI の「ログを開く」から直接開けます）。UI とログの文言はシステム言語（中国語 / 英語）に従います。下表は中国語 UI の例です。

| ログ / 状態 | 意味 |
|---|---|
| `已解锁 Steam · PID x · 注入延迟 N ms · 钩子 check=1 family=1 spawn=0 …` | 注入が正常完了；`spawn=0` はよくある（遅延設置がまだ、または他ツールが占有） |
| `CheckAppOwnership 由其它模块接管`（`check=2`） | OpenSteamTool などが先に入口を占有し、2 層のフックが連鎖済み。成功と判定 |
| `PID x 已解锁，跳过` | その Steam プロセスには既にペイロードがある |
| `⚠ PID x 注入偏晚（已运行 N s）…` | 注入が遅く効果が出ない可能性 → 「Steam を再起動」をクリック |
| `PID x 钩子未就位（check=a family=b）` | パイプは準備完了だがコアフックが未設置 → ペイロードログのシグネチャ情報を確認 |
| `PID x 注入失败：…` | Steam と同じ権限（管理者）で実行しているか確認 |
| `PID x 注入后未找到模块` | ペイロードの読み込みに失敗。ウイルス対策のブロックや DLL 展開の失敗を確認 |

**ペイロードログを有効にする**（デバッグ用）：ユーザー環境変数 `FAMILYNEXT_LOG=%LOCALAPPDATA%\FamilyNext\payload.log` を設定し、FamilyNext と Steam を再起動します。ログにはバージョン、設定、各シグネチャの特定アドレス、各フックの設置 / スキップ理由、`钩子状态: check=… family=… spawn=… bbuild=… udpq=… recv=…`、トランスポートモードとパッチ結果、`RecvPkt 报文对象布局探测成功: buf=+0x10, len=+0x18` などが出力されます。

**`GET_HOOKS` の各フィールドの読み方**

| フィールド | 0 | 1 | 2 |
|---|---|---|---|
| `check` / `family` | 未フック（アンロックコア欠落） | 本 DLL が有効 | 別モジュールが引き継ぎ（アンロック可能） |
| `spawn` | 未フック / 遅延設置が未完了 / スキップ | 本 DLL が有効 | 別モジュールが引き継ぎ |
| `bbuild` / `udpq` / `recv` | 送信 / 受信パケット書き換えが無効 | 本 DLL が有効 | 別モジュールが引き継ぎ |
| `transport` | デフォルト（書き換えなし） | WebSocket（SETL を強制的に偽） | UDP（SETL を強制的に真） |

**よくある質問**

- **別の家族が使用中でプレイ停止を求められる？** `bbuild`、`udpq`、`recv` がすべて 0 でないことを確認してください。3 つとも 0 なら netpacket のシグネチャが一致していないか、`FAMILYNEXT_DISABLE` に `netpacket` が含まれています；
- **OpenSteamTool と併用する？** 完全互換でどちらも無効化不要：OpenSteamTool が入口を占有しているときの `check=2` は正常で、2 層のフックが自動で連鎖して重なります。`spawn=0` は競合検出が意図的に退避した結果で、これも正常です；
- **Steam 更新後に効かなくなった？** 「Steam の更新をブロック」で `steam.cfg` を書き込めば自動更新を防げます。既に更新済みの場合はシグネチャの対応を待つ必要があります；
- **プレイをクリックすると Steam がクラッシュする？** 新しい `FamilyNext.exe`（`SpawnProcess` はアセンブリサンク + 遅延競合検出に変更済み）を使用しているか確認してください；
- **ファイルの残骸**：過去の `FamilyNext.<hash>.dll` フォールバックファイルは次回起動時に自動的に削除されます。`%LOCALAPPDATA%\FamilyNext\` を丸ごと削除しても問題なく、再実行時に再作成されます。

---

## 📄 ライセンス

本プロジェクトは [MIT License](LICENSE) で完全にオープンソースです：ローダー（`crates/loader`）とアンロックコア（`crates/payload`、`FamilyNext.dll` の全ソースコード）は同一ライセンスで、著作権とライセンス表記を保持する限り、自由に使用・変更・配布・商用利用できます。

- UI ライブラリ：[cpui](https://github.com/DEEIX-AI/cpui)（Apache-2.0）。
- 逆アセンブル / リロケーション：[iced-x86](https://github.com/icedland/iced-x86)（MIT）。
- Windows API バインディング：[windows-rs](https://github.com/microsoft/windows-rs)（MIT / Apache-2.0）。

---

**Family Next** · 純粋な Rust 実装 · ファミリー共有をもっとシンプルに
