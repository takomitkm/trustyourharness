//! B 类能力（Rust CORE）：编辑器文本统计——**纯函数，无 IO、无状态**。
//!
//! 存在理由：Scheme 插件要给出字数/字符数，但统计口径必须只有一份实现，
//! 否则各插件各写一套口径必然漂移（同 Rust CORE 不下沉到 Scheme 的纪律）。

/// 编辑器文本统计结果。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct EditorStats {
    /// 字符数（含空白，按 Unicode 标量计）。
    pub chars: usize,
    /// 非空白字符数。
    pub chars_no_spaces: usize,
    /// 词数（按空白切分）。
    pub words: usize,
    /// 行数（末尾换行不额外计一行）。
    pub lines: usize,
}

/// 统计文本。空文本返回全 0（不是 1）。
pub fn editor_stats(text: &str) -> EditorStats {
    let chars = text.chars().count();
    let chars_no_spaces = text.chars().filter(|c| !c.is_whitespace()).count();
    let words = text.split_whitespace().count();
    let lines = if text.is_empty() {
        0
    } else {
        text.lines().count()
    };
    EditorStats {
        chars,
        chars_no_spaces,
        words,
        lines,
    }
}

/// 人类可读的一行摘要（宿主与插件共用同一口径）。
pub fn format_stats(stats: &EditorStats) -> String {
    format!(
        "{} words · {} chars · {} lines",
        stats.words, stats.chars, stats.lines
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_text_is_all_zero() {
        assert_eq!(
            editor_stats(""),
            EditorStats {
                chars: 0,
                chars_no_spaces: 0,
                words: 0,
                lines: 0
            }
        );
    }

    #[test]
    fn counts_words_chars_and_lines() {
        let s = editor_stats("hello brave new world\nsecond line");
        assert_eq!(s.words, 6);
        assert_eq!(s.lines, 2);
        assert_eq!(
            s.chars,
            "hello brave new world\nsecond line".chars().count()
        );
        assert_eq!(s.chars_no_spaces, 28);
    }

    #[test]
    fn format_is_stable() {
        let s = editor_stats("one two");
        assert_eq!(format_stats(&s), "2 words · 7 chars · 1 lines");
    }
}
