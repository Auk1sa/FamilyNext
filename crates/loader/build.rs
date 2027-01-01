//! 加载器构建脚本：
//! 1. 把应用图标与版本信息编译成 PE 资源并链接进 exe（资源管理器 / 任务栏 / 文件属性里显示图标），
//!    并把图标写到 `OUT_DIR/app.ico` 供 `icon.rs` 的 `include_bytes!` 使用；
//! 2. 解析要内嵌的载荷 `FamilyNext.dll` 路径，通过 `FAMILYNEXT_PAYLOAD_DLL` 环境变量交给
//!    `main.rs` 的 `include_bytes!`。
//!
//! 载荷定位顺序：
//! 1. 环境变量 `FAMILYNEXT_PAYLOAD_DLL` 指向的文件；
//! 2. `crates/loader/payload/FamilyNext.dll`（`build.bat` / CI 在编译加载器前复制过来）；
//! 3. 工作区产物 `target/<profile>/FamilyNext.dll`；
//! 4. 以上都没有、或比载荷源码旧：自动调用 `cargo build --release -p familynext-payload`
//!    （独立 `target/embed` 目录，避免与当前构建抢锁），改用其产物。
//!
//! 图标来源：优先 `assets/app.ico`，其次解码仓库文本资源 `assets/app.ico.b64`，
//! 都没有则用 `tools/make_icon.py`（需要 Python + Pillow）生成到 `OUT_DIR/app.ico`。
//!
//! 资源编译器按以下顺序查找，找不到就跳过（只告警不失败）：
//! `RC` / `WINDRES` / `ZIG` 环境变量 → PATH 里的 rc.exe / windres.exe / zig.exe → python `ziglang` 包自带的 zig.exe

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

fn find_in_path(name: &str) -> Option<PathBuf> {
    let paths = env::var_os("PATH")?;
    for dir in env::split_paths(&paths) {
        let p = dir.join(name);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

fn find_zig_python() -> Option<PathBuf> {
    for py in ["py", "python", "python3"] {
        let mut cmd = Command::new(py);
        if py == "py" {
            cmd.arg("-3.11");
        }
        let out = cmd
            .args([
                "-c",
                "import ziglang,os;print(os.path.join(os.path.dirname(ziglang.__file__),'zig.exe'))",
            ])
            .output();
        if let Ok(o) = out {
            if o.status.success() {
                let p = PathBuf::from(String::from_utf8_lossy(&o.stdout).trim());
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    None
}

/// 迷你 base64 解码（解码仓库内的 `assets/app.ico.b64`，避免在源码仓库里存二进制）。
fn decode_base64(input: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut buf: u32 = 0;
    let mut bits: u32 = 0;
    for b in input.bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' | b'\r' | b'\n' | b' ' | b'\t' => continue,
            _ => return None,
        };
        buf = (buf << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
            buf &= (1 << bits) - 1;
        }
    }
    Some(out)
}

// ---------------------------------------------------------------- 载荷解析

/// 递归收集 `dir` 下所有 `.rs` 文件。
fn collect_rs(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            collect_rs(&p, out);
        } else if p.extension().and_then(|s| s.to_str()) == Some("rs") {
            out.push(p);
        }
    }
}

/// 载荷相关源文件（任一变化都需要重新内嵌 DLL）。
fn payload_sources(root: &Path) -> Vec<PathBuf> {
    let mut v = Vec::new();
    collect_rs(&root.join("crates/payload/src"), &mut v);
    for rel in ["crates/payload/Cargo.toml", "Cargo.toml", "Cargo.lock"] {
        let p = root.join(rel);
        if p.is_file() {
            v.push(p);
        }
    }
    v
}

fn newest_mtime(files: &[PathBuf]) -> Option<SystemTime> {
    files
        .iter()
        .filter_map(|p| fs::metadata(p).ok()?.modified().ok())
        .max()
}

fn is_fresh(dll: &Path, sources: &[PathBuf]) -> bool {
    let Ok(dll_time) = fs::metadata(dll).and_then(|m| m.modified()) else {
        return false;
    };
    match newest_mtime(sources) {
        Some(src_time) => dll_time >= src_time,
        None => true,
    }
}

/// 用独立 target 目录编译载荷，避免与当前构建的 target 锁冲突。
fn build_payload_nested(root: &Path) -> Option<PathBuf> {
    let cargo = env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let embed_target = root.join("target").join("embed");
    println!(
        "cargo:warning=FamilyNext.dll 缺失或过期，正在编译载荷：cargo build --release -p familynext-payload"
    );
    let status = Command::new(cargo)
        .current_dir(root)
        .env_remove("CARGO_TARGET_DIR")
        .args([
            "build",
            "--release",
            "-p",
            "familynext-payload",
            "--target-dir",
        ])
        .arg(&embed_target)
        .status();
    match status {
        Ok(s) if s.success() => {
            let dll = embed_target.join("release").join("FamilyNext.dll");
            dll.is_file().then_some(dll)
        }
        _ => None,
    }
}

fn resolve_payload(manifest: &Path, root: &Path) -> PathBuf {
    let sources = payload_sources(root);
    for p in &sources {
        println!("cargo:rerun-if-changed={}", p.display());
    }

    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(p) = env::var_os("FAMILYNEXT_PAYLOAD_DLL") {
        candidates.push(PathBuf::from(p));
    }
    candidates.push(manifest.join("payload").join("FamilyNext.dll"));
    let profile = env::var("PROFILE").unwrap_or_else(|_| "debug".into());
    let target_dir = env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("target"));
    candidates.push(target_dir.join(&profile).join("FamilyNext.dll"));

    for c in candidates {
        if c.is_file() && is_fresh(&c, &sources) {
            let abs = fs::canonicalize(&c).unwrap_or(c);
            println!("cargo:rerun-if-changed={}", abs.display());
            return abs;
        }
    }

    if let Some(dll) = build_payload_nested(root) {
        let abs = fs::canonicalize(&dll).unwrap_or(dll);
        println!("cargo:rerun-if-changed={}", abs.display());
        return abs;
    }

    panic!(
        "找不到可内嵌的 FamilyNext.dll：请先运行 build.bat，或设置环境变量 FAMILYNEXT_PAYLOAD_DLL 指向已编译的载荷"
    );
}

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let root = manifest
        .parent()
        .and_then(|p| p.parent())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| manifest.clone());
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());

    // 1) 解析并内嵌载荷 DLL
    let payload = resolve_payload(&manifest, &root);
    println!(
        "cargo:rustc-env=FAMILYNEXT_PAYLOAD_DLL={}",
        payload.display()
    );

    // 2) 图标与资源
    let assets = manifest.join("assets");
    println!("cargo:rerun-if-changed=assets/app.ico");
    println!("cargo:rerun-if-changed=assets/app.ico.b64");
    println!("cargo:rerun-if-changed=tools/make_icon.py");
    println!("cargo:rerun-if-changed=assets/app.rc");
    println!("cargo:rerun-if-changed=build.rs");

    // 图标：assets/app.ico（本地可选）→ assets/app.ico.b64（仓库文本资源）→ tools/make_icon.py
    let ico = assets.join("app.ico");
    let ico_out = out_dir.join("app.ico");
    let mut have_ico = false;
    if ico.is_file() {
        have_ico = fs::copy(&ico, &ico_out).is_ok();
    }
    if !have_ico {
        let ico_b64 = assets.join("app.ico.b64");
        if ico_b64.is_file() {
            if let Ok(text) = fs::read_to_string(&ico_b64) {
                if let Some(bytes) = decode_base64(&text) {
                    have_ico = fs::write(&ico_out, bytes).is_ok();
                }
            }
        }
    }
    if !have_ico {
        let script = manifest.join("tools").join("make_icon.py");
        if script.is_file() {
            for py in ["py", "python", "python3"] {
                let mut cmd = Command::new(py);
                if py == "py" {
                    cmd.arg("-3.11");
                }
                let ok = cmd
                    .arg(&script)
                    .arg("--output")
                    .arg(&ico_out)
                    .status()
                    .map(|st| st.success())
                    .unwrap_or(false);
                if ok && ico_out.is_file() {
                    have_ico = true;
                    break;
                }
            }
        }
    }
    if !have_ico {
        println!("cargo:warning=缺少图标资源（assets/app.ico.b64），且无法用 tools/make_icon.py 生成（需要 Python + Pillow），本次构建不带图标");
        return;
    }

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let rc_src = assets.join("app.rc");
    if !rc_src.is_file() {
        return;
    }
    if fs::copy(&rc_src, out_dir.join("app.rc")).is_err() {
        return;
    }

    // 1) windres（mingw / MSYS2）：直接产出 COFF 目标文件
    let windres = env::var_os("WINDRES")
        .map(PathBuf::from)
        .or_else(|| find_in_path("windres.exe"));
    if let Some(wr) = windres {
        let obj = out_dir.join("app_res.o");
        // windres 默认调 `gcc -E` 预处理 RC；只有 windres 没有 gcc 时，用同目录（或 WINDRES_PP）的
        // rcpp.exe 透传（源码见 tools/rcpp.rs）
        let pp = env::var_os("WINDRES_PP").map(PathBuf::from).or_else(|| {
            wr.parent()
                .map(|d| d.join("rcpp.exe"))
                .filter(|p| p.is_file())
        });
        let mut cmd = Command::new(&wr);
        cmd.current_dir(&out_dir);
        if let Some(pp) = pp {
            cmd.arg("--preprocessor").arg(pp);
        }
        cmd.args(["app.rc", "-O", "coff", "-o"]).arg(&obj);
        let st = cmd.status();
        if matches!(&st, Ok(s) if s.success()) && obj.is_file() {
            println!("cargo:rustc-link-arg={}", obj.display());
            return;
        }
    }

    // 2) rc.exe（Windows SDK / VS Build Tools）或 zig rc（LLVM 实现）：产出 .res
    //    .res 只有 MSVC 链接器（link.exe）能直接吃；GNU ld 不认，所以仅 msvc 目标走这条路
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        println!("cargo:warning=GNU 目标需要 windres.exe 来内嵌图标（未在 PATH/WINDRES 中找到），本次构建的 exe 不带文件图标");
        return;
    }
    let mut compilers: Vec<(PathBuf, bool)> = Vec::new(); // (路径, 是否 zig 子命令)
    if let Some(rc) = env::var_os("RC").map(PathBuf::from) {
        compilers.push((rc, false));
    }
    if let Some(rc) = find_in_path("rc.exe") {
        compilers.push((rc, false));
    }
    if let Some(zig) = env::var_os("ZIG").map(PathBuf::from) {
        compilers.push((zig, true));
    }
    if let Some(zig) = find_in_path("zig.exe") {
        compilers.push((zig, true));
    }
    if let Some(zig) = find_zig_python() {
        compilers.push((zig, true));
    }
    for (exe, is_zig) in compilers {
        let res = out_dir.join("app.res");
        let mut cmd = Command::new(&exe);
        if is_zig {
            cmd.arg("rc");
        }
        cmd.current_dir(&out_dir);
        cmd.args(["/nologo", "/fo"]).arg(&res).arg("app.rc");
        let st = cmd.status();
        if matches!(&st, Ok(s) if s.success()) && res.is_file() {
            println!("cargo:rustc-link-arg={}", res.display());
            return;
        }
    }
    println!("cargo:warning=没有找到资源编译器（rc.exe / windres / zig），exe 将不带文件图标；安装 VS Build Tools 或设置 ZIG 后重编译即可");
}
