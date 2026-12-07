# 04 · POC Implementation（Phase 2–6 实现说明）

- **日期**：2026-12-07
- **分支**：`rewrite/scheme`
- **状态**：POC 实现已交付，测试证据见 [`05-POC-RESULTS.md`](./05-POC-RESULTS.md)
- **边界**：全部实现位于新增 `poc/eval/` 独立 workspace；**未修改任何既有模块**（审计见 §7）

## 1. 新增模块（只新增，不合并）

```text
poc/eval/
├── host/                         # Scheme Host + Emacs-like object system（Rust）
│   ├── src/lib.rs                # SchemeHost、插件生命周期、反射、自修改
│   └── src/registry.rs           # Function/Command/Hook/Advice/Mode/Plugin 元数据
├── markdown-core/                # POC Markdown Core Capability（Rust，真实渲染）
├── poc-demo/                     # 端到端演示 + benchmark（bin/lib）
├── plugins/
│   ├── message-formatting/       # Plugin A：manifest.toml + main.scm
│   └── message-processing/       # Plugin B：依赖 A + advice/mode
├── runtime-eval/                 # Phase 1 运行时评估（Steel/Guile embedding）
└── probes/                       # Chez/Racket CLI 探针
```

说明：
- 未新建/修改主 workspace `components/chat-composer` 的 crate 或模块。
- `poc-demo` 用 `include_str!` 嵌入两个 plugin 的 manifest 与 Scheme 源码；
  POC 不依赖 CLI 参数或运行目录，可重复执行。
- `runtime-eval` 的 Guile shim 由 feature `guile` 门控；ubuntu-latest 主 `eval` job 无
  `libguile.h` 时明确打印 SKIP，而 ubuntu-22.04 的 `eval-guile-2204` job 安装
  `guile-3.0-dev` 后真实 PASS（见 03 §3.1），不把 SKIP 当 PASS。

## 2. Runtime 封装（SchemeHost）

`SchemeHost` 是 Steel `Engine` 的薄封装，不把 Steel API 泄漏给既有 Core：

| API | 作用 |
|---|---|
| `SchemeHost::new()` | `Engine::new()` + 注册 core bindings |
| `eval(&str)` | 运行时求值，返回最后一个 `SteelVal`；错误映射为 `HostError` |
| `call<T: FromSteelVal>` | Rust → Scheme 函数调用 + 类型转换 |
| `call_string(name, Vec<String>)` | POC 常用字符串调用 |
| `register_fn(name, func)` | 注册 Rust 闭包（Steel `RegisterFn`） |
| `eval_with_timeout(source, Duration)` | `InterruptHandler` 限定执行时间；超时返 Err |
| `engine_mut()` | 仅供 Host 内部/测试需要 |

Phase 2 回归（`cargo test -p scheme-host`）覆盖：eval+call、Rust 函数注册、Scheme 错误隔离、
无限循环超时、Markdown capability 真实调用。

## 3. 插件模型（Phase 4）

### 3.1 Manifest

`PluginManifest`（TOML）字段：`id`、`version`、`entry`、`dependencies`、`capabilities`、
`provides`。Loader 在 eval 源码**之前**校验：

1. `id` 非空且未重复加载；
2. 所有 `dependencies` 都已是 `Active`（B 依赖 A 的强制顺序）；
3. 所有 `capabilities` 在 `ALLOWED_CAPABILITIES` 内（POC 只开放 `core:render-markdown`，
   未授权能力直接拒绝）。

### 3.2 生命周期

POC 实现状态：`Discovered → Validated → Loaded → Initialized → Active → Deactivating → Disabled → Unloaded`（状态在 load/disable/unload 内逐步推进）：

- `load_plugin(manifest, source)`：校验 → 记录 `Loaded` → eval → 校验 `provides` 都存在
  → `Active`。
- `disable_plugin(id)`：清理 Function/Command/Hook/Advice/Mode 注册；把该插件提供的
  Scheme 全局函数覆盖为错误 stub（Steel 无真正 undefine，stub 是 POC 的边界替代）。
- `enable_plugin(id)`：重新 eval 源码，恢复注册。
- `unload_plugin(id)`：先 disable，再从插件表移除源码与元数据。
- Capability / 依赖 / 候选校验失败都有负向测试（见 05）。

### 3.3 两个插件

- **Plugin A `message-formatting`**：定义 `plugin:format-message`、`plugin:format-hook`；
  注册 function、command `format-message`、hook `message-formatted`。
- **Plugin B `message-processing`**：声明依赖 A；定义 `plugin:process-message`
  （调用 A 的 `plugin:format-message`）、`plugin:advice-format`；注册 advice、command、
  mode `message-mode`。

完整链：`Rust Host → Scheme B → Scheme A → Rust Markdown Renderer`。

## 4. Emacs-like Object System（Phase 5）

| 机制 | 实现 |
|---|---|
| Function Registry | `Registry.functions`，含 owner/description/replaceable/adviceable |
| Command Registry | `Registry.commands`，name → function/owner/description；`run_command` 调用 |
| Hook Registry | hook 名 → 多个 `(owner, function)`；`run_hook` 逐函数调用，单函数错误不阻止其余 |
| Advice Registry | target → advice 列表；`call_advised` 将原函数作为第一参数传给 advice；可移除 |
| Mode Registry | `ModeMeta` 含 on/off function；`enable_mode` / `disable_mode` 调用生命周期函数 |
| Reflection | `reflection_json`、`list_functions`、`list_plugins`；另有 Scheme 侧 `core:list-*` |

边界：
- `InterruptHandler` 是执行中断，不是沙箱；POC **不宣称**不可信插件安全隔离。
- Advice 首轮只支持**单个 around advice**；多 advice 链不在 POC 承诺（见 05 已知限制）。
- Hook 错误被记录在返回值中（`ERR:...`），不把整批 Hook 打断。

## 5. 自修改（Phase 6）

`SchemeHost` 提供：

- `define_tracked_function(name, source)`：运行定义并记录源码。
- `propose_change(target, new_source)`：在独立 `Engine::new_sandboxed()` 中验证；
  候选必须能定义目标函数。**不触碰主 Engine**。
- `activate_change(target)`：验证通过后写入主 Engine；记录审计。
- `rollback_change(target)`：回放候选保存的旧源码；记录审计。
- `audit_json()`：candidate.validate / activate / rollback / plugin.* 审计记录。

POC 演示实际得到 `"hello poc" -> "hi poc" -> "hello poc"`。

## 6. Markdown Core Capability 的冲突处理

任务书要求“优先使用项目现有 Markdown Renderer”，但审计（`00-REPOSITORY-AUDIT.md`）
确认仓库**没有**现成 Markdown Renderer（`rg markdown` 无 Rust/TS 实现，Cargo 无 markdown 依赖）。

按任务书“发现冲突先记录、给出保持边界的替代设计、不得擅自合并”的要求：

- 新增独立 crate `poc/eval/markdown-core`，实现真实解析 + HTML 渲染（标题/段落/列表/
  fenced code/粗体/斜体/行内代码/链接/HTML 转义），不是 Mock；
- 它**没有**放进 `components/chat-composer` 的任何既有 crate；
- 正式迁移时应决定是否把此能力提升为新的 Core Capability crate；
- 当前实现不支持完整 CommonMark（表格/嵌套列表/引用等），边界如实列在 05。

## 7. 边界审计（POC-17）

以 POC 基线 `1791ea6` 对比当前 `rewrite/scheme`：

```text
git diff --name-only 1791ea6..HEAD -- components/chat-composer   -> 0 个文件
git diff --name-status 1791ea6..HEAD                             -> 全部为 A（新增）
```

- 原有 Crate/Module/Protocol/Adapter/Bridge/Plugin 边界全部保留；
- 没有合并任何既有模块；
- POC 期间 `main` 未被改动（`1791ea6`）；12-07 用户确认后 fast-forward 转主线
  （`main == origin/main == aa3329d`）。

## 8. 已知实现限制

- Steel 0.8.3 自述 1.0 前 API 可能变化；POC 用 `=0.8.3` 锁定。
- 未做 WASM 路线（任务书 §14 要求单独立项）。
- 未把 Scheme Host 接入 Composer 的运行链/UI；本 POC 是独立闭环。
- 插件卸载用错误 stub 代替真正的全局 undefine（Steel 公开 API 无 unbind）。
- 单 around advice；多 advice 链、异步 Hook、Capability 运行时撤销未实现。
- 未实现不可信插件沙箱；`new_sandboxed()` 仅用于候选验证隔离。

## 9. 如何运行（本地/CI 同源）

```sh
cd poc/eval
cargo test -p poc-markdown-core
cargo test -p scheme-host
cargo run -p poc-demo          # 端到端 POC（17/17 checks）
cargo run -p poc-demo -- --bench  # p50/p95/p99 + RSS
```

CI：`.github/workflows/scheme-poc-eval.yml`（push 到 `rewrite/scheme` 自动触发；
`eval` job 做 Steel/CLI 运行时评估，`eval-guile-2204` job 做真实 Guile embedding，
`phase2` job 做 Host/Markdown/demo/bench）。