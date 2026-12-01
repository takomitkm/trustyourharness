# Run 结果报告：任务 01 — 共享 Runtime 提交确认后才派发

## 失效模式清单（写测试前定，writing-tests 阶段 1）

| # | 失效类别 | 机制 | 注入手段 | 观察什么 | 绑定用例 |
|---|---|---|---|---|---|
| 1 | 写未提交就派发 | dirty 分支同批 `[Persist, Deliver]`，Host 按序先执行 Deliver，Persisted{ok=false} 在下一轮才处理 | persist() 返回 false + queued/Rejected 台账 | deliver() 调用次数=0 | task01_*_zero_when_persist_fails |
| 2 | 写成功才派发（基线） | 同上但 persist 成功 | persist() 返回 true | deliver() 恰好一次 + 状态 Accepted | task01_*_exactly_once_when_persist_succeeds |
| 3 | 假绿陷阱 | Submit 路径 persist 失败已置 paused，pump 提前返回掩盖 bug | 不走 Submit，手工构造台账 | 见 #1 用例确实红 | 测试设计说明已记录 |

## 修复（语义/副作用/跨平台自查）

`composer-runtime/src/lib.rs` dirty 分支：**只 emit Persist，不再同批 pump**。
派发统一推迟到 `Persisted { ok: true }` 分支（该分支原有 pump 调用）——
写未确认时不发、失败时不发，跨所有 dirty 路径（Submit/EndTurn/Retry/Restore/Flush）一致。
非目标平台行为不变（纯 Rust 逻辑，无平台分支）。

## 验证证据（全部走 GitHub Actions；本机只做静态检查）

- **红（未修复代码）**：校机 `cargo test -p composer-host --test task01_dispatch_gate`
  → 4/4 失败（早期版本）；修好测试夹具后 2/2 失效模式用例在 revert-check 分支上红
  （`end_turn_dispatch_zero` / `retry_dispatch_zero` FAILED，成功路径 2 个绿）。
- **绿（修复后）**：GitHub Actions run **46550729990**（headSha=9cc3be8）`conclusion: success`，
  `Workspace Rust tests` 步骤绿，四个 task01 用例逐条 `ok`。
- **revert-fix 校准**：临时分支回退修复→校机跑同一套件→2 个写失败用例红，
  恢复修复→GHA 全绿。红绿闭环成立。
- **CI 附带修复**：`composer.yml` 加 wasm guest 构建步骤（原 workspace tests 因缺
  `wasm_demo_guest.wasm` 6 红，属 fixture 缺失，非本次修复引入）；预检
  `precheck_workflows.py` PASS（10 run blocks，0 warning）。

## 已知问题 / 边界

- 任务 02/03（Web/React 真落盘 CAS）未做——本任务只保证共享 Runtime 的派发闸门，
  不证明 IndexedDB 事务语义。
- 真实 OS IME 矩阵不在本任务范围。
- CI 的 E2E 步骤在 run 46550729990 中同样全绿（一个 job 内顺序执行）。
