# MASTER-PLAN — TrustYourHarness 2.0 POC 执行总表

- **唯一执行任务总表**；详细证据在 `docs/poc/` 与 `agent-runs/`。
- **分支**：Phase 0–7 在 `rewrite/scheme`；12-07 用户确认后 fast-forward 转主线
  （`main`），随后 `rewrite/scheme` 本地+远端已删除

| 阶段 | 内容 | 状态 | 证据 |
|---|---|---|---|
| Phase 0 | Repository Audit | ✅ 完成 | `docs/poc/00`–`02`；CI 47690323242 / 47690327474 |
| Phase 1 | Scheme Runtime Evaluation | ✅ 完成（Steel 选定；Guile 3.0.7 在 ubuntu-22.04 专用 job 真实 embedding PASS） | `docs/poc/03`；ADR 0001；run 47706188152 `eval`/`eval-guile-2204` |
| Phase 2 | Minimal Scheme Host | ✅ 完成 | `poc/eval/host`；`cargo test -p scheme-host` |
| Phase 3 | Core Capability Binding | ✅ 完成 | `poc/eval/markdown-core`；POC-05 PASS |
| Phase 4 | Plugin System | ✅ 完成（2 插件/依赖/生命周期/清理） | `poc/eval/plugins`；POC-07/08 PASS |
| Phase 5 | Emacs-like Object System | ✅ 完成（Function/Command/Hook/Advice/Mode/Reflection） | `poc/eval/host`；POC-06/09–13 PASS |
| Phase 6 | Self-modification | ✅ 完成（Candidate/Validate/Activate/Rollback/Audit） | POC-15/16 PASS |
| Phase 7 | POC Evaluation | ✅ 完成（17/17 checks + bench + 故障注入 + 边界审计） | `docs/poc/05`、`06`；run 47706188152 `phase2` |
| Phase 8 | Scheme ↔ Rust 边界表 + 插件层方针 | ✅ 完成（逐项归属表 + DSH 插件逐个判定 + 迁移顺序） | `docs/poc/07`；ADR 0003 |

## 当前判定

```text
POC: GO（最小闭环通过）
Production migration: 未开始；先解决文档 06 §E 的隔离/对比/接入问题
```

## 下一步（尚未排期）

1. Guile 已在 ubuntu-22.04 专用 job 复测 PASS；若考虑生产化，需评估系统依赖与 GPL 分发审计。
2. 不可信插件隔离方案选型（进程/WASM/受限 Engine）。
3. 与 Composer 运行链的 adapter 设计（不合并既有 crate）。
4. WASM 路线单独立项评估。
5. **按 ADR 0003 把 DSH 插件形态逐个做成 Scheme 插件**（顺序见 `docs/poc/07` §7：
   S1 Host 补 6 个 DSH 对等绑定 + 模型可见工具服务 → S2 `word-count`/`slash-commands`/`file-completion`
   → S3 `attachment-tools`/`deja-search` → S4 接入 Composer 运行链 → S5 Rust 插件是否退休**待用户拍板**）。