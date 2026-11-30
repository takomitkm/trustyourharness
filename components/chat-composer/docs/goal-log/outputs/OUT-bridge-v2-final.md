# OUT-bridge-v2-final：Bridge V2 Phase B–E 最终交付

- **日期**：2026-11-30
- **基线**：origin/main `08d790f`（Phase A：d349b47 四层类型 + ack 修复）
- **工作分支**：`phase-b`（cbca842 → 2e0741d，14 工作提交 + 台账）
- **真实验收 CI Run**：[46402668192](https://github.com/takomitkm/trustyourharness/actions/runs/46402668192)
  （composer.yml workflow_dispatch，全 21 steps success——**本次验证的真实 Run，非旧 Run 冒充**）

## 一、架构

### 四层模型最终关系（同一附件在四层的四种形状）

```
L4 Editor Document（编辑器无关契约；taino adapter 优先、Lexical island 次之）
   └─ EditorAdapter（显式双向转换；临时状态永不入 ComposerContent）
L1 Domain（composer-core：ComposerContent/ComposerDocument/AssetDescriptor/
   ReferenceDescriptor/ScopeState/Snapshot——D009 运行链载体）
   └─ Persistence Codec（composer-host/persistence.rs——上层 Adapter 完成；
      core 不引用持久化 Schema）
L2 Persistence（composer-session-format：PersistedEnvelopeV1/PersistedScopeV1/
   PersistedComposerContentV1——零 core 依赖；信封 format+format_version 自描述）
   └─ Protocol Mapper（composer-host/mapper.rs——集中实现，六函数）
L3 Bridge DTO（composer-bridge-protocol/src/v2/——零 core 引用，静态断言钉死）
   └─ WasmBridgeV2（composer-bridge-wasm/src/v2.rs——统一 V2 协议门面）
Host（app-web taino 线 / wasm 桥 / 未来 desktop）
```

### 每层权威类型与依赖

| 层 | crate | 权威对象 | 依赖（允许） | 关键纪律 |
|---|---|---|---|---|
| L1 | composer-core | ComposerContent/Draft/Submission/ScopeState/Snapshot/Status/DeliveryResult/Receipt | 业务类型 | Domain 不直接当持久化结构（§2.9） |
| L2 | composer-session-format | PersistedEnvelopeV1/PersistedScopeV1/PersistedAssetV1(blob_hash)/LegacyScopeStateV1 | serde（**零 core**） | Schema 独立版本；Blob 字节永不进 JSON |
| L3 | composer-bridge-protocol（v2/） | BridgeRequestDto/AckRequestDto/SnapshotDtoV2/EffectDtoV2/ComposerContentDto | serde（**零 core**，断言） | DTO 能力边界；UI 只发意图 |
| Mapper | composer-host | domain_to_snapshot_dto/domain_to_content_dto/dto_to_domain_content/domain_effect_to_dto/dto_outcome_to_domain_event/domain_to_persisted_payload | core+session-format+protocol | 集中映射、有校验即 Result、ID 验证、身份验证 |
| Editor | composer-editor-adapter（TainoEditorAdapter）+ lexical-island（Lexical adapter/AssetStore） | 编辑器文档↔ComposerContent | taino-edit-core（零依赖）/lexical | 显式双向转换；未知节点保留或明确拒绝 |
| Host | app-web / composer-bridge-wasm | 运行链接线 + V2 门面 | 以上全部 | 统一 V2 协议；persist payload 不透明 |

### Mapper 清单（§4.9 六函数 + 辅助）

`domain_to_snapshot_dto`（只读视图，无 ScopeState 直通）·
`domain_to_content_dto` · `dto_to_domain_content`（ID 验证+内容校验）·
`domain_effect_to_dto`（Persist payload 走 codec；Deliver 内容取自台账）·
`dto_outcome_to_domain_event`（回执身份验证 message/scope/turn；形状不匹配
OutcomeMismatch）· `domain_to_persisted_payload`（格式标记+不透明 payload）·
辅助：`dto_event_to_domain_event`（base_draft 过期检查+Submit 完整内容）、
`validate_request_version`/`validate_ack_version`（版本闸门）。

### Bridge V1/V2 迁移情况

- **V2 已达成**：wasm 桥 V2 内核+门面（BridgeV2Core/WasmBridgeV2——统一 V2
  协议，恢复走 codec：信封直读+legacy 显式迁移；5 测）；app-web taino 线
  persist/restore 经 codec（C6）。
- **V1 保留**（规格 §9 允许，明确记录）：BM05 冻结契约（protocol crate lib.rs）
  + app-react 参考实现 + composer_view_json（island E2E 数据面）——全部消费者
  迁移后才删（OUT-phase-d.md 逐点处置表）。

### Editor Adapter / AssetStore 实现情况

- **EditorAdapter 契约**（C1）：七方法+三版本线+过期事件四类判定+临时状态纪律。
- **taino adapter**（C2）：doc↔ComposerContent、位置 id、往返恒等、非段落块
  明确拒绝；独立 crate 原生可测（taino-edit-core 零依赖绕 wasm-bindgen 精确锁）。
- **Lexical adapter**（C3）：节点类（marks 自序列化不走 format 位）+双向转换+
  校验器；往返恒等（L4 中间形透明）。
- **AssetStore**（C4）：接口+Memory（5 测）+IndexedDB 薄壳；引用检查回收；
  taino 附件字节仍内存面（页面级——边界如实）。

## 二、数据正确性

### 旧格式迁移前后对照（legacy ScopeState serde → 信封 PersistedScopeV1）

| 维度 | 迁移前（旧） | 迁移后（新） | 验证 |
|---|---|---|---|
| 消息数量/身份 | submissions[].id | 恒等（FIFO 序保持） | 迁移测试 + idb-e2e 6a |
| 草稿文本 | snapshot.text（整段） | Paragraph/Text 单块（plain_text 投影恒等） | 迁移测试 + e2e 6b |
| 草稿代次/修订 | generation/revision | generation_id/draft_revision 恒等 | e2e 6c |
| store revision | revision | store_revision 恒等 | e2e 6c |
| 附件身份 | attachment_ids | AssetId 保留；无元数据→Missing+空（不编造）；resolver 可恢复 | 迁移 12 类用例 |
| 引用身份 | reference_ids | ReferenceId 保留+kind="unresolved"（禁静默删除） | 迁移用例 |
| 回执数据 | pending_receipts[].result | **完整**回执（message/scope/turn 三字段） | 迁移用例+codec 测试 |
| 时间戳 | （无 scope 级） | 自 submissions min/max 派生（推导非虚构） | 迁移报告 |
| 序列化形状 | core serde 直存（审计 #5/#6） | format="composer-scope"+format_version=1 信封 | idb-e2e 1c + 6d |

### Draft/Submission/Attachment/Reference 身份与 CAS

- 身份保持：编辑器往返（taino/Lexical 适配器测试）、迁移往返（idb-e2e 6a–6c）、
  golden 深比对（TS≡Rust serde）三重验证。
- CAS：persist_revision 仅 Persisted{ok:true} 前移（FM23：ok=false 用同一
  expected 重试）；Mapper/V2 内核测试覆盖。

## 三、测试证据

| 测试类别 | 原基线 | 本次结果 | 证据 |
|---|---:|---:|---|
| Rust Workspace（cargo test --workspace） | 179 passed / 0 failed | **238 passed / 0 failed** | 本地实测 + CI 46402668192「Workspace Rust tests」success |
| cargo check --workspace | — | 通过（零错误） | 本地实测 |
| wasm32 构建（app-web release+bindgen + island bundle） | — | **success** | CI 步骤日志 |
| Bridge Golden（Rust↔TS 17 fixtures） | 新增 | **9/9**（app-react TS 测试） | CI「app-react TS 测试」success |
| Persistence Migration（Rust 15 + 浏览器内 6a–6d） | 新增 | **全过**（迁移测试 + idb-e2e） | CI「E2E — taino」18/18 内含 |
| taino E2E | 18 | **18/18** | CI run 46402668192 |
| taino Menu E2E | 14 | **14/14** | 同上 |
| taino Attachment E2E | 12 | **12/12** | 同上 |
| Lexical Island E2E | 24 | **24/24** | 同上 |
| 跨层集成（island TS：C3 adapter 6 + C4 store 5 + keynav） | 新增 | **全过** | CI「Island TS 测试」success |
| V1 参考面回归（app-react IT/KD 系列） | 既有 | **全过**（不删降断言） | CI「app-react TS 测试」success |

跨层故障覆盖核对（E4）：IDB 写失败/JSON 损坏（idb 解析失败路径）✓ · CAS
冲突（persist_revision 重试语义）✓ · 旧数据迁移失败（闸门终局+两侧失败
LegacyFallback）✓ · ACK 类型不匹配（OutcomeMismatch）✓ · 重复 ACK（UnknownRef
幂等）✓ · 重复 Submit（DuplicateId）✓ · 页面刷新（idb-e2e 2a/2b）✓ · 过期
Editor Revision（is_stale_editor_event+base_draft 闸门）✓ · 旧 Draft 异步恢复
（restore 拒绝非空草稿）✓ · Deliver 不确定（Uncertain 无自动出口）✓ · Lookup
恢复（LookupResult）✓ · Submission 历史完整性（迁移+恢复+e2e）✓。Blob 丢失
（AssetStore Missing 语义）✓。

## 四、代码审计（四态分类——不把新增类型或 Mock 当完整交付）

| 交付物 | 已定义 | 已实现 | 已接入运行链 | 已过单测 | 已过真实浏览器 E2E | 已过迁移测试 |
|---|---|---|---|---|---|---|
| Persistence Codec（B1） | ✓ | ✓ | ✓（app-web persist/restore） | ✓（10） | ✓（idb-e2e 信封断言） | ✓（codec 往返） |
| Legacy 迁移（B2） | ✓ | ✓ | ✓（decode_scope_auto 恢复路径） | ✓（15） | ✓（idb-e2e 6a–6d 浏览器内） | ✓（12 类用例） |
| V2 Mapper（B3） | ✓ | ✓ | ✓（wasm V2 面） | ✓（10） | —（协议面，golden 双侧） | — |
| Golden Fixtures（B4） | ✓ | ✓ | ✓（TS≡Rust 字节约束） | ✓（Rust 2+TS 9） | — | — |
| EditorAdapter（C1） | ✓ | ✓ | ✓（taino 线 Edit/Submit） | ✓（5） | ✓（taino E2E 18 含） | — |
| taino adapter（C2） | ✓ | ✓ | ✓（C5 链路） | ✓（7） | ✓（taino E2E） | — |
| Lexical adapter（C3） | ✓ | ✓ | △（island 线未切 V2 桥——adapter 就绪） | ✓（6，CI） | ✓（island E2E 24 既有面） | — |
| AssetStore（C4） | ✓ | ✓ | △（Memory 接线；IDB 服务 island） | ✓（5，CI） | ✓（island E2E 持久面） | — |
| taino 完整链路（C5） | — | ✓ | ✓（拉取模型+同步捕获） | — | ✓（taino E2E 18） | — |
| 恢复链路（C6） | — | ✓ | ✓（IDB→codec→Domain→快照） | — | ✓（idb-e2e 2a/2b/6a–6d） | ✓ |
| wasm 桥 V2（D） | ✓ | ✓ | ✓（WasmBridgeV2 门面） | ✓（5） | —（wasm 构建+TS 校验） | ✓（恢复 codec） |
| 五词耦合清理（D） | — | ✓ | ✓（OUT-phase-d 逐点处置） | — | — | — |

## 五、收尾

- **提交 SHA**（phase-b）：cbca842 · d590a8b · 9acfa98 · c5bc209 · 642086d ·
  3ed8d4f · 9efcbe7 · e18acb3 · ddbae4a · f801a5a · 8301a35 · 14edabf ·
  288a6fd · 2228b1f · 2e0741d（+台账 d9bd528 等）
- **真实 CI Run**：46402668192（success，全 21 steps；E2E 18/18·14/14·12/12·24/24）
- **台账**：agent-runs/20261129T193004Z-bridge-v2-phase-b-c-d/
- **架构文档**：docs/architecture/composer-four-layer-model.md（Phase A）+
  OUT-bridge-v2-phase-b/c/d.md（本轮三份阶段报告）
- **剩余阻塞与后续工作**（如实）：
  1. taino 附件字节 IDB 化（Rust 侧资产仓）——页面级内存面边界。
  2. island 线文档交换已接 ComposerContent（controller setDocument 双形状识别）；
     事件桥仍 V1 文本（app-react 迁移经验后切 V2）。
  3. app-react 消费者迁移到 V2（wasm 桥 V2 方法已备）——V1 退役前置。
  4. Heading/Quote 完整结构保留（L4 降级投影现状）——编辑器面扩展项。
  5. scope 级时间戳权威来源（Clock 注入）——迁移期派生政策。

**最终目标达成核验**：更换编辑器/持久化格式/Host 时只需调整对应
Adapter/Mapper/Migration——本次实证：wasm 桥换 V2 协议未动 runtime；persist
格式换信封未动 Domain；编辑器换 taino/Lexical 未动 Domain/协议。四层真正
解耦，不只是把 ScopeState 改名成 DTO。
