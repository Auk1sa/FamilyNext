//! 轻量文件日志：默认静默，只有设置了 `FAMILYNEXT_LOG`（日志文件路径）或
//! `FAMILYNEXT_LOG_DIR`（写入 `<dir>\FamilyNext-payload.log`）时才落盘。
//!
//! 诊断输出不能影响主流程：所有 I/O 失败都被忽略。

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

static LOG: OnceLock<Mutex<Option<File>>> = OnceLock::new();

fn file() -> &'static Mutex<Option<File>> {
    LOG.get_or_init(|| {
        let path = std::env::var("FAMILYNEXT_LOG").ok().or_else(|| {
            std::env::var("FAMILYNEXT_LOG_DIR")
                .ok()
                .filter(|d| !d.is_empty())
                .map(|d| format!(r"{}\FamilyNext-payload.log", d.trim_end_matches('\\')))
        });
        let f = path.and_then(|p| OpenOptions::new().create(true).append(true).open(p).ok());
        Mutex::new(f)
    })
}

pub fn info(msg: &str) {
    let Ok(mut g) = file().lock() else { return };
    let Some(f) = g.as_mut() else { return };
    let _ = writeln!(f, "{} [INFO] {}", timestamp(), msg);
}

fn timestamp() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // 本地时区偏移在 DLL 里不查注册表，直接输出 UTC，避免引入额外 Win32 依赖
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let (y, m, d) = civil_from_days(days);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        y,
        m,
        d,
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

/// Howard Hinnant 的 civil_from_days 算法（1970-01-01 起的 UTC 天数 → 年月日）。
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m as u32, d as u32)
}

#[cfg(test)]
mod tests {
    use super::civil_from_days;

    #[test]
    fn epoch_and_known_dates() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(19_723), (2024, 1, 1)); // 2024-01-01
        assert_eq!(civil_from_days(11_016), (2000, 2, 29)); // 2000-02-29
    }
}
