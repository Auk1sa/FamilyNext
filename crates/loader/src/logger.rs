//! 线程安全日志：内存缓冲（UI 拉取）+ 文件追加。
//! 文件格式：`YYYY-MM-DD HH:MM:SS  消息`，UTF-8。

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::sys::local_stamp;

const MAX_CHARS: usize = 40_000;
const KEEP_CHARS: usize = 30_000;

struct State {
    text: String,
    dirty: bool,
}

pub struct Logger {
    path: PathBuf,
    state: Mutex<State>,
}

impl Logger {
    pub fn new(path: &Path) -> Self {
        Logger {
            path: path.to_path_buf(),
            state: Mutex::new(State {
                text: String::new(),
                dirty: true,
            }),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn write(&self, msg: &str) {
        let (date, time) = local_stamp();
        {
            let mut st = self.state.lock().unwrap();
            st.text.push_str(&time);
            st.text.push_str("  ");
            st.text.push_str(msg);
            st.text.push_str("\r\n");
            if st.text.len() > MAX_CHARS {
                let cut = st.text.len() - KEEP_CHARS;
                // 对齐到字符边界
                let mut cut = cut;
                while cut < st.text.len() && !st.text.is_char_boundary(cut) {
                    cut += 1;
                }
                st.text.drain(..cut);
            }
            st.dirty = true;
        }
        if let Ok(mut f) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
        {
            let _ = writeln!(f, "{} {}  {}", date, time, msg);
        }
    }

    /// 若有新内容，取走整段文本并清脏标记
    pub fn take_dirty(&self) -> Option<String> {
        let mut st = self.state.lock().unwrap();
        if !st.dirty {
            return None;
        }
        st.dirty = false;
        Some(st.text.clone())
    }
}
