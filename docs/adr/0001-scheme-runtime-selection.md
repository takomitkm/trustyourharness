# ADR 0001 — Scheme Runtime 选择：Steel（POC 阶段）

- **状态**：Accepted for POC only
- **日期**：2026-12-07
- **背景**：TrustYourHarness 2.0 需要 Scheme 作为主要扩展语言；任务书要求至少调查
  Guile / Chez / Racket，并以真实 Rust embedding 证据决定，不按语言特性表选。
- **证据**：`docs/poc/03-SCHEME-RUNTIME-EVALUATION.md`；GitHub Actions run 47697101740 artifact。

## 决策

POC 阶段采用 **Steel 0.8.3**（`steel-core` crate，lib 名 `steel`）。

## 理由

1. 唯一在当前 CI 中完成真实 Rust embedding 全链路的候选：初始化、eval、Rust→Scheme 注册调用、
   Scheme→Rust 回调、函数重定义、错误返回、超时中断。
2. 纯 Rust 实现，crate 形式接入，不需要系统级 dev headers；许可证 MIT / Apache-2.0。
3. 初步测量可复跑（init 1.23s、first eval 1.43ms、1000 calls 0.93ms）；不作性能承诺。

## 备选为何不选

- **Guile**：当前 runner 只有 `libguile-3.0.so.1`，没有 `libguile-3.0-dev`；C shim 无法编译，
  embedding 为 SKIP。不是语言否定，是证据不足。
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
- 提供带 `libguile.h` 的 CI 环境并跑通 Guile embedding；
- 出现稳定的 Chez/Racket Rust embedding crate并完成同口径测试；
- Steel 0.8.x 在目标平台（Windows/WASM）出现不可接受的兼容问题。