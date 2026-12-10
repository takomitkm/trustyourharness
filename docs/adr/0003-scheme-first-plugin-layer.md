# ADR 0003 — Scheme-first 插件层（DSH 插件形态一律 Scheme 插件）

- **状态**：Accepted（迁移方向已定；实施未开始）
- **日期**：2026-12-10
- **背景**：TrustYourHarness 2.0 已用 Steel 建起 Scheme Host 与 Emacs-like 对象系统
  （见 [`../docs/poc/07-SCHEME-RUST-BOUNDARY.md`](../docs/poc/07-SCHEME-RUST-BOUNDARY.md)），
  但既有 `components/chat-composer` 的 6 个插件 crate 仍是 Rust。
  用户明确要求参考 DSH 架构：**DSH 里做成插件的东西，本仓一律做成 Scheme 插件，不做 Rust 插件。**
- **相关**：[ADR 0001 Runtime 选型](./0001-scheme-runtime-selection.md)、
  [ADR 0002 Rust–Scheme FFI 边界](./0002-rust-scheme-ffi.md)、
  `components/chat-composer/docs/architecture/e5-plugin-contract.md`（DSH 插件宿主依赖面实测）

## 决策

1. **插件层一律 Scheme**：凡"以插件包形态发布的功能"（注册 tool / command / 事件 /
   prompt 上下文 / 配置），在本仓实现为 **Scheme 插件**（manifest + `.scm`），不再新增 Rust 插件 crate。
2. **Rust 只保留两类**：
   - **Rust CORE**：领域不变量、状态机、持久化、纯算法内核、真实能力实现（Scheme 不得复制其实现）；
   - **Rust HOST**：加载器、注册表、绑定面、进程/线程模型。
3. **一条 DSH 插件拆成 A+B**：编排部分（行为、策略、命令/视图贡献）用 Scheme；
   真实能力（网络、文件系统、embedding、通知、PDF 解析）以 `core:*` 绑定由 Rust 提供。
4. **迁移方式 = 先并行落地、接线验证，再删 Rust 版**（用户 12-10 拍板："判为 A 要做插件的，
   新增 Scheme 版并行，**Rust 版删，就由 Scheme 实现了**"）：
   - 先新增 Scheme 插件与现有 Rust 插件**并存**，跑通同一能力（CI 绿）；
   - 再把 Scheme 插件接入真实运行链（Composer Runtime/Host）；
   - **最后删除对应 Rust 插件 crate**——删除顺序不可颠倒，否则产品会短暂丢失这些能力
     （slash 命令 / 文件候选 / 字数 / 附件工具 / deja 搜索）。
   - 删除动作本身需要用户对该批 crate 单独点头（与仓库"删除需确认"纪律一致）。
5. **不合并既有 crate 边界**：新能力一律新增独立 crate 或新增 `core:*` 绑定；
   `composer-plugin-api` 保留为 Scheme 插件的**宿主服务面**
   （Context / Scope / Fiber / Commands / Slots / CompletionSources / PromptContext / EventBus）。

## 判定依据（DSH 实测）

本机 `~/.dsh/profiles/desktop` 实测：已装 11 个 `dsh-*` 插件包 + `cordis.patch.yml` 引用的上游插件。
插件与宿主的分界稳定落在 6 类服务面上：

| DSH 服务面 | 本仓对应 |
|---|---|
| `ctx.tools.register(defineTool)` | **缺**（Composer 无"模型可见工具"服务面）→ 需新增 B 类服务 |
| `ctx.commands.register` | `Commands` ≈ Scheme `core:register-command` |
| `ctx.on(event)` | `EventBus` ≈ Scheme `core:register-hook`（需补通用事件订阅） |
| `ctx.systemPrompt.context` | `PromptContext`（Scheme 侧缺绑定） |
| `ctx.inject([...])` / `requires` | `FiberSpec.requires` ≈ Scheme manifest `dependencies`（缺运行期降级判定） |
| `config`（patch 注入） | `Scope.config`（Scheme 侧缺绑定） |

## 后果

- **优点**：插件行为可热改、可自修改（Host 已有 candidate/validate/activate/rollback/audit），
  跨宿主可移植性更好；Rust CORE 的不变量不被插件面稀释；
  插件层只剩一种语言后，插件生态不再有"两套写法"的心智负担。
- **风险**：Scheme 插件无法直接触碰 Rust 内部结构，只能经 `core:*` 绑定——能力面不足时会逼出
  "要么加绑定、要么放弃该能力"的取舍；Steel 1.0 前 API 可能变化；
  不可信插件仍**没有沙箱**（`InterruptHandler` 是执行中断）；
  **删除 Rust 插件 crate 会一次性减少 Rust 侧的测试与类型检查覆盖**（Scheme 版需要补上等价测试）。
- **代价**：Scheme 插件的性能与调试体验需重新验证（当前只有 POC 级别基准）。

## 复核条件

- 若 Scheme 插件无法覆盖某类 DSH 插件能力（如需要线程/子进程/复杂二进制解析），
  经实测与 ADR 追加后，允许该能力以 **Rust CORE 能力**形式提供，但**插件编排仍留在 Scheme**。
- 若引入不可信插件来源，必须先设计隔离（进程/WASM/受限 Engine），再谈插件层归属。
- 若 Steel 升级或换 runtime（Guile/Chez/Racket），本 ADR 的"Scheme 优先"结论不变，但绑定面需重做。
