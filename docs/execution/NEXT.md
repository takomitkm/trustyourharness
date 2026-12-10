# NEXT — 未完成事项与续跑入口（唯一权威）

- **用途**：这是"还没做完的事"的**唯一权威清单**。下次说「继续」时，从这里开始，不要重新推导。
- **维护纪律**：完成一项就把它从这里移走（并在对应文档留证据），不要让清单变旧。
- **最后更新**：2026-12-10；状态基准 = S5 完成提交 `c63ad49`（之后的文档提交不改变本清单结论）。

## 0. 当前状态快照（先读这段，避免重复劳动）

| 项 | 状态 |
|---|---|
| TrustYourHarness 2.0 POC（POC-01–18） | ✅ 完成（`docs/poc/05`、`06`） |
| S1–S4（DSH 对等 Host 面 / 8 个 Scheme 插件 / 6 个 B 类能力 crate / Composer adapter） | ✅ 完成（`docs/poc/07` §7） |
| S5（app-web 全面切 Scheme + 删 5 个 Rust 插件 crate） | ✅ 完成（`docs/poc/07` §7.1；main `5a19e4d`） |
| §13.4 跨语言对拍（Scheme 输出钉死 Rust 契约） | ✅ 完成（`docs/poc/07` §7.2；main `273de20`） |
| 最终验证 | composer CI 48557820443（133 E2E 全过）、POC CI 48557829584（三 job 全绿） |
| 现在的插件层 | `poc/eval/plugins/*.scm`（8 个）+ `scheme-composer-adapter`；`components/chat-composer/plugins/` 只剩 `wasm-demo-guest` |
| 归档 | `archive/rust-v1`（1791ea6）+ tag `backup/rust-plugins-before-s5` 保留原 Rust 插件实现 |

## 1. 续跑协议（说「继续」时怎么做）

1. 先跑环境核对：
   ```bash
   cd S:/apps/llm/agentwork/betterharness
   git status --short --branch
   git fetch origin main:refs/remotes/origin/main
   git log -1 --oneline
   ```
   预期：干净、`main == origin/main`、HEAD 为 `c63ad49` 之后的最新提交。
2. 按下面表格**从 N1 开始**；若用户点名 Nx，则只做那一项。
3. 纪律不变：**编译/验证一律 GitHub Actions**（composer.yml / scheme-poc-eval.yml），校机次之，本机只做 `cargo fmt` / 静态检查；不擅自装依赖、不删未授权文件、删除走回收站。
4. 每完成一项：更新本文件（移走该项）+ 在 `docs/poc/07`（或对应文档）写证据（CI run id、commit、命令输出）。

## 2. 未完成事项（按建议顺序）

| ID | 事项 | 为什么还没做 | 入口 / 关键文件 | 第一步动作 | 验收标准 |
|---|---|---|---|---|---|
| **N1** | **WASM 插件架构（任务书 §8）** | 任务书明确"单独立项"；S5 只做了 Scheme 路径 | `components/chat-composer/crates/composer-wasm/`、`plugins/wasm-demo-guest/`、`docs/architecture/composer.wit`、`docs/architecture/e5-plugin-contract.md` | 冻结 WIT 契约（命令/候选/事件/prompt），让 wasm guest 注册 1 个 command + 1 个 source | wasmtime 宿主装载 guest，命令与候选可被 Composer 消费；原生测试 + CI 绿；不并入 Scheme 路径 |
| **N2** | **不可信插件隔离（真沙箱）** | 当前 `InterruptHandler` 只是执行中断，不是沙箱 | `poc/eval/host/src/lib.rs`（eval/timeout）、`docs/poc/07` §8 | 选型（进程 / WASM / 受限 Engine）并写威胁模型 ADR | 对抗性测试：插件读写文件/网络/起子进程全部被拒；文档明确"能防什么/不能防什么" |
| **N3** | **多 advice 链 / 异步 Hook / 注册表持久化** | POC 只做单 around advice、同步 Hook、内存注册表 | `poc/eval/host/src/{lib.rs,registry.rs}`；`docs/poc/07` §8 | 先做多 advice 顺序语义（before/after/around）+ 测试；再评估异步 Hook | 多 advice 顺序可断言；Hook 异步不阻塞宿主；注册表可落盘/恢复（或明确记为"不做"） |
| **N4** | **性能长稳与跨平台** | 只有 POC 级基准（init 2.17s、load 7ms、RSS delta 0/5000 calls），无长跑/并发/Windows | `poc/eval/poc-demo/src/lib.rs`（bench）、composer CI | 加长跑场景（≥10 万次调用 / 反复 load-unload）与内存曲线；Windows 原生跑一遍 | CI 有长稳 job；RSS 无单调增长；Windows 上 Scheme 插件可装载（或记录平台差异） |
| **N5** | **用户级 Scheme 工作流（任务书 §12 `user/`）** | S5 只接插件层；`user/init.scm` / commands / modes / workflows 未做 | 任务书 §12；`poc/eval/plugins/` 为模板 | 定义 `user/init.scm` 加载约定（启动时 eval），加 1 个用户自定义命令 + mode 示例 | app-web 启动即加载用户 init；用户命令可执行；测试覆盖加载失败降级 |
| **N6** | **统一 Capability API 收口（任务书 §7）** | 现有 40 个 `core:*` 扁平绑定，无命名空间/版本/授权 | `poc/eval/host/src/lib.rs` 的 `install_core_bindings`；`docs/adr/0002` | 设计 `core:<namespace>:<name>` 命名与 manifest 授权表；先文档后改造 | 命名规范落地；未授权绑定不可调用；旧名保留兼容（或列出迁移表） |
| **N7** | **Guile/Chez/Racket 生产对比** | Guile embedding 已 PASS（专用 job），但未做同口径性能/分发对比；Chez/Racket 只有 CLI | `docs/poc/03`、`poc/eval/runtime-eval/` | 用同一组 5 个微基准跑 Guile vs Steel；记录 GPL/分发约束 | 对比表（init/call/内存）可复跑；结论写进 ADR 0001 复核段 |
| **N8** | **生产接入剩余层（§9/§10）** | S5 只把"插件层"切了 Scheme；`composer-runtime`/`composer-host`/持久化/配置仍是 Rust 且未接 Scheme 扩展点 | `components/chat-composer/crates/composer-runtime`、`composer-host`、`composer-session-*` | 画一张"哪些事件/效果可暴露给 Scheme"的表（先只读/后写），按表加 1 个 `core:runtime-*` 只读查询 | 只读接入落地且有 E2E；写路径另行评审（不改不变量） |

> 说明：N1–N8 之间**没有硬依赖**，可以按用户点名单做；但 N2 若先做，会影响 N1 的选型，建议 N1/N2 一起评审。

## 3. 明确"不做"（避免被误认为漏项）

- 不把 Rust CORE 的实现搬进 Scheme（不变量/状态机/持久化留在 Rust）。
- 不做"任何容器/任意插件"的能力承诺（POC 只证明最小闭环）。
- 不把 WASM 与 Scheme 合并成一套插件系统（任务书 §8 明确分开）。
- 不在未经确认时删除 `archive/*` 或改动 `archive/rust-v1`。

## 4. 相关文档索引

| 文档 | 作用 |
|---|---|
| `docs/execution/MASTER-PLAN.md` | 阶段总表（Phase 0–11 状态） |
| `docs/poc/07-SCHEME-RUST-BOUNDARY.md` | Scheme/Rust 逐项归属、S1–S5、§13.4 对拍、S5 根因 |
| `docs/poc/06-FINAL-REPORT.md` | A–E 最终报告（POC 级） |
| `docs/poc/05-POC-RESULTS.md` | POC-01–18 验收矩阵与基准 |
| `docs/adr/0001..0003` | 运行时选型 / FFI 边界 / Scheme-first 插件层 |
| `docs/architecture/TRUSTYOURHARNESS-2.0-REFACTOR-PLAN.md` | 任务书原文（§8 WASM、§7 Capability、§12 目录、§14 测试等） |