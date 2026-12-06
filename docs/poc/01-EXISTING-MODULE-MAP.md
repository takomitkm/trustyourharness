# 01 · Existing Module Map（Phase 0）

- **审计基线**：`rewrite/scheme` @ `1791ea6`（详见 `00-REPOSITORY-AUDIT.md`）
- **纪律**：本表只记录现状与"可暴露候选"，**不代表已实现**；任何合并现有模块的方案一律拒绝。
- **Scheme Exposure** 列是 Phase 2–5 的候选暴露面（提案），最终以 Capability 审查为准。
- **POC Relevance**：High = POC 要用到；Medium = 有参考价值/后续接入；Low = 了解即可；
  None = POC 不碰。

## 1. Rust crates（16）

| Existing Module | Current Responsibility | Dependencies (local) | Boundary to Preserve | Scheme Exposure (proposal) | POC Relevance |
|---|---|---|---|---|---|
| `composer-core` | Domain 状态与持久 outbox 台账：`ScopeState`/`Submission`/`Snapshot`/`ComposerContent`、轮次与结算规则、ID 类型 | serde, serde_json | L1 领域模型与不变量；不得依赖持久化/UI；`Snapshot.text` 是 `content` 的派生投影 | `core:state`/`core:submission` 只读查询（受 Capability 限制）；写操作只经 Runtime | High |
| `composer-runtime` | 事件/效果引擎：`Event`→`Effect` 顺序契约、Persist 闸门、pump/FIFO、pause/resume | `composer-core` | Durable/Live 边界；写未确认不派发；状态只经本引擎变更 | `core:dispatch-message`/`core:save-draft` 等**动作**最终落到 Runtime（不是直接改 state） | High |
| `composer-host` | 宿主适配：typed event/effect dispatch over Runtime；`PersistOutcome{Immediate,Deferred}` | `composer-core`, `composer-runtime` | Host 不注入提前确认；Deferred 由宿主回灌 `Persisted` | `runtime:` 生命周期/宿主回调 | Medium |
| `composer-bridge-protocol` | Bridge V1/V2 DTO 与 private mapper；ACK 语义；协议版本闸门 | `composer-core`, `composer-runtime`, serde, serde_json | DTO 零 core 公开字段；core 类型只允许出现在 mapper 内部 | 协议层不暴露给 Scheme；`runtime:` 查询可复用 DTO | Low |
| `composer-bridge-wasm` | Bridge 的 Web WASM Host（JSON 字符串单序列化路径） | `composer-bridge-protocol`, `composer-core`, `composer-runtime`, `wasm-bindgen =0.2.130`, js-sys | JS/WASM 边界与 bindgen 版本钉死；不展开结构体 | 无（UI 宿主用） | Low |
| `composer-session-format` | L2 持久化模型：信封、V2 scope/content DTO、版本字段 | serde, serde_json（**零 core 依赖**） | 不得引用 `composer-core`（规格硬约束） | 无（持久化内部形状不暴露） | Medium（POC 不得破坏） |
| `composer-session-store` | Domain↔Persistence 显式映射、Legacy 迁移、写前验证/原子写路径 | `composer-core`, `composer-session-format` | 映射不塞进 format crate；旧字节只读；缺元数据不伪造 | 无（存储内部能力）；迁移状态可只读查询 | Medium |
| `composer-snapshot` | 有序文档与附件身份的纯校验（JSON shape、attachment nodes） | serde_json | 零 DOM、纯函数；不拥有持久化 | `core:validate-snapshot` 可考虑暴露（纯函数） | Low |
| `composer-keynav` | Enter/IME 仲裁纯函数 + 注入时钟 | 无 | 零依赖纯函数；不读真实时间 | `core:decide-enter`（纯函数，天然可绑定） | Medium |
| `composer-completion` | 候选菜单状态机：触发检测、代次、高亮、选择写回 | 无 | 零依赖；不渲染 UI | `core:completion-*` 查询/决策 | Low |
| `composer-intake` | 文件准入纯组件（选择/粘贴/拖放统一策略） | 无 | 零依赖；不读文件系统 | `core:intake-files`（策略查询） | Low |
| `composer-reorder` | 附件节点重排纯数学 | 无 | 零依赖；与段落位置解耦 | `core:reorder-*` | Low |
| `composer-composition` | Profile + Bundle + Patch 分层组合（DSH 模式 B） | `composer-plugin-api`, serde, toml | 组合层不吞并插件 API；层叠顺序稳定 ID | `composition:` 配置/生效查询 | Medium（与 Scheme 层叠可对照） |
| `composer-plugin-api` | Cordis 式插件运行时：Context/Service/inject/Fiber/Reversible Effects/Typed Events | serde_json | 一切皆服务；能力接缝（Capability Seam）；可逆注册 | **核心参考**：Command/Hook/Mode 注册可复用其 reversible 语义 | High |
| `composer-wasm` | wasmtime 插件载体：`.wasm` exports → Commands 服务 | `composer-plugin-api`, `wasmtime 29`（runtime+cranelift）, serde_json | 载体与插件 API 分离；实例随句柄释放 | 无（Scheme Runtime 不塞进此载体） | Low |
| `composer-taino-adapter` | taino 编辑器文档 ↔ Domain 结构化内容双向映射 | `composer-core`, `taino-edit-core 0.7` | 编辑器模型不是 domain 模型；显式映射；未知样式显式降级 | 无（UI 编辑器适配层） | Medium（POC 演示真实 Core 能力时可能复用） |

## 2. Plugins（6）

| Existing Module | Current Responsibility | Dependencies (local) | Boundary to Preserve | Scheme Exposure (proposal) | POC Relevance |
|---|---|---|---|---|---|
| `plugins/slash-commands` | 斜杠命令走 Commands 服务，候选走 Slash 触发源 | `composer-plugin-api` | 插件只贡献命令/候选，不自渲染 UI | `plugin:` Command 注册样例 | Medium |
| `plugins/file-completion` | 项目文件候选源（Reference 触发） | `composer-plugin-api` | 与 attachment-tools 的来源独立；菜单合并 | `plugin:` 候选源样例 | Low |
| `plugins/word-count` | 编辑器状态槽贡献者（字数/字符数） | `composer-plugin-api` | 槽位贡献不注册命令也能有用 | `plugin:` 槽位/只读视图样例 | Low |
| `plugins/attachment-tools` | 附件卡片能力：替代文本、压缩/原图、前移/后移 | `composer-plugin-api`, `composer-reorder` | 命令 + 槽位 + 候选来源，不自己渲染 | `plugin:` Command+Slot 样例 | Medium |
| `plugins/deja-search` | deja session-search tool 按 composer 契约重写 | `composer-plugin-api` | 外部工具适配插件（移植示范） | `plugin:` 外部能力适配样例 | Low |
| `plugins/wasm-demo-guest` | wasm32-unknown-unknown `no_std` guest（WIT v0 契约） | 独立（workspace 排除） | guest 与宿主编译隔离；CI 单独构建 | 无（WASM 路线另立 Phase） | Low |

## 3. Hosts / editors（3 + 2 历史）

| Existing Module | Current Responsibility | Dependencies (local) | Boundary to Preserve | Scheme Exposure (proposal) | POC Relevance |
|---|---|---|---|---|---|
| `app-web` | Dioxus Web/Desktop 宿主：taino 主线编辑器、IDB V2 持久化、AssetStore、插件装载、E2E 钩子 | 16 个本地 crate + dioxus 0.7 + taino 0.7 + wasm-bindgen 0.2.130 | 独立 workspace；UI 与 Core 同进程但只经 Host/Runtime；不得把业务不变量挪进 UI | UI 事件桥；不直接暴露给 Scheme 内部状态 | High（POC 的真实 Core 能力来源） |
| `app-react` | React 19 参考宿主 + TS adapter + WASM Engine（对照实现） | bridge wasm bindgen 产物；React/Lexical/Playwright | 保持"对照实现"定位，不扩张为第二产品线 | 无（参考线） | Low |
| `lexical-island` | Lexical 0.36.2 vanilla fallback 编辑器（controller/keynav） | lexical 0.36.2 | 只做 fallback；不接管 taino 主线 | 无 | Low |
| `spike-taino` | E0 spike（taino 作为 composer 编辑器） | `composer-keynav`（**陈旧路径，当前不可构建**） | 历史 spike，不并入运行链 | 无 | None |
| `archive/rust` | 历史 Rust 核心实现 | 独立 Cargo（workspace 外） | 只作历史锚点/语义参考；不复活为运行链 | 无 | None |
| `archive/ts` | 历史 TypeScript 实现（core/completion/intake/reorder/keynav/snapshots） | 无（参考源码） | 语义对拍来源；不得改动/回归为生产路径 | 无 | Low（语义参考） |

## 4. 工程/文档支撑（非运行时模块）

| Existing Module | Current Responsibility | Boundary to Preserve | POC Relevance |
|---|---|---|---|
| `verify.sh` + `.github/workflows/composer.yml` | 本地/CI 同一验证入口；阶段化非零退出；7 套 E2E | "单一入口"纪律；不引入遗留产物假绿 | High |
| `.github/workflows/composer-react.yml` | React 参考线 CI（typecheck/build/demo2） | 与 composer.yml 独立 | Medium |
| `.github/workflows/verify-isolated.yml` | 隔离目录钻取（无旧产物） | 一次性/手动 | Low |
| `docs/architecture/*` | 四层模型、Bridge 规格、边界审计、Run 回滚设计等 | 文档不改写历史；新增 POC 文档独立 | High |
| `docs/goal-log/*` | D 决策 / OUT 验收记录 | 只读引用，不改写 | Medium |
| `agent-runs/*` | Run 台账（prompt/result/metadata） | 每个重大操作一 Run；不伪造完成态 | Medium |

## 5. 边界保留检查清单（POC 期间逐项自查）

- [ ] 没有合并任何两个现有 crate。
- [ ] 没有把新 Runtime 塞进 `composer-core` / `composer-plugin-api` 等既有 crate 内部。
- [ ] `composer-session-format` 仍然零 `composer-core` 依赖。
- [ ] `composer-bridge-protocol` 的 DTO 仍不公开 core 类型（mapper 例外）。
- [ ] 纯组件（keynav/completion/intake/reorder/snapshot）仍保持零依赖。
- [ ] app-web 仍独立 workspace；app-react 仍是对照线。
- [ ] 新 Plugin / 新 Crate 只做"新增 + 细分"，不做职责吞并。
- [ ] 测试入口仍从 `verify.sh` 出发，CI 与本地同源。