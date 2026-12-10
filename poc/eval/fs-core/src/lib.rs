//! B 类能力（Rust CORE）：项目文件列举——**真实读目录**。
//!
//! 存在理由：文件候选源（completion source）需要列目录，但"跳哪些目录、按什么顺序、
//! 上限多少"必须有唯一实现，否则各插件各写一套会漂移。
//!
//! 边界：只读；不跟随符号链接；跳过隐藏目录与常见重目录；结果按路径排序后截断。

use std::path::Path;

/// 单次列举的最大递归深度（防止深目录树拖垮）。
const MAX_DEPTH: usize = 6;

/// 目录名黑名单：重目录/构建产物，列举时跳过。
const SKIP_DIRS: &[&str] = &["node_modules", "target", "dist", "build", "out", "vendor"];

/// 列举 `root` 下的文件（相对路径，`/` 分隔），按字典序截断到 `limit` 条。
///
/// - `root` 不存在或不可读 → `Err`（宿主侧决定是拒绝还是降级）。
/// - 隐藏项（以 `.` 开头）与黑名单目录一律跳过。
pub fn list_files(root: &str, limit: usize) -> Result<Vec<String>, String> {
    let root_path = Path::new(root);
    if !root_path.is_dir() {
        return Err(format!("not a directory: {root}"));
    }
    let mut out: Vec<String> = Vec::new();
    walk(root_path, root_path, 0, &mut out);
    out.sort();
    out.truncate(limit);
    Ok(out)
}

fn walk(root: &Path, dir: &Path, depth: usize, out: &mut Vec<String>) {
    if depth > MAX_DEPTH {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') {
            continue;
        }
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            if SKIP_DIRS.contains(&name.as_ref()) {
                continue;
            }
            walk(root, &path, depth + 1, out);
        } else if file_type.is_file() {
            if let Ok(rel) = path.strip_prefix(root) {
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
        // 符号链接既不跟随也不列出（file_type.is_symlink() 时两者皆 false）。
    }
}

/// 列出 `root` 下的子目录名（供"目录候选"用）。
pub fn list_dirs(root: &str, limit: usize) -> Result<Vec<String>, String> {
    let root_path = Path::new(root);
    if !root_path.is_dir() {
        return Err(format!("not a directory: {root}"));
    }
    let mut out: Vec<String> = Vec::new();
    for entry in std::fs::read_dir(root_path)
        .map_err(|e| e.to_string())?
        .flatten()
    {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') || SKIP_DIRS.contains(&name.as_ref()) {
            continue;
        }
        if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            out.push(name.to_string());
        }
    }
    out.sort();
    out.truncate(limit);
    Ok(out)
}

/// 便于调用方拼路径：把 `Path` 转成 `String`（Windows 下用 `\` 原样）。
pub fn path_string(path: &Path) -> String {
    path.to_string_lossy().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    fn fixture() -> PathBuf {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("poc-fs-core-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::create_dir_all(dir.join("node_modules")).unwrap();
        std::fs::write(dir.join("src/main.rs"), "fn main() {}").unwrap();
        std::fs::write(dir.join("README.md"), "x").unwrap();
        std::fs::write(dir.join("node_modules/big.js"), "x").unwrap();
        std::fs::write(dir.join(".hidden"), "x").unwrap();
        dir
    }

    #[test]
    fn lists_files_sorted_and_skips_heavy_dirs() {
        let dir = fixture();
        let root = path_string(&dir);
        let files = list_files(&root, 100).unwrap();
        assert_eq!(
            files,
            vec!["README.md".to_string(), "src/main.rs".to_string()]
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn limit_truncates() {
        let dir = fixture();
        let root = path_string(&dir);
        let files = list_files(&root, 1).unwrap();
        assert_eq!(files.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_root_is_error() {
        assert!(list_files("/definitely/not/here", 10).is_err());
    }

    #[test]
    fn lists_dirs() {
        let dir = fixture();
        let root = path_string(&dir);
        assert_eq!(list_dirs(&root, 10).unwrap(), vec!["src".to_string()]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
