# 当前状态页（Composer 参考实现）

- **日期**：2026-12-01 · **用途**：本仓库唯一"当前做到了什么"的权威页；历史归档在
  `docs/goal-log/`（**不改写**）
- **纪律**：只写有证据的声明；测试数字不写死（会过时）——写"哪套测试、跑在哪、怎么跑"

## 一句话

当前交付的是 **Composer 参考实现**：一套可验证、可恢复的聊天输入组件（Rust Core + 平台适配层），
不是完整产品。

## 长期方向

**Trust Your Harness**：可验证、可恢复、可迁移的 harness 基础设施。当前仓库是它的一个零件——
聊天输入组件；会话存储（HSF 格式）与运行台账（`agent-runs/`）是同方向的另两个零件。

## 能力矩阵（每格写验证方式，不写"支持/不支持"的空话）

| 能力面 | 状态 | 验证方式 |
|---|---|---|
| **默认编辑器（textarea）** | 可用 | `cargo test -p composer-host -p composer-runtime`；app-web `?editor=text` |
| **Web taino 主线**（`?editor=taino`） | 可用 | app-web/verify/taino-e2e.mjs（浏览器 E2E，校机 msedge + CI chromium） |
| **Lexical fallback**（island） | 可用，定位为 fallback | app-web/verify/island-e2e.mjs |
| **候选菜单 / 附件** | 可用（附件字节在 AssetStore，状态 JSON 只留身份；缺 blob 显示缺失） | taino-menu-e2e.mjs / taino-attach-e2e.mjs |
| **IndexedDB 持久化** | 可用（**事务级 CAS**：记录带存储 revision，写成功只认事务 complete；同 scope 两标签页冲突→暂停、不覆盖、不派发） | taino-idb-e2e.mjs（记录形状 / CAS / 两标签页冲突 / 旧格式兼容判据） |
| **不可靠网络语义** | 可用（丢 ack→uncertain、迟到结果不降级） | taino-network-e2e.mjs |
| **原生插件** | 可用（命令 + UI 槽贡献） | taino-plugins-e2e.mjs |
| **React 参考宿主** | 可用（对照实现，非第二条产品线） | app-react/verify/demo2-wasm.mjs（React workflow） |
| **Desktop（Dioxus Native）** | **冒烟级**——能启动、能渲染；非权威功能验证面 | docs/testing/desktop-webview.md |
| **真实 OS 输入法** | **人工矩阵**，自动化只覆盖合成组合事件 | docs/testing/browser-ime.md |
| **Bridge V2（四层模型）** | **taino 主线已接入**：结构化内容 + V2 信封记录 + 旧记录迁移；Lexical/React/Desktop 仍是旧接线 | taino-e2e.mjs / taino-idb-e2e.mjs / taino-attach-e2e.mjs；`cargo test -p composer-taino-adapter -p composer-session-store` |
| **旧格式迁移（Bridge V2 Phase B）** | 库级可用，**未接运行链**（不切换默认读写路径） | `cargo test -p composer-session-store`（真实旧快照 fixture + 原子写 / 中断重试 / 损坏不覆盖） |
| **会话存储 HSF** | **设计稿，未排期** | docs/notes/session-storage-design.md + hsf-spec-1.0-draft-full.md |

## 怎么跑（当前 checkout）

```sh
cd components/chat-composer
bash verify.sh                # 同一入口：Rust 测试 + wasm 构建 + 七套 E2E（本地/CI 共用）
bash verify.sh test           # 只跑 Rust workspace 测试
bash verify.sh build          # 只构建（wasm + bindgen + island bundle）
bash verify.sh e2e            # 只跑 E2E（复用已构建产物）
CE_E2E_SET=taino-idb-e2e.mjs bash verify.sh e2e   # 指定一套做快验
```

CI：`.github/workflows/composer.yml`（Rust 测试 + wasm32 构建 + 七套浏览器 E2E）与
`composer-react.yml`（React 参考线）。两者都是 **workflow_dispatch 手动触发**。
另有 `.github/workflows/verify-isolated.yml`：把 `git archive` 出的**无旧产物**副本
真跑一遍 build + 定向 E2E，并验证缺失输入时入口非零退出（任务 04 钻取）。
`legacy-fixture-dump.yml` 是任务 06 的旧版本取件工具（一次性）。

## 已知限制（别被 README 的措辞误导）

- Desktop 只到冒烟级；功能验证以 Web 线为准。
- 浏览器 E2E 通过 ≠ 真实输入法验收（合成事件覆盖不了 IME 组词）。
- Bridge V2 只接了 **taino Web 主线**（V2 记录 + 结构化内容）；Lexical、React、Desktop 仍是旧接线。HSF 仍是设计。
- 校机是 Windows/msedge 权威环境；CI 是 ubuntu/chromium 跨平台回归面，两者不互相替代。
