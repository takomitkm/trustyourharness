# ADR 0001 — Scheme Runtime 选择：Steel（POC 阶段）

- **状态**：Accepted for POC only
- **日期**：2026-12-07
- **背景**：TrustYourHarness 2.0 需要 Scheme 作为主要扩展语言；任务书要求至少调查
  Guile / Chez / Racket，并以真实 Rust embedding 证据决定，不按语言特性表选。
- **证据**：`docs/poc/03-SCHEME-RUNTIME-EVALUATION.md`；GitHub Actions run 47706188152
  （`eval`、`eval-guile-2204`、`phase2` 三个 job）。

## 决策

POC 阶段采用 **Steel 0.8.3**（`steel-core` crate，lib 名 `steel`）。

## 理由

1. Steel 完成真实 Rust embedding 全链路：初始化、eval、Rust→Scheme 注册调用、
   Scheme→Rust 回调、函数重定义、错误返回、超时中断。Guile 3.0.7 也在 ubuntu-22.04
   专用 job 完成同类 embedding（PASS），但 Steel 的纯 Rust、无系统头文件依赖更适合 POC 默认路径。
2. 纯 Rust 实现，crate 形式接入，不需要系统级 dev headers；许可证 MIT / Apache-2.0。
3. 初步测量可复跑（init 1.99s、first eval 2.22ms、1000 calls 1.45ms）；不作性能承诺。

## 备选为何不选

- **Guile**：在 ubuntu-22.04 + `guile-3.0-dev` 专用 job 完成真实 embedding
  （eval、Rust→Scheme、Scheme→Rust 全 PASS）；未选是因为需要系统级 dev headers 与手写
  C shim 的部署成本，不是语言能力问题。
- **Chez**：CLI 探针可用，但没有稳定 Rust embedding crate；CLI 通过不等于嵌入成立。
- **Racket**：CLI 探针通过、生态成熟，但没有本次可复用的轻量 Rust embedding 路径；
  CLI 通过不等于嵌入成立。

## 后果

- POC 的 Scheme Runtime 包装层以 Steel `Engine` 为基础，但保持在独立 crate 内，
  避免把 API 绑定到现有 Core。
- Steel 自述 1.0 前 API 可能变化；正式迁移前需要再评估版本锁定/升级策略。
- `InterruptHandler` 与 `new_sandboxed()` 不等于安全沙箱；不可信插件隔离仍是未解决问题。

## 复核条件

若出现下列任一情况，应重开本 ADR：
- 需要把 Guile 作为生产 Runtime（部署环境可接受系统级 dev headers 与 C shim 维护）；
- 出现稳定的 Chez/Racket Rust embedding crate并完成同口径测试；
- Steel 0.8.x 在目标平台（Windows/WASM）出现不可接受的兼容问题。