//! POC Markdown Core Capability：独立 Rust crate，真实解析 + HTML 渲染，不是 Mock。
//!
//! 审计结论：现有仓库没有可复用的 Markdown Renderer（`docs/poc/00-REPOSITORY-AUDIT.md`
//! 已记录这一冲突）；因此按任务书"给出保持边界的替代设计"，新增本独立 capability crate，
//! 作为 POC-05 的真实 Rust 实现。正式迁移时应评估是否提升为项目核心 capability。
//!
//! 支持：标题、段落、无序列表、fenced code、行内粗体/斜体/代码、链接的转义输出。
//! 不支持完整 CommonMark；边界在文档中如实列出。

fn escape_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
    out
}

fn render_inline(input: &str) -> String {
    // 单遍扫描：`code` 优先逐字保留，**bold**、*italic*、[text](url) 依次处理。
    let mut out = String::new();
    let mut rest = input;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix('`') {
            if let Some(end) = after.find('`') {
                out.push_str("<code>");
                out.push_str(&escape_html(&after[..end]));
                out.push_str("</code>");
                rest = &after[end + 1..];
                continue;
            }
        }
        if let Some(after) = rest.strip_prefix("**") {
            if let Some(end) = after.find("**") {
                out.push_str("<strong>");
                out.push_str(&escape_html(&after[..end]));
                out.push_str("</strong>");
                rest = &after[end + 2..];
                continue;
            }
        }
        if let Some(after) = rest.strip_prefix('*') {
            if let Some(end) = after.find('*') {
                out.push_str("<em>");
                out.push_str(&escape_html(&after[..end]));
                out.push_str("</em>");
                rest = &after[end + 1..];
                continue;
            }
        }
        if let Some(after) = rest.strip_prefix('[') {
            if let Some(mid) = after.find("](") {
                if let Some(end) = after[mid + 2..].find(')') {
                    let text = &after[..mid];
                    let url = &after[mid + 2..mid + 2 + end];
                    out.push_str("<a href=\"");
                    out.push_str(&escape_html(url));
                    out.push_str("\">");
                    out.push_str(&escape_html(text));
                    out.push_str("</a>");
                    rest = &after[mid + 2 + end + 1..];
                    continue;
                }
            }
        }
        let ch = rest.chars().next().unwrap();
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
        rest = &rest[ch.len_utf8()..];
    }
    out
}

/// 真实 Markdown → HTML 渲染。空输入返回空字符串。
pub fn render_markdown(input: &str) -> String {
    let mut out = String::new();
    let mut lines = input.lines().peekable();
    let mut in_code = false;
    let mut code = String::new();

    while let Some(line) = lines.next() {
        if line.trim_start().starts_with("```") {
            if in_code {
                out.push_str("<pre><code>");
                out.push_str(&escape_html(&code));
                out.push_str("</code></pre>\n");
                code.clear();
                in_code = false;
            } else {
                in_code = true;
            }
            continue;
        }
        if in_code {
            code.push_str(line);
            code.push('\n');
            continue;
        }
        let trimmed = line.trim_start();
        if trimmed.starts_with('#') {
            let level = trimmed.chars().take_while(|c| *c == '#').count().min(6);
            let text = trimmed[level..].trim_start();
            out.push_str(&format!("<h{0}>{1}</h{0}>\n", level, render_inline(text)));
            continue;
        }
        if trimmed.starts_with("- ") {
            out.push_str("<ul>\n");
            let mut rest = line;
            while let Some(trimmed) = rest.trim_start().strip_prefix("- ") {
                out.push_str("<li>");
                out.push_str(&render_inline(trimmed));
                out.push_str("</li>\n");
                rest = match lines.peek() {
                    Some(next) if next.trim_start().starts_with("- ") => lines.next().unwrap(),
                    _ => "",
                };
                if rest.is_empty() {
                    break;
                }
            }
            out.push_str("</ul>\n");
            continue;
        }
        if line.trim().is_empty() {
            continue;
        }
        out.push_str("<p>");
        out.push_str(&render_inline(line));
        out.push_str("</p>\n");
    }

    if in_code {
        out.push_str("<pre><code>");
        out.push_str(&escape_html(&code));
        out.push_str("</code></pre>\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_heading_and_inline() {
        assert_eq!(
            render_markdown("# 你好 **Markdown**"),
            "<h1>你好 <strong>Markdown</strong></h1>\n"
        );
        assert_eq!(render_markdown("`code`"), "<p><code>code</code></p>\n");
        assert_eq!(
            render_markdown("[link](https://example.com)"),
            "<p><a href=\"https://example.com\">link</a></p>\n"
        );
    }

    #[test]
    fn escapes_html() {
        assert_eq!(render_markdown("<script>"), "<p>&lt;script&gt;</p>\n");
    }

    #[test]
    fn renders_list_and_fence() {
        assert_eq!(
            render_markdown("- one\n- two"),
            "<ul>\n<li>one</li>\n<li>two</li>\n</ul>\n"
        );
        assert_eq!(
            render_markdown("```\n<b>\n```"),
            "<pre><code>&lt;b&gt;\n</code></pre>\n"
        );
    }
}
