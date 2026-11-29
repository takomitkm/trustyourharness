# OUT-bridge-v2-phase-d：Bridge V2 Phase D——全仓旧耦合搜索与处置

- **日期**：2026-11-29
- **方法**：五词（`ScopeState` / `DeliveryResult` / `Snapshot` / `attachment_ids` /
  `reference_ids`）全仓搜索（crates + app-web/src + app-react + lexical-island/src，
  排除 target/node_modules），逐命中读上下文定处置。
- **处置分类**：① L1 内部合法（Domain 权威类型本体）② Host 映射层合法（唯一
  同时见两层的适配层）③ V1 冻结契约（合法保留，明确记录）④ 已迁移（本任务落地）
  ⑤ 参考实现资产（保留，不混淆产品路径）⑥ 待迁移（明确记录为后续项）。

## 一、composer-bridge-protocol

| 位置 | 命中 | 处置 |
|---|---|---|
| `src/lib.rs`（V1） | `SnapshotDto{state: ScopeState}`、`EffectDto::Persist{state}`、`Delivered{result: DeliveryResult}`、ids 导入 | **③ V1 冻结契约保留**（BM05 JSON 冻结 + app-react 消费者未迁移；§9 两版本并存直至全部 Host 迁移——规格明令，不为任务删兼容） |
| `src/v2/mod.rs` | `ScopeState` ×2 | **① 合法**：命中为模块文档 + 静态断言字样本身（`assert!(!source.contains("ScopeState"))`）——断言即 V2 DTO 干净的证明 |
| `src/v2/*`（六 DTO 文件） | 无命中（content/effect/event/outcome/snapshot/common） | **④ 已达成**：V2 DTO 层零 core 引用（静态断言钉死） |

## 二、composer-bridge-wasm

| 位置 | 命中 | 处置 |
|---|---|---|
| `src/lib.rs`（V1 门面） | `BridgeCore`/`ScopeState` 恢复直读（审计 #5） | **⑥→④ 部分迁移**：新增 `WasmBridgeV2` 门面（restore 走 `decode_scope_auto`：新格式直读 + legacy 显式迁移）；V1 方法保留至 app-react 迁移（消费者清单见四） |
| `src/v2.rs`（V2 内核，本 Phase 新增） | `ScopeState`（mapper 编排输入） | **② Host 映射层合法**——编排必需，V2 DTO 面无泄漏（快照/persist payload 均经 mapper/codec） |

## 三、composer-host / composer-session-format / composer-core / composer-runtime

| 位置 | 命中 | 处置 |
|---|---|---|
| `composer-core/src/state.rs` | 五词全部（类型定义本体 + handoff/settle/restore 语义） | **① L1 内部合法**——Domain 权威类型；`Snapshot` 是 D009 现行运行形状（V1 JSON 冻结依赖），`ComposerContent::from_snapshot/to_snapshot` 提供投影转换 |
| `composer-core/src/content.rs` | `snapshot`/`attachment_ids`/`reference_ids`（转换半区签名） | **① 合法**（L1 内部转换） |
| `composer-core/src/ids.rs` | `DeliveryResult`/`Receipt` 定义 | **① 合法**（L1 权威类型） |
| `composer-runtime/src/lib.rs` | `Event::Edit{snapshot}`/`Effect::Persist(ScopeState)` | **① L1 引擎内部合法**——runtime 输入输出；协议镜像的收敛由 Mapper 完成（V2），runtime 本体是 D009 运行链（不动） |
| `composer-session-format/src/legacy.rs`+`lib.rs`+`envelope.rs` | `ScopeState`/`attachment_ids`/`reference_ids` | **① 合法**——legacy 镜像 schema 是迁移器本体（纯 String，零 core 依赖 ✓） |
| `composer-session-format/src/scope.rs`/`content.rs` | 无五词命中（独立命名） | **④ 已达成**（L2 独立 schema） |
| `composer-host/src/mapper.rs`+`persistence.rs` | 五词（Mapper 输入/codec 双向） | **② Host 映射层合法**——唯一同时见 L1/L2/L3 的适配层（§4.9 集中映射点） |
| `composer-host/src/lib.rs`+`tests/*` | `ScopeState`/`DeliveryResult` | **①/测试资产**——ComposerHost 持 runtime 台账（L1 内部）；测试为迁移对照 |
| `composer-host/tests/golden.rs` | `attachment_ids`/`reference_ids`/`Snapshot` | 测试资产（golden 样本构造） |

## 四、app-web（native 线）

| 位置 | 命中 | 处置 |
|---|---|---|
| `src/main.rs` `LEDGER_MIRROR`/`composer_view_json`/`trace_state` | `ScopeState` | **① 合法**——L1 台账镜像（宿主持有 runtime 状态），非跨层直通 |
| `src/main.rs` `LoopbackExecutor::persist` | `ScopeState`（经 `encode_scope`） | **④ 已迁移**（C6：IDB payload = 信封，core serde 直存收敛） |
| `src/main.rs` 恢复路径 | `ScopeState`（经 `decode_scope_auto`） | **④ 已迁移**（C6：新格式直读 + legacy 迁移 + 闸门终局） |
| `src/main.rs` Edit 拉取/Submit 捕获 | `Snapshot`/`attachment_ids` | **④ 已迁移**（C5：适配器拉取完整文档 → to_snapshot 投影；rail 合并语义保留——E2E 4b） |
| `src/main.rs` `composer_view_json`（island 数据面） | `ScopeState` serde 直出（V1 形状） | **③ 合法保留 + ⑥ 记录**：island E2E（24 项）数据面仍 V1 形状；island 切 V2 视图依赖 V2 桥接线（见六） |
| `src/main.rs` Attach/Detach/MoveAsset | `attachment_ids`（rail 合成） | **① 合法**——rail 附件面语义（E2E 4b），富文本内联附件由 Lexical 线承接 |

## 五、app-react（V1 参考实现——⑤ 保留）

| 位置 | 命中 | 处置 |
|---|---|---|
| `types.ts`/`core.ts`/`store.ts`/`snapshots.ts`/`http-transport.ts`/`generated/protocol.ts`/`key-decision.ts`/`index.ts`/`ChatComposer.tsx`/`LexicalEditor.tsx`/`editor-adapter.ts`/`vendor/composer_bridge_wasm.d.ts`/`src/composer/*` | `ScopeState`/`DeliveryResult`/`Snapshot`/`attachment_ids`/`reference_ids` | **⑤ 参考实现资产保留**（规格 §9：V1 保留至消费者迁移；这些文件是 V1 契约的 TS 对拍面 + 既有测试载体——不混淆产品路径，其 V1 形状由 BM05/generated/protocol.ts 冻结） |
| `src/composer/protocol-v2.ts` | `DeliveryResult`（V2 镜像命名） | **④ 本任务新增**——V2 协议 TS 镜像 + 运行时校验器（golden 钉死） |
| `verify/core.test.ts` 等 | V1 形状断言 | **⑤ 参考测试资产保留**（迁移对照，非产品运行路径） |

## 六、lexical-island（L4）

| 位置 | 命中 | 处置 |
|---|---|---|
| `src/**`（model/adapter/nodes/controller） | **零命中** | **④ 已达成**——C3/C4 新建层完全不带旧耦合（纯 JSON 面转换 + AssetStore 身份语义） |

## 七、Phase D 落地的处置动作汇总

1. **composer-bridge-wasm V2 面**（8301a35）：`WasmBridgeV2` + `BridgeV2Core`——
   事件/回执/快照全部 V2 DTO（无 ScopeState 直通）；restore 走 codec（新格式
   直读 + legacy 显式迁移）；ref 配对/幂等/身份验证与 V1 同纪律。**5 测试**。
2. **Mapper Submit 语义修正**（8301a35）：空内容不在映射层早拒——放行给 core
   的空草稿拒绝纪律（与 V1/native 可观察行为一致）。
3. **idb-e2e 断言升级**（ddbae4a）：payload 断言改信封契约 + 浏览器内 legacy
   迁移用例（6a–6d）——「未验证旧数据恢复就切换持久化格式」的浏览器级验收。
4. **一致性核对**：v2 六 DTO 文件静态断言持续为绿（233+5 workspace 全绿时证实）。

## 八、明确记录的保留项（非阻塞，规格允许）

1. **V1 协议面保留**：BM05 冻结 + app-react 消费者未迁移（§9 两版本并存；
   V2 方法已在 wasm 桥备好，app-react 迁移 = 后续项）。
2. **composer_view_json V1 形状**：island E2E 数据面依赖；island→V2 视图切换
   待 island 线接 V2 桥（依赖 app-react 迁移经验），记为后续项。
3. **runtime Event/Effect 仍 Snapshot/ScopeState 形状**：D009 运行链不变是
   Phase C/D 纪律；四层隔离的达成 = 协议/持久化/编辑器三面均经适配层，L1
   本体保持权威（规格 §2.9）。
