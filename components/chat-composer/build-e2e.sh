#!/usr/bin/env bash
# 已退役（任务 04，2026-12-01）：本脚本曾硬编码校机路径 /d/yzd/composer-rust-3，
# 新 checkout 无法使用。统一入口见同目录 verify.sh（从自身路径解析项目位置）。
#
# 旧用途等价于：
#   ./verify.sh            # Rust 测试 + wasm 构建 + 七套 E2E
#   ./verify.sh quick      # 快验（一套 E2E）
set -u
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
exec "$SCRIPT_DIR/verify.sh" "${1:-all}"
