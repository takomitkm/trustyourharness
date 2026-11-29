# OUT-bridge-v2-phase-b：Bridge V2 Phase B——Codec / Legacy 迁移 / V2 Mapper / Golden Fixtures

- **日期**：2026-11-30
- **基线**：origin/main `08d790f`（Phase A：d349b47 四层类型 + 08d790f 台账）
- **工作分支**：`phase-b`（cbca842 起）；**提交链**：cbca842（.gitignore 卫生前置）→ d590a8b（B1–B3）→ 9acfa98（B4）
- **纪律核对**：未用 reset --hard / clean；Phase A 之上的未提交工作先保全在 `phase-a-wip`（f1e60c3）再迁到干净基线；运行链零改动（本阶段全部为新增类型/映射/测试）

## 本轮做了什么

### B1 Domain ↔ Persistence Codec（composer-host/src/persistence.rs）

- `domain_to_persisted` / `persisted_to_domain` / `encode_scope` / `decode_scope`：走
  `PersistedEnvelopeV1` 信封（format="composer-scope" + format_version=1），序列化
  **不依赖 Domain 字段布局**（§3.5）。
- `ComposerContent ↔ PersistedComposerContentV1` 显式字段映射（L1 `id` ↔ L2 `node_id`；
  文档版本随文档走；资产/引用记录首次入库 version=1）。
- PendingReceipt **完整**回执数据保留（Accepted 的 receipt 三字段在位，不是 count）。
- 身份一致性复核：跨 scope 的 submission / 回执身份不符 → `InvalidIdentity` 明确拒绝。
- `decode_scope_auto`（迁移期读取路径）：信封成功→新格式；**格式/版本闸门失败→终局
  错误**（不静默回退 legacy）；其余解析失败→显式 legacy 迁移；两侧都失败→
  `LegacyFallback`（附两侧错误）。
- 放置裁定：session-format 零 core 依赖是硬约束 → codec 在 Host 侧（四层文档职责表）。

### B2 LegacyScopeStateV1 迁移（composer-session-format/src/legacy.rs，零 core 依赖）

- 纯 String 镜像 schema 逐字段对齐旧 `ScopeState` serde 布局（含 `schema` 闸门、
  BTreeSet→数组、tagged DeliveryResult）。
- `migrate_legacy_scope(bytes, resolver)`：**纯函数**——同输入恒同输出（幂等可重试）、
  失败无部分产物（旧数据不可能被覆盖）；产物过 `PersistedScopeV1::validate` 才返回。
- 附件/引用身份逐一保留：旧格式无元数据**不编造**（name/media_type 留空、size=0、
  availability=Missing）；`LegacyAssetResolver` 钩子供宿主 AssetStore 恢复元数据
  （Phase C 接入后由恢复链路传入）；引用保留原 ID + kind="unresolved"，禁静默删除。
- 时间戳：scope 级 created/updated 自 submissions 的 min/max **派生**（非虚构来源）。
- 任务 B2 十二类用例全覆盖（空 Scope/普通 Draft/多条 Submission/Accepted/Pending
  Receipt/活跃 Turn/历史 Turn/缺失附件/损坏 JSON/不支持 schema/重复迁移/中断恢复）
  + 3 条补充（引用未解析状态、跨 scope 拒绝、信封可编码）。

### B3 Bridge V2 Mapper（composer-host/src/mapper.rs）

六函数集中映射（规格 §4.9；放置按四层文档裁定在 Host 侧，protocol crate 保持
DTO-only，v2 静态断言不变）：

| 函数 | 说明 |
|---|---|
| `domain_to_snapshot_dto` | 只读 UI 视图；RuntimeInputs 门控投影；**无 ScopeState 直通** |
| `domain_to_content_dto` | L1 内容 → L3 DTO 显式映射 |
| `dto_to_domain_content` | ID 验证（空 ID 拒绝）+ 内容校验 → Result |
| `domain_effect_to_dto` | Persist payload 走 codec（自描述格式标记）；Deliver 内容取自台账（未知消息拒绝） |
| `dto_outcome_to_domain_event` | 回执→事件；**回执业务身份验证**（message/scope/turn）；形状不匹配 OutcomeMismatch |
| `domain_to_persisted_payload` | 格式标记 + 不透明 payload（与 EffectDtoV2::Persist 同源） |

另含 `dto_event_to_domain_event`（UI Edit/Submit：**base_draft 过期检查** + 完整内容
转换 + 空内容拒绝）与版本闸门 `validate_request_version`/`validate_ack_version`。

### B4 Golden Fixtures（Rust ↔ TS）

- `golden/*.json` **17 个**：edit/submit 事件（多段+粗体+附件+Mention+引用块）、
  snapshot、六种 Effect、L2 持久化信封、五种 ACK、persist payload 元数据三源一致。
- Rust 侧 `composer-host/tests/golden.rs`：serde 实际输出逐字节比对（
  `GOLDEN_UPDATE=1` 再生成）+ 台账样本业务不变量自检。
- TS 侧 `app-react/src/composer/protocol-v2.ts`（V2 协议 TS 镜像 + 显式运行时校验器）
  + `verify/golden-v2.test.ts`（同批 fixture 解析 + 键序无关深比对；已接线
  package.json test）。**本机无 node，TS 侧由 CI（composer.yml）验证**——见未决项。

## 迁移前后数据对照（legacy → 新持久化格式）

| 旧（ScopeState serde 直存） | 新（PersistedScopeV1 + 信封） | 身份/纪律 |
|---|---|---|
| `schema: 1` | 信封 `format="composer-scope"` + `format_version=1` | 旧 schema 值不进新模型；**原始旧数据由调用方归档**（§3.7），迁移纯函数不写盘 |
| `snapshot.text`（整段含换行） | 单 `Paragraph{n0}` + `Text{n0:t0}`（不按 \n 拆段——拆段是解释不是迁移） | `plain_text()` 投影恒等于原文（roundtrip 恒等测试在位） |
| `attachment_ids: [String]` | `PersistedAssetV1{id=原值, availability=Missing\|Available(resolver), blob_hash=None\|恢复, name/media_type=""(未恢复)}` | AssetId 逐字符保留；元数据缺失**不编造**；禁静默删除 |
| `reference_ids: [String]` | `PersistedReferenceV1{id=原值, kind="unresolved", value=null, version=1}` | 原身份+未解析状态保留 |
| `draft.generation / revision` | `generation_id / draft_revision` | 值恒等 |
| `submissions[]`（id/scope/source_generation/status/delivery/queued_for_turn/attempt/attempts/created_at_ms/reason） | `submissions[]`（message_id/scope_id/generation_id/status/delivery/queued_for_turn_id/attempt_id/…） | 逐条恒等 + FIFO 顺序保持；scope 不一致整体拒绝 |
| submission 无回执字段 | `receipt: None` | 旧格式就没存——不编造 |
| `pending_receipts[].result`（DeliveryResult） | `PersistedDeliveryResultV1`（**完整**回执：message_id/scope_id/turn_id） | 完整数据保留（规格明令非 count） |
| `active_turn: Option<TurnId>` / `finished_turns: BTreeSet` | `active_turn_id` / `finished_turn_ids: Vec`（BTreeSet 序=排序序） | 值恒等 |
| （无） | `created_at_ms/updated_at_ms`（自 submissions min/max 派生）、`extensions`、资产/引用 `version` | 派生并报告，不虚构来源 |

测试断言：新旧消息数量相等、身份逐字符相等、附件/引用关系成立、恢复结果过
`PersistedScopeV1::validate` + L1 `ComposerContent::validate` 双重校验。

## 测试证据

| 类别 | 基线（cbca842） | Phase B 后 | 证据 |
|---|---:|---:|---|
| composer-core | 33 | **36**（+3 Snapshot↔Content） | `cargo test -p composer-core` |
| composer-session-format | 13 | **28**（+15 legacy 迁移） | `cargo test -p composer-session-format` |
| composer-host（lib：persistence 10 + mapper 10） | 0 | **32** | `cargo test -p composer-host` |
| composer-host（golden 集成测试） | 0 | **2**（17 fixture 字节比对 + 样本自检） | `cargo test -p composer-host --test golden` |
| 全 workspace（cargo test --workspace --no-fail-fast） | 179 passed / 0 failed | **221 passed / 0 failed（rc=0）** | b5-test.log |
| cargo check --workspace | — | **通过（rc=0）** | 运行日志 |
| TS golden（app-react） | 0 | 9 测试（CI 验证） | verify/golden-v2.test.ts |

## 未解决问题 / 边界（如实）

1. **TS 侧 golden 测试本机未跑**：本机无 node（node/bun/deno 均不可用）；测试已接线
   `app-react` test 脚本，由 CI（composer.yml）验证。若 CI 失败按输出修。
2. **运行链未接线**（按计划）：`ScopeState` 仍以 `Snapshot` 为载体（D009 不变），
   codec/Mapper 已备好转换；Edit/Submit 完整内容链在 Phase C 接线。
3. **Submission 最终回执**：Domain 台账不存（legacy 亦不存）→ 持久化/视图 `receipt=None`
   如实；UI 若需展示最终回执，Phase C 决定是否给 Domain Submission 加 receipt 字段。
4. **blob_hash 正向编码为 None**：BlobHash 属 BlobStore 层，Phase C AssetStore 登记时补齐。
5. **scope 级时间戳**：派生策略（submissions min/max）是迁移期政策；权威来源（Clock 注入）
   待 Phase C 接线时定。

## 下一步（Phase C）

1. Editor Adapter 契约（getDocument/setDocument/…）+ taino adapter 优先、Lexical 次之。
2. AssetStore（元数据↔Blob 分离；put/get/getMetadata/remove；引用计数回收）。
3. 完整 Edit/Submit 链路（document-changed→Adapter→ComposerContent→Bridge V2 Edit；
   Submit 同步捕获）+ 恢复链路（IDB→codec→Domain→SnapshotDtoV2→Adapter）。
