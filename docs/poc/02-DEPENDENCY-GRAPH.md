# 02 · Dependency Graph（Phase 0）

- **审计基线**：`rewrite/scheme` @ `1791ea6`
- **来源**：各 `Cargo.toml` 的 local `path` 依赖 + `package.json`；未读取锁定版本的完整传递闭包
  （那是 Phase 1 的运行时选型工作，不是本阶段）。
- 图中实线 = 现有编译依赖；虚线 = POC 预计新增（**尚未存在**）。

## 1. Rust 编译依赖图（主 workspace）

```mermaid
graph TD
  subgraph Pure["纯组件（零依赖）"]
    keynav[keynav]
    completion[completion]
    intake[intake]
    reorder[reorder]
    snapshot[snapshot]
  end

  subgraph Domain["L1 Domain / 引擎"]
    core[composer-core]
    runtime[composer-runtime]
    host[composer-host]
  end

  subgraph Persist["L2 持久化"]
    sformat[composer-session-format]
    sstore[composer-session-store]
  end

  subgraph Protocol["L3 协议 / WASM"]
    bproto[composer-bridge-protocol]
    bwasm[composer-bridge-wasm]
  end

  subgraph PluginRuntime["插件运行时"]
    papi[composer-plugin-api]
    comp[composer-composition]
    wasmc[composer-wasm]
  end

  subgraph Plugins["内置插件"]
    slash[slash-commands]
    filec[file-completion]
    wc[word-count]
    attach[attachment-tools]
    deja[deja-search]
  end

  subgraph Editors["编辑器/UI 适配"]
    tadapt[composer-taino-adapter]
    appweb[app-web]
  end

  core --> runtime
  core --> host
  runtime --> host
  core --> bproto
  runtime --> bproto
  bproto --> bwasm
  core --> bwasm
  runtime --> bwasm

  papi --> comp
  toml_dep[toml 0.8] -.-> comp
  papi --> wasmc
  wasmtime_dep[wasmtime 29] -.-> wasmc

  papi --> slash
  papi --> filec
  papi --> wc
  papi --> attach
  papi --> deja
  reorder --> attach

  core --> sstore
  sformat --> sstore
  core --> tadapt

  %% app-web（独立 workspace）对上述 16 个本地 crate 的依赖，画成汇总边避免图爆炸
  runtime --> appweb
  host --> appweb
  bproto --> appweb
  sstore --> appweb
  sformat --> appweb
  tadapt --> appweb
  keynav --> appweb
  completion --> appweb
  intake --> appweb
  reorder --> appweb
  papi --> appweb
  slash --> appweb
  filec --> appweb
  wc --> appweb
  attach --> appweb

  %% POC 预计新增（虚线，尚未实现）
  scheme_rt[proposed: Scheme Runtime crate]:::proposed
  scheme_bind[proposed: Core Capability Binding crate]:::proposed
  scheme_rt -.-> scheme_bind
  scheme_bind -.-> core
  scheme_bind -.-> papi
  appweb -.-> scheme_rt

  classDef proposed stroke-dasharray: 6 4,stroke:#999,color:#666;
```

说明：
- `composer-session-format` **没有任何 core 依赖**（规格硬约束）；`session-store` 才是映射层。
- `composer-bridge-protocol` 是 V2 里唯一允许出现 core 类型的 crate（且只在 private mapper 内）。
- `app-web` 是独立 workspace；上图只用一条汇总边表示它对 16 个本地 crate 的依赖，不表示
  crate 反向依赖 app-web（**禁止**）。
- `spike-taino`（未进 workspace）与 `archive/rust`（独立 Cargo）不在此图；`spike-taino` 有一条
  指向不存在路径的陈旧依赖，见 `00-REPOSITORY-AUDIT.md` §6。

## 2. 非 Rust 宿主的依赖

| Host | 依赖 | 说明 |
|---|---|---|
| `app-react` | `composer-bridge-wasm` 的 bindgen 产物（`app-react/vendor/*`）；React 19、Lexical 0.36、esbuild、TypeScript 5.9、playwright-core | 对照实现；不在主 workspace |
| `app-web` | 主 workspace 的 16 个本地 crate；`dioxus 0.7`；`taino-edit-core/dioxus/extensions 0.7`；`wasm-bindgen =0.2.130`；`web-sys`/`js-sys`/`url`/`futures` | Dioxus 依赖树不进主门禁 |
| `lexical-island` | `lexical 0.36.2`、`@lexical/plain-text`、`@lexical/history`、esbuild | 产物 `island.js` 被 app-web 引用 |
| 浏览器 E2E | playwright-core（CI 用 bundled chromium；校机 msedge 是权威环境） | 七套 E2E + React demo2 |

## 3. 外部依赖（审计级，不含完整传递闭包）

| 依赖 | 版本/约束 | 出现位置 | 备注 |
|---|---|---|---|
| `serde` / `serde_json` | workspace = 1 | 多数 crate | 统一 workspace 依赖 |
| `dioxus` | 0.7 | app-web | web/desktop 双 feature |
| `taino-edit-core` / `-dioxus` / `-extensions` | 0.7 | app-web、taino-adapter | 外部编辑器 crate；mark 名 `strong`/`em` 由扩展定义 |
| `wasm-bindgen` | `=0.2.130` | app-web、bridge-wasm | 与 CI `wasm-bindgen-cli@0.2.130` 严格配对 |
| `wasmtime` | 29（runtime+cranelift） | composer-wasm | 插件载体；不影响 Scheme 选型 |
| `toml` | 0.8 | composer-composition | Profile/Bundle 配置 |
| React / React DOM | ^19.2 | app-react | 参考宿主 |
| `lexical` | 0.36.2 | lexical-island；app-react ^0.36 | 两处独立使用 |
| Node | `>=24`（engines） | app-react、lexical-island | CI 实际 `node-version: 24`（步骤名写 22，仅标签陈旧） |
| 浏览器 | chromium（CI）/ msedge（校机） | E2E | 跨平台回归面 |

## 4. 依赖方向纪律（POC 必须继续满足）

1. **纯组件零依赖**：`keynav`/`completion`/`intake`/`reorder`/`snapshot` 不得引入 core/host/UI 依赖。
2. **持久化零 core**：`composer-session-format` 不 `use composer_core`；映射留在 `session-store`。
3. **协议 DTO 不公开 core 类型**：`bridge-protocol` 的公开 JSON 契约不得出现 core 类型；
   现有架构测试已把例外限定为 private mapper。
4. **UI 宿主只向上依赖**：任何 crate 都不得依赖 `app-web`/`app-react`；UI 只通过 Host/Runtime
   与 Core 交互。
5. **新增只增不减**：POC 新 crate 作为主 workspace 成员（或独立 workspace，若依赖树冲突），
   **不合并**任何现有 crate、不吞并既有模块。

## 5. POC 预计接入点（提案，Phase 2 再定）

```text
app-web (UI 宿主)
   │  (可选：演示入口)
   ▼
proposed: Scheme Runtime crate        ← 独立 crate，不并入 composer-core
   │  calls / exposes
   ▼
proposed: Core Capability Binding     ← 独立 crate，薄绑定层（Markdown Renderer 优先）
   │
   ├── composer-core（只读状态 / 受约束动作）
   └── composer-plugin-api（Command/Hook 的 reversible 语义参考）
```

原则：
- Runtime crate 不依赖 `app-web`；Binding 不把 core 内部结构直接暴露给 Scheme。
- POC 先接一个真实 Rust 能力（Markdown Renderer）验证双向 FFI，再谈多 Plugin 环境。
- WASM 路线（若选）单独立项，不与原生 Runtime 同时建设（任务书 §14）。