# 任务 07 · Bridge V2 Phase C：贯通 taino Web 主线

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

（原文出处：`components/chat-composer/docs/architecture/agent-improvement-plan.md` §07。）