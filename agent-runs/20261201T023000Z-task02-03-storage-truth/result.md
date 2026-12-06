# Run 结果报告：任务 02/03/04/05 — 真落盘与现状分离

## 做了什么

### 任务 02 · Dioxus Web：事务级 CAS 与可见恢复（完成）

- **存储记录形状**：`{ revision, state }`（旧格式裸字符串仍可读，向后兼容）
- **写路径**：一个 `readwrite` 事务内 compare + put，**只在事务 `complete` 后**回 true；
  abort / 请求错误 / CAS 不匹配回 false
- **revision 归属**：写循环自己维护（串行 ⇒ 天然串行递增），调用方不传 expected
  ——踩过坑：调用方传 expected 时，同一批里连续两次 persist 用同一个 expected，
  第二次必冲突（这是本轮抓到的真 bug）
- **防抖覆盖的 ack 不丢**：被新快照覆盖的旧 job，其 sender **必须回灌**
  （旧 job 被 drop → 调用方永远收不到结果 → 误判写失败 → Runtime 暂停）——第二个真 bug
- **异步回灌**：`LoopbackExecutor::persist` 同步 trait 不能等异步 → 只"受理"，
  事务结果经 `events_slot` 回灌 `Event::Persisted { ok }`（任务 01 已保证派发在
  `Persisted{ok:true}` 之后 ⇒ 写失败不派发）
- **恢复带 revision**：读整条记录，坏记录报错但**不覆盖原字节**
- **E2E 判据同步**：`taino-idb-e2e.mjs` 从"裸字符串记录"改为"{revision, state}"，
  新增"记录带存储 revision"判据

### 任务 03 · React WASM：revision 恢复（代码完成，CI 验证中）

- `BridgeCore::with_persist_revision`（保留原 `new` 兼容既有调用方）
- WASM 构造入口加 `persist_revision: Option<u32>`（JS 侧补 `undefined`）
- `persist.ts`：`loadRecord()` 返 `{state, revision}`；`cas()` 改为
  **只在事务 complete 时 resolve(true)**，CAS 不匹配 → abort → false
- `WasmEngine.initialize` 用 `loadRecord` 恢复 revision 并传入构造
- `demo2-wasm.mjs` 新增"重载后可继续提交"+"重载后的提交到达宿主"判据
- 顺带修 React workflow 的 `node-version: 22` → 24（package.json 声明 `>=24`）

### 任务 04 · 构建入口（部分）

- 新增 `components/chat-composer/verify.sh`：从**脚本自身路径**解析 BASE，
  阶段化失败（非零退出 + 指明阶段），支持 `quick`/`build`/`e2e` 模式
- CI 补：wasm guest 构建步骤（在 workspace tests 之前，否则 carrier 测试 6 红）
- CI 补：taino-idb / taino-network / taino-plugins 三套 E2E（原清单只有四套）

### 任务 05 · README 现状与历史分开

- 新增 `components/chat-composer/docs/current-status.md`：**唯一状态页**
  （能力矩阵按"验证方式"写，不写死的支持/不支持；已知限制单列）
- 根 README：从 3 行想法改为"当前交付 + 长期方向 + 指向状态页/任务集/运行台账"
- Composer README：删掉"当前状态仅存活于页面内存"（E3c 后已接 IDB）、
  去掉会过时的用例数、加状态页指针

## 测试结果（全部 GitHub Actions；本机只做静态检查）

- composer workflow **46557841091 / 46560194620 success**（七套 E2E 全跑）
- IDB E2E 7/7 绿（新增"记录带存储 revision"判据）
- 两标签页冲突 E2E **46587367002 success**（确定性编排：先开 B → 开 A → A 提交 → B 提交 ⇒
  B CAS 冲突暂停、库中仍为 A 内容、B 无 accepted、零页面错误）
- 旧格式裸字符串记录 E2E **46588186993**（IDB 步骤判据全绿；同 run 的 island 步骤因
  admitting 竞态失败，见发现 7）
- admitting 窗口修正后 **46589573566 success**（七套 E2E 全过，taino/island/attach/menu/idb/network/plugins）
- React workflow **46564547402 success**（14/14）：wasm-bindgen 版本对齐
  （0.2.100→0.2.130，CLI 必须匹配 crate 版本）、workflow 相对路径错一层
  （`../../crates`→`../crates`）两处修复后转绿；新判据
  "重载后可继续提交（未冲突）"+"重载后的提交在轮次结束后到达宿主" 逐条 ✔

### 过程中的四处真发现

1. **IDB CAS 的 expected 不能由调用方传**——同一批里连续两次 persist 会用同一个
   expected，第二次必冲突。改为写循环自己维护 revision（串行 ⇒ 串行递增）。
2. **防抖覆盖时旧 job 的 ack 不能丢**——sender 被 drop ⇒ 调用方永远收不到结果 ⇒
   误判写失败 ⇒ Runtime 暂停。改为覆盖时回灌"已被新快照取代"。
3. **"重载后可继续提交"的正确判据是 queued 而非 accepted**——恢复的台账里
   active_turn 仍活跃 ⇒ 新提交按 FM11 排队是**正常业务语义**；任务 03 的验收点是
   "不因 CAS 冲突失败"（冲突会落 paused/uncertain），不是"立即派发"。
4. **任务 01 的闸门在真实异步宿主上曾被绕过（最重要的一处）**——
   `EffectExecutor::persist` 返回同步 bool，Host 用它**立即**注入
   `Persisted{ok:true}`；而 app-web 的 executor 因为"同步 trait 不能 await"
   **永远返回 true** ⇒ Web 侧实际是"投递发生在 IndexedDB 事务完成之前"，
   写失败也无从得知。任务 01 的测试用同步假 executor，正好绕过这个洞。
   修法：`persist` 改返回 `PersistOutcome::{Immediate(ok), Deferred}`；
   Deferred 时 Host **不注入**回执，由宿主经事件通道回灌真实 `Persisted{ok}`。
   补 2 个 Deferred 语义回归测试（回灌前不派发 / 回灌失败不派发 / 回灌成功恰好一次）。
5. **Deferred 改造引出的第二处时序洞（CI 抓回）**：改成 Deferred 后 E2E 超时——
   `events_slot`（协程句柄）在 `use_coroutine` **首次 poll 后**才回填，而启动阶段的
   第一次 dispatch 发生在回填之前 ⇒ persist 时取句柄拿到 None ⇒ **回灌永久丢失**
   （admitting 卡死 → 后续 Submit 全被拒）。修法：句柄改在**异步任务内部**取，
   并有限次短等待兜底。

### 归属与就绪条件（2026-12-01 追加）

- **共同作者**：由 Aider/agent-improve Markdown 派生的 8 个文档提交按用户要求
  追加 `Co-authored-by: OPaimon <62583707+OPaimon@users.noreply.github.com>`
  （历史重写，`range-diff` 36 对提交对拍确认零内容变化）；后续执行提交不加。
- **跨标签 CAS 的两处实现缺陷（CI 抓回）**：
  (a) 写循环用"首次写时现读库中 revision"当起点 ⇒ 把别的标签页已写的新 revision
  当成自己的起点，**跨标签冲突永远不发生**（静默覆盖）。起点必须是**本标签启动时
  读到的 revision**。
  (b) 账本若放成写循环的局部变量，循环退出再重启就回退到加载时值 ⇒ 后续每次写都
  CAS 冲突（taino-e2e 提交后永不 accepted）。账本必须**跨写循环重启保留**（per-tab
  thread_local）。
- **E2E 就绪条件修正**：异步落盘后"submissions 数量达到 N"不再蕴含"已派发"——
  attach case4 / menu case6 / attach case5 三处就绪条件从"等数量"改为"等 accepted 状态"。
  这是"测试的就绪条件必须盯被测行为"的又一实例。
- **两标签页 E2E 的确定性编排**：编辑器**挂载本身**会触发一次落盘（document-changed），
  所以"先开 A 再开 B"会让 B 读到的 revision 已含 A 的挂载写，冲突被推迟/掩盖。
  编排改为：先开 B（库 rev=1）→ 开 A（rev=2）→ A 提交（rev=3，accepted）→
  B 提交（B 的账本停在 rev=1）⇒ B CAS 冲突暂停、不覆盖、不派发。
- **旧格式兼容**（E2E case 8）：库中存放裸 `ScopeState` 字符串（无 revision）→ 页面恢复出
  已接纳 outbox；挂载写完成后记录升级为 `{revision ≥ 1, state}`（legacy 记录按 revision 0 计）。
- **admitting 窗口成为真实约束**：落盘真异步后，Submit 到 `Persisted` 确认之间
  `admitting=true`（FM07 只读），窗口内 `Edit`/`Submit` 按设计被运行时丢弃。
  E2E 若只等"数量=N"就继续打字，字进了编辑器但草稿没进 Runtime，下一次 Enter 被空草稿拒绝
  （症状：等数量超时、无页面错误）。修法：E2E 在继续输入前等 `runtime.admitting === false`
  （island case6 / taino case6 两处）。
6. **事件循环句柄槽从未被回填（第三处，也是最隐蔽的）**：`events_slot_hook` 声明后
   从未使用 → `Rc<RefCell<Option<Coroutine>>>` 恒为 `None` ⇒ `schedule_timeout`
   与 persist 回灌**双双静默失效**（超时从未真正触发过，只是恰好没有判据依赖它）。
   诊断证据（taino-e2e 全量 console）：`persist ack lost: event loop handle never
   became available` + `admitting=true` 永久卡住。修法：`use_effect` 回填句柄；
   `wait_for_coroutine` 用微任务让出（E3c 实录：spawn_local 下 setTimeout Promise 不触发）。
7. **E2E 输入落在 admitting 窗口内（第四处，CI 抓回）**：run 46588186993 的 island E2E
   在"第三条"处超时——island/taino 都只等 `submissions.length === 2`（交接时即成立），
   接着 `insertText`+Enter 时落盘确认尚未回来，`Edit` 被丢、`Submit` 被空草稿拒绝。
   这是"数量不是派发行为"的同一纪律在输入侧的补课；修法见上（run 46589573566 全绿）。
8. **被覆盖写 job 的 ack 提前回 `true`（第五处，CI 抓回）**：防抖写循环把"被新快照覆盖"
   的旧 job 直接回灌成功（假设新 job 会写成功）——但新 job 自己也可能 CAS 冲突失败，
   旧 ack 已骗过 Runtime ⇒ **未落盘就派发**。run 46595818271 实录：两标签页用例里冲突方
   同时出现 `accepted`（派发过）与 `paused`（写失败）。修法：被覆盖 job 的等待者**并入**
   新 job，随同一次 CAS 的真实结果一起回灌（commit d8a9870；run 46597568028 全绿）。

9. **`Resume` 不重走持久化（任务 03 新 E2E 抓回）**：暂停前的那次 persist 已失败，
   队列条目从未落盘；`Event::Resume` 只清 `paused` 不置 dirty ⇒ 恢复后既不重写也不派发，
   直到用户再输入才被动解开——若此时直接 pump 又会绕过任务 01 的"写未确认不派发"闸门。
   修法：Resume 置 dirty（重走持久化），落盘确认后才由 pump 派发（commit 14b8a73；
   runtime 回归用例 `resume_after_failed_persist_repersists_then_dispatches_queued`）。
10. **React `persist.ts` 对已结束事务 abort 会冒未捕获错误（任务 03 中止夹具抓回）**：
    put 请求在事务 abort 后触发 `put.onerror`，其中再次 `transaction.abort()` 抛
    InvalidStateError → pageerror（E2E 的"零未捕获错误"会红）。修法：`abortSafely()`
    吞掉已结束事务的 abort（commit 14b8a73）。
11. **网络 E2E 旧断言字段名误用（顺带修正）**：`ScopeState` 序列化是 snake_case
    `attempt`，旧用例读 `attemptId`（undefined）——迟到超时用例可能"假绿"。
    已改回 `attempt`，7a–7c 同时用 `attempt/attempts` 断言刷新后调用次数不增加。

## 已知问题 / 边界

- 任务 04 的隔离目录钻取已完成：见 `agent-runs/20261201T023000Z` 之外的
  `.github/workflows/verify-isolated.yml` 与 plan 表 04 行（run 46595810296）
- 任务 06 的真实旧快照演练与原子写路径已由后续 Run 补齐：
  `agent-runs/20261201T031252Z-task06-legacy-migration/`
- 任务 07（Phase C）已完成：见 `agent-runs/20261201T073140Z-task07-phase-c/`
- 任务 08 只交设计（`docs/architecture/run-rollback-design.md`），回滚能力未实现
- 真实 OS IME 矩阵仍为人工面
