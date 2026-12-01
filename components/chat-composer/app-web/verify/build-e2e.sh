#!/usr/bin/env bash
# 已退役（任务 04，2026-12-01）：曾硬编码校机路径；统一入口见 ../verify.sh。
set -u
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
exec "$SCRIPT_DIR/../verify.sh" "${1:-all}"
