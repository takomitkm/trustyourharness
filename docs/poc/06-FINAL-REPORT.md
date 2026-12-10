# 06 · 最终交付报告（A–E）

- **日期**：2026-12-07
- **分支**：`rewrite/scheme`（POC 基线 `1791ea6`；POC 代码/文档全部在该分支；12-07 用户确认后 fast-forward 转主线 `main=aa3329d`）
- **结论**：POC-01–18 最小闭环 **GO**；正式迁移前仍需补充隔离/对比/接入设计
- **不宣称**：本 POC 不是完整产品，未接入 Composer 运行链，未验证不可信插件沙箱

## A. 架构结论

- **最终选择 Runtime**：Steel 0.8.3（`steel-core`，lib 名 `steel`）。
- **选择理由**：Steel 与 Guile 3.0.7 都完成了真实 Rust embedding 全链路（init、eval、
  Rust→Scheme、Scheme→Rust）；POC 选 Steel 是因为纯 Rust crate、无需系统级 dev headers，
  Guile 需要 `guile-3.0-dev` 与手写 C shim。Steel 还覆盖重定义、错误、超时测试；许可证 MIT/Apache-2.0。
- **Rust/Scheme 边界**：
  - Rust：可信能力（Markdown 渲染、Host 对象系统、插件生命周期、审计、候选验证）；
  - Scheme：行为表达（插件函数、Hook/Advice 函数、Mode 生命周期函数、用户函数）；
  - 不把 `SteelVal` / Steel 内部类型暴露为既有模块的公共契约。
- **Plugin 模型**：Manifest（TOML）声明 id/依赖/capability/provides；每个插件源码独立 eval；
  B 依赖 A；Host 管理注册与卸载；卸载用错误 stub 代替全局 undefine。
- **Emacs 机制映射**：Function/Command/Hook/Advice/Mode/Reflection 均有对应 Registry；
  Advice 实现单 around 包装；Mode 有 on/off 生命周期。
- **DSH 参考**：分层（Host/Core/Runtime）、插件 manifest/lifecycle、capability 声明、
  可逆注册语义；未把 DSH 插件接口当作唯一扩展方式。
- **遗留架构问题**：不可信插件隔离（无真沙箱）、多 advice 链、异步 Hook、WASM 路线、
  与 Composer 既有 Runtime/Host 的接入点。

## B. 真实实现

### 新增文件（全部在 `poc/eval/`，独立 workspace）

| 文件 | 作用 |
|---|---|
| `poc/eval/host/src/lib.rs` | SchemeHost：eval/注册/调用/超时；插件生命周期；反射；自修改 |
| `poc/eval/host/src/registry.rs` | Function/Command/Hook/Advice/Mode/Plugin/Audit 数据模型 |
| `poc/eval/markdown-core/src/lib.rs` | 真实 Markdown → HTML 渲染（新增独立 capability） |
| `poc/eval/poc-demo/src/lib.rs` | 端到端 POC 断言 + benchmark |
| `poc/eval/poc-demo/src/main.rs` | demo / `--bench` 入口 |
| `poc/eval/plugins/message-formatting/{manifest.toml,main.scm}` | Plugin A |
| `poc/eval/plugins/message-processing/{manifest.toml,main.scm}` | Plugin B（依赖 A） |
| `poc/eval/runtime-eval/**` | Phase 1 Steel/Guile embedding 评估 harness |
| `poc/eval/probes/run-probes.sh` | Chez/Racket CLI 探针 |
| `.github/workflows/scheme-poc-eval.yml` | POC CI（非默认分支用 push 触发） |

### 关键 API

- `SchemeHost::{new, eval, eval_with_timeout, call, call_string, register_fn}`
- `SchemeHost::{load_plugin, disable_plugin, enable_plugin, unload_plugin, plugin_state}`
- `SchemeHost::{run_command, run_hook, call_advised, remove_advice, enable_mode, disable_mode}`
- `SchemeHost::{reflection_json, list_functions, list_plugins, audit_json}`
- `SchemeHost::{define_tracked_function, propose_change, activate_change, rollback_change}`

### 示例 Plugin / Scheme

```scheme
;; Plugin A
(define (plugin:format-message message)
  (string-append "[formatted] " (core:render-markdown message)))
(core:register-function "message-formatting" "plugin:format-message" "...")

;; Plugin B（依赖 A）
(define (plugin:process-message message)
  (plugin:format-message message))
(define (plugin:advice-format original message)
  (string-append "[advised] " (original message)))
```

完整演示见 `cargo run -p poc-demo`（17/17 checks）。

## C. 测试证据

- **CI**：[scheme-poc-eval run 47706188152](https://github.com/takomitkm/trustyourharness/actions/runs/47706188152)
  - `eval` job ✅（Steel embedding PASS；Chez/Racket CLI 探针）
  - `eval-guile-2204` job ✅（安装 `guile-3.0-dev` 3.0.7，真实 Guile embedding PASS）
  - `phase2` job ✅（Markdown tests、host tests、demo 17/17、benchmark）
- **转主线后复验**：[run 47737114852](https://github.com/takomitkm/trustyourharness/actions/runs/47737114852)
  在 `main` @ `aa3329d` 上手动 dispatch，`eval`/`eval-guile-2204`/`phase2` 三 job 全 success。
- **端到端**：demo 32/32 checks passed（详见 `05-POC-RESULTS.md` §2）；adapter 1 test 通过。
- **§13.4 跨语言对拍**（CI 48518144823）：host 19 tests 含 3 个 `parity_*`，钉死 word-count / slash-commands / file-completion 的 Scheme 输出与 Rust 契约逐字一致（见 `docs/poc/07` §7.2）。
- **S1–S4 CI**（12-10）：48480248381 / 48482748498 / 48483924997 / 48489547139；
  最终 48495749319（三 job 全绿，host 16 tests、adapter 1、demo 32/32）。
- **S5 完成**（main `5a19e4d`）：wasm 阻塞根因是本仓 `now_ms()` 的 `SystemTime::now()`
  （wasm32 无时钟会 panic）；修复后 app-web 全面切 Scheme 插件，5 个 Rust 插件 crate 已删除。
  composer CI 48555241527 的 133 项 E2E 全过；详见 `docs/poc/07` §7.1。
- **性能初测**（CI）：init p50=2.17s / p95=3.11s；call p50=3.53µs；render p50=3.72µs；
  hook p50=4.57µs；advice p50=9.48µs；plugin load+unload p50=7.03ms；RSS delta=0（5000 calls）。
- **故障注入**：缺依赖/未授权 capability/坏候选/无限循环/Scheme 错误/卸载后调用 → 全部拒绝或隔离。
- **回归**：Phase 0 同提交 Composer 基线 run 47690323242 / 47690327474 success。

## D. 架构边界审计

| 检查 | 结果 |
|---|---|
| 原有 Crate 全部保留 | ✅（未改 `components/chat-composer` 任何文件） |
| 原有 Module 全部保留 | ✅ |
| 原有 Protocol/Adapter/Bridge 保留 | ✅ |
| 是否出现职责合并 | ❌ 无 |
| 新增拆分/模块理由 | ✅ 独立 `poc/eval` workspace；新 capability 因仓库无现成 Markdown renderer |
| `main` 是否被改动 | POC 期间未改动（`1791ea6`）；12-07 用户确认后 fast-forward 转主线：`main == origin/main == aa3329d` |
| 归档分支是否被删除/覆盖 | ❌ 未触碰 |

证据命令：

```text
git diff --name-only 1791ea6..HEAD -- components/chat-composer   -> 0
git diff --name-status 1791ea6..HEAD                             -> 全部 A
```

## E. 下一步计划

### 已完成（POC）

- POC-01–18 最小闭环可运行、可重复、有 CI 证据。
- Steel 选型 ADR、Phase 0 审计、Phase 1 评估、04/05/06 文档。
- **12-10 追加**：`docs/poc/07-SCHEME-RUST-BOUNDARY.md`（Scheme ↔ Rust 逐项归属表 +
  DSH 插件逐个判定）与 [ADR 0003](../adr/0003-scheme-first-plugin-layer.md)
  （插件层一律 Scheme 的方针）。均为文档，未改任何既有模块。

### 未完成 / 未验证

- Guile 真实 embedding 已完成（ubuntu-22.04 + `guile-3.0-dev` 专用 job PASS，commit `4164de9`）；
  未做生产集成/性能对比；Chez/Racket 的 Rust embedding 仍是 CLI 探针，不算 embedding 证明；
- 不可信插件安全隔离（Steel `InterruptHandler` 不等于沙箱）；
- 多 advice 链、异步 Hook、并发插件、注册表持久化；
- WASM 路线（任务书要求单独立项）；
- 与 `components/chat-composer` 的 Runtime/Host/UI 接入（本 POC 是独立 workspace）；
- **既有 6 个 Rust 插件 crate 的 Scheme 化**（方针见 ADR 0003，顺序见 `docs/poc/07` §7 S1–S5）——**未开始**。

> 未完成事项的**唯一权威清单与续跑入口**：[docs/execution/NEXT.md](../execution/NEXT.md)（N1–N8）。

### 进入正式迁移前必须解决

1. Runtime 版本锁定与升级策略（Steel 0.8.x / 1.0 前 API 变化）。
2. 插件隔离模型（独立进程/WASM/受限 Engine）与 Capability 运行时授权。
3. 与现有 Composer 四层模型的接线方案（不合并既有 crate，只新增适配层）。
4. 真实 Markdown Renderer 是否提升为项目 Core Capability（当前是独立 POC crate）。
5. 并发/长稳/内存与 Windows/WASM 平台的复测。