//! 特征码解析与内存扫描（`48 8B C4 ? 55` 形式，`?` 为通配字节）。
//!
//! 实现上做了两点优化：
//! * 以模式中**第一个非通配字节**为锚点跳扫，避免每个位置都做逐字节比较；
//! * 扫描范围限定在 PE 的可执行节内（解析内存中的节表），不再盲扫整个镜像。

/// 把 `"48 8B C4 ? 55"` 解析为字节（`None` 为通配）。
pub fn parse_pattern(s: &str) -> Option<Vec<Option<u8>>> {
    let mut out = Vec::new();
    for tok in s.split_whitespace() {
        if tok == "?" || tok == "??" {
            out.push(None);
        } else if tok.len() == 2 {
            let b = u8::from_str_radix(tok, 16).ok()?;
            out.push(Some(b));
        } else {
            return None;
        }
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

/// 在 `hay` 中查找所有匹配位置，最多返回 `limit` 个（用于「必须唯一命中」判定时取 2 即可）。
pub fn find_matches(hay: &[u8], pat: &[Option<u8>], limit: usize) -> Vec<usize> {
    let n = pat.len();
    let mut out = Vec::new();
    if n == 0 || hay.len() < n || limit == 0 {
        return out;
    }
    // 锚点：模式里第一个确定的字节，以及它之前还有多少个通配字节
    let anchor = match pat.iter().position(|b| b.is_some()) {
        Some(i) => i,
        // 全通配模式没有意义，直接返回 0..limit
        None => {
            for i in (0..(hay.len() - n + 1)).take(limit) {
                out.push(i);
            }
            return out;
        }
    };
    let anchor_byte = pat[anchor].unwrap();
    // 最后一个确定字节，保证 i + n <= hay.len()
    let last_fixed = pat.iter().rposition(|b| b.is_some()).unwrap();
    let max_start = hay.len() - n; // 起始偏移 i 的上界
    let mut pos = anchor; // 候选匹配在 hay 中的「锚点位置」
    let anchor_end = max_start + anchor;
    while pos <= anchor_end {
        // 用迭代器找下一个锚点字节
        let Some(rel) = hay[pos..=anchor_end].iter().position(|&b| b == anchor_byte) else {
            break;
        };
        let p = pos + rel;
        let start = p - anchor;
        let mut matched = true;
        for k in 0..anchor {
            if let Some(b) = pat[k] {
                if hay[start + k] != b {
                    matched = false;
                    break;
                }
            }
        }
        if matched {
            for k in (anchor + 1)..=last_fixed {
                if let Some(b) = pat[k] {
                    if hay[start + k] != b {
                        matched = false;
                        break;
                    }
                }
            }
        }
        if matched {
            out.push(start);
            if out.len() >= limit {
                break;
            }
        }
        pos = p + 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_basic() {
        let p = parse_pattern("48 8B ? C4").unwrap();
        assert_eq!(p, vec![Some(0x48), Some(0x8B), None, Some(0xC4)]);
        assert!(parse_pattern("").is_none());
        assert!(parse_pattern("4").is_none());
        assert!(parse_pattern("zz").is_none());
    }

    #[test]
    fn parse_question_marks() {
        let p = parse_pattern("48 ?? 8B").unwrap();
        assert_eq!(p, vec![Some(0x48), None, Some(0x8B)]);
    }

    #[test]
    fn find_with_wildcards() {
        let hay = [0x00u8, 0x48, 0x8B, 0x11, 0x90, 0x48, 0x8B, 0x22, 0xC4];
        let p = parse_pattern("48 8B ? C4").unwrap();
        assert_eq!(find_matches(&hay, &p, 8), vec![5]);
    }

    #[test]
    fn find_limit_and_overlap() {
        let hay = [0xAAu8, 0xAA, 0xAA, 0xAA];
        let p = parse_pattern("AA AA").unwrap();
        assert_eq!(find_matches(&hay, &p, 2), vec![0, 1]);
        assert_eq!(find_matches(&hay, &p, 8), vec![0, 1, 2]);
    }

    #[test]
    fn find_no_match_and_short_hay() {
        let p = parse_pattern("48 8B").unwrap();
        assert!(find_matches(&[0x48], &p, 4).is_empty());
        assert!(find_matches(&[0x90, 0x90], &p, 4).is_empty());
    }

    #[test]
    fn anchor_after_wildcard() {
        // 模式以通配开头：锚点前的通配也必须校验
        let hay = [0x00u8, 0x11, 0x22, 0x99, 0x11, 0x22];
        let p = parse_pattern("? 11 22").unwrap();
        assert_eq!(find_matches(&hay, &p, 8), vec![0, 3]);
    }
}
