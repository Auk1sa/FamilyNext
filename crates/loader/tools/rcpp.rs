//! 极简 RC 预处理器：忽略所有选项，把最后一个存在的文件原样输出到 stdout。
//! 给只有 windres 而没有 gcc 预处理器的环境用（windres --preprocessor rcpp.exe）。
//! 构建：rustc -O tools/rcpp.rs -o rcpp.exe（放到 windres.exe 同目录）
use std::io::Write;

fn main() {
    let mut file = None;
    for a in std::env::args().skip(1) {
        if a.starts_with('-') {
            continue;
        }
        if std::path::Path::new(&a).is_file() {
            file = Some(a);
        }
    }
    let Some(path) = file else {
        eprintln!("rcpp: no input file");
        std::process::exit(1);
    };
    match std::fs::read(&path) {
        Ok(bytes) => {
            let mut out = std::io::stdout();
            let _ = out.write_all(&bytes);
            let _ = out.flush();
        }
        Err(e) => {
            eprintln!("rcpp: {e}");
            std::process::exit(1);
        }
    }
}
