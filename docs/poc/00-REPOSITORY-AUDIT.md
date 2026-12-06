# 00 · Repository Audit（Phase 0）

- **日期**：2026-12-07
- **分支**：`rewrite/scheme`
- **HEAD**：`1791ea65e6882385707931d0a9a30a451f60e81d`
- **上游基线**：`origin/rewrite/scheme` = 同 SHA；`main` = 同 SHA
- **工作区**：干净（`git status --short --branch` 只有分支行）
- **方法**：只读检查 + 源码/配置阅读；未修改任何现有模块，未合并任何边界
- **审计范围**：整个仓库目录树（代码集中在 `components/chat-composer/`）

## 1. 仓库布局

```
betterharness/
├── components/chat-composer/   # 唯一的代码主体（Rust workspace + Web/React hosts + island）
├── agent-runs/                 # Agent Run 运行台账（prompt/result/metadata，逐 Run 目录）
├── docs/
│   ├── architecture/           # 目前只有 TRUSTYOURHARNESS-2.0-REFACTOR-PLAN.md（2.0 任务书）
│   └── poc/                    # 本次 Phase 0 新增
├── README.md                   # 仓库现状/历史分离入口
└── HCI / Standardization / agent / compact / dev / methodology /
    preproc / productmgr / token / visual   # 纯链接/笔记汇总文件（非代码、非模块）
```

说明：根目录那批无扩展名文件是资料链接与笔记汇总（内容为 URL/摘录），不是运行时模块，POC 不依赖它们。

### components/chat-composer 结构

```
components/chat-composer/
├── Cargo.toml                  # 主 workspace：members = ["crates/*", "plugins/*"]
│                               # exclude = ["plugins/wasm-demo-guest"]
├── crates/                     # 16 个 Rust crate（见 01-EXISTING-MODULE-MAP.md）
├── plugins/                    # 6 个插件（5 个 workspace 成员 + 1 个 wasm32 guest）
├── app-web/                    # Dioxus Web/Desktop 宿主（独立 workspace）
├── app-react/                  # React 19 参考宿主 + TS adapter + WASM bridge 调用方
├── lexical-island/             # Lexical 0.36.2 vanilla fallback 编辑器（npm 包）
├── spike-taino/                # E0 spike（独立 crate，未进 workspace）
├── archive/rust/               # 历史 Rust 实现（独立 Cargo，workspace 之外）
├── archive/ts/                 # 历史 TypeScript 实现（语义对拍来源）
├── core-rs/                    # 空目录（历史遗留，无 Cargo.toml）
├── docs/                       # 组件级文档（architecture/goal-log/notes/testing/upstream）
└── verify.sh                   # 本地与 CI 共用的验证入口
```

## 2. Workspace 与构建配置

### 2.1 主 workspace（`components/chat-composer/Cargo.toml`）

- `resolver = "2"`；members = `crates/*` + `plugins/*`；`exclude = ["plugins/wasm-demo-guest"]`。
- workspace 公共依赖：`serde`（derive）、`serde_json`。
- 许可：`GPL-3.0-only`；`publish = false`。
- release profile：`opt-level = "s"`、`lto = true`、`panic = "abort"`。
- 为什么 exclude wasm guest：guest 是 `no_std + bump allocator` 的 `wasm32-unknown-unknown` 产物，不进宿主 workspace 门禁；CI 单独构建（`cargo build --target wasm32-unknown-unknown --release`）。

### 2.2 app-web（独立 workspace）

- `app-web/Cargo.toml` 自带 `[workspace]`，不并入主 workspace（Dioxus 依赖树不进主门禁）。
- features：`default = ["web"]`、`desktop = ["dioxus/desktop"]`。
- 关键依赖：`dioxus 0.7`、`taino-edit-core/dioxus/extensions 0.7`、`wasm-bindgen = "=0.2.130"`（与 CI 的 wasm-bindgen-cli 0.2.130 严格对齐）、`web-sys`/`js-sys`/`url`/`futures`。
- 本地依赖 16 项：core、host、runtime、keynav、completion、intake、reorder、plugin-api、session-format、session-store、taino-adapter + 4 个内置插件。

### 2.3 app-react（TypeScript 参考宿主）

- npm 包 `@betterharness/chat-composer`；`engines.node >= 24`。
- React 19 / Lexical 0.36 / esbuild / playwright-core / TypeScript 5.9。
- 通过 `src/composer/WasmEngine.ts` 调 `composer-bridge-wasm` 的 bindgen 产物；`src/hosts/web/persist.ts` 做 IndexedDB CAS。
- CI 步骤名写的是 “Node 22”，实际 `node-version: 24`（仅是步骤名陈旧，非运行不一致）。

### 2.4 lexical-island

- npm 包 `@betterharness/lexical-island`；`lexical 0.36.2`（plain-text/history 同版本）。
- 产物 `.runtime/island.js`，由 `build.mjs` 打包，被 `app-web/vendor/island.js` 引用。

### 2.5 其他

- `spike-taino`：包名 `spike-taino-composer`，**未加入 workspace**；其本地依赖路径
  `../composer-rust-3/crates/composer-keynav` 指向不存在的目录（陈旧 spike，构建会失败）。
  记录为审计发现，不在本次 POC 修复范围内（任务书禁止顺手改既有模块）。
- `archive/rust`：独立 Cargo 工程（历史 Rust 核心），workspace 之外。
- `archive/ts`：历史 TypeScript 实现（core.ts / completion.ts / intake.ts / reorder.ts /
  key-decision.ts / snapshots.ts 等），是多个纯组件的语义对拍来源。
- `core-rs/`：空目录，无构建文件。

## 3. 现有模块摘要

共 **16 个 Rust crate + 6 个插件 + 3 个 Web/编辑器宿主 + 2 个历史归档**。逐模块职责、依赖、
边界与 Scheme 暴露候选见 [`01-EXISTING-MODULE-MAP.md`](./01-EXISTING-MODULE-MAP.md)；
依赖方向见 [`02-DEPENDENCY-GRAPH.md`](./02-DEPENDENCY-GRAPH.md)。

分层速览（四层模型 + 插件层）：

| 层 | 模块 |
|---|---|
| L1 Domain | `composer-core` |
| 执行/宿主 | `composer-runtime`、`composer-host` |
| L2 持久化 | `composer-session-format`（零 core 依赖）、`composer-session-store`（映射/迁移） |
| L3 协议 | `composer-bridge-protocol`（V1/V2 DTO）、`composer-bridge-wasm` |
| 编辑器适配 | `composer-taino-adapter` |
| 纯组件（零依赖） | `composer-keynav`、`composer-completion`、`composer-intake`、`composer-reorder`、`composer-snapshot` |
| 插件运行时 | `composer-plugin-api`、`composer-composition`、`composer-wasm` |
| 插件 | `slash-commands`、`file-completion`、`word-count`、`attachment-tools`、`deja-search`、`wasm-demo-guest` |
| UI 宿主 | `app-web`（Dioxus）、`app-react`（React 参考）、`lexical-island`（fallback 编辑器） |

## 4. 现有测试与 CI 基线

### 4.1 基线（本次审计所在提交 `1791ea6`，`rewrite/scheme` 分支）

| 工作流 | Run | 结果 | 覆盖 |
|---|---|---|---|
| `composer.yml` | [47690323242](https://github.com/takomitkm/trustyourharness/actions/runs/47690323242) | ✅ success | workspace Rust 测试 + wasm32 构建（app-web + bridge wasm）+ island bundle + 7 套浏览器 E2E |
| `composer-react.yml` | [47690327474](https://github.com/takomitkm/trustyourharness/actions/runs/47690327474) | ✅ success | bridge wasm 构建 + app-react typecheck/build + demo2-wasm（IDB 持久化 + reload ×2 轮） |

两者均为 `workflow_dispatch` 手动触发；这是 POC 开工前的分支基线。

### 4.2 测试入口与命令

- 统一入口：`components/chat-composer/verify.sh`
  - `bash verify.sh test` → `cargo test --workspace --no-fail-fast`
  - `bash verify.sh build` → app-web wasm32 + bindgen + island bundle + bridge wasm + bindgen
  - `bash verify.sh e2e` → 七套浏览器 E2E（`CE_E2E_SET=all|quick|<suite>`）
- 七套 E2E（composer.yml 逐条）：
  `taino`（编辑器基线）、`taino-menu`、`taino-attach`、`island`、`taino-idb`、
  `taino-network`、`taino-plugins`。
- React 线：`npm run typecheck`、`npm run build:demo`、`node verify/demo2-wasm.mjs`。
- 隔离钻取：`verify-isolated.yml`（无 vendor/target 的 `git archive` 副本 build + 定向 E2E；
  缺 wasm 必须非零退出）。
- 一次性取件：`legacy-fixture-dump.yml`（任务 06 旧版本 IDB 快照，非回归测试）。

### 4.3 测试分布（按 crate/插件）

带 `#[test]` 的文件数（只作规模参考，不当作通过数字）：

- 协议/存储：`composer-bridge-protocol` 10、`composer-session-format` 4、`composer-session-store` 2
- 引擎：`composer-core` 3、`composer-host` 2、`composer-runtime` 1
- 纯组件：`keynav`/`completion`/`intake`/`reorder`/`snapshot` 各 1
- 插件运行时：`plugin-api` 2、`wasm` 1、`composition` 1
- 编辑器适配：`taino-adapter` 1
- 插件：除 `wasm-demo-guest`（guest 侧无宿主测试）外各 1
- `composer-bridge-wasm`：无 `#[test]` 文件（由 `wasm-smoke.mjs` 冒烟覆盖）

## 5. 文档现状

- `docs/architecture/`（组件级，14 个文件）：四层模型、Bridge 规格、E4/E5 契约、边界审计、
  编辑器调研、wasm 兼容、Run 回滚设计、任务改进计划/状态等。
- `docs/goal-log/`（51 个文件）：D0xx 决策记录、OUT-0xx 验收输出。
- `docs/notes/`（8）：Bridge V2 原规格、HSF 设计、存储调研等。
- `docs/testing/`（5）：浏览器 IME、Desktop 冒烟、Bridge conformance 等。
- `docs/upstream/`（1）。
- 仓库根 `docs/architecture/TRUSTYOURHARNESS-2.0-REFACTOR-PLAN.md`：2.0 任务书（本 POC 依据）。

## 6. 审计发现（按 POC 相关性排序）

1. **边界现状整体清晰**：纯组件（keynav/completion/intake/reorder/snapshot）零依赖；
   `composer-session-format` 严格零 `composer-core` 依赖；`bridge-protocol` 把 core 类型限制在
   private mapper 内（有架构豁免测试）。这些边界正是 POC 需要保留的既有事实。
2. **app-web 不在主 workspace**：`cargo test --workspace` 不覆盖 Dioxus 宿主；宿主由
   `verify.sh build` + 浏览器 E2E 覆盖。POC 若新增独立 Crate，应作为主 workspace 成员
   （不并入 app-web，也不合并既有 crate）。
3. **wasm-bindgen 严格钉 0.2.130**：app-web 与 bridge-wasm 都钉同版，CI 安装同版 CLI；
   POC 新增 wasm 产物必须沿用该版本约束，否则 bindgen 读不了 wasm（2026-12-01 实录）。
4. **`plugins/wasm-demo-guest` 被 workspace 排除**：它是 `no_std` wasm32 guest，CI 单独构建；
   POC 的 Scheme 插件不应塞进这个 guest 形态，除非明确验证 WASM 路线（任务书 §14 要求单独立项）。
5. **`spike-taino` 的本地依赖路径陈旧**（指向不存在的 `composer-rust-3`），该 crate 无法构建；
   它是历史 spike，不是 POC 起点（POC 用 taino Web 主线，见 `app-web` + `composer-taino-adapter`）。
6. **`archive/rust` 与 `archive/ts` 是历史参考**：不并入现有构建；POC 的语义对拍可引用
   `archive/ts`，但不得改动或"复活"它们作为运行链。
7. **`core-rs/` 为空目录**：无构建文件；POC 不得把新 Runtime 放进这里假装"既有模块"，
   应新建独立 Crate。
8. **运维事实**：`remote.origin.fetch` 只映射 `main`（`+refs/heads/main:refs/remotes/origin/main`），
   其他远端分支需要显式 fetch；`refs/original/refs/heads/main` 是历史 filter-branch 残留引用
   （不是分支头），审计时不要误认为新分支。
9. **CI 步骤名漂移**：`composer-react.yml` 步骤名为 "Node 22"，实际 `node-version: 24`；
   只是标签陈旧，运行无影响（记录，不在 POC 范围修）。
10. **仓库没有现成 Markdown Renderer**：Rust/TS 源码与 Cargo 依赖均无 Markdown 实现
    （审计命令 `rg markdown` 空、`grep markdown Cargo.toml` 空）。任务书要求"优先使用项目
    现有 Markdown Renderer"，与现状冲突。POC 按任务书冲突处理条款，新增独立
    `poc/eval/markdown-core`（真实渲染，不是 Mock），并记录正式迁移前需决定是否提升为
    Core Capability。

## 7. 未覆盖 / 未验证项（Phase 0 边界）

- 未运行本机全量测试（按本仓库纪律，测试在 GitHub Actions / 校机执行）；基线取
  `rewrite/scheme` 上的 CI 全绿 run。
- 未审计 `agent-runs/` 内每个历史 Run 的内容（只确认它是台账目录，不是运行模块）。
- 未逐行审计 `docs/goal-log/` 的 51 个决策文件（POC 需要时按主题引用）。
- 未验证 `archive/rust`、`spike-taino`、`core-rs` 的构建（它们不是当前运行链）。

## 8. Phase 0 结论

- 现有模块边界、依赖方向、测试入口与 CI 基线已记录。
- 未发现必须"合并"才能继续的边界冲突；POC 可以在"只新增、不合并"的约束下开始。
- 下一阶段（Phase 1：Scheme Runtime Evaluation）需要新建独立 Crate / 独立模块，
  候选 Runtime（Guile / Chez / Racket）用真实 embedding 测试选型。