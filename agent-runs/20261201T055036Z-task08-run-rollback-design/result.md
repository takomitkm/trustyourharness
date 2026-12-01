# Run 结果报告：任务 08 — 单工作区 Run 回滚设计

## 交付

`components/chat-composer/docs/architecture/run-rollback-design.md`（commit 7f743ea）：

- **两条路径比较**：隔离 worktree + patch 交付 vs 就地变更 + Run 基线快照；选就地+基线为
  默认路径（agent 必须看到用户未提交改动），worktree 保留为高风险场景 opt-in。
- **机制**：Run 开始 `git status --porcelain -z` 记录已跟踪改动与未跟踪清单，对每个将改动
  的跟踪文件用 `git hash-object -w` 存工作区当前内容为基线；Run 期间写前登记 pre-image；
  收尾按"基线 vs HEAD vs 当前"三类判定归因。
- **同行冲突**：`git merge-file` 三方合并（base=Run 基线、current=当前、target=基线）；
  冲突不写入、报 `conflicts[]` 交用户逐条判定，绝不猜测。
- **幂等**：已回滚文件（当前 == 基线）重复 revert 判 `noop` 跳过。
- **验收设计（三条可自动化 + 一条负面）**：用户先改/Agent 后改→撤销只留用户改动且逐字节；
  同行并发→报冲突且不写入；重复回滚→`noop` 计数==全部文件且哈希不变；回滚前后未跟踪文件
  清单不变。
- **边界**：未跟踪文件只登记不接管；二进制只整文件回滚；删除按内容变更处理、重命名语义
  恢复不承诺；外部副作用不可回滚；禁止 `reset --hard`。

## 测试结果

无（设计交付，按要求不含实现；本机只做文档检查）。文档未宣称任何回滚能力已落地。

## 已知问题 / 边界

- 仅设计：`run-baseline` CLI 未实现，三条验收用例未跑。
- 依赖未来的工具层接线（Agent 写文件前调 `run-baseline note`）。