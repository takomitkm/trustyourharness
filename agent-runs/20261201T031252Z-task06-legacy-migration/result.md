# Run 结果报告：任务 06 — Bridge V2 Phase B：证明旧数据可迁移

## 做了什么

- **session-store crate**（be7ac88）：显式 domain↔persisted 映射（身份校验）、
  `LegacyScopeStateV1` 迁移（不伪造：缺附件 `Missing`、引用保留身份 + `unresolved`、
  `missing_fields` 如实报告）、信封**先判别头**再做版本闸门。
- **导入路径修正**（f489e20）：`Status`/`DeliveryResult`/`Receipt` 从 `composer_core::ids`
  导入（`state` 模块的 re-export 是私有的）。
- **V2 mapper**（7176283）：domain↔DTO 显式映射、回执身份校验、架构测试显式豁免 mapper。
- **迁移写路径**（e9813ec）：
  `migrate_and_verify`（写前验证：encode → decode → **整信封相等**，不以"不报错"当等价）；
  `migrate_legacy_file_to`（旧字节全程只读 → 验证通过才写 → 同目录临时文件 + rename →
  回读校验 + 旧字节未变断言）；同名临时文件路径可被中断重试覆盖。
- **fixture 取件工具**（881d8ba）：`.github/workflows/legacy-fixture-dump.yml` —— 用旧 commit
  的 app-web 构建，在 chromium 里真实操作页面后读出 IndexedDB 记录。

## 真实旧快照（来源与脱敏）

- **来源**：app-web commit `813038a54d68d3666bca30a4a8d7b2c1034bff14`（pre-Task-02；IDB 记录 =
  裸 `ScopeState` JSON 字符串）。GitHub Actions run `46592099896`（ubuntu/chromium）：
  页面真实走「提交 1（accepted）→ 提交 2（turn 活跃 → queued）→ 未提交草稿」，读出记录。
- **脱敏**：仅改 scope 名（`legacy-fixture-…` → `legacy-demo`）与三条示例文案；
  身份 / 数量 / 顺序 / 状态 / 轮次 / 时间戳字段保持原样。
- **无法从旧格式还原的字段**（迁移报告 `missing_fields`）：`asset_metadata`（名称/类型/大小/
  blob 引用）、`reference_details`（结构化 value）、`submission_receipt`（旧格式不存回执）、
  scope 级 `created_at_ms/updated_at_ms`。
- 该快照无附件/引用 → 报告 0 Missing（空集不伪造）；"缺附件/引用不伪造"由合成 fixture 覆盖
  （`assets_marked_missing ≥ 1` / `references_unresolved ≥ 1`）。

## 测试结果（全部 GitHub Actions；本机只做静态检查）

- GHA **46569264276 success**（session-store / 映射 / Golden fixture 阶段）
- GHA **46592099896 success**（旧版本 fixture 取件 workflow）
- GHA **46593591899 success**（本轮：workspace 全测 + 七套 E2E，含新迁移 / 原子写 /
  真实快照 / 中断重试 / 损坏不覆盖用例）
- 本机只做 `cargo check -p composer-session-format -p composer-session-store --tests`（通过；未跑测试）

## 已知问题 / 边界

- 迁移写路径是**库级能力**，未接运行链（任务 07 Phase C 之后才可能接线）；本任务按要求
  不切换产品默认读写路径，V1 调用者保留。
- 旧格式确实没有的字段不补造（见上 `missing_fields`）；附件内容/二进制不迁移。
- 迁移文件路径的原子性依赖同目录 rename（同一文件系统）；跨卷新位置不在本任务范围。