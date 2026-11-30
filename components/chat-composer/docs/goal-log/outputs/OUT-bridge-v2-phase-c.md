# OUT-bridge-v2-phase-c：Bridge V2 Phase C——编辑器/AssetStore/完整链路/恢复链路

- **日期**：2026-11-29
- **基线**：phase-b（c5bc209，Phase B 221/0 + TS golden 待 CI）
- **提交链**：642086d（C1）→ 3ed8d4f（C2）→ 9efcbe7（C3+C4）→ e18acb3（C5+C6）→ ddbae4a（C6-e2e 升级）
- **验收运行**：composer.yml run **46295079435**（phase-b，手动触发约定保留——原 workflow
  因不活动被 GitHub 自动禁用，本次已重新 enable）

## C1 编辑器无关契约（composer-host/src/editor_adapter.rs）

- `EditorAdapter` 七方法：get_document / set_document / get_plain_text / clear /
  focus / set_disabled / destroy；全部**同步**（Submit 同步捕获语义依赖）。
- 三条版本线（§9）：instanceId / editorRevision（编辑器内部计数）/ documentVersion
  （L4 文档版本）——独立维护，互不混淆。
- **临时状态纪律成文**：Selection/IME/Undo-Redo/DOM/Hover/菜单是编辑器私有，
  永不进 ComposerContent（MockEditorAdapter.temp_selection 字段证明隔离）。
- `EditorEventContext` + `is_stale_editor_event`：过期事件四类判定（迟到编辑器
  通知/文档版本不符/草稿代次推进/草稿修订推进）——迟到的异步恢复/编辑不得
  覆盖新输入（FM22 家族的契约面）。
- MockEditorAdapter 参考实现；**5 测试**。

## C2 taino Adapter（composer-editor-adapter 新 crate）

- `TainoEditorAdapter`：doc↔ComposerContent 文档半区映射（段落文本、位置 id
  `n{i}`/`n{i}:t0`）、set_document/get_document 往返恒等、多段 \n 无损、
  Heading/Quote/Custom 与 inline 附件**明确拒绝**（taino schema 不支持——rail
  承担附件/菜单；不静默降级成纯文本）、clear/focus/set_disabled/destroy。
- 放置裁定：**独立 crate 原生可测**（app-web 是 wasm32-only，跑不了 cargo test）；
  依赖只用 taino-edit-core（**零依赖**）+ taino-edit-extensions——绕开
  taino-edit-dioxus 的 wasm-bindgen ≥0.2.121 与 composer-bridge-wasm 的 =0.2.100
  精确锁冲突（Cargo 解析器死锁）。
- 闭包注入解耦 dioxus Signal（get/set 各持 cell 克隆——RPIT 生命周期纪律）。
- **7 测试**（native）。

## C3 Lexical Adapter（lexical-island，TS，headless 测试）

- `model/editor-document-v1.ts`：L4 文档模型（nodeId/nodeVersion 版本线、
  attachment=Mention 身份、validateEditorDocument 六类问题报告）。
- `nodes/`：ComposerTextNode（**marks 自序列化**——不走 Lexical format 位，数据
  保真优先，渲染面尽力）、ComposerAttachmentNode（DecoratorNode，身份=AssetId，
  JSON `{type,version:1,assetId}`）、ComposerMentionNode（TextNode 子类，
  身份=ReferenceId，label 即文本）。
- `adapter/composer-to-lexical.ts`：Rust serde 形状（snake_case）→ L4 → Lexical
  序列化树（id→nodeId / asset_id→assetId / reference_id→referenceId 逐字符）。
- `adapter/lexical-to-composer.ts`：Lexical 树→L4→ComposerContent；**未知节点
  缺省明确拒绝**（keep 选项包 custom 保留）；资产/引用清单反向收集，resolver
  恢复元数据（缺省 Missing/空元数据，不编造）。
- `adapter/validate-editor-document.ts`：强制闸门 + Lexical 树未知类型发现。
- **6 测试**（往返恒等/两步透明/未知拒绝/空 assetId/重复 nodeId/无 resolver
  Missing 语义）——node --test headless，CI 执行。

## C4 AssetStore（lexical-island/src/adapter/asset-store.ts）

- 接口：put/get/getMetadata/remove/idsByBlobHash；语义纪律成文（AssetId≠
  BlobHash、同 Blob 多 AssetId、删除前引用检查、确认无引用才回收字节、
  存储失败如实抛错不伪装成功、object URL 非持久引用）。
- `MemoryAssetStore`：**5 测试**（分离存取/失败不落数据/同 Blob 双登记/
  in-use 不删/引用判定先于回收）。
- `IndexedDbAssetStore`：浏览器薄壳（接口一致；island E2E 持久化判据覆盖）。

## C5 完整 Edit/Submit 链路（app-web taino 线）

- 协程内构造适配器（Signal 闭包注入）。
- **Edit 拉取模型**（§7.1）：document-changed 只是通知——taino 线经适配器拉
  完整文档，rail 附件身份在捕获时合并（E2E 4b「编辑器只拥有文本」语义不变）；
  island 线维持现状（V2 桥切换归 Phase D）。
- **Submit 同步捕获**（§7.2）：内容以**当下编辑器文档**为准（同一次排空内先
  Edit 后 Submit；不依赖此前 document-changed 已处理）；空内容交给 core 的
  空草稿拒绝纪律（WrongStatus）。
- 提交内容不可被后续 Draft 修改：core handoff 消费语义（既有）；只有交接成功
  才清空编辑器：FM01 事务式清空保持（D014 undo/选区语义不动）；交接失败保留
  用户输入（Runtime 无交接即不清）。
- base_draft 过期检查在 Mapper（B3 `dto_event_to_domain_event`）——V2 桥路径
  生效；native 线的过期事件判定面为 C1 `is_stale_editor_event`（接线点已备）。

## C6 恢复链路

- **persist**：IDB payload = 信封（format="composer-scope" + format_version=1 +
  payload=PersistedScopeV1）——审计 #5/#6（core serde 直存）泄漏点收敛；编码
  失败如实回 false（FM14 暂停面）。
- **restore**：IDB → `decode_scope_auto` → Domain：新格式直读；**legacy 显式
  迁移**（console 记录 attachments_missing/references_unresolved）；版本/格式
  闸门失败终局（None=全新台账，旧字节保留不动——§3.5/§3.6）。
- 恢复草稿写回编辑器：既有事务路径保持（E2E 判据 3 实录的顺序语义）。
- **taino-idb-e2e.mjs 断言升级**（不是降低）：轮询/1b 改读信封 payload；新增
  1c（信封字段）/1d（内容投影）；**新增场景 6（浏览器内迁移）**：种 legacy
  ScopeState JSON → 重载 → 迁移路径恢复（6a 消息身份/6b 草稿/6c revision 与
  代次）→ 迁移后提交写回新格式信封（6d）——「未验证旧数据恢复就切换持久化
  格式」禁令的浏览器级验收。

## 测试证据

| 类别 | 基线（phase-b） | Phase C 后 | 证据 |
|---|---:|---:|---|
| composer-host（lib） | 32 | **37**（+5 C1） | cargo test |
| composer-editor-adapter（新） | — | **7** | cargo test（native） |
| lexical-island composer-adapter（TS） | — | **6** | CI node --test |
| lexical-island asset-store（TS） | — | **5** | CI node --test |
| workspace Rust（全量） | 233 passed / 0 failed | 见 CI run 46295079435 | CI |
| wasm32 构建 app-web | — | check 通过；E2E 走 release build | CI |
| taino E2E 18 / 菜单 14 / 附件 12 / island 24 | 全绿 | **CI run 46295079435 判定**（含升级后的 idb-e2e 15+1 项） | CI 日志 |

## 未解决问题 / 边界（如实）

1. **taino 附件字节仍是内存面**（页面级）：Attach 流的 FileMeta.bytes 留在
   assets signal（内存），C4 的 IndexedDbAssetStore 服务 island 线；taino 线
   的资产字节 IDB 化（Rust 侧 IDB 资产仓）记为 Phase D 收尾项。
2. **island 线文档交换已接 ComposerContent**（Phase D 收尾补全）：controller
   `setDocument` 双形状识别（`root`=Lexical raw 保 E2E / `document`=ComposerContent
   经 C3 适配器）；自定义节点注册进编辑器。事件桥仍 V1 文本（`bh-island-event`
   携带 getPlainText）——V2 协议桥切换待 app-react 迁移经验。island-e2e 新增
   3c 判据（ComposerContent 形状恢复）。
3. **rail-only 资产在编辑器往返中由宿主合成**：taino 文档半区不含 rail（适配器
   契约如此）；capture_full_content = 编辑器文档 + rail 镜像（app 合成）——
   Lexical 线附件在文档内，rail-only 资产由宿主 AssetStore 清单承接。
4. **Heading/Quote 的 L4 保留为降级投影**（composer-to-lexical.ts：Heading 平铺
   段落、Quote 平铺保序）——taino schema 不支持且 island 未有渲染判据；完整
   结构保留待编辑器面扩展（规格 §5.2 允许自定义节点扩展）。
5. **TS golden/adapter 测试本机未跑**（无 node）——CI run 46295079435 全量判定。

## 下一步（Phase D）

1. 全仓搜索 ScopeState/DeliveryResult/Snapshot/attachment_ids/reference_ids 五词
   ——逐调用点处理（bridge-wasm V2 桥切换、app-react 参考实现、Dioxus web 线）。
2. V1 退役评估（BM05 契约冻结保留至全部消费者迁移）。
3. 保留旧测试资产作为迁移对照。
