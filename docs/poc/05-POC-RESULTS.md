# 05 · POC Results（Phase 7 验收报告）

- **日期**：2026-12-07
- **分支**：`rewrite/scheme` @ `4164de9`（证据 commit；文档更新 `872e1da`；12-07 转主线 `main=aa3329d`）
- **证据工作流**：[scheme-poc-eval run 47706188152](https://github.com/takomitkm/trustyourharness/actions/runs/47706188152) ✅ success
  （`eval` + `eval-guile-2204` + `phase2` 三个 job 全部 success）
- **原始日志**：`poc/eval/runtime-eval.log`、`poc/eval/runtime-eval-guile.log`、`poc/eval/probes.log`、`poc/eval/poc-bench.log`
  （artifact 名 `scheme-runtime-eval` / `scheme-runtime-eval-guile` / `scheme-poc-bench`）

## 1. POC-01–18 验收矩阵

| ID | 能力 | 状态 | 证据 |
|---|---|---|---|
| POC-01 | Scheme Runtime | ✅ PASS | `runtime-eval` 的 Steel `Engine::new` + `cargo test -p scheme-host`；Guile 3.0.7 在 `eval-guile-2204` 真实 embedding PASS；run 47706188152 |
| POC-02 | Scheme Eval | ✅ PASS | demo `(define (add1 x)...)` + eval；host 单测 `eval_and_call` |
| POC-03 | Rust → Scheme | ✅ PASS | `SchemeHost::call_string("plugin:process-message", ...)` 真实调用 Plugin B |
| POC-04 | Scheme → Rust | ✅ PASS | Plugin A/B 调 `core:render-markdown`（Rust）；另绑定既有 `composer-intake::format_bytes`（`core:format-bytes`，demo 显示 `2 KB`） |
| POC-05 | Markdown Renderer | ✅ PASS | `core:render-markdown` 输出 `<p><strong>hello</strong></p>`；插件链 `[formatted] ...` |
| POC-06 | Function Registry | ✅ PASS | demo 反射包含 `plugin:process-message`；`registry.rs` + 反射 JSON |
| POC-07 | Plugin Packaging（2 个） | ✅ PASS | `message-formatting` + `message-processing` 加载；依赖声明生效 |
| POC-08 | Plugin Lifecycle | ✅ PASS | 全状态机（Discovered→Validated→Loaded→Initialized→Active→Deactivating→Disabled→Unloaded）；卸载后函数不可调用/注册对象移除/插件列表清空 |
| POC-09 | Hook | ✅ PASS | `run_hook("message-formatted","ping") -> ["[hook] ping"]` |
| POC-10 | Advice | ✅ PASS | `[advised] [formatted] ...`；移除后恢复为 `[formatted] ...` |
| POC-11 | Command | ✅ PASS | `run_command("process-message", ...)` 输出含格式化结果 |
| POC-12 | Mode | ✅ PASS | `enable_mode/disable_mode("message-mode")` + 反射确认 `enabled:true` |
| POC-13 | Reflection | ✅ PASS | `reflection_json()` 含 functions/commands/hooks/advices/modes/plugins |
| POC-14 | Error Handling | ✅ PASS | `(car 1)` 返回 Err 不 panic；`InterruptHandler` 打断无限循环；故障注入三项拒绝 |
| POC-15 | Function Redefinition | ✅ PASS | `"hello poc" -> "hi poc"` |
| POC-16 | Rollback | ✅ PASS | 回滚后 `"hello poc"`；`audit_json` 含 `candidate.activate`/`candidate.rollback` |
| POC-17 | Boundary Preservation | ✅ PASS | `git diff --name-only 1791ea6..HEAD -- components/chat-composer` = 0；全部改动为新增 |
| POC-18 | Documentation | ✅ PASS | 本文件 + `04-POC-IMPLEMENTATION.md` + `06-FINAL-REPORT.md` + ADR |

## 2. 端到端 demo（原样摘录）

```text
PASS POC-05 Scheme 调用 Rust Markdown — <p><strong>hello</strong></p>
PASS POC-04 Scheme 调用既有 Rust Core（composer-intake） — 2 KB
PASS POC-07 两个插件已加载 — ["message-formatting", "message-processing"]
PASS POC-06/13 反射含函数/命令/Hook/Advice/Mode — { ... }
PASS POC-05 插件链真实调用 — [formatted] <p><strong>hi</strong></p>
PASS POC-09 Hook 执行 — ["[hook] ping"]
PASS POC-10 Advice 包装函数 — [advised] [formatted] <p>hi</p>
PASS POC-10 Advice 移除后恢复 — [formatted] <p>hi</p>
PASS POC-11 Command 执行 — [formatted] <p>cmd</p>
PASS POC-12 Mode 启用/禁用 — { ... }
PASS POC-15/16 重定义/激活/回滚 — "hello poc" -> "hi poc" -> "hello poc"
PASS POC-16 审计记录 — [ ... ]
PASS POC-14 Scheme 错误隔离 — eval(car 1) should return Err
PASS POC-08 禁用/启用 — active=true disabled_state=true enabled_state=true disabled_err=true enabled=true
PASS POC-08/14 故障注入（缺依赖/未授权能力/坏候选） — missing_dep=true bad_cap=true bad_candidate=true
PASS POC-08 卸载清理（函数不可调用/注册对象移除/状态移除） — call_err=true
PASS POC-08 全部卸载后插件列表清空 — []
17/17 checks passed
```

## 3. 测试命令与结果

```sh
cd poc/eval
cargo test -p poc-markdown-core   # Markdown 渲染/转义/列表/fence 测试
cargo test -p scheme-host         # eval/FFI/错误/超时/Markdown 能力
cargo run -p poc-demo             # 17/17 checks
cargo run -p poc-demo -- --bench  # 性能初测
```

CI（run 47706188152，三个 job 全 success）：
- `eval` job：Steel embedding PASS；Chez/Racket CLI 探针输出；Guile 在该 runner 无 dev headers，SKIP；
- `eval-guile-2204` job：安装 `guile-3.0-dev` 3.0.7，真实 `PASS guile:embedding`（eval、Rust→Scheme、Scheme→Rust）；
- `phase2` job：Markdown tests + scheme-host tests + POC demo + benchmark 全绿。

转主线后在 `main` @ `aa3329d` 手动 dispatch run 47737114852，同样三个 job 全 success。

## 4. 性能初测（CI ubuntu-latest，单位 µs）

```text
BENCH init_us p50=2174198 p95=3106747 p99=3106747 n=5
BENCH call_us p50=3.53 p95=4.00 p99=7.80 n=1000
BENCH render_us p50=3.72 p95=4.02 p99=5.91 n=1000
BENCH hook_us p50=4.57 p95=4.68 p99=7.01 n=300
BENCH advice_us p50=9.48 p95=10.46 p99=24.92 n=300
BENCH plugin_load_unload_us p50=7034 p95=7219 p99=7219 n=3
MEM rss_kb_before=61924 rss_kb_after=61924 delta=0
```

说明：
- init 是 **2.17s**（2,174,198µs，首次 Kernel 构建）；call/render/hook/advice 为微秒级；
  plugin load+unload 单次约 7.0ms。
- 样本量小（init n=5、plugin n=3），是**初步测量**，不构成生产性能结论。
- RSS 在 5000 次调用前后相同（61924KB），**未观察到增长**；这只是短时间样本，
  不是长稳结论。
- 直接调用 Rust、Rust→Scheme→Rust、Scheme 插件链、Markdown 端到端四组对照中，
  POC 只完成了 POC 场景的单一测量；跨组直接对比留待正式迁移前。

## 5. 故障注入结果

| 注入 | 结果 |
|---|---|
| Plugin B 在 A 未加载时加载（缺依赖） | 拒绝（`load_plugin` Err） |
| 声称 `fs:write` 能力（未授权 capability） | 拒绝（`capability not allowed`） |
| 候选源码语法坏 | `propose_change` 返回 Err，不激活 |
| 无限循环 | `InterruptHandler` 打断，`eval_with_timeout` 返 Err |
| Scheme `(car 1)` | 返回 Err，宿主不 panic |
| 卸载后调用插件函数 | Err（函数被 stub 覆盖） |

## 6. 回归与边界

- 既有 Composer 基线（Phase 0）：`composer.yml` run 47690323242 success、
  `composer-react.yml` run 47690327474 success（同提交 `1791ea6`）。
- POC 改动只新增 `poc/eval/**`、`.github/workflows/scheme-poc-eval.yml`、`docs/poc/**`、
  `docs/adr/**`；`components/chat-composer` 0 文件变更；POC 期间 `main` 未动
  （`1791ea6`），12-07 用户确认后已 fast-forward 转主线 `main=aa3329d`。
- 已检查现有 crate 边界未被合并/删除；新模块没有依赖 `app-web` 或既有 crate。
- 没有删除/覆盖任何归档分支；`rewrite/scheme` 之外的 `archive/*` 未被触碰。

## 7. 已知限制 / 未验证项

1. **Guile embedding 的环境限制**：ubuntu-22.04 + `guile-3.0-dev` 专用 job 已真实 PASS；
   ubuntu-latest 主 `eval` job 仍无 dev headers（该 job 记 SKIP）。Guile 未选为 Runtime，
   不影响 Steel 的 POC 结论。Chez/Racket 只有 CLI 探针，不等于 Rust embedding 证明。
2. **Steel 0.8.3 API 可能变化**（上游自述）；POC 用 `=0.8.3` 锁定。
3. **无真沙箱**：`InterruptHandler` 只是执行中断；POC 未验证不可信插件隔离。
4. **单 around advice**：多 advice 链/异步 Hook 未实现。
5. **卸载是 stub 清除**：Steel 无全局 undefine API，POC 用错误 stub 阻止调用；
   不能称为"内存级完全卸载"。
6. **未接 Composer 运行链/UI**：POC 是独立 workspace，与 `components/chat-composer` 的
   Runtime/Host 未联通。
7. **Markdown 不是 CommonMark 全集**：仅标题/段落/列表/fence/粗体/斜体/行内代码/链接。
8. **未做 WASM 路线、长期内存稳定性、并发插件、持久化注册表**。

## 8. 结论

POC-01–18 的**最小闭环已跑通**：Steel Runtime、真实 Rust Markdown capability、两个 Scheme
插件、A/B 依赖链、Hook/Advice/Command/Mode/Reflection、自修改与回滚、卸载清理、故障注入、
边界审计均有可重复的 CI 证据。

**不进入正式迁移**的结论：POC 是 GO，但生产化前必须解决不可信插件隔离、多 advice/异步 Hook、
与 Composer 运行链的接入设计；Guile 已完成真实 embedding（专用 job PASS），Chez/Racket 仍只有
CLI 探针，正式 runtime 选型若要覆盖它们需再补同口径证据。