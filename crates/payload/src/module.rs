//! 目标模块（`steamclient64.dll`）定位与可执行节扫描。
//!
//! 不依赖 Toolhelp / 外部模块表：`GetModuleHandleW` 拿基址，直接从内存中的 PE 头解析
//! `SizeOfImage`、节表与 `.pdata` 异常目录，只扫描 `IMAGE_SCN_MEM_EXECUTE` 节。

use windows::core::PCWSTR;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;

use crate::pattern;

#[derive(Clone, Copy, Debug)]
pub struct Module {
    pub base: usize,
    pub size: usize,
}

#[inline]
unsafe fn rd_u16(addr: usize) -> u16 {
    std::ptr::read_unaligned(addr as *const u16)
}

#[inline]
unsafe fn rd_u32(addr: usize) -> u32 {
    std::ptr::read_unaligned(addr as *const u32)
}

impl Module {
    /// 查找已加载模块；未加载返回 `None`。
    pub fn find(name: &str) -> Option<Module> {
        let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
        let h = unsafe { GetModuleHandleW(PCWSTR(wide.as_ptr())) }.ok()?;
        let base = h.0 as usize;
        if base == 0 {
            return None;
        }
        let size = unsafe { image_size(base)? };
        Some(Module { base, size })
    }

    /// 列出所有可执行节在内存中的 `(起始地址, 长度)`。
    pub fn exec_sections(&self) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        unsafe {
            let base = self.base;
            let Some(nt) = nt_header(base) else {
                return out;
            };
            let num = rd_u16(nt + 6) as usize;
            let opt_size = rd_u16(nt + 20) as usize;
            let mut sec = nt + 24 + opt_size;
            for _ in 0..num.min(64) {
                let vsize = rd_u32(sec + 8) as usize;
                let va = rd_u32(sec + 12) as usize;
                let chars = rd_u32(sec + 36);
                if chars & 0x2000_0000 != 0 && va != 0 && va < self.size {
                    let len = vsize.min(self.size - va);
                    if len > 0 {
                        out.push((base + va, len));
                    }
                }
                sec += 40;
            }
        }
        out
    }

    /// 用 `.pdata`（异常目录）里的 `RUNTIME_FUNCTION` 表把任意指令地址归一化到所在函数入口。
    ///
    /// 特征码可能只命中函数体中后段（例如 `BIsSubscribedFromFamilySharing` 的第三套特征码
    /// 就是函数返回片段），而 Hook 必须打在函数入口。找不到时返回 `None`。
    pub fn function_start(&self, va: u64) -> Option<u64> {
        let va = usize::try_from(va).ok()?;
        unsafe {
            let base = self.base;
            let nt = nt_header(base)?;
            let size_of_opt = rd_u16(nt + 20) as usize;
            if size_of_opt < 112 + 8 * 4 {
                return None;
            }
            // PE32+ DataDirectory[3] = Exception Table（可选头偏移 112 起）
            let dd = nt + 24 + 112 + 3 * 8;
            let rva = rd_u32(dd) as usize;
            let size = rd_u32(dd + 4) as usize;
            if rva == 0 || size < 12 {
                return None;
            }
            let count = size / 12;
            let tbl = base + rva;
            let (mut lo, mut hi) = (0usize, count);
            while lo < hi {
                let mid = (lo + hi) / 2;
                let e = tbl + mid * 12;
                let begin = base + rd_u32(e) as usize;
                let end = base + rd_u32(e + 4) as usize;
                if va < begin {
                    hi = mid;
                } else if va >= end {
                    lo = mid + 1;
                } else {
                    return Some(begin as u64);
                }
            }
        }
        None
    }

    /// 特征码唯一命中后归一化到函数入口。
    pub fn locate_fn(&self, patterns: &[&str]) -> Option<u64> {
        let hit = self.locate(patterns)?;
        self.function_start(hit)
    }

    /// 定位传输补丁的两个 `SETL`：要求同一函数内**恰好各一处** `0F 9C C1`（setl cl）与
    /// `0F 9C C0`（setl al），且整个模块只有一个函数同时包含两者。
    /// 返回 `(setl cl 地址, setl al 地址)`；当前 Steam 构建满足该条件，老构建则回退到裸特征码。
    pub fn locate_setl_pair(&self) -> Option<(u64, u64)> {
        let p_cl = pattern::parse_pattern("0F 9C C1")?;
        let p_al = pattern::parse_pattern("0F 9C C0")?;
        let mut hits_cl = Vec::new();
        let mut hits_al = Vec::new();
        for (start, len) in self.exec_sections() {
            let hay = unsafe { std::slice::from_raw_parts(start as *const u8, len) };
            for off in pattern::find_matches(hay, &p_cl, 100_000) {
                hits_cl.push((start + off) as u64);
            }
            for off in pattern::find_matches(hay, &p_al, 100_000) {
                hits_al.push((start + off) as u64);
            }
        }
        if hits_cl.is_empty() || hits_al.is_empty() {
            return None;
        }
        let mut found: Option<(u64, u64)> = None;
        for &c in &hits_cl {
            let Some(f) = self.function_start(c) else {
                continue;
            };
            if hits_cl
                .iter()
                .filter(|&&h| self.function_start(h) == Some(f))
                .count()
                != 1
            {
                continue;
            }
            let als: Vec<u64> = hits_al
                .iter()
                .copied()
                .filter(|&h| self.function_start(h) == Some(f))
                .collect();
            if als.len() != 1 {
                continue;
            }
            if found.is_some() {
                return None; // 多个候选函数，拒绝猜测
            }
            found = Some((c, als[0]));
        }
        found
    }

    /// 依次尝试若干特征码，返回**唯一命中**的指令地址；某个模式命中 0 处或 >1 处都换下一个。
    ///
    /// 多套特征码用于兼容不同版本的 `steamclient64.dll`，每一套都要求唯一命中才采用。
    pub fn locate(&self, patterns: &[&str]) -> Option<u64> {
        let sections = self.exec_sections();
        for pat_str in patterns {
            let Some(pat) = pattern::parse_pattern(pat_str) else {
                continue;
            };
            let mut hit: Option<u64> = None;
            let mut count = 0usize;
            'sections: for (start, len) in &sections {
                let hay = unsafe { std::slice::from_raw_parts(*start as *const u8, *len) };
                for off in pattern::find_matches(hay, &pat, 2) {
                    count += 1;
                    hit = Some((*start + off) as u64);
                    if count > 1 {
                        break 'sections;
                    }
                }
            }
            if count == 1 {
                return hit;
            }
        }
        None
    }
}

/// 校验 DOS/NT 头并返回 NT 头地址。
unsafe fn nt_header(base: usize) -> Option<usize> {
    if rd_u16(base) != 0x5A4D {
        return None;
    }
    let e_lfanew = rd_u32(base + 0x3C) as usize;
    if !(0x40..=0x1000).contains(&e_lfanew) {
        return None;
    }
    let nt = base + e_lfanew;
    if rd_u32(nt) != 0x0000_4550 {
        return None;
    }
    Some(nt)
}

/// 从内存中的 PE 头读取 `SizeOfImage`。
unsafe fn image_size(base: usize) -> Option<usize> {
    let nt = nt_header(base)?;
    let size = rd_u32(nt + 0x50) as usize;
    if size == 0 || size > 0x4000_0000 {
        return None;
    }
    Some(size)
}

/// 测试用：把磁盘上的 PE 文件按节表铺成“内存镜像”，供 `Module` 直接解析。
#[cfg(test)]
pub(crate) fn map_file_to_image(data: &[u8]) -> Option<Vec<u8>> {
    if data.len() < 0x100 || &data[..2] != b"MZ" {
        return None;
    }
    let nt = u32::from_le_bytes([data[0x3c], data[0x3d], data[0x3e], data[0x3f]]) as usize;
    if nt + 24 > data.len() || &data[nt..nt + 4] != b"PE\0\0" {
        return None;
    }
    let nsec = u16::from_le_bytes([data[nt + 6], data[nt + 7]]) as usize;
    let optsz = u16::from_le_bytes([data[nt + 20], data[nt + 21]]) as usize;
    let opt = nt + 24;
    let soi = u32::from_le_bytes([
        data[opt + 0x38],
        data[opt + 0x39],
        data[opt + 0x3a],
        data[opt + 0x3b],
    ]) as usize;
    if soi == 0 || soi > 0x2000_0000 {
        return None;
    }
    let mut img = vec![0u8; soi];
    let hdr = (opt + optsz + 40 * nsec).min(soi);
    img[..hdr].copy_from_slice(&data[..hdr.min(data.len())]);
    for i in 0..nsec {
        let e = opt + optsz + i * 40;
        let rsz =
            u32::from_le_bytes([data[e + 16], data[e + 17], data[e + 18], data[e + 19]]) as usize;
        let roff =
            u32::from_le_bytes([data[e + 20], data[e + 21], data[e + 22], data[e + 23]]) as usize;
        let va =
            u32::from_le_bytes([data[e + 12], data[e + 13], data[e + 14], data[e + 15]]) as usize;
        if roff >= data.len() || va >= soi {
            continue;
        }
        let n = rsz.min(data.len() - roff).min(soi - va);
        img[va..va + n].copy_from_slice(&data[roff..roff + n]);
    }
    Some(img)
}

#[cfg(test)]
mod real_tests {
    use super::*;

    /// 对真实 `steamclient64.dll` 扫描全部特征码：各 Hook 都能唯一定位，且 SETL 配对可用。
    /// 未安装 Steam 时自动跳过；也可用 `FAMILYNEXT_STEAMCLIENT` 指定文件。
    #[test]
    fn real_steamclient_patterns() {
        let path = std::env::var("FAMILYNEXT_STEAMCLIENT")
            .unwrap_or_else(|_| r"C://Program Files (x86)//Steam//steamclient64.dll".to_string());
        let Ok(data) = std::fs::read(&path) else {
            eprintln!("skip: {path} not found");
            return;
        };
        let img = map_file_to_image(&data).expect("PE image");
        let m = Module {
            base: img.as_ptr() as usize,
            size: img.len(),
        };
        let check = m
            .locate_fn(crate::hooks::ownership::CHECK_PATTERNS)
            .expect("CheckAppOwnership");
        let family = m
            .locate_fn(crate::hooks::ownership::FAMILY_PATTERNS)
            .expect("BIsSubscribedFromFamilySharing");
        let spawn = m
            .locate_fn(crate::hooks::spawn::SPAWN_PATTERNS)
            .expect("SpawnProcess");
        assert!(check > 0 && family > 0 && spawn > 0);
        let bbuild = m
            .locate_fn(crate::hooks::netpacket::BBUILD_PATTERNS)
            .expect("BBuildAndAsyncSendFrame");
        let udpq = m
            .locate_fn(crate::hooks::netpacket::UDPQ_PATTERNS)
            .expect("UdpQueueEncrypt");
        let recv = m
            .locate_fn(crate::hooks::netpacket::RECV_PATTERNS)
            .expect("RecvPkt");
        assert!(bbuild > 0 && udpq > 0 && recv > 0);
        let (cl, al) = m.locate_setl_pair().expect("SETL pair");
        assert!(cl > 0 && al > 0 && cl != al);
        let b = img.as_ptr() as usize;
        eprintln!(
            "check={:#x} family={:#x} spawn={:#x} bbuild={:#x} udpq={:#x} recv={:#x} setl_cl={:#x} setl_al={:#x}",
            check - b as u64,
            family - b as u64,
            spawn - b as u64,
            bbuild - b as u64,
            udpq - b as u64,
            recv - b as u64,
            cl - b as u64,
            al - b as u64
        );
        drop(img);
    }
}
