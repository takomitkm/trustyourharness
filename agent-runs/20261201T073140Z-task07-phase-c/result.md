# Run 结果报告：任务 07 — Bridge V2 Phase C：贯通 taino Web 主线

## 做了什么

- **core**（9865641）：`Snapshot` 增加 `content: Option<ComposerContent>`（document 是唯一正文
  事实，`text` 是派生投影；旧记录 serde 默认 None，纯文本路径不变）；`Snapshot::from_content`。
- **runtime**：`Event::SubmitWith(Box<Snapshot>)` 与 `Submit` 共用交接路径（busy 模式 /
  空内容拒绝 / FM01 交接+空草稿同一次持久化）；新增回归用例证明"不依赖先前 Edit"。
- **新 crate `composer-taino-adapter`**：`document_from_taino`（段落 + 文本 + 标记；节点 ID
  按位置确定）与 `nodes_from_document`（恢复）；标记名用扩展的真实名字
  `strong`/`em`/`underline`/`strikethrough`/`code`；未支持块/行内按纯文本显式降级；
  空文本不生成零宽节点（CI 抓回的 hidden 编辑器根因）。
- **app-web**：
  - schema 加 Bold/Italic 扩展；`Mod-b`/`Mod-i` 直接用核心 `toggle_mark`（含撤销语义）；
  - Enter 与"发送"按钮改 `SubmitWith`：提交携带按键当刻完整内容；草稿 Edit 也带 content；
  - 恢复优先按 content 还原编辑器（失败退回纯文本）；
  - **持久化切 V2**：记录写 `<scope>:v2`（`{revision, state}`，state = V2 信封 JSON）；
    启动先读 v2；无 v2 则读旧键并 `migrate_and_verify` → 写新位置（旧字节只读、成功才用）；
    迁移写失败（被打断）→ 本次仍用迁移结果、下次启动可重试；**未知 format_version →
      阻断全部写入 + 运行时暂停，记录字节不变**；
  - **AssetStore**（DB v2 增 `assets` 仓库）：上传先按 asset id 存字节再通知台账；状态 JSON
    只留身份/元数据；恢复时按 id 查可用性，缺 blob 显示"缺失"徽标、availability Missing。
- **E2E**：taino 8a–8h（两段 + Ctrl+B/Ctrl+I 提交、立即提交、reload 后 outbox 保结构）；
  IDB 全套改为 v2 键并新增 8a–8f（迁移/重载/中断重试）与 9a–9c（未知版本阻断）；
  attach 8a–8e（字节入 AssetStore、状态 JSON 无标记字节、缺 blob 徽标、身份保留）。

## 测试结果（全部 GitHub Actions；本机只做静态检查）

- 46602962627 **fail** → adapter 猜错标记名（`bold`/`italic`，真实为 `strong`/`em`）——CI 抓回
- 46604101155 **fail** → `SubmitWith` 未被当作"提交"（4d/5a 红）+ E2E 8f 误期望 accepted（轮次活跃时应 queued）
- 46604816053 **fail** → 空草稿恢复生成零宽 text node → 第二标签页编辑器 hidden（pageA 超时）
- 46605976726 **success**（七套 E2E；结构化提交 + reload 结构保留）
- 46609019115 **fail** → E2E `waitRevision` 把 `min` 留在 Node 闭包，页面函数拿不到
- **46609798578 success**（七套 E2E 全过，含 V2 记录/迁移/未知版本/AssetStore/两标签页 CAS）
- **46637814420 success**（`?persist=slow` 慢回执：提交后 admitting 窗口内输入的新草稿不被迟到的确认清除）
- 本机静态：`cargo check`（workspace、wasm32、adapter tests）+ `node --check` + semgrep 循环规则

## 已知问题 / 边界

- **Lexical、React、Desktop 未切 V2**（按要求保留旧接线）；V1 调用者与 V1 DTO 保留。
- "旧保存确认不清除新草稿"：已补 `?persist=slow`（只延迟回执 1200ms，写仍是真写）+
  IDB E2E 10a–10c（提交后在 admitting 窗口继续输入 → 迟到确认不清除新草稿），46637814420 全绿。
  另有"写失败不清空"（IDB 6b）覆盖失败路径。
- 真实 OS IME 仍是人工矩阵；合成组合事件（Enter 不提交、宽限窗）已由 taino 3a/3b 覆盖。
- AssetStore 按 asset id 存字节；未做 blob 去重/hash 引用。附件节点不进文档正文（rail 面）。
- 迁移写路径仍是启动期单写（非事务化"切换读取路径"）；读路径切换以"v2 存在即读 v2"实现。