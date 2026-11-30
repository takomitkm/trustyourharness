# OUT-bridge-v2-progress：Bridge V2 任务——已完成（2026-11-30 收口）

> 状态：**已完成**（CI 46402668192 全绿）。最终交付见
> [OUT-bridge-v2-final.md](OUT-bridge-v2-final.md)。本文件留档收尾过程。

## 分支与提交链（phase-b，均已推送 origin/phase-b）

| 提交 | 内容 |
|---|---|
| cbca842 | .gitignore 补 target/（卫生前置） |
| d590a8b | B1–B3：codec + Legacy 迁移 + V2 Mapper |
| 9acfa98 | B4：golden fixtures 17 个 + TS 镜像/校验器/测试 |
| c5bc209 | B5：验收 221/0 + OUT-phase-b |
| 642086d | C1：EditorAdapter 契约 |
| 3ed8d4f | C2：taino adapter（composer-editor-adapter crate） |
| 9efcbe7 | C3+C4：Lexical adapter + AssetStore |
| e18acb3 | C5+C6：taino 完整链路 + codec 持久化/恢复 |
| ddbae4a | C6-e2e：idb-e2e 断言升级 + 浏览器内迁移用例 |
| f801a5a | ci：composer.yml 修历史缺口（guest 预构建 + node24 + TS 测试步骤） |
| 8301a35 | D：wasm 桥 V2 内核+门面（BridgeV2Core/WasmBridgeV2，5 测试） |

分支上另有未提交 OUT-bridge-v2-progress.md（本文件）。

## 验收状态

- workspace Rust：**238 passed / 0 failed**（8301a35 实测）
- CI composer.yml run 46295079435（f801a5a 之前触发）：**failure**——失败点为
  「Workspace Rust tests」中 composer-wasm carrier.rs 依赖 guest wasm 预构建产物
  （**历史缺口**：workflow 曾被 GitHub 自动禁用，从未在 CI 跑过；本地 target 残留
  掩盖）。修复已入 f801a5a，**修复后尚未重跑**。
- app-web wasm32 check 通过；native 4 错为既有 wasm-only 助手 cfg 缺口（非本次引入）。

## 已完成（验收过）

- **Phase A–B**：四层类型 / codec（B1）/ LegacyScopeStateV1 迁移 15 测（B2）/
  V2 Mapper 六函数+回执身份验证+base_draft 闸门（B3）/ golden fixtures 17 个 +
  TS 镜像协议层 + 双侧测试（B4）/ 验收报告（B5）。
- **Phase C**：EditorAdapter 契约+过期事件判定（C1）/ taino adapter 独立 crate
  （C2，taino-edit-core 零依赖绕 wasm-bindgen 精确锁）/ Lexical 节点类+双向
  adapter+校验器+6 测（C3）/ AssetStore 接口+Memory 5 测+IndexedDB 薄壳（C4）/
  taino 完整 Edit/Submit 链路（拉取模型+同步捕获，C5）/ persist/restore 经 codec
  （C6）/ idb-e2e 升级+浏览器内迁移用例（C7 前半）/ OUT-phase-c。
- **Phase D（部分）**：五词全仓搜索已跑（OUT-C 未落表，命中分布见会话）；
  composer-bridge-wasm V2 内核+门面落地（8301a35）。

## 原剩余工作（已全部完成，留档）

1. **CI 重跑**（Phase C/D 验收收口）：gh workflow run composer.yml --ref phase-b
   （已 enable）；预期过点：guest 预构建→workspace 测试→app-web wasm 构建→
   island bundle→island TS 测试→app-react TS 测试（含 golden）→四套 E2E（含
   升级后的 idb-e2e 15+1 项）。失败按日志修（重点：E2E 对 C5 拉取模型/C6 信封
   恢复的行为断言）。
2. **OUT-bridge-v2-phase-d.md**：五词搜索命中逐点处置表（已在会话跑过搜索；
   处置分类：L1 内部合法 / V1 冻结合法 / 已迁移 / 待迁移），重点记录：
   - composer-bridge-protocol/lib.rs V1 = BM05 冻结契约 + app-react 未迁移
     （保留，明确记录——任务允许）；
   - composer-bridge-wasm V2 面已落地（8301a35），V1 方法保留；
   - app-web main.rs 的 ScopeState 引用 = L1 台账镜像（合法）+ composer_view_json
     仍 V1 形状（island E2E 数据面，Phase D 决策点：island 切 V2 视图或保留）；
   - app-react = V1 参考实现（保留为测试资产，不混淆产品路径）。
3. **Phase E**：cargo test/check 终验 + wasm32 release 构建 + 四套 E2E（CI）+
   跨层故障核对（IDB 写失败/CAS 冲突/Blob 丢失/JSON 损坏/迁移失败/ACK 不匹配/
   重复 ACK/重复 Submit/刷新/过期 revision/旧 Draft 恢复/Deliver 不确定/Lookup
   恢复/Submission 历史——大部分已有判据，缺的补）+ OUT-bridge-v2-final.md
   （四层关系图/数据对照/测试证据表/代码审计四态分类/真实 CI Run）。
4. **收尾**：更新执行台账（agent-runs/）+ 架构文档 + 本文件改「已完成」或删除。

## 环境备忘（本机）

- 无 nix/node/gh 在 PATH；gh 在 `C:\Users\YiZhidi\gh-dl\gh\bin\gh.exe`（已登录）。
- Rust 构建：PATH 前缀 `/d/yzd/MSYS2/ucrt64/bin`（gcc），`CARGO_BUILD_JOBS=8`
  （本机并行上限纪律）。
- 网络：代理 127.0.0.1:7890 间歇故障——git push/fetch 用
  `env -u http_proxy … git -c http.https://github.com.proxy=` 直连绕行。
- app-web 是独立 workspace（wasm32-only，native cargo test 不可用）；
  TS 测试只能 CI 跑。
