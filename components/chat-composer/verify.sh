#!/usr/bin/env bash
# Composer 统一验证入口（任务 04）：本地与 CI 用同一个入口。
#
# 设计要点（按任务 04 完成标准）：
# - **从自身路径解析项目位置**——不依赖校机目录、预生成 vendor、全局 npm 包。
# - 生成本轮可追溯的产物（wasm + bindgen + island bundle），不用遗留产物冒充绿灯。
# - 构建或测试失败**必定非零退出**，并指出失败阶段。
# - 可选参数：指定一套浏览器用例做快验（`./verify.sh quick`）。
#
# 用法：
#   ./verify.sh              # 全量：Rust 测试 + wasm 构建 + 七套 E2E
#   ./verify.sh quick        # 快验：Rust 测试 + wasm 构建 + 一套 E2E（taino 基线）
#   ./verify.sh test         # 只跑 Rust workspace 测试
#   ./verify.sh build        # 只构建（wasm + bindgen + island bundle；不跑测试/E2E）
#   ./verify.sh e2e          # 只跑 E2E（复用已构建产物）
#
# 环境变量：
#   CE_BROWSER_CHANNEL=chromium   # 用 CI 的 bundled chromium（不传则用系统默认）
#   CE_E2E_SET=all|quick|<名字>   # 跑哪几套 E2E
set -u
set -o pipefail

# —— 从脚本自身位置解析项目位置 ——
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# 脚本就在 chat-composer 根（crates/ app-web/ 都在它下面）——BASE 即脚本所在目录。
BASE="$SCRIPT_DIR"
cd "$BASE" || { echo "FATAL: cannot cd to $BASE" >&2; exit 1; }
echo "== BASE: $BASE"

MODE="${1:-all}"
CARGO="${CARGO:-cargo}"
NODE="${NODE:-node}"
NPM="${NPM:-npm}"
WASMBINDGEN="${WASMBINDGEN:-wasm-bindgen}"

stage() { echo; echo "== STAGE: $1"; }
fail() { echo "FATAL(stage=$1): $2" >&2; exit 1; }

# 工具存在性检查（缺工具要早失败，不是跑一半才炸）
for tool in "$CARGO" "$NODE"; do
  command -v "$tool" >/dev/null 2>&1 || fail "preflight" "missing tool: $tool"
done

# —— 1. Rust 原生测试 ——
if [ "$MODE" = "all" ] || [ "$MODE" = "quick" ] || [ "$MODE" = "test" ]; then
  stage "1. Rust workspace tests"
  "$CARGO" test --workspace --no-fail-fast || fail "rust-tests" "cargo test --workspace failed"
fi

# —— 2. app-web wasm32 构建 + bindgen ——
if [ "$MODE" = "all" ] || [ "$MODE" = "quick" ] || [ "$MODE" = "build" ]; then
  stage "2. app-web wasm32 build + bindgen"
  ( cd app-web && "$CARGO" build --release --target wasm32-unknown-unknown ) \
    || fail "app-web-build" "app-web wasm32 build failed"
  command -v "$WASMBINDGEN" >/dev/null 2>&1 || fail "app-web-bindgen" "missing wasm-bindgen CLI"
  ( cd app-web && mkdir -p vendor && "$WASMBINDGEN" --target web --out-dir vendor --out-name app_web \
      target/wasm32-unknown-unknown/release/app-web.wasm ) \
    || fail "app-web-bindgen" "wasm-bindgen failed for app-web"
  [ -f app-web/vendor/app_web.js ] || fail "app-web-bindgen" "app_web.js missing after bindgen"

  stage "3. lexical-island bundle"
  ( cd lexical-island && "$NPM" install --no-audit --no-fund && "$NPM" run build ) \
    || fail "island-build" "lexical-island build failed"
  [ -f lexical-island/.runtime/island.js ] || fail "island-build" "island.js missing"
  cp lexical-island/.runtime/island.js app-web/vendor/island.js || fail "island-build" "copy island.js failed"

  stage "4. bridge wasm + bindgen"
  ( cd crates/composer-bridge-wasm && "$CARGO" build --release --target wasm32-unknown-unknown \
      && "$WASMBINDGEN" --target web --out-dir pkg --out-name composer_bridge_wasm \
      ../../target/wasm32-unknown-unknown/release/composer_bridge_wasm.wasm ) \
    || fail "bridge-build" "bridge wasm build/bindgen failed"
  [ -f crates/composer-bridge-wasm/pkg/composer_bridge_wasm.js ] \
    || fail "bridge-build" "composer_bridge_wasm.js missing"
fi

# —— 5. 浏览器 E2E ——
if [ "$MODE" = "build" ] || [ "$MODE" = "test" ]; then
  stage "done ($MODE only)"
  exit 0
fi

E2E_SET="${CE_E2E_SET:-all}"
case "$E2E_SET" in
  quick) SUITES="taino-e2e.mjs" ;;
  all)   SUITES="taino-e2e.mjs taino-menu-e2e.mjs taino-attach-e2e.mjs taino-idb-e2e.mjs taino-network-e2e.mjs taino-plugins-e2e.mjs island-e2e.mjs" ;;
  *)     SUITES="$E2E_SET" ;;
esac

for suite in $SUITES; do
  stage "E2E: $suite"
  ( cd app-web/verify && "$NODE" "$suite" ) || fail "e2e:$suite" "$suite failed"
done

stage "all green"
