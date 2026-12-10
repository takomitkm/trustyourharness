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
| Phase 9 | S1–S4 Scheme 插件迁移（POC 侧） | ✅ 完成（8 Scheme 插件 / 6 B 类能力 crate / adapter；host 16 tests、demo 32/32；adapter 1 test） | CI 48480248381 / 48482748498 / 48483924997 / 48489547139 / 48495749319 |
| Phase 11 | §13.4 跨语言对拍（Scheme 插件 vs Rust 插件行为保真） | ✅ 完成（word-count/slash-commands/file-completion 三插件同输入同结果；3 对拍测试 + demo 断言对齐） | CI 48518144823；host 19 tests、adapter 1、demo 32/32；main `273de20` |
| Phase 10 | S5 app-web 切换 + 删 Rust 插件 | ❌ 受阻并回滚（Steel 在 wasm32 运行时挂住，E2E 实证） | `docs/poc/07` §7.1；composer CI 48494338264 失败 / 48495102576 恢复绿 |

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
5. **按 ADR 0003 完成 S5**（解除阻塞后）：先修复 Steel wasm32 运行时 init 挂住（或换 wasm 友好 runtime），
   在 composer E2E 七套全绿后，再切 app-web 到 Scheme 插件并删除 5 个 Rust 插件 crate
   （现状/证据见 `docs/poc/07` §7.1）。