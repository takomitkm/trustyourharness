# Trust Your Harness

构建更好的 agent 环境：**可验证、可恢复、可迁移**。

所有删除都换成回收站，所有修改用 git 形式或用 fs 解决可回滚。

## 当前交付

本仓库当前交付的是 **Composer 参考实现**——一套可验证、可恢复的聊天输入组件
（Shared Rust Core + 平台适配层 + 插件组合引擎），不是完整产品。

- **未完成事项与续跑入口（唯一权威）**：[docs/execution/NEXT.md](docs/execution/NEXT.md)
- **当前状态页**（唯一权威：做到什么 / 怎么跑 / 已知限制）：
  [components/chat-composer/docs/current-status.md](components/chat-composer/docs/current-status.md)
- **组件说明与目录**：[components/chat-composer/README.md](components/chat-composer/README.md)
- **改进任务集**（派发式，含每项完成标准与验证方式）：
  [components/chat-composer/docs/architecture/agent-improvement-plan.md](components/chat-composer/docs/architecture/agent-improvement-plan.md)
- **Agent 运行台账**（每次重大 Agent 操作一个 Run：原始指令 + 最终报告 + 对应 commit）：
  [agent-runs/](agent-runs/)

## 长期方向

会话存储（HSF 格式）与运行台账（agent-runs）是同方向的另两个零件：让 agent 的行为
**可复盘、可追责、可回滚**——每一步都留原始指令、最终报告和对应 commit。

## 相关仓库

- zcode 插件：https://github.com/zai-org/zcode-plugins
