# TrustYourHarness 2.0 — Scheme-first Programmable Runtime 重构总计划

> **项目：** `takomitkm/trustyourharness`
> **重构代号：** TrustYourHarness 2.0 / Scheme Runtime
> **目标架构：** Emacs-like Programmable Runtime
> **核心语言：** Scheme
> **底层语言：** Rust
> **外部扩展：** WebAssembly Component Model / WIT
> **前端：** 保留平台适配与编辑器专用实现
> **性质：** 架构级重构，不是局部语言替换
> **目标：** Scheme 成为整个系统的主要可编程语言，Rust Core 提供可靠、稳定、可复用的底层能力。

---

# 0. 给执行 Agent 的最高优先级指令

你不是来给现有 Rust 项目增加一个 Scheme 插件接口的。

你的任务是重新设计和重构整个 TrustYourHarness，使它成为一个类似 Emacs 的、由 Scheme 驱动的可编程运行环境。

必须遵循以下原则：

1. Scheme 是系统的主要行为定义语言。
2. Rust Core 是系统的可靠性与基础能力边界。
3. Rust Core 提供的能力必须可以被 Scheme 组合和调用。
4. 用户不能通过普通 Scheme 扩展绕过 Rust Core 的安全性和正确性约束。
5. 不能为了语言统一而把所有底层实现都翻译成 Scheme。
6. 不允许丢失原 TypeScript 和现有 Rust 实现已经验证的行为。
7. 不允许在迁移期间直接删除旧实现。
8. 不允许用接口存在、编译成功或 Mock 测试代替真实功能验证。
9. 不允许自行缩小本计划的目标范围。
10. 不允许只实现一个 Scheme REPL 就宣布完成。

**最终目标不是 Rust 项目嵌入 Scheme，而是 Scheme-first、Rust-backed 的可编程运行时。**

执行过程中，如果发现本计划与实际代码冲突：

- 先检查代码和历史实现。
- 记录冲突。
- 提出有证据的架构修订。
- 不得擅自改变核心不变量。
- 不得因为实现困难而删除要求。

所有重大架构决定必须写入 ADR（Architecture Decision Record）。

# 1. 项目背景与历史实现

本项目经历过两个主要实现阶段：

## 1.1 TypeScript 阶段

旧版使用 TypeScript 实现聊天输入框、状态管理、编辑器交互和提交逻辑。

它是重要的行为参考和历史基线。

必须保留：

- 原始 TypeScript 源码。
- 原始测试。
- 历史行为契约。
- 原始提交历史。
- 已验证的边界条件。
- 具有参考价值的浏览器测试。

不得因为 Rust 已经重写就认为 TypeScript 版本没有价值。

## 1.2 Rust 阶段

当前 Rust 实现是可靠性和领域模型的重要基线。

现有主要组件包括：

- `composer-core`
- `composer-runtime`
- `composer-host`
- `composer-bridge-protocol`
- `composer-bridge-wasm`
- `composer-plugin-api`
- `composer-composition`
- `composer-snapshot`
- `composer-session-store`
- `composer-keynav`
- `composer-completion`
- `composer-intake`
- `composer-reorder`

当前还有：

- Dioxus Web 宿主。
- Taino 编辑器主线。
- Lexical fallback。
- React WASM 参考宿主。
- IndexedDB 持久化。
- Agent Run 操作记录。

必须对这些模块进行完整盘点，不能仅凭目录名称判断其实现状态。

## 1.3 Scheme 阶段

新版本以 Scheme 作为系统的主要可编程语言。

Scheme 负责：

- 用户自定义行为。
- 命令定义。
- 工作流定义。
- 事件处理。
- Hook 和 Advice。
- 插件组合。
- 功能模式。
- 规则系统。
- 策略配置。
- 动态行为替换。
- 系统反射。
- 自动化任务。
- 算法实验和优化。

Rust 保留底层可靠性实现。

# 2. Git 分支与历史保护

这是本次重构的第一项工作。

禁止直接在现有 `main` 上进行 Scheme 重构。

## 2.1 当前分支盘点

已知远端分支：

| 分支                            | 已知用途             | 处理           |
| ----------------------------- | ---------------- | ------------ |
| `main`                        | 当前 Rust 实现       | 保留           |
| `feat/reliable-chat-composer` | 包含 TypeScript 实现 | 核实后保留为 TS 历史 |
| `feat/textbox-interactions`   | 历史交互开发           | 保留           |
| `phase-b`                     | 历史阶段实现           | 保留           |

开始前必须重新获取远端所有分支及 SHA，不得仅依赖本计划中的历史记录。

检查每个分支的：

- HEAD SHA。
- 文件树。
- 独有提交。
- 与其他分支的 merge-base。
- 独有源码。
- 独有测试。
- 是否包含未合并的重要工作。

## 2.2 目标分支结构

目标结构：

```text
main
│
├── archive/typescript
│   └── TypeScript 原始实现
│
├── archive/rust-v1
│   └── 当前 Rust 实现
│
├── archive/legacy-textbox-interactions
│   └── 历史交互实现（如有独立价值）
│
├── archive/phase-b
│   └── 历史阶段参考
│
└── rewrite/scheme
    └── Scheme-first 全新架构
```

分支操作要求：

### 第一步：保护现有历史

- 确认 TypeScript 版本的准确 commit。
- 创建 `archive/typescript`，指向 TypeScript 实现的准确历史 commit。
- 创建 `archive/rust-v1`，指向当前 Rust `main` 的准确 commit。
- 保留原有历史分支，不删除、不强制覆盖。
- 如果现有分支包含尚未保存的独有提交，单独记录其保护位置。

注意：`archive/typescript` 不是通过从当前 Rust main 重新复制旧 TypeScript 文件得到的，而必须指向真正的 TypeScript 历史提交。

### 第二步：创建新重构分支

从当前 Rust `main` 创建：

```bash
git switch main
git fetch origin --prune
git switch -c rewrite/scheme
git push -u origin rewrite/scheme
```

实际操作前确认工作区干净、远端 SHA 与本地一致。

所有 Scheme 重构工作只允许在 `rewrite/scheme` 上进行。

### 第三步：新主线迁移

重构完成后：

1. 对 `rewrite/scheme` 进行完整验证。
2. 生成迁移验收报告。
3. 检查 TypeScript 和 Rust 历史分支是否完整。
4. 创建最终发布候选版本。
5. 将 `rewrite/scheme` 提升为新的默认 `main`。
6. 将原 Rust main 保留为 `archive/rust-v1`。
7. 保留 TypeScript 历史分支。

如果 GitHub 默认分支变更需要管理权限，由 Agent 输出明确操作步骤，不得假装已经完成。

最终效果：

- `main`：Scheme-first 新版本。
- `archive/typescript`：旧 TypeScript 版本。
- `archive/rust-v1`：旧 Rust 版本。

## 2.3 历史可追溯要求

不要求把三个时代的源码强行塞进同一条提交历史。

但必须确保：

- 旧提交仍可访问。
- 旧版本仍可检出。
- 历史测试仍能运行或有明确的运行环境说明。
- 旧版本行为可以用于新版本对拍。
- 新版本可以追溯某个行为来自哪个历史实现。

# 3. 总体架构

采用以下架构：

```text
┌───────────────────────────────────────────────┐
│                 User Environment              │
│                                               │
│  Scheme Scripts / Configuration / Commands    │
│  Modes / Hooks / Advice / Workflows / DSL     │
├───────────────────────────────────────────────┤
│               Scheme Runtime                  │
│                                               │
│  Evaluator / Macro / Environment / Reflection │
│  Function Registry / Module / Dynamic Loading │
├───────────────────────────────────────────────┤
│             Runtime Object System             │
│                                               │
│  Object Model / Event System / Command Bus    │
│  Hook Dispatcher / Introspection / Tracing   │
├───────────────────────────────────────────────┤
│                Rust Core                      │
│                                               │
│  Editor Core / Markdown / Composer State      │
│  Persistence / Outbox / Queue / Dispatch      │
│  Session / Snapshot / Validation / Recovery   │
├───────────────────────────────────────────────┤
│              Host Capability Layer            │
│                                               │
│  Web / Desktop / WASM / Storage / Network      │
│  DOM / Browser / Filesystem / Platform APIs    │
└───────────────────────────────────────────────┘
```

原则：

- Scheme 是主要行为语言。
- Rust 是可靠性核心。
- 平台适配层不承担领域逻辑。
- WASM 是隔离扩展和跨语言组件机制。
- 前端只负责展示、输入事件和平台特有能力。

# 4. Rust Core：不可随意修改的基础能力

本项目最重要的架构边界。

不是所有功能都应该交给用户通过 Scheme 重写。

凡是涉及数据正确性、持久化、事务、状态一致性、编辑器基础行为和可靠消息交付的功能，默认属于 Rust Core。

这些功能应当提供稳定的公开 API，让 Scheme 可以调用，但不允许普通用户脚本直接绕过底层实现。

## 4.1 Editor Core

必须保留 Rust 实现的编辑器基础能力。

包括：

- 编辑器状态模型。
- 文档结构。
- 文本与结构化内容转换。
- Selection 和编辑状态的领域表示。
- 编辑器命令的基础语义。
- 文档 Snapshot。
- 编辑操作的验证。
- 编辑状态恢复。
- 文档与附件身份管理。

平台 DOM、浏览器 Selection、IME 原生事件等平台相关操作仍由专用前端适配器处理。

不要把浏览器 DOM 操作强行塞进 Rust。

## 4.2 Streaming Markdown Renderer

流式 Markdown 渲染属于 Rust Core。

必须保留：

- Markdown 解析。
- 增量解析。
- 流式内容处理。
- 未闭合 Markdown 结构处理。
- 代码块处理。
- 列表和引用处理。
- 格式节点生成。
- 增量更新。
- 错误恢复。
- 安全输出。

需要区分：

1. Markdown Parser。
2. Incremental Markdown State。
3. Render Tree / AST。
4. Renderer。
5. Frontend Rendering Adapter。

Rust Core 负责解析、增量状态和标准化渲染结果。

前端负责将结果转换成实际 DOM 或平台 UI。

**禁止让 Scheme 重新实现一套 Markdown Parser 来代替 Rust Core。**

## 4.3 Markdown 能力必须可调用

虽然 Markdown Renderer 固化在 Rust Core，但不能变成只能由 Composer 内部使用的私有功能。

必须将其设计为可复用的基础能力。

例如 Scheme 可以：

```scheme
(render-markdown message)

(render-markdown
  "**Hello**")

(render-markdown
  (message-content message))

(stream-markdown
  stream-state
  incoming-chunk)
```

以上为目标 API 示例，具体接口由架构设计确定。

必须允许：

- 渲染用户发送的消息。
- 渲染 Agent 输出。
- 渲染插件生成的内容。
- 渲染工具输出。
- 渲染普通文本。
- 渲染流式文本。
- 在不同 UI 容器中复用同一渲染器。

渲染结果必须有稳定的数据结构，不允许返回依赖某个特定 Dioxus 组件的对象。

## 4.4 Composer State Core

发送框的状态保存必须属于 Rust Core。

必须保留：

- Draft 状态。
- Draft 身份。
- Snapshot。
- 提交状态。
- 附件身份。
- 持久化 revision。
- 持久化确认。
- 恢复机制。
- 错误状态。
- 未保存内容保护。

Scheme 可以查询和调用状态操作，但不能直接修改底层持久化记录。

## 4.5 Queue / Outbox / Dispatch Core

队列和消息派发必须属于 Rust Core。

包括：

- Outbox。
- Queue。
- Steer。
- FIFO 顺序。
- Attempt 身份。
- Ack 身份。
- Timeout。
- Unknown 状态。
- Uncertain 状态。
- 恢复机制。
- 防重复派发。
- 持久化确认后派发。
- 迟到回执处理。

必须保留现有可靠性约束：

- 未确认的持久化不能触发派发。
- `unknown` 不允许自动重发。
- 迟到回执不能错误释放其他操作。
- 重复 ACK 必须幂等。
- UI 不得伪造真实传输结果。
- 存储确认和接收方接纳不能混为一谈。

Scheme 只能调用受约束的高层 API。

不能提供允许用户直接改写 Outbox 内部状态的普通扩展接口。

## 4.6 Session / Storage / Recovery Core

必须保留：

- Session 状态。
- Snapshot。
- 持久化格式。
- 版本迁移。
- CAS。
- Revision。
- 原子写入。
- 崩溃恢复。
- 数据损坏检测。
- 兼容性验证。

持久化格式与 Scheme 脚本格式必须分离。

不能把 Scheme 对象直接序列化为唯一持久化事实。

必须保持跨版本数据迁移能力。

## 4.7 Rust Core 的扩展原则

Rust Core 可以增加稳定的能力 API，但不能允许 Scheme 绕过底层不变量。

例如：

```text
Scheme
  │
  ▼
Core Capability API
  │
  ▼
Rust Validation
  │
  ▼
Core State Machine
  │
  ▼
Persistence / Dispatch
```

所有涉及可靠性和数据一致性的操作都必须经过 Rust 验证。

# 5. Scheme Runtime：系统主要可编程环境

Scheme 不是附属脚本语言，而是新版本的核心行为定义语言。

## 5.1 基本语言能力

至少需要：

- Scheme Evaluator。
- Lexical Environment。
- Dynamic Environment（如有需要）。
- First-class Functions。
- Closures。
- Macros。
- Modules。
- Dynamic Evaluation。
- Error Handling。
- Continuation 支持（根据选定实现）。
- Runtime Introspection。
- Dynamic Definition。
- Module Reload。

必须优先使用成熟 Scheme 实现，不要在本次重构中顺便从零设计一门 Lisp 方言。

## 5.2 Scheme 实现选型

需要专门进行技术调研和 ADR。

至少比较：

- Guile。
- Chez Scheme。
- Racket。
- 其他真正符合目标的 Scheme 实现。

评估维度：

| 维度             | 要求                    |
| -------------- | --------------------- |
| Rust Embedding | 必须能与 Rust 系统集成        |
| Dynamic Eval   | 必须支持运行时求值             |
| Macro          | 必须有成熟宏系统              |
| Reflection     | 必须支持或能够构建反射层          |
| Hot Reload     | 必须有可行方案               |
| Runtime Size   | 需要考虑分发体积              |
| WASM           | 需要评估浏览器和 WASM 路线      |
| AOT            | 需要评估预编译               |
| FFI            | 必须能连接 Rust Core       |
| Cross-platform | 必须覆盖项目目标平台            |
| Licensing      | 必须与 GPL-3.0 项目及依赖策略兼容 |

特别注意：

不要因为某个 Scheme 实现能编译到 WASM，就认定它适合所有宿主。

需要区分：

- Scheme Interpreter。
- Scheme AOT。
- Scheme → C → WASM。
- Scheme → WASM。
- WASM 插件宿主。
- 浏览器环境下的运行时限制。

最终选择必须通过 ADR 解释，而不是凭语言喜好决定。

## 5.3 Scheme 是行为定义的主要来源

以下内容原则上必须迁移为 Scheme 定义：

- Commands。
- Hooks。
- Advice。
- Modes。
- Workflows。
- 用户策略。
- 插件组合规则。
- 事件响应逻辑。
- 用户配置。
- 行为级 DSL。
- Agent 工作流编排。

不要继续把这些内容主要写在 Rust 里，再额外提供 Scheme 包装函数。

Rust 只负责提供底层能力和可靠性边界。

# 6. Emacs-like Runtime Object System

必须建立一个真正可反射的运行时对象系统。

不能只实现函数注册表。

## 6.1 Object Model

定义稳定的对象类型和身份。

至少覆盖：

- Application。
- Runtime。
- Session。
- Composer。
- Message。
- Draft。
- Attachment。
- Document。
- Command。
- Hook。
- Plugin。
- Mode。
- Workflow。
- Task。
- Tool。
- Policy。
- Event。

要求：

- 稳定对象 ID。
- 类型信息。
- 生命周期。
- 查询接口。
- 权限检查。
- 可观察状态。
- 必要的状态变更事件。

## 6.2 Command System

命令应当是系统一等对象。

需要：

- 注册。
- 查询。
- 调用。
- 参数校验。
- 帮助信息。
- 权限声明。
- 来源追踪。
- 动态替换。
- 动态卸载。
- 执行记录。

Scheme 可以定义自己的命令。

例如：

```scheme
(define-command send-message
  (lambda (message)
    ...))
```

命令应能被其他 Scheme 程序、UI 和插件统一调用。

## 6.3 Hook System

实现可组合的事件 Hook。

例如：

```scheme
(add-hook! 'before-submit
  validate-message)

(add-hook! 'after-submit
  record-submission)
```

必须支持：

- 确定性顺序。
- 插入和删除。
- 优先级。
- 错误传播。
- 执行上下文。
- 取消机制。
- 超时。
- 来源追踪。
- 生命周期管理。

Hook 需要区分：

- Observer Hook：只观察。
- Transform Hook：修改允许修改的数据。
- Guard Hook：允许或拒绝操作。
- Effect Hook：触发有权限的外部操作。

可靠性核心事件不能通过普通 Hook 被绕过。

## 6.4 Advice System

支持对现有命令和行为进行包装。

例如：

```scheme
(advice-add 'submit-message
  :around
  (lambda (original context)
    (log-operation context)
    (original context)))
```

需要支持：

- Before。
- After。
- Around。
- 替换实现。
- 多个 Advice 组合。
- 顺序管理。
- 动态卸载。
- 原始实现恢复。

## 6.5 Mode System

实现可组合的功能模式。

例如：

```scheme
(define-mode research-mode
  ...)

(define-mode coding-mode
  ...)

(enable-mode! research-mode)
```

Mode 不应只是 UI 主题，而是可以组合的功能集合。

Mode 可以贡献：

- 命令。
- Hook。
- Advice。
- 配置。
- 工具。
- 工作流。
- UI 描述。

必须有明确的冲突处理机制。

## 6.6 Introspection

用户必须能够查询运行时结构。

例如：

```scheme
(list-commands)

(list-hooks)

(list-modes)

(list-plugins)

(describe 'submit-message)

(inspect-object current-session)

(trace 'submit-message)
```

目标是让程序能够理解当前系统中：

- 有哪些对象。
- 有哪些行为。
- 函数如何关联。
- 插件提供了什么能力。
- 某个行为由谁定义。
- 当前生效的是哪个实现。
- 某个对象的状态从何而来。

# 7. Rust Core 与 Scheme 的统一 API

必须设计稳定的 Core Capability API。

禁止让 Scheme 直接依赖 Rust 内部 crate 的实现细节。

建议按能力域分组：

```text
core.editor
core.markdown
core.composer
core.message
core.queue
core.outbox
core.session
core.storage
core.snapshot
core.attachment
core.transport
core.event
core.validation
```

例如：

```scheme
(core.markdown.render content)

(core.composer.current-draft)

(core.composer.update-draft! draft)

(core.message.submit message)

(core.queue.enqueue message)

(core.session.snapshot session)
```

以上为概念 API，实际签名由架构设计决定。

要求：

1. API 有明确输入输出。
2. API 有版本策略。
3. API 有权限要求。
4. API 有错误类型。
5. API 有事务语义。
6. API 不暴露 Rust 内部对象布局。
7. API 不允许绕过 Core 不变量。
8. API 可以被不同前端和 WASM 插件复用。

# 8. WASM 插件架构

保留现有 WASM 方向，但重新明确职责。

Scheme 和 WASM 不是互相替代的两套插件系统。

## Scheme

负责：

- 系统内部行为定义。
- 用户扩展。
- 规则组合。
- 动态命令。
- Hook。
- Advice。
- Mode。
- 工作流。

## WASM

负责：

- 第三方插件隔离。
- 不可信扩展。
- 跨语言组件。
- 跨平台分发。
- 受限能力调用。

架构：

```text
Scheme Runtime
      │
      ▼
Unified Capability API
      │
      ├── Rust Core
      │
      └── WASM Host
              │
              ▼
         WASM Components
```

必须使用稳定的接口描述。

评估并使用：

- WIT。
- WebAssembly Component Model。
- Wasmtime。
- 浏览器 WASM 适配。

不要让 Scheme Runtime 直接依赖某个 WASM Runtime 的私有 API。

# 9. 前端和编辑器架构

不要求 Scheme 接管 DOM 和浏览器原生事件。

保留合理的平台边界。

## Rust Core 负责

- 编辑器领域模型。
- 文档结构。
- Markdown 解析。
- 增量渲染状态。
- 编辑命令语义。
- Snapshot。
- 状态验证。

## 前端负责

- DOM。
- 浏览器 Selection。
- 原生 IME 事件。
- Clipboard。
- 滚动。
- 焦点。
- 平台 UI。
- 实际渲染适配。

Dioxus 可以继续作为宿主 UI 技术，但不能成为领域模型的唯一表达方式。

Lexical/Taino 等编辑器的适配必须遵循统一的 Core API。

未来新增桌面或其他前端时，不应该重写 Composer 领域逻辑。

# 10. 持久化和配置分离

必须严格区分三类数据：

1. Core Domain State。
2. Persistence State。
3. Scheme Runtime State。

Scheme 程序、宏和运行时对象不能直接成为唯一持久化格式。

需要分别定义：

- 用户配置。
- Scheme 模块。
- 插件清单。
- Runtime Revision。
- Core Snapshot。
- Session 数据。
- Outbox 数据。
- Agent Run 记录。

需要支持：

- 配置版本。
- Schema 迁移。
- 运行时恢复。
- 模块加载失败恢复。
- 未知版本保护。
- 配置与核心状态独立备份。

Scheme 配置加载失败不能导致可靠消息状态被破坏。

# 11. 自我修改与可验证修改

这是相对于普通插件系统最重要的扩展目标。

允许 Scheme 修改运行时行为，但修改必须可追踪、可验证、可撤销。

## 11.1 Revision System

每次行为定义都应该具有版本身份。

需要记录：

- 定义名称。
- 原始定义。
- 新定义。
- 定义来源。
- Revision。
- 依赖。
- 修改时间。
- 验证结果。

## 11.2 Transactional Modification

目标流程：

```text
创建候选定义
      ↓
记录原始版本
      ↓
静态检查
      ↓
依赖分析
      ↓
运行测试
      ↓
验证不变量
      ↓
性能对比
      ↓
原子激活
      ↓
记录 Run
```

验证失败：

- 不激活新版本。
- 保留原实现。
- 保存失败证据。
- 记录失败原因。

## 11.3 Core 不变量保护

以下不变量不得由普通 Scheme 修改：

- 持久化确认顺序。
- Outbox 身份。
- Ack 幂等。
- 防重复派发。
- CAS。
- Revision 正确性。
- 数据恢复。
- 权限边界。
- 不可信插件隔离。

Scheme 可以提出新的实现，但不能自行宣布这些不变量已经得到保证。

# 12. 文件和目录结构目标

以下是目标结构，不要求一开始就机械地按照目录创建全部文件。

```text
trustyourharness/
│
├── README.md
├── ARCHITECTURE.md
├── ROADMAP.md
│
├── docs/
│   ├── architecture/
│   │   ├── overview.md
│   │   ├── core-boundary.md
│   │   ├── scheme-runtime.md
│   │   ├── object-model.md
│   │   ├── capability-api.md
│   │   ├── plugin-system.md
│   │   ├── persistence.md
│   │   └── self-modification.md
│   │
│   ├── adr/
│   │
│   ├── migration/
│   │   ├── typescript-to-rust.md
│   │   ├── rust-to-scheme.md
│   │   └── compatibility.md
│   │
│   └── verification/
│
├── core/
│   ├── editor/
│   ├── markdown/
│   ├── composer/
│   ├── message/
│   ├── queue/
│   ├── outbox/
│   ├── session/
│   ├── storage/
│   ├── snapshot/
│   └── validation/
│
├── runtime/
│   ├── scheme/
│   │   ├── evaluator/
│   │   ├── environment/
│   │   ├── modules/
│   │   ├── macros/
│   │   ├── reflection/
│   │   └── bindings/
│   │
│   ├── object-system/
│   ├── command-system/
│   ├── event-system/
│   ├── hook-system/
│   ├── advice-system/
│   └── mode-system/
│
├── api/
│   ├── core-capabilities/
│   ├── scheme-abi/
│   └── wit/
│
├── plugins/
│   ├── builtin/
│   └── wasm/
│
├── user/
│   ├── init.scm
│   ├── commands/
│   ├── modes/
│   ├── workflows/
│   └── packages/
│
├── hosts/
│   ├── web/
│   ├── desktop/
│   └── browser-wasm/
│
├── compatibility/
│   ├── typescript/
│   └── rust-v1/
│
└── tests/
    ├── core/
    ├── scheme/
    ├── integration/
    ├── compatibility/
    ├── browser/
    └── fault-injection/
```

具体 crate/workspace 划分以实际依赖关系为准。

不得为了追求目录整齐产生不必要的 crate 和抽象层。

# 13. 迁移策略

采用行为保真迁移，而不是直接删除旧代码后重写。

## 13.1 建立历史行为基线

从 TypeScript 和 Rust 两个历史版本提取：

- 行为契约。
- 状态转换。
- 边界条件。
- 测试用例。
- 故障场景。
- 性能基线。

建立统一的行为对照表。

## 13.2 明确哪些迁移到 Rust Core

至少覆盖：

| 能力                  | 目标实现 |
| ------------------- | ---- |
| Markdown Parser     | Rust |
| Streaming Markdown  | Rust |
| Render Tree         | Rust |
| Composer State      | Rust |
| Draft Persistence   | Rust |
| Queue               | Rust |
| Outbox              | Rust |
| Dispatch            | Rust |
| Ack Validation      | Rust |
| Session             | Rust |
| Snapshot            | Rust |
| Recovery            | Rust |
| Editor Domain Model | Rust |

已有正确的 Rust 实现优先保留和重构，不要重新发明。

## 13.3 明确哪些迁移到 Scheme

| 能力         | 目标实现   |
| ---------- | ------ |
| 用户命令       | Scheme |
| Hook       | Scheme |
| Advice     | Scheme |
| Mode       | Scheme |
| 用户工作流      | Scheme |
| 插件组合规则     | Scheme |
| 用户策略       | Scheme |
| 动态行为定义     | Scheme |
| DSL        | Scheme |
| Runtime 配置 | Scheme |
| 自动化编排      | Scheme |

## 13.4 建立跨语言对拍

至少验证：

- 相同输入产生相同领域结果。
- 相同事件序列产生相同状态。
- 相同持久化记录可以恢复。
- 相同故障注入产生相同可靠性结果。
- Scheme 调用 Rust API 不改变核心语义。

不得把简单序列化成功当成行为等价。

# 14. 测试和质量要求

本次重构必须保持现有可靠性纪律。

## 14.1 测试层级

### Unit Tests

- Rust Core。
- Scheme Runtime。
- Object System。
- Hook。
- Advice。
- Command。
- Macro。
- Reflection。

### Integration Tests

- Scheme 调用 Rust。
- Rust 事件进入 Scheme。
- Scheme 调用 Markdown Renderer。
- Scheme 调用 Composer API。
- Scheme 调用 Storage API。
- WASM 插件注册和调用。

### Browser E2E

- 输入。
- 中文 IME。
- 编辑器。
- Markdown。
- 流式渲染。
- 附件。
- 提交。
- 持久化。
- 恢复。
- Queue。
- 网络故障。

### Fault Injection

- 持久化失败。
- CAS 冲突。
- Ack 丢失。
- 重复 Ack。
- 迟到 Ack。
- 进程中断。
- Scheme 模块加载失败。
- 插件崩溃。
- Hook 异常。
- 动态修改失败。

## 14.2 测试纪律

必须遵循：

```text
最小失败测试
      ↓
旧实现验证 Red
      ↓
新实现修复
      ↓
新实现 Green
      ↓
回归测试
      ↓
必要的故障注入
      ↓
记录原始日志
```

禁止：

- 删除失败测试来获得绿色 CI。
- 修改断言以迁就错误实现。
- 只运行新增测试而跳过原有测试。
- 用 Mock 代替关键持久化和派发路径。
- 用编译成功代替功能验证。

# 15. 性能要求

不能因为增加 Scheme Runtime 就让底层可靠性和编辑器体验出现明显退化。

需要建立：

- Scheme 调用 Rust 的开销基线。
- Hook 分派开销。
- Command 调用开销。
- Markdown 增量解析开销。
- 流式渲染延迟。
- Draft 保存延迟。
- Queue 操作延迟。
- WASM 插件调用开销。
- Runtime 启动时间。
- 内存占用。

性能比较必须有原始数据。

对高频路径：

- 不要每个字符都经过不必要的 Scheme 求值。
- 不要重复解析整个 Markdown 文档。
- 不要在每次渲染时重新创建完整 Runtime。
- 不要为普通 Core 调用引入多余序列化。
- 不要因为抽象统一而破坏原有增量处理。

# 16. 安全与权限

Scheme 是高度动态的语言，不能把动态求值当成安全边界。

必须实现：

- Capability-based Security。
- 模块权限。
- 文件访问权限。
- 网络访问权限。
- 存储访问权限。
- 插件权限。
- 资源预算。
- 执行超时。
- 错误隔离。

区分：

1. Trusted User Scheme。
2. Installed Package。
3. Third-party WASM Plugin。
4. Untrusted Code。

不可信代码不得获得 Rust Core 的任意内部访问能力。

# 17. 执行阶段与交付物

这是完整重构计划，不是要求一次性把所有内容写进一个提交。

Agent 必须将工作拆成可追踪的任务，并持续执行，不能在每个阶段都要求用户重新决定下一步。

## Phase 0：历史保护和仓库准备

交付：

- 分支盘点报告。
- TypeScript 历史 commit 确认。
- Rust 历史 commit 确认。
- 历史分支保护。
- `rewrite/scheme` 创建。
- Git 历史保护验证。

验收：

- 旧版本都能检出。
- 新分支从正确的 Rust 基线创建。
- 旧分支没有被覆盖。

## Phase 1：现状分析与架构冻结

交付：

- 完整源码盘点。
- TypeScript/Rust 行为对照表。
- Rust Core 不可变边界清单。
- Scheme 职责清单。
- 目标架构图。
- Scheme 实现选型 ADR。
- Rust/Scheme API 设计。
- WASM 兼容性分析。
- 迁移依赖图。

必须明确：

哪些已有代码保留、哪些重构、哪些迁移语言、哪些废弃。

## Phase 2：Scheme Runtime 与基础 ABI

交付：

- Scheme Runtime。
- Rust Embedding。
- Scheme ↔ Rust 类型映射。
- 统一错误模型。
- Module System。
- Runtime Environment。
- Core Capability API。

验收：

Scheme 能够真实调用 Rust Core，不依赖 Mock。

## Phase 3：Core 能力统一暴露

交付：

- Markdown API。
- Editor API。
- Composer API。
- Message API。
- Queue API。
- Session API。
- Storage API。
- Snapshot API。

验收：

Scheme 可以调用现有可靠的 Rust Core 能力，而不直接访问内部实现。

## Phase 4：Emacs-like Object System

交付：

- Object Model。
- Command System。
- Event System。
- Hook System。
- Advice System。
- Mode System。
- Introspection。
- Tracing。

验收：

用户可以通过 Scheme 定义、查询、组合和替换普通系统行为。

## Phase 5：用户环境和插件系统

交付：

- `init.scm`。
- 用户模块。
- Package System。
- Plugin Registry。
- WASM Component Host。
- WIT Capability API。
- 插件加载和卸载。

验收：

不修改 Rust Core 就能通过 Scheme 扩展系统功能。

## Phase 6：原有前端和业务迁移

交付：

- 新 Scheme Runtime 接入现有宿主。
- Markdown 渲染链路接入。
- Composer 状态链路接入。
- 持久化链路接入。
- Queue 和 Dispatch 接入。
- 浏览器 E2E。
- 桌面适配。

验收：

新架构能够完整运行原有聊天输入、发送、恢复和消息处理流程。

## Phase 7：自修改和版本验证系统

交付：

- Runtime Revision。
- Dynamic Definition。
- Candidate Definition。
- Validation Pipeline。
- Atomic Activation。
- Rollback。
- Run Audit。

验收：

可以在不破坏稳定版本的情况下尝试、验证和激活新的 Scheme 行为定义。

## Phase 8：全面迁移与主线切换

交付：

- 全量回归报告。
- 性能报告。
- 安全报告。
- 兼容性报告。
- 文档。
- 新版 README。
- 新版架构图。
- 迁移说明。
- Release Candidate。
- 最终验收报告。

完成后将 `rewrite/scheme` 提升为新的默认 `main`。

旧 TypeScript 和 Rust 版本继续保留在历史分支。

# 18. 最终验收标准

只有全部满足以下条件，才能宣布重构完成。

## 语言层面

- [x] Scheme 是系统主要行为定义语言。
- [x] 支持运行时求值。
- [x] 支持宏。
- [x] 支持模块。
- [x] 支持动态定义。
- [x] 支持反射。
- [x] 支持热重载或等价的安全替换机制。

## 系统层面

- [x] 有统一对象模型。
- [x] 有统一命令系统。
- [x] 有 Hook。
- [x] 有 Advice。
- [x] 有 Mode。
- [x] 有事件系统。
- [x] 有 Introspection。
- [x] 用户可以组合和扩展行为。

## Rust Core

- [x] Markdown Parser 保留在 Rust。
- [x] Streaming Markdown 保留在 Rust。
- [x] Render API 可由 Scheme 调用。
- [x] Editor Core 保留。
- [x] Composer State 保留。
- [x] Draft Persistence 保留。
- [x] Queue 保留。
- [x] Outbox 保留。
- [x] Dispatch 保留。
- [x] Session 和 Snapshot 保留。
- [x] Recovery 保留。
- [x] 可靠性不变量未被 Scheme 绕过。

## 插件

- [x] Scheme 内部扩展可用。
- [x] WASM 插件可用。
- [x] 有统一能力接口。
- [x] 有权限控制。
- [x] 有插件生命周期管理。

## 兼容性

- [x] TypeScript 历史版本可访问。
- [x] Rust 历史版本可访问。
- [x] 核心行为有对拍证据。
- [x] 原有持久化数据有明确迁移策略。
- [x] 浏览器端真实运行。
- [x] 中文 IME 有独立验收记录。

## 工程

- [x] CI 通过。
- [x] 构建可复现。
- [x] 测试入口统一。
- [x] 性能有基线。
- [x] 文档完整。
- [x] 新版成为默认 `main`。

# 19. Agent 执行纪律

你必须将本文件视为项目级重构规范。

## 19.1 不要反复询问用户

对于可以通过仓库检查、源码分析、技术调研和测试确定的事项，自行完成。

不要每完成一个模块就询问是否继续。

不要将架构决策推回给用户。

只有涉及以下事项才需要暂停并明确报告：

- 无法撤销的 Git 历史操作。
- 无法确认的外部服务或凭据。
- 需要用户提供的外部信息。
- 存在无法自动解决的重大架构冲突。
- 需要用户承担真实数据风险的操作。

## 19.2 不要提前开始编码

先完成：

1. Git 历史保护。
2. 现状盘点。
3. 架构设计。
4. 技术选型。
5. 迁移依赖分析。
6. 测试策略。
7. 实施计划。

完成设计后，再按依赖关系实施。

不要一边随意编码一边决定系统架构。

## 19.3 任务管理

建立：

```text
docs/
  architecture/
  adr/
  migration/
  execution/
```

其中：

- `architecture/`：目标架构。
- `adr/`：技术决策。
- `migration/`：旧实现迁移和兼容。
- `execution/`：任务、进度和验证记录。

建立唯一权威的：

`docs/execution/MASTER-PLAN.md`

每个任务必须有：

- ID。
- 目标。
- 依赖。
- 输入。
- 修改范围。
- 完成标准。
- 测试命令。
- 实际测试结果。
- 证据位置。
- 当前状态。

状态必须区分：

- NOT STARTED
- IN PROGRESS
- BLOCKED
- IMPLEMENTED
- VERIFIED
- ACCEPTED

`IMPLEMENTED` 不等于 `VERIFIED`。

## 19.4 每次提交

每次提交应当：

- 有明确任务编号。
- 范围尽可能独立。
- 保留可审查的提交历史。
- 不混入无关格式化。
- 不删除历史证据。
- 不伪造测试结果。

## 19.5 阶段报告

每个阶段完成时输出：

1. 本阶段目标。
2. 实际修改。
3. 架构决定。
4. 新增和删除的文件。
5. 测试命令。
6. 原始测试结果。
7. 尚未验证的部分。
8. 已知问题。
9. 下一阶段依赖。
10. Git commit SHA。

不能只说「完成了」。

---

# 20. 立即执行的第一批任务

收到本计划后，按以下顺序执行：

**TASK-001：Git Branch Preservation**

检查所有远端分支、SHA、merge-base、独有提交和文件树。

确认 TypeScript 和 Rust 历史版本。

保护历史分支，创建 `rewrite/scheme`。

不要修改旧分支。

**TASK-002：Full Repository Audit**

完整检查：

- TypeScript 历史实现。
- 当前 Rust 实现。
- 所有 crate。
- 所有测试。
- 浏览器 E2E。
- 持久化实现。
- Markdown 实现。
- Editor 实现。
- Plugin API。
- WASM 实现。
- CI。

输出源码级证据和能力矩阵。

**TASK-003：Core Boundary Specification**

明确 Rust Core 必须保留的底层能力。

特别检查：

- Streaming Markdown。
- Markdown Renderer。
- Editor Domain Model。
- Composer State。
- Draft Persistence。
- Queue。
- Outbox。
- Dispatch。
- Session。
- Snapshot。
- Recovery。

输出每个模块的 API、输入输出、状态边界和禁止绕过的不变量。

**TASK-004：Scheme Runtime Technology Evaluation**

比较候选 Scheme 实现。

必须有真实的 Rust 集成原型、运行时能力测试、跨平台分析和依赖许可分析。

不允许仅凭 README 或 benchmark 宣布选型。

**TASK-005：Complete Target Architecture**

交付完整架构设计：

- Runtime。
- Object Model。
- Command。
- Hook。
- Advice。
- Mode。
- Reflection。
- Core Capability API。
- WASM。
- Persistence。
- Frontend。
- Self-modification。

**TASK-006：Migration Plan**

把所有现有模块映射到新架构。

每个模块必须标记：

- KEEP。
- REFACTOR。
- MOVE TO SCHEME。
- KEEP IN RUST CORE。
- REPLACE。
- DEPRECATE。

说明依据和依赖关系。

**TASK-007：Implementation Breakdown**

将全部重构任务拆成可独立执行的任务包。

给出依赖 DAG、并行任务边界、关键路径、验收条件和回归范围。

完成 TASK-001 至 TASK-007 后，不要停下来等待用户再次安排。

继续按照确认的架构和任务依赖执行完整重构。

如果发现本计划存在必须修订的地方，先提交 ADR 和修订依据，再继续。

---

# 最终产品定义

TrustYourHarness 2.0 应当成为：

**A Scheme-first, Rust-backed, Emacs-like Programmable Runtime.**

它不是一个聊天输入框，也不只是一个 Agent Framework。

它是一个可以被用户编程、检查、扩展、组合、重新定义和逐步优化的运行环境。

Rust Core 保证系统的基础正确性。

Scheme 赋予用户对系统行为的编程能力。

WASM 提供安全、隔离和跨语言扩展。

系统自身提供反射、验证、版本管理和回滚能力。

最终目标是：

**Everything is Programmable, but not Everything is Mutable.**

一切都可以通过统一接口被编程和调用，但不是所有底层不变量都允许被随意修改。
