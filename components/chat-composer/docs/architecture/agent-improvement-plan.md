# Trust Your Harness：给 Agent 的修复与改进任务集

- **日期**：2026-12-01 · **来源**：用户提供的修正计划（S:\apps\unigram\AGENT-IMPROVEMENT-PROMPTS.md），
  按仓库现状落档；文中源码线索已于落档当日逐条核对（见各任务「核对备注」）
- **性质**：可分派的任务清单。每个编号是一份可以单独分派的 Prompt。一次只派一个编号；
  不要求一个 Agent 同时重写 Runtime、存储、编辑器和协议
- **口径**：本文基于仓库静态检查（源码顺序与数据流已核对），回归结果由执行 Agent 实测，
  **不沿用历史报告的通过数字**

## 任务总表

| 任务 | 优先级 | 依赖 | 交付 |
| --- | --- | --- | --- |
| 01 持久化确认控制派发 | P0 | 无 | 共享 Runtime/Host 不会在写失败后派发 |
| 02 Dioxus Web 真落盘与恢复 | P0 | 01 | IndexedDB 事务确认、同 scope CAS、用户可见的恢复路径 |
| 03 React WASM 宿主落盘与重载 | P0 | 01 | 事务中止不会报成功，重载后还能继续写 |
| 04 可复现的构建和回归入口 | P1 | 无；接收 01–03 新用例 | 本地与 CI 使用同一个入口，失败即退出 |
| 05 仓库入口与当前状态 | P1 | 无；写明哪些行为尚未交付 | 新 checkout 知道如何运行和验证主线 |
| 06 Bridge V2 Phase B：迁移和映射 | P2 | 01–03 | 旧数据可恢复，新格式可读写，V2 JSON 有兼容证据 |
| 07 Bridge V2 主线接通 | P2 | 04、06 | taino 编辑内容、提交、保存和恢复贯通 |
| 08 单工作区 Run 回滚 | 独立项目 | 无 | 先做可验证的设计，不宣称全仓回滚已实现 |

**派发顺序：** `01 → 02 + 03 → 06 → 07`。`04`、`05` 可以先开始；如果 `04` 与其他任务都要改
同一个浏览器脚本，按文件分工并顺序合入。`08` 不阻塞 Composer。只派一份就派 **01**：它负责
共享的因果顺序；**02** 才负责让 Web 真正收到落盘结果。

**所有任务的交付约定：**从实际工作树核对下文线索，保护用户已有改动。先定可观察的回归条件，
再修；报告针对性验证命令及结果，区分本次实测、历史记录和未覆盖。不可用浏览器或输入法时说明
缺失的证据；不能用回环 fixture 证明真实服务部署就绪。除当前任务需要外，不迁移其他宿主、
不加通用框架、不改手动 CI 的触发约定。

## 执行状态（随执行更新）

| 任务 | 状态 | 证据 |
|---|---|---|
| 01 | ✅ 已完成（2026-12-01） | 修复 `composer-runtime` dirty 分支只发 Persist；4 回归用例 red-green 闭环；GHA run 46550729990 success；Run 台账 `agent-runs/20261201T004300Z-task01-dispatch-gate/` |
| 02 | ✅ 完成（2026-12-01）：IDB 事务级 CAS（记录带 `{revision, state}`，写成功只认事务 complete）+ revision 恢复 + 异步 `Persisted` 回灌（Deferred）；编辑器只在落盘确认后清空（文本比对保护新输入，`?persist=fail` 夹具验证失败路径）；两标签页同 scope 并发 E2E（确定性编排：后写者 CAS 冲突→暂停、不覆盖、不派发）；旧格式裸字符串记录可恢复并升级为带 revision 记录；E2E 就绪条件补 admitting 窗口等待（真实异步落盘下 FM07 只读窗内 Edit/Submit 被运行时丢弃）；**刷新 while uncertain**（network E2E 7a–7c：保持待确认、attempt/attempts 不增） | GHA 46587367002（两标签页）、46589573566（七套全绿）、47682905360（刷新 uncertain 判据绿）；台账 agent-runs/20261201T023000Z-task02-03-storage-truth/ |
| 03 | ✅ 完成（2026-12-01）：BridgeCore `with_persist_revision` + WASM 构造带 revision + React `loadRecord`/`cas` 等事务 complete + "重载后再写"E2E（queued 语义修正）；顺带修 wasm-bindgen 版本（0.2.100→0.2.130）与 workflow 相对路径；**真实事务中止**（put 后 abort 不报成功，resume 可恢复）+ **同 scope 双宿主冲突**（后写者暂停、库中先写者内容、未派发）；顺带修 `Resume` 未重走持久化（会绕过任务 01 闸门）与 abort 已结束事务的 InvalidStateError | GHA 46564547402、47682905360、47682909614 success；commit fae4dcb/b37972b/c971997/14b8a73 |
| 04 | ✅ 完成（2026-12-01）：`verify.sh` 统一入口（自解析 BASE / 阶段化非零退出 / quick 模式）；老 build-e2e.sh 退役为包装；CI 用同一入口（`verify.sh test` / `verify.sh build`，e5df37d）；**隔离目录钻取**（git archive 副本无 vendor/target → build + 定向 E2E 成功；删 wasm 后必须非零并指出阶段——首次钻取抓到"旧 dist 冒充绿灯"真缺陷，已修 fa42fc6）；七套 E2E 清单齐 | GHA 46595810296 success（钻取）；46589573566 / 46605976726（七套全绿） |
| 05 | ✅ 完成（2026-12-01）：新增唯一状态页 `docs/current-status.md`（能力矩阵按验证方式写 + 已知限制单列）；根 README 与 Composer README 改为"当前 vs 历史"分离 | commit 4cc3317 |
| 06 | ✅ 完成（2026-12-01）：`composer-session-store`（Domain↔Persistence 显式映射 + Legacy 迁移，不伪造缺失元数据）+ 信封先判别头 + V2 Mapper（回执身份校验）+ 手写 Golden fixture；**真实旧快照演练**（旧 build `813038a` 实际产出、脱敏；GHA 46592099896 取件）+ 迁移写路径（写前验证 / 旧字节只读 / temp+rename 原子 / 中断重试 / 损坏不覆盖）；**未接运行链**（任务 07 才接） | GHA 46569264276 + 46593591899 success；Run 台账 `agent-runs/20261201T031252Z-task06-legacy-migration/` |
| 07 | ✅ 完成（2026-12-01）：taino 主线接 V2——`Snapshot` 携带结构化 `content`（document 唯一事实、text 派生）；`SubmitWith` 携带按键当刻完整内容（不依赖先前 Edit）；taino↔domain adapter（段落 + `strong`/`em` 标记；未知样式显式降级不伪造）；IDB 记录切 V2 信封写 `<scope>:v2`，旧键只读一次迁移（验证通过才写、旧字节不动、中断可重试）、未知版本阻断覆盖并暂停；AssetStore（字节按 asset id，状态 JSON 无字节，缺 blob 显示缺失）；`?persist=slow` 慢回执夹具 + E2E 证明"旧保存确认不清除新草稿"。Lexical/React/Desktop **未切**（按要求保留旧接线） | GHA 46605976726 + 46609798578 + 46637814420 success（七套 E2E 全过：结构化提交/reload、迁移与重试、未知版本、AssetStore 缺失、两标签页 CAS、慢确认不清新稿）；Run 台账 `agent-runs/20261201T073140Z-task07-phase-c/` |
| 08 | ✅ 设计交付（2026-12-01）：`docs/architecture/run-rollback-design.md`——就地变更+基线快照为默认路径、三方合并处理同行冲突、三条可自动化验收用例；**未实现**（按要求只交设计） | 同上文件 |

## 01 · 共享 Runtime：提交确认后才派发

> **任务：**修复 Composer 持久化与传输的共享时序。用真实 `Runtime` / `ComposerHost` 的回归测试
> 证明：写没提交时不发，失败时不发；恢复之后只派发从未交给传输的条目。不要把正确性分散到各
> UI 的 `if` 分支。
>
> **从这里查：**`composer-runtime` 的 `Event::Persisted` 分支在落盘成功后才调 `pump`
>（[lib.rs L233-244](../../crates/composer-runtime/src/lib.rs#L233-L244)），但状态变更的
> 收尾路径[能在同一批里产出 `Persist` 与 `Deliver`](../../crates/composer-runtime/src/lib.rs#L345-L349)；
> [`ComposerHost::dispatch`](../../crates/composer-host/src/lib.rs#L88-L132) 遍历完整批次后才
> 回灌结果。顺带核对 V1 Bridge 的 `ack` 和 `Flush`、`Resume`：无身份的存储确认不能被当成
> 任意待落盘状态的确认。
>
> **核对备注（2026-12-01 已核实）：**两条线索属实——`Persisted { ok: false }` 置 paused 且
> 不 pump；收尾路径 `dirty` 时先 `pump` 再插 `Persist`（同一 effects 批）。待修缺口正是批内
> 顺序的语义完整性：需用回归测试钉住"写未提交/失败不派发"。
>
> **完成标准：**（1）首次提交、忙转闲 FIFO、明确拒绝后的重试，各自遇到提交失败时，对应
> `Deliver` 调用为零；成功时发送恰好一次。（2）接收方可能已接纳但没有回执：恢复状态为
> `uncertain`，不会自动重发。（3）只补写未落盘的接纳回执不再发消息；迟到或重复的确认不释放
> 另一次写入的派发，也不抹掉新草稿。（4）仅已派发的 attempt 才进入送达超时。跨端维持一致
> 语义；刚收到事件、写请求成功、存储事务完成三者不能混为一谈。允许明确串行化写确认；不要求
> 引入新队列框架。
>
> **验证：**从 `components/chat-composer` 跑 `cargo test -p composer-runtime -p composer-host -p composer-bridge-protocol`，再跑直接受影响的 Bridge 测试；报告至少一个能在旧行为上捕获错误派发的测试。IndexedDB 和 Web 用户提示交给 02，React 的适配器和重载交给 03，本任务不改磁盘格式或 V1 JSON 形状。

## 02 · Dioxus Web：事务级 CAS 与可见恢复

> **任务：**让 `app-web` 的 `?editor=taino` 主验证路径以真实 IndexedDB 事务结果确认保存。
> 依赖 01 的共享派发约束；不要只把现有 `request_put` 改成异步等待就宣称完成。
>
> **从这里查：**[`LoopbackExecutor::persist`](../../app-web/src/main.rs#L263-L272) 入队即返
> `true`，[`idb.rs` 的 `put`](../../app-web/src/idb.rs#L88-L127) 写入只监听请求成功；启动时的
> 解码分支（app-web/src/main.rs 启动恢复路径）把解析失败降为空状态；清空编辑器目前根据
> dispatch 的交接标志触发。核对异步完成时 UI 从哪个状态得知真正的交接。已有
> [`taino-idb-e2e.mjs`](../../app-web/verify/taino-idb-e2e.mjs) 可扩展。
>
> **核对备注（2026-12-01 已核实）：**两条线索属实——`persist` 直接 `return true`（请求仅
> `idb::request_put` 入队，不等待事务完成）；`put` 只设 `onsuccess` 于 request，事务级
> abort/失败不可见。
>
> **完成标准：**（1）同一个 IndexedDB `readwrite` 事务比较并更新 scope 的存储 revision，成功
> 只认事务 `complete`；事务 abort、请求错误和 CAS 不匹配有明确结果。（2）两个标签页从同一
> revision 开始，冲突方不覆盖获胜方、不派发失败提交，界面能取回本地未保存内容并在不覆盖对端
> 的前提下恢复；不能通过无条件重试或重置 revision 偷过 CAS。（3）新草稿与已接纳 outbox 在
> 正常提交后可重载；读失败、坏旧记录不当首次启动，也不覆盖旧字节。（4）输入层只在持久化
> 交接成功后清空对应稿件；失败可见，新输入不会被旧确认清掉。（5）受控接收端记录已接纳、但
> 响应未交付时刷新：待确认、调用次数不增加。测试可用隔离的接收端 fixture，不允许只给
> `LookupResult` 注入成功就宣称验证过不重发。
>
> **验证：**构建 `app-web` 的 wasm32 产物；跑现有 IDB、网络故障和受编辑器清空影响的浏览器用例。事务中止、同 scope 并发、重载前断点通过确定性同步点触发，不靠固定睡眠碰运气。不接生产 HTTP，不改附件 blob 格式，不混入 Bridge V2。

## 03 · React WASM：真提交确认与重载后继续写

> **任务：**修复 React 参考宿主的 IndexedDB CAS 与 WASM Revision 恢复，保持它作为对照，
> 不扩张为第二条产品线。依赖 01 的共享派发约束。
>
> **从这里查：**[`persist.ts`](../../app-react/src/hosts/web/persist.ts#L31-L52) 的 `cas()` 在
> 事务内比对 revision；但 [`load()`](../../app-react/src/hosts/web/persist.ts#L39-L41) 只返回
> `state` **把 revision 丢掉**，[`WasmEngine.initialize`](../../app-react/src/composer/WasmEngine.ts#L46-L58)
> 用 payload 创建 Bridge，而 [`BridgeCore`](../../crates/composer-bridge-protocol/src/lib.rs#L192-L218)
> 初始化 `persist_revision` 恒为零——重载后再写必然以 revision 0 起步。现有
> [`demo2-wasm`](../../app-react/verify/demo2-wasm.mjs#L95-L104) 验证了恢复后的读，没有验证
> 恢复后的下一次写。
>
> **核对备注（2026-12-01 已核实）：**原计划写的"put 后立即 resolve(true)"与现状有偏差——
> `persist.ts` 已有事务内 CAS；真缺口是 revision 在 `load` 处被丢弃、WASM 构造不接收
> revision、`BridgeCore` 恒从 0 起步（三条已逐一核实）。
>
> **完成标准：**（1）启动时从同一记录恢复 payload **和存储 revision**；已有数据重载后再编辑、
> 提交、再重载，两条提交和后续草稿均可恢复。（2）中止发生在 `put` 已发出但事务完成前时不能
> 报成功，连同 rejected Promise 都必须进入 Runtime 可恢复的失败路径，而非停在半完成的 effect
> 队列。（3）同 scope 两个宿主从旧 revision 写入，后提交者得冲突，不覆盖、不派发。（4）仅事务
> 成功才推进存储 revision；不把领域状态 revision 当成存储 revision，不用无数据/内存演示模式
> 掩盖失败。若更改 WASM 构造入口，同步更新 TS 声明、直接调用者与现有验证脚本。
>
> **验证：**跑受影响的 Bridge 原生测试和 [`wasm-smoke.mjs`](../../crates/composer-bridge-wasm/verify/wasm-smoke.mjs)，然后从 `app-react` 跑 `npm run typecheck` 和 `node verify/demo2-wasm.mjs`，覆盖首次落盘、重载后再写、真实事务中止和 CAS 冲突。保留 V1 现有 DTO 语义，不把本文任务改成 V2 切换。

## 04 · 一条命令：构建、浏览器回归和失败退出

> **任务：**给本地和 `.github/workflows/composer.yml` 一个共同的 Web 验证入口；新 checkout
> 不依赖校机目录、预先生成的 `vendor`、全局 npm 包或用户正在使用的 Edge。React workflow
> 保持独立，修正与共用工具链直接相关的不一致即可。
>
> **从这里查：**两个 [`build-e2e.sh`](../../build-e2e.sh) [入口](../../app-web/verify/build-e2e.sh)
> 使用绝对路径（`/d/yzd/composer-rust-3`）和会掩盖故障的管道；[`composer.yml`](../../../.github/workflows/composer.yml)
> 另写了一份构建流程，E2E 清单只有 island/taino-e2e/taino-menu/taino-attach，未跑
> `taino-idb`、`taino-network`、`taino-plugins`；[`composer-react.yml`](../../../.github/workflows/composer-react.yml)
> 选 Node 22，但 [React](../../app-react/package.json) 和 [island](../../lexical-island/package.json)
> 均声明 Node `>=24`。
>
> **核对备注（2026-12-01 已核实）：**三条线索属实（绝对路径、CI E2E 清单缺三套、
> Node 22 vs `>=24` 不一致）。
>
> **完成标准：**（1）主入口从自身路径解析项目位置，锁定 Node/包依赖与兼容的 wasm-bindgen
> CLI；生成本轮可追溯的产物，不使用遗留产物冒充绿灯。（2）支持指定一套浏览器用例做快验；
> 手动 CI 回归清单覆盖 taino 编辑、菜单、附件、IDB、网络、插件及 island。使用独立浏览器
> 上下文和测试目录，不终止系统浏览器进程。（3）构建或测试失败必定让入口非零退出，并指出
> 失败阶段；崩溃后也清理自己创建的资源。真实 OS 输入法保留人工矩阵；Chromium 的合成事件
> 通过不等于 IME 验收。
>
> **验证：**换到没有旧产物的隔离目录，实际执行一条成功的定向浏览器命令，并在隔离目录注入一次缺失输入或受控测试失败，证明退出码非零、没有复用旧 wasm。更新使用说明。不要把本任务扩成自动触发、打包发布或 CI 性能改造。

## 05 · README：当前状态与历史分开

> **任务：**让新人从根 README 找到项目定位、第一条可运行命令、主线和参考实现；归档内容不
> 改写。对运行能力只做有证据的声明。
>
> **从这里查：**[根 README](../../../README.md) 是简短想法；[Composer README](../../README.md)
> 仍写「传输为本地回环、当前状态仅存活于页面内存」，但 [OUT-020](../goal-log/outputs/OUT-020-idb-persist.md)
> 有正常刷新恢复的历史证据；[D015](../goal-log/decisions/D015-taino-integration.md) 解释
> taino 与 fallback，[Bridge V2 Phase A](composer-four-layer-model.md#L98-L114) 明确只定义类型、
> 未接运行链。不要用历史计划书的状态替代可执行代码。
>
> **核对备注（2026-12-01 已核实）：**Composer README「当前状态仅存活于页面内存」表述过时
>（E3c 后已有 IndexedDB 持久化路径），其余线索属实。
>
> **完成标准：**根 README 讲清「当前交付是 Composer 参考实现」和「长期方向是可验证、可恢复
> 的 harness」，链接到唯一当前状态页和验证入口；当前状态区分默认 textarea、Web taino 路径、
> Lexical fallback、React 参考线、Desktop 冒烟、真实 IME 与 Bridge V2 的验证深度。如果
> 01–04 未合入，写清限制，不把开发机路径或未实现的命令当公共指令。不重复维护静态测试数量，
> 不把历史结果标成当前 HEAD 的结果。
>
> **验证：**检查改动涉及的相对链接与当前 checkout 的命令入口；能执行的公开启动命令实际从文档声明的目录尝试一次。命令尚不可移植时明确限制，并链接 04，不编造可用性。

## 06 · Bridge V2 Phase B：证明旧数据可迁移

> **任务：**按 Bridge V2 Phase B 交付显式 domain/persistence/DTO 映射、`LegacyScopeStateV1`
> 迁移、版本闸门和 Golden JSON。用一个由旧版本实际产出并脱敏的固定快照证明完整恢复；本任务
> 不切换产品默认读写路径。
>
> **从这里查：**[原规格 §3.6](../notes/composer-bridge-v2-spec-original.md#L698-L739)、
> [Phase B](../notes/composer-bridge-v2-spec-original.md#L1891-L1902)、
> [Phase A 交付记录](../../../agent-runs/20261122T024105Z-bridge-v2-phase-a/result.md)。
> `composer-session-format` 不能引用 core；[现有 `decode`](../../crates/composer-session-format/src/envelope.rs#L29-L45)
> 会先完整反序列化 payload，未知版本如果碰巧带新形状可能先报解析错，要先判别信封头。
> Phase A 已报告 ACK 修复，复验而不是重写。
>
> **核对备注（2026-12-01 已核实）：**信封解码先整体 `serde_json::from_slice` 进
> `PersistedEnvelopeV1`、再查 format/version——未知版本带新形状时确实先报解析错，需先判别
> 信封头。ACK 修复已随 Phase A 落地（BM03b–g）。
>
> **完成标准：**（1）旧 fixture 保留草稿、submission 身份/数量/顺序、轮次、原格式确有的回执
> 及附件/引用 ID；不存在的回执或元数据不伪造，缺附件用 Missing，未解析引用保留身份。（2）
> 验证通过才允许写入独立的新位置，重试迁移不得损坏旧字节；迁移被打断、记录损坏或版本不支持
> 时都不写错数据。（3）新格式重新解码后比较关键业务状态，不以「反序列化不报错」当作等价。
> （4）V2 实际使用的请求/效果/回执 JSON 与独立 fixture 对比；同一套类型自我序列化再反序列化
> 不算跨端协议证明。已有有效 V1 调用者先保留。
>
> **验证：**运行 `composer-session-format`、`composer-bridge-protocol` 与 mapper 所在 crate 的定向测试；执行旧→新→恢复、迁移中断后重试、版本不支持且 payload 也不匹配、缺附件/引用的 fixture。报告旧记录来源及无法从旧格式还原的字段。

## 07 · Bridge V2 Phase C：贯通 taino Web 主线

> **任务：**在 06 的 codec/mapper 与 01–02 的落盘保证之上，将 taino Web 从纯文本路径接到
> 结构化内容。以用户操作的完整链为交付，而不是只提交几个接口。沿用
> [本地 taino 优先裁定](composer-four-layer-model.md#L80-L85)，对照
> [Phase C](../notes/composer-bridge-v2-spec-original.md#L1904-L1915)。Web 的 Rust 直调可以
> 用强类型 adapter，不为了证明 DTO 存在而强制做一次 JSON 往返；线上的持久格式与 Bridge 协议
> 仍各归各的模块。
>
> **完成标准：**（1）编辑器中输入两段带可表示格式的正文，并加入一个附件或引用；提交携带
> 按键当刻完整内容，不依赖上一条 `document-changed` 是否已送达。（2）恢复未提交草稿和已入
> outbox 的内容时，顺序、身份和已支持的格式不变；附件字节用 AssetStore 解析，不把对象 URL
> 或 blob 原始字节塞进状态 JSON；缺 blob 显示缺失且不伪造内容。（3）有旧记录的独立浏览器
> 上下文首次启动完成迁移，重载仍能编辑和提交；断在切换前能够安全重试。读到未知版本时明确
> 阻止覆盖。（4）中文组合中 Enter 不提交，旧保存确认不清除新草稿。Lexical、React、Desktop
> 不跟着切 V2；如果它们仍依赖旧接线，本任务不删。不得把任务 06 的 fixture 成功写成其他宿主
> 已迁移。
>
> **验证：**wasm32 构建、跑 taino 编辑器/附件/IDB/网络故障中直接相关的 E2E，实际执行旧记录迁移、延迟 edit 事件、缺 blob 和新稿不被清除场景。另注明合成 IME 与真实 OS IME 各自的验证状态。

## 08 · 设计任务：单个 Git 工作区的 Run 回滚

> **任务：**把 [根 README](../../../README.md) 的可回滚原则收成一份可执行设计，复用
> [`agent-runs` 的 Run ID 约定](../../../agent-runs/README.md)；本次只提交设计和最小验证
> 方案，不改真实用户工作区，不执行删除或回滚。
>
> **范围：**单仓、单次 Run、Git 跟踪文件的内容变更。说明执行前如何记录基线及工作区原有改动，
> 如何归因本次 Run 的变更、预览逆向修改，如何处理同文件同一行的并发修改。比较「隔离
> worktree 后交付 patch」和「直接在用户工作区记可逆变更」，选择一种默认路径，说明需要用户
> 判定的冲突。明确未跟踪文件、二进制、删除、外部副作用不在首轮承诺范围内；不允许
> `reset --hard` 或覆盖未知改动。
>
> **验收设计：**用临时仓库描述三条可自动化的用例及其断言：用户先改、Agent 后改，撤销后只留
> 用户改动；用户和 Agent 改同一处时明确报冲突且不写入；重复执行同一回滚不破坏已恢复状态。
> 交付时给出可运行的验收步骤、建议接口和剩余不能回滚的边界，不把设计验收写成实现已通过。
