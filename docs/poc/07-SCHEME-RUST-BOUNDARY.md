# 07 · Scheme ↔ Rust 边界表（现状 vs 计划）

- **日期**：2026-12-10
- **分支**：`main`（基线 `e55cad6`；本文件为文档，不改任何既有模块）
- **补的是什么**：POC-01–18 已完成，但"谁在 Scheme、谁在 Rust"此前只有原则
  （[ADR 0002](../adr/0002-rust-scheme-ffi.md)）和三行概括（[06 §A](./06-FINAL-REPORT.md)），
  **缺一张逐项到文件/函数的对照表**。本文件补上这张表，并落一条用户拍板的架构方针。
- **配套决策**：[ADR 0003 — Scheme-first 插件层](../adr/0003-scheme-first-plugin-layer.md)

## 0. 诚实面（先说清现状，避免误判）

| 事实 | 证据 |
|---|---|
| **S5 已把插件层切到 Scheme**：5 个 A 类 Rust 插件 crate 已从 main 删除 | `ls components/chat-composer/plugins` → 只剩 `wasm-demo-guest` |
| app-web 通过 `scheme-host` + `scheme-composer-adapter` 装载 8 个 Scheme 插件中的 5 个（其余 3 个是 POC demo 插件） | `components/chat-composer/app-web/Cargo.toml` |
| Scheme 插件 **8 个 / 213 行** | `wc -l poc/eval/plugins/*/main.scm` |
| POC 侧 Rust：host（1739 行）+ 6 个能力 crate + adapter（261 行）+ demo + runtime-eval | `find poc/eval -name '*.rs' -not -path '*/target/*' \| xargs wc -l` |
| Scheme 能触达的 Rust 面 = **40 个 `core:*` 绑定**（S1 加 9、S2 加 7、S3 加 7、S5 收尾加 5） | `rg -o 'register_fn\(\s*"core:[a-z?-]+"' -U poc/eval/host/src/lib.rs \| rg -o 'core:[a-z?-]+' \| wc -l` → **40** |

> 更正此前口头说法：POC 初始绑定是 12 个（不是 14）；S1–S5 后已达 40 个，逐个见 §2.2。
> Rust 原实现保留在 `archive/rust-v1`（`1791ea6`）与 tag `backup/rust-plugins-before-s5`。

## 1. 判定规则（三类归属）

| 类别 | 判据 | 落地形态 |
|---|---|---|
| **A · Scheme** | 行为、编排、策略、命令与视图贡献、插件实现 | `.scm` 插件（manifest + 源码） |
| **B · Rust CORE** | 领域不变量、状态机、持久化、纯算法内核、真实能力实现；**Scheme 不得复制其实现** | 既有 crate，或新增独立 crate（只细分不合并） |
| **C · Rust HOST** | 加载器、注册表、绑定面、进程/线程模型、Scheme 运行时宿主 | host / plugin-api crate |

判定优先级：**B > A**（能不新增 Rust 就不新增）；只有 A 无法安全表达时才升 B，且必须写明理由并记 ADR。

## 2. 现状逐项归属（POC 已落地的代码）

### 2.1 文件级

| 文件 | 类别 | 关键符号 |
|---|---|---|
| `poc/eval/host/src/lib.rs` | **C** | `SchemeHost::{new, eval, call, call_string, eval_with_timeout, register_fn}`；`install_core_bindings`；`load_plugin / disable_plugin / enable_plugin / unload_plugin / plugin_state`；`run_command / run_hook / call_advised / remove_advice / enable_mode / disable_mode`；`define_tracked_function / propose_change / activate_change / rollback_change`；`reflection_json / list_functions / list_plugins / audit_json` |
| `poc/eval/host/src/registry.rs` | **C** | `Registry`；`PluginState`（Discovered→Validated→Loaded→Initialized→Active→Deactivating→Disabled→Unloaded）；`FunctionMeta / CommandMeta / HookHandler / AdviceEntry / ModeMeta / PluginMeta / AuditEntry / Candidate` |
| `poc/eval/markdown-core/src/lib.rs` | **B** | `render_markdown`（真实渲染，非 mock；仓库原本无 renderer，故新增独立 crate） |
| `poc/eval/plugins/message-formatting/main.scm` | **A** | `plugin:format-message`、`plugin:format-hook`；`core:register-function/command/hook` |
| `poc/eval/plugins/message-processing/main.scm` | **A** | `plugin:process-message`、`plugin:advice-format`、`plugin:mode-on/off`；`core:register-advice`、`core:define-mode` |
| `poc/eval/plugins/*/manifest.toml` | **A**（元数据） | `id / version / entry / dependencies / capabilities / provides` |
| `poc/eval/poc-demo/src/*` | 测试 | 17 项断言 + benchmark |
| `poc/eval/runtime-eval/**` | 评估 | Steel / Guile 真实 embedding 探针（非产品代码） |
| `components/chat-composer/**`（16 crate + 6 plugin + 3 host） | **B/C** | 本轮 **0 变更**，仍是纯 Rust；目标归属见 §5 |

### 2.2 Scheme ↔ Rust 的唯一通道：12 个 `core:*` 绑定

| 绑定 | 方向 | 落到 Rust 的什么 |
|---|---|---|
| `core:render-markdown` | Scheme→Rust | `poc_markdown_core::render_markdown`（B 类真实能力） |
| `core:format-bytes` | Scheme→Rust | **既有生产 crate** `composer_intake::format_bytes` |
| `core:register-function` | Scheme→Rust | `Registry.functions` |
| `core:register-command` | Scheme→Rust | `Registry.commands`（owner/描述/**函数名字符串**，调用时按名在同 Engine 解析） |
| `core:register-hook` | Scheme→Rust | `Registry.hooks` |
| `core:register-advice` | Scheme→Rust | `Registry.advices` |
| `core:define-mode` | Scheme→Rust | `Registry.modes` |
| `core:list-functions` | Scheme←Rust | 反射查询 |
| `core:list-commands` | Scheme←Rust | 反射查询 |
| `core:list-hooks` | Scheme←Rust | 反射查询 |
| `core:list-modes` | Scheme←Rust | 反射查询 |
| `core:list-plugins` | Scheme←Rust | 反射查询 |

**不变式**：注册表元数据归 Rust（`Arc<Mutex<Registry>>`），Scheme 只能**声明**不能改结构；
能力白名单 `ALLOWED_CAPABILITIES` 只有 `core:render-markdown`（未授权 capability 直接拒绝加载）。

## 3. 用户拍板的方针（12-10）

> **参考 DSH 架构：DSH 做成插件的东西，本仓一律做成 Scheme 插件，不做 Rust 插件。**

- **适用范围**：DSH 里以**插件包**形态发布的功能（注册 tool / command / 事件 / prompt 上下文 / 配置）。
- **不适用**：DSH 宿主核心（cordis 运行时、`client-ui-*`、`api-gateway`、模型路由、工具载体）
  —— 这些在本仓对应 **C 类 Rust HOST**，不进 Scheme。
- **迁移方式**：**新增 Scheme 插件并行存在**，现有 Rust 插件**不删不改**；
  是否退休 Rust 版本由用户单独拍板（遵"只细分不合并"与"删除需确认"）。
- **落地形态**：完整定义见 [ADR 0003](../adr/0003-scheme-first-plugin-layer.md)。

## 4. DSH 插件清单与逐个判定（实测）

来源（本机 2026-12-10 实测）：

- `~/.dsh/profiles/desktop/node_modules/dsh-*` → 11 个已装插件包；
- `~/.dsh/profiles/desktop/cordis.patch.yml` → 上游插件引用；
- 每个包的 `package.json` 的 `dsh` 字段 + entry 源码里的注册调用计数
  （一次性取证脚本，本机未入库：`S:\apps\llm\agentwork\.tmp\dsh_plugin_manifests.py`）。

| DSH 插件（实测版本） | 它注册什么 | 判定 | 本仓计划落点 |
|---|---|---|---|
| `dsh-deja` v0.24.2 | 12 tool + 1 command + 8 事件 + 4 prompt 上下文 | **A** | Scheme 插件 `deja-search`（对应现有 `plugins/deja-search`）+ B 类能力 `core:deja-search` |
| `dsh-chat-import` v0.26.6 | 导入 25+ agent 会话；systemPrompt + inject | **A** | Scheme 插件 `session-import` + B 类能力 `core:session-io` |
| `dsh-context` v0.82.1 | 上下文洞察/仪表盘/命令；1 tool + 2 prompt | **A** | Scheme 插件 `context-inspect` |
| `dsh-knowledge` v0.5.3 | 知识库（bases/docs/chunking/embeddings） | **A**（embedding 调用属 B） | Scheme 插件 `knowledge-base` + B 类能力 `core:embedding` |
| `dsh-session-find` v1.4.1 | 会话内全文查找 | **A** | Scheme 插件 `session-find` + B 类能力 `core:session-search` |
| `dsh-notify-desktop` v0.2.5 | 28 个事件订阅 → 桌面通知 | **A**（系统调用属 B） | Scheme 插件 `notify-desktop` + B 类能力 `core:notify` |
| `dsh-pdf-mineru` v0.2.3 | 4 tool + 34 事件 | **A** | Scheme 插件 `pdf-read` + B 类能力 `core:http` / `core:pdf-parse` |
| `dsh-vision-router` v3.1.4 | 视觉链路路由 | **A** | Scheme 插件 `vision-router` + B 类能力 `core:vision-route` |
| `dsh-zotero` v1.0.0 | 文献检索与阅读 | **A** | Scheme 插件 `zotero` + B 类能力 `core:http` |
| `dsh-full-access-switch` v2.0.0 | 会话权限预设一键切换 | **A**（状态变更属 B） | Scheme 插件 `access-switch` + B 类能力 `core:permission-preset` |
| `dsh-ops` v0.5.5 | 原生文件/PTC 工具（子进程与工具载体） | **B/C** | **不做 Scheme**：对应宿主工具服务，留 Rust |
| `memsearch`（@zilliz）/ `dsh-context` / 上游 `@deepseek-ai/dsh-*`（`client-ui-settings`、`client-ui-chat`、`client-locale`、`experimental-inspector`、`permission-presets`、`llm-pi-ai`、`web-search-deepseek`、`tool-subagent`、`web`、`mcp-client`、`tool-pwsh`、`bosskey`） | UI 面板 / 模型路由 / 工具载体 / 调试器 | **C** | **不迁移为 Scheme**：宿主与 UI 层留 Rust |

**读法**：DSH 的"插件" ≈ 本仓的"Scheme 插件"；DSH 的"宿主核心" ≈ 本仓的"Rust CORE/HOST"。
一条 DSH 插件常常同时需要 A（编排）与 B（真实能力）——**B 部分由 Rust 提供，A 部分由 Scheme 表达**。

## 5. 本仓目标归属（现状 → 计划）

### 5.1 16 个 Rust crate

| crate | 现状 | 计划类别 | 计划落点 | 理由 |
|---|---|---|---|---|
| `composer-core` | B | **B** | 保留 | 领域不变量与 ID 类型；Scheme 不得复制 |
| `composer-runtime` | B | **B** | 保留 | 事件/效果引擎 + Persist 闸门 |
| `composer-host` | C | **C** | 保留 | 宿主适配（typed dispatch、PersistOutcome） |
| `composer-bridge-protocol` | C | **C** | 保留 | DTO 零 core 公开字段；不暴露给 Scheme |
| `composer-bridge-wasm` | C | **C** | 保留 | WASM Host 边界 |
| `composer-session-format` | B | **B** | 保留 | 零 core 依赖是硬约束 |
| `composer-session-store` | B | **B** | 保留 | 写前验证/原子写/迁移 |
| `composer-snapshot` | B | **B** | 保留 | 有序文档与附件身份校验 |
| `composer-keynav` | B | **B** | 保留 | Enter/IME 仲裁（纯函数） |
| `composer-completion` | B | **B** | 保留 | 候选状态机（代次/高亮/写回） |
| `composer-intake` | B | **B** | 保留 | 文件准入策略；`core:format-bytes` 已实证可被 Scheme 调用 |
| `composer-reorder` | B | **B** | 保留 | 附件重排纯数学 |
| `composer-composition` | C | **C** | 保留 | Profile/Bundle/Patch 装载 |
| `composer-plugin-api` | C | **C** | 保留 | **Scheme 插件的宿主服务面**：Context/Scope/Fiber/Commands/Slots/CompletionSources/PromptContext/EventBus；Scheme 经 `core:*` 绑定访问 |
| `composer-wasm` | C | **C** | 保留 | WASM 载体（另一条路线，不与 Scheme 合并） |
| `composer-taino-adapter` | C | **C** | 保留 | 编辑器 ↔ domain 映射 |

### 5.2 6 个 Rust 插件（方针的直接对象）

| 现有 Rust 插件 | 它注册什么 | 计划 | 计划 Scheme 插件 | 需要的 B 类能力（Rust 提供） | Rust 版处置 |
|---|---|---|---|---|---|
| `plugins/slash-commands` | `slash.clear` 命令 + 斜杠候选源 | **A** | `slash-commands.scm` | `core:editor-*`（清草稿/读输入） | **接线验证后删除** |
| `plugins/file-completion` | 项目文件候选源 | **A** | `file-completion.scm` | `core:fs-list` | **接线验证后删除** |
| `plugins/word-count` | `wordcount.current` 命令 + 状态栏视图 | **A** | `word-count.scm` | `core:editor-stats` | **接线验证后删除** |
| `plugins/attachment-tools` | 4 条 attachment 命令 + 4 个视图贡献 | **A** | `attachment-tools.scm` | `core:attachment-*`（alt-text/send-as-file/前后移） | **接线验证后删除** |
| `plugins/deja-search` | `deja.version` / `deja.search` 命令 | **A** | `deja-search.scm` | `core:deja-search`（调 deja CLI） | **接线验证后删除** |
| `plugins/wasm-demo-guest` | WASM guest 示例 | **C** | 不做 Scheme | 载体路线独立（ADR: WASM 单独立项） | 保留 |

**并存纪律**：Scheme 版本是**新增**，Rust 版本在**接线验证前**保留不动；
两者不得同时注册同一 id（需要 Rust 侧加"同 id 冲突"拒绝，或走显式优先级——属实施细节，实施时另记 ADR）。
**删除纪律**（用户 12-10 拍板）：A 类的 Rust 插件 crate **最终删除，由 Scheme 实现**；
删除必须在「Scheme 版已接线 + CI 绿」之后，并且删除动作需对该批 crate 单独点头。

### 5.3 3 个宿主

`app-web` / `app-react` / `lexical-island` → **C**，保留 Rust；Scheme 只经 Host/Runtime 接入。

## 6. Scheme Host 需要补的 DSH 对等服务面（实施前置）

把 DSH 的 6 类服务面翻译成 Scheme，Host 侧还缺的绑定：

| DSH 服务面（实测） | composer-plugin-api 对应 | Scheme Host 现状 | 计划新增绑定 |
|---|---|---|---|
| `ctx.tools.register(defineTool)` | **无对应**（Commands 是用户命令，不是模型可见工具） | 无 | `core:register-tool` + **B 类新服务**：模型可见工具注册面 |
| `ctx.commands.register` | `Commands` | `core:register-command`（owner/描述/函数名，按名解析） | **已基本覆盖**；若要 DSH 式 handler 体，再加 `core:bind-command` |
| `ctx.on(event)` | `EventBus.subscribe` | `core:register-hook`（固定 hook 名） | `core:on-event` + 反注册令牌 |
| `ctx.systemPrompt.context` | `PromptContext` | 无 | `core:add-prompt-context` |
| `ctx.inject([...])` / `requires` | `FiberSpec.requires` | manifest `dependencies`（装载期硬依赖） | `core:has-capability?`（**运行期降级判定**） |
| `config`（patch 注入） | `Scope.config` | manifest 字段 | `core:config` |

另外必须继承 DSH 插件的一条纪律：**缺服务降级不崩**（`typeof ctx.inject !== "function"` → 直接 return），
对应 Scheme 侧的 `core:has-capability?` + 异常隔离。

## 7. 迁移顺序与真实状态（12-10）

| 步 | 内容 | 状态 | 证据 |
|---|---|---|---|
| S1 | Host 补 DSH 对等服务面：模型可见工具/事件/prompt 上下文/能力探测/配置 | ✅ 完成 | CI run 48480248381：host 11 tests、demo 23/23；main `0e63ae5` |
| S2 | Scheme 化 3 个最轻插件：`word-count` / `slash-commands` / `file-completion` + 2 个 B 类 crate（editor-core/fs-core） | ✅ 完成 | CI run 48482748498：host 14 tests、demo 28/28；main `9a7f058` |
| S3 | Scheme 化 `attachment-tools` / `deja-search` + 2 个 B 类 crate（attachment-core/deja-core） | ✅ 完成 | CI run 48483924997：host 16 tests、demo 32/32；main `a2acc49` |
| S4 | 新增适配层 `scheme-composer-adapter`：把 Scheme 注册镜像到 `composer-plugin-api`（Commands/Slots/CompletionSources/PromptContext） | ✅ 完成（POC 层） | CI run 48489547139：adapter test 通过；main `27151b8`。适配层编译到 wasm32 通过 |
| **S5** | app-web 切换 Scheme 插件 + **删除 5 个 A 类 Rust 插件 crate** | ✅ 完成 | 见 §7.1；CI 48555241527（composer，133 E2E 全过）/ 48555253832（POC）；main `5a19e4d` |
| **S6** | §13.4 跨语言对拍：Scheme 插件输出对齐 Rust 契约（word-count / slash-commands / file-completion） | ✅ 完成 | CI 48518144823；host 19 tests、demo 32/32；main `273de20`

### 7.1 S5 完成：wasm 阻塞根因与修复（12-10）

**根因不在 Steel，在本仓 host：`now_ms()` 调用 `SystemTime::now()`。**
wasm32-unknown-unknown 的 std 没有时钟，该调用会 panic（"time not implemented on this
platform"）；panic 在 wasm 里直接 abort 实例，JS 侧只表现为后续事件全失联（E2E 超时、
抓不到 pageerror）。

定位过程（逐步骤打点，branch `diag/steel-wasm-init`）：

| 观测 | 结论 |
|---|---|
| `Engine::new begin → done`（0.44s） | Steel 初始化正常 |
| `eval begin → done`（2ms） | Scheme 求值正常 |
| `load file-completion begin` 后无 done | 卡在 `load_plugin`，不是 eval |
| 与直接 eval 的唯一差异 = 结尾 `reg.audit.push(at_ms: now_ms())` | 命中 `SystemTime::now()` |
| 改成 wasm 下 `now_ms()=0` 后，init 全步骤通过、taino E2E 过到 5b | 根因确认 |

**修复**（main `a6caf47`）：`now_ms()` 在 `cfg(target_arch="wasm32")` 下返回 0；
native 保持真实毫秒。审计时间戳不是行为判据。

修复后又抓出 3 个真实行为缺口（都已对齐 Rust 契约）：

1. **命令 payload 形状**：Composer 传 JSON 对象（`{"text": ...}`），Scheme 插件须按字段取
   （新增 `core:json-field`）；adapter 统一传 JSON。
2. **候选源顺序**：`completion_sources` 是 BTreeMap，按 key 排序会打乱插件装载顺序
   （@ 菜单第 3 项从 `meeting-2026-11-14.md` 变成 `数据.csv`）。新增注册序号 `seq`，
   adapter 按 seq 恢复顺序。
3. **/help 契约**：Rust Help 返回 `{action: show-help, commands: [id 字符串]}`；
   `core:list-commands` 是元数据对象数组，新增 `core:list-command-ids` 供 /help 使用。

**最终验收**：

- composer CI run `48555241527` ✅ — 133 项 E2E 全过（taino 基线 18 / 候选菜单 14 /
  附件 12 / island 24 / IDB 6 / 不可靠网络 12 / 插件面 9）；
- POC CI run `48555253832` ✅ — host 19 tests、adapter 1、demo 32/32；
- 5 个 Rust 插件 crate（slash-commands / file-completion / word-count / attachment-tools /
  deja-search）已从 main 删除，由 Scheme 实现；原实现保留在 `archive/rust-v1`（`1791ea6`）
  与 tag `backup/rust-plugins-before-s5`。

### 7.2 S6：跨语言对拍结果（13.4）

对拍把 Scheme 版插件输出**钉死到 Rust 插件契约**，不是序列化成功就完：

| 插件 | 对拍项 | Scheme 对齐后行为（= Rust 契约） |
|---|---|---|
| `word-count` | `wordcount.current` | `{chars, words}`（两字段，非 Scheme 版最初 4 字段）；空串 → `{chars:0,words:0}` |
| `slash-commands` | `slash.clear` | `{"action":"clear-draft"}`（交宿主执行，非直接清草稿） |
| `slash-commands` | `slash.help` | `{"action":"show-help","commands":[宿主命令表]}` |
| `slash-commands` | 候选源 | `/` 触发 → `["/help 帮助","/clear 清理上下文"]`（label 同 Rust）；空 query 恒返回两项（同 Rust `contains("")` 语义） |
| `file-completion` | 候选源 | `@` 触发；未配白名单根时降级空集（不崩），与 Rust 在真实宿主列文件的触发面一致 |

测试位置：`poc/eval/host/src/lib.rs` 的 `parity_*_matches_rust_contract`（3 个）。

## 8. 未完成事项（权威清单）

未完成项与续跑入口统一记录在 [`docs/execution/NEXT.md`](../execution/NEXT.md)（N1–N8，含每项入口文件、第一步动作、验收标准）。

## 9. 复算命令

```bash
cd S:/apps/llm/agentwork/betterharness
# 1) 插件层已切 Scheme：plugins/ 只剩 wasm-demo-guest
ls components/chat-composer/plugins
# 2) core:* 绑定数（含 S1/S2/S3/S5 新增）
rg -o 'register_fn\(\s*"core:[a-z?-]+"' -U poc/eval/host/src/lib.rs | rg -o 'core:[a-z?-]+' | wc -l   # -> 40
# 3) Scheme 代码行数（8 个插件）
wc -l poc/eval/plugins/*/main.scm
# 4) DSH 插件清单（本机实测）
"C:/Users/takomi/.dsh/dsh-runtimes/dsh-primary-runtime/dependencies/python/python.exe" -I \
  S:/apps/llm/agentwork/.tmp/dsh_plugin_manifests.py \
  "C:/Users/takomi/.dsh/profiles/desktop/node_modules"
```
