# Family Next

**Windows x64 上的 Steam 家庭库解锁管理工具，发布物只有一个 EXE。**

Family Next 是一个使用 C++、Win32 和 GDI+ 编写的 Windows x64 原生工具，用于在 Steam 启动时管理家庭库解锁流程。程序将所需的 `SteamFamily.dll` 直接内嵌到 EXE 中，运行时再释放到本地数据目录，因此发布时只需要一个可执行文件。

关闭主窗口不会退出程序，它会缩到系统托盘继续监听 Steam 的启动。想直接上手，可跳到[使用方法](#使用方法)。

## 功能

主界面只有三个开关：

| 开关 | 作用 |
|---|---|
| **解锁家庭库** | Steam 启动后自动注入内嵌 DLL |
| **随 Steam 启动解锁** | 开机自启并在后台驻留，Steam 启动时自动解锁 |
| **禁止 Steam 更新** | 写入 `steam.cfg`，阻止 Steam 自动更新 |

这三个开关之外，后台还负责：

- 等待 `steamclient64.dll` 加载完成后再执行注入，避免抢在登录握手之前
- 通过 `SteamFamilyUnlockerV2` 命名管道检测 DLL 是否就绪
- 主界面提供「重启 Steam」和「打开日志」，托盘菜单可以显示主界面、打开日志或退出
- 配置、日志和释放出的 DLL 统一保存在 `%LOCALAPPDATA%\FamilyNext`

## 项目结构

```text
.
├── .github/
│   └── workflows/
│       └── build.yml          # GitHub Actions 自动构建
├── payload/
│   └── SteamFamily.dll        # 构建时内嵌的 DLL
├── scripts/
│   ├── build_native.py        # 生成内嵌段、图标资源并链接 EXE
│   └── make_icon.py           # 生成 Windows 应用图标
├── src/
│   └── main.cpp               # C++ 应用源码
├── tests/
│   └── verify_build.py        # 校验 EXE 架构和 DLL 内嵌结果
├── .gitattributes
├── .gitignore
├── build.bat                  # Windows 一键构建脚本
├── LICENSE
├── README.md
└── requirements.txt
```

构建过程中生成的文件统一放在 `build/` 和 `dist/` 中，这两个目录已被 `.gitignore` 忽略，不会提交到 GitHub。

## 构建环境

- Windows x64
- Python 3.11 x64
- `requirements.txt` 中列出的 Python 依赖（`Pillow`、`ziglang`）

项目使用 `ziglang` 提供的 C/C++ 编译器、Windows 链接器和资源编译器，不需要额外安装 Visual Studio。

## 构建方法

### 一键构建

在项目根目录双击：

```bat
build.bat
```

脚本会先检查 `py` 启动器和构建依赖。如果依赖未安装，会先执行：

```bat
py -3.11 -m pip install -r requirements.txt
```

随后依次构建 EXE 并运行校验脚本，两步都通过才会提示 `Build completed: dist\FamilyNext.exe`。

### 手动构建

```bat
py -3.11 -m pip install -r requirements.txt
py -3.11 scripts/build_native.py
py -3.11 tests/verify_build.py
```

构建成功后，可执行文件位于：

```text
dist/FamilyNext.exe
```

构建脚本会打印产物路径和体积：

```text
[build] exe: ...\dist\FamilyNext.exe (xxx.x KB)
```

### 指定 DLL 和输出路径

默认使用 `payload/SteamFamily.dll` 作为内嵌文件。也可以显式指定：

```bat
py -3.11 scripts/build_native.py --dll payload/SteamFamily.dll --output dist/FamilyNext.exe
```

构建脚本会按以下顺序查找 Zig：

1. `ZIG` 环境变量指向的 `zig.exe`
2. `PATH` 中的 `zig.exe`
3. Python 包 `ziglang` 自带的 `zig.exe`

## DLL 内嵌原理

`src/main.cpp` 中声明了两个边界符号：

```cpp
extern "C" const unsigned char kDllStart[];
extern "C" const unsigned char kDllEnd[];
```

它们不是从系统 DLL 导入的符号，而是由构建脚本生成的。

构建时，`scripts/build_native.py` 会生成一份内联汇编的 C++ 源文件，通过 `__asm__` 中的 `.incbin` 指令把 `payload/SteamFamily.dll` 的原始字节放入 EXE 的 `.rdata` 段，并用 `kDllStart`、`kDllEnd` 标记数据的起点和终点。

程序运行时会将这段内嵌数据写入：

```text
%LOCALAPPDATA%\FamilyNext\SteamFamily.dll
```

然后再执行注入。因此，虽然最终发布的是单文件 EXE，但重新构建项目时仍然需要保留 `payload/SteamFamily.dll`。

## 构建校验

`tests/verify_build.py` 会检查：

- 文件是否具有有效的 DOS / PE 结构
- EXE 是否为 x64 架构（`machine == 0x8664`）
- `payload/SteamFamily.dll` 的完整字节是否包含在 EXE 中

校验成功时会输出：

```text
[verify] PASS: FamilyNext.exe is x64 and embeds SteamFamily.dll.
```

## GitHub Actions

`.github/workflows/build.yml` 配置了 Windows 自动构建流程。每次推送代码、创建 Pull Request 或手动触发时，GitHub Actions 会：

1. 安装 Python 3.11 x64
2. 安装 `requirements.txt` 中的依赖
3. 构建 `dist/FamilyNext.exe`
4. 运行构建校验脚本
5. 将 EXE 上传为 Workflow Artifact

构建产物名为 `FamilyNext-windows-x64`，可以在对应 Actions 运行页面的 Artifacts 区域下载。

## 使用方法

1. 运行 `dist/FamilyNext.exe`。
2. 保持「解锁家庭库」开关开启。
3. 点击「重启 Steam」，让 Steam 重新经历完整的启动流程。
4. 在日志中看到 `已解锁 Steam（PID xxxx）` 即表示解锁成功。

首次运行会在 `%LOCALAPPDATA%\FamilyNext` 下生成默认的 `config.ini`，日志写入同目录的 `FamilyNext.log`。

如果 Steam 以管理员权限运行，Family Next 也需要以管理员权限运行。

### 常见问题

- **日志显示「已注入（PID xxxx），但 hook 未确认」**：注入已经完成，但 DLL 没来得及在登录握手前生效。点「重启 Steam」重来一次即可。
- **日志提示找不到 `steam.exe`**：Steam 装在非默认位置时，把安装目录填到 `config.ini` 的 `SteamPath` 项。
- **关闭窗口后找不到程序**：程序仍在托盘运行，双击托盘图标可以重新打开主界面。

## 注意事项

- 仅支持 Windows x64。
- `payload/SteamFamily.dll` 是重新构建所必需的输入文件，请勿删除。
- `build/` 和 `dist/` 都是生成目录，可以安全删除后重新构建。
- 配置、日志和运行释放的 DLL 位于 `%LOCALAPPDATA%\FamilyNext`，不会写在 EXE 旁边。
- 修改 Steam 客户端行为可能违反 Steam 用户协议，请自行评估风险。

## 许可证

Copyright (c) 2026 Auk1sa. All rights reserved.

本项目仅供个人技术学习和研究使用，完整许可与免责声明见 [LICENSE](LICENSE)。未经许可，不得用于商业分发或售卖。请勿用于账号共享买卖或其他违法违规用途。
