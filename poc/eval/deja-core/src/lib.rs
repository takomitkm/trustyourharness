//! B 类能力（Rust CORE）：deja 二进制解析与子进程调用，迁自
//! `components/chat-composer/plugins/deja-search/src/lib.rs`。
//!
//! 纪律：解析失败 = 诚实缺席（不是伪造能力）；Windows 子进程不弹控制台窗口。

use std::path::{Path, PathBuf};
use std::process::Command;

/// env `DEJA_BIN` 优先，其次 PATH 上的 `deja[.exe]`；必须通过 `version` 验证。
pub fn resolve_deja() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(from_env) = std::env::var("DEJA_BIN") {
        candidates.push(PathBuf::from(from_env));
    }
    candidates.push(PathBuf::from(if cfg!(windows) {
        "deja.exe"
    } else {
        "deja"
    }));
    for candidate in candidates {
        if run(&candidate, &["version"]).is_ok() {
            return Some(candidate);
        }
    }
    None
}

/// 执行一次 deja 子进程，返回 stdout（去首尾空白）；非零退出码 = Err。
pub fn run(path: &Path, args: &[&str]) -> Result<String, String> {
    let mut cmd = Command::new(path);
    cmd.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let output = cmd.output().map_err(|e| format!("deja spawn: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "deja exit {:?}: {}",
            output.status.code(),
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_binary_is_error() {
        assert!(run(Path::new("/definitely/not/a/deja/binary"), &["version"]).is_err());
    }

    #[test]
    fn resolve_is_honest() {
        // 本机可能装了也可能没装；只断言"解析成功则真能跑 version"，不假设环境。
        if let Some(bin) = resolve_deja() {
            assert!(run(&bin, &["version"]).is_ok());
        }
    }
}
