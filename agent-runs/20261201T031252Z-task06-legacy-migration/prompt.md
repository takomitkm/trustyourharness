# 任务 06 · Bridge V2 Phase B：证明旧数据可迁移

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

（原文出处：`components/chat-composer/docs/architecture/agent-improvement-plan.md` §06。）