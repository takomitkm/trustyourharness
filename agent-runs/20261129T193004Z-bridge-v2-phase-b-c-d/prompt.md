# TrustYourHarness：继续完成 Composer Bridge V2 Phase B–E

**仓库：** `takomitkm/trustyourharness`
**当前已知基线：** `main`，最近已知提交 `08d790fcb40f753ebbfacceba12cec7ebc4f88be`
**任务目标：** 在已完成的 Bridge V2 Phase A 基础上，真正完成四层数据模型隔离，接入现有运行链，并通过持久化、编辑器、浏览器和跨层集成验收。
（完整原始指令逐字存档——Phase B1–B5 / C1–C7 / D / E / 最终交付要求五节，
见会话原始消息；此处保留完整文本。）

## Phase B：Mapper、Persistence Codec 和旧数据迁移
B1. Domain ↔ Persistence Codec（ScopeState↔PersistedScopeV1 双向、身份保持、
    PendingReceipt 完整数据、四条版本线区分、session-format 零 core 依赖）
B2. LegacyScopeStateV1 显式迁移（旧数据保留、12 类测试用例、缺失附件不编造
    标 Missing、引用保留原身份、失败不覆盖旧数据）
B3. Bridge V2 Mapper 六函数（集中式、Result、ID 验证、Effect/Outcome 身份配对、
    Persist payload 独立 Codec、DeliveryResult 身份验证、版本不匹配明确失败）
B4. Golden JSON（Rust↔TS 协议 fixtures：Edit/Submit/Snapshot/Persist/Deliver/
    ACK×4/Timeout/Lookup/附件/引用/多段富文本）
B5. 验收 cargo test --workspace + OUT-bridge-v2-phase-b.md
## Phase C：编辑器与完整 ComposerContent 接线（taino 优先，Lexical fallback）
C1 编辑器无关契约（getDocument/setDocument/getPlainText/clear/focus/setDisabled/
   destroy + instanceId/editorRevision/Document Version；临时状态不进 ComposerContent）
C2 taino Adapter　C3 Lexical Adapter（LexicalDocumentV1、往返验证、未知节点
   保留或明确拒绝）　C4 AssetStore（元数据↔Blob 分离、引用检查回收）
C5 完整 Edit/Submit 链路（Submit 同步捕获、交接成功才清空、过期事件不覆盖）
C6 恢复链路（IndexedDB→Codec→Domain→SnapshotDtoV2→Editor Adapter）
C7 验收（taino 18/菜单 14/附件 12/Lexical 24 + 新增）+ OUT-bridge-v2-phase-c.md
## Phase D：清理旧耦合
全仓搜索 ScopeState/DeliveryResult/Snapshot/attachment_ids/reference_ids 逐点处置；
SnapshotDto 不携带 ScopeState；EffectDto::Persist 不携带；DTO 不用内部
Delivery/DeliveryResult/Receipt；持久化不依赖 Core serde 布局；编辑器不以纯文本
为唯一交换；所有 Host 统一 V2；旧读取路径有迁移策略。V1 等全部消费者迁移后才删。
OUT-bridge-v2-phase-d.md 附全仓搜索结果与每命中处置。
## Phase E：完整回归验收
E1 cargo test/check（feature 组合）　E2 wasm32 构建+bindgen　E3 四套 Playwright
E2E 不删降断言+真实浏览器　E4 跨层故障（IDB 失败/CAS/Blob 丢失/JSON 损坏/迁移
失败/ACK 不匹配/重复 ACK/重复 Submit/刷新/过期 revision/旧 Draft 恢复/Deliver
不确定/Lookup/Submission 历史）　E5 composer.yml（保留人工触发约定；记录真实 Run）
## 最终交付
OUT-bridge-v2-final.md：架构（四层关系图/权威类型/依赖/Mapper/V1V2 迁移/Adapter/
AssetStore）+ 数据正确性（迁移对照/身份/CAS）+ 测试证据表 + 代码审计四态
（已定义/已实现/已接入/已过单测/已过 E2E/已过迁移）+ 收尾（台账/文档/SHA/Run）。
最终目标：四层模型真正解耦，而不只是把 ScopeState 改名成 DTO。
（执行纪律：禁 reset --hard/clean；保留 Phase A 成果；不每步等批准；不伪造成功。）
