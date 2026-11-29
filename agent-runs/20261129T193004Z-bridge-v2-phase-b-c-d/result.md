# Run 20261129T193004Z：Bridge V2 Phase B–D（B/C 全交付 + D 核心）报告

## 交付概览（phase-b 分支，13 工作提交 + 台账）

- **B1–B5**（d590a8b/9acfa98/c5bc209）：Domain↔Persistence Codec（composer-host/
  persistence.rs，信封自描述+身份复核+PendingReceipt 全量）；LegacyScopeStateV1
  迁移（session-format/legacy.rs，纯函数幂等、附件 Missing 不编造、引用 unresolved
  身份保留、15 测）；V2 Mapper 六函数（mapper.rs，回执身份验证+base_draft 闸门，
  10 测）；Golden Fixtures 17 个 + TS 镜像协议层 + 双侧测试（9acfa98）。
- **C1–C7 前半**（642086d/3ed8d4f/9efcbe7/e18acb3/ddbae4a）：EditorAdapter 契约+
  过期事件四类判定（5 测）；taino adapter 独立 crate（taino-edit-core 零依赖绕
  wasm-bindgen =0.2.100 精确锁，7 测）；Lexical 节点类（marks 自序列化不走 format
  位）+双向 adapter+校验器（6 测，CI）；AssetStore 接口+Memory（5 测）+IndexedDB
  薄壳；taino 完整 Edit/Submit 链路（拉取模型+同步捕获）；persist/restore 经 codec；
  idb-e2e 断言升级到信封契约 + 浏览器内 legacy 迁移用例（6a–6d）。
- **D 核心**（8301a35）：五词全仓搜索逐点处置（OUT-phase-d.md 表）；wasm 桥
  V2 内核+门面（BridgeV2Core/WasmBridgeV2——统一 V2 协议，无 ScopeState 直通，
  restore 走 codec，V1 保留至 app-react 迁移，5 测）；Mapper Submit 空内容语义
  放行 core（可观察行为对齐 V1/native）。
- **CI 修历史缺口**（f801a5a）：composer.yml 曾被 GitHub 自动禁用；enable 后首跑
  （46295079435）暴露 carrier.rs 依赖 guest wasm 预构建产物从未在 CI 构建——补
  构建步骤 + node24 + island/app-react TS 测试步骤。

## 验收状态

- workspace Rust：**238 passed / 0 failed**（8301a35 实测；基线 179）
- CI：run 46295079435 失败（guest 产物缺口，已修）；run 46300757915 推进到
  Island TS 测试（夹具漏 marks:[]——真实 serde 对 Vec 恒输出，夹具已修 288a6fd）；
  **run 46301178547 重跑中**（本文档落盘时），结论见 OUT-bridge-v2-final.md。

## 已知边界（如实）

1. taino 附件字节仍内存面（页面级）；IndexedDbAssetStore 服务 island 线。
2. island 线未切 V2 桥（V2 方法已备）；app-react 为 V1 参考实现（保留）。
3. composer_view_json 仍 V1 形状（island E2E 数据面）。
4. runtime Event/Effect 保持 D009 形状（四层隔离达成 = 协议/持久化/编辑器三面
   经适配层）。
5. TS 测试本机无 node——全部 CI 判定。

## 状态

task_status: partial（Phase E 验收与 OUT-final 在续作轮次完成）
