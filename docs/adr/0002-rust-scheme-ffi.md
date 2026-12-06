# ADR 0002 — Rust–Scheme FFI 与 Host 对象系统边界（POC）

- **状态**：Accepted for POC only
- **日期**：2026-12-07
- **证据**：`poc/eval/host/src/lib.rs`、`poc/eval/host/src/registry.rs`、`docs/poc/05-POC-RESULTS.md`

## 决策

1. **数据映射**：Rust ↔ Scheme 的参数/返回值走 Steel 的 `FromSteelVal` / `IntoSteelVal`；
   POC 只使用 String / Integer / Boolean / 函数值（`SteelVal`）的组合，不把 Rust 裸指针交给 Scheme。
2. **函数值跨边界**：Rust 通过 `Engine::extract_value` 取 Scheme 函数值，再作为 `SteelVal` 参数
   传给 advice；函数值只在同一 Engine 生命周期内使用。
3. **注册表由 Host 管理**：Function/Command/Hook/Advice/Mode 元数据在 Rust `Registry`
   （内部 `Arc<Mutex<...>>`）；Scheme 通过 `core:register-*` 声明，不直接改 Rust 内部结构。
4. **插件隔离**：每个插件源码在同一 Engine 中 eval；卸载用错误 stub 覆盖函数，不宣称
   “内存级完全卸载”；不使用/不模拟安全沙箱。
5. **候选验证隔离**：`Engine::new_sandboxed()` 仅用于候选源码验证，不用于不可信插件执行。

## 后果

- 优点：无自研 FFI 桥、无跨语言 GC 句柄手工管理；POC 可在纯 Rust + Steel 内闭环。
- 风险：Steel 0.8.x API 在 1.0 前可能变化；函数值跨 Engine 不可持有（POC 按名称/同 Engine 调用）；
  注册表为内存态，未设计持久化/并发。
- 不等于：不是安全沙箱证明；不覆盖大对象/二进制/SIMD/并发调用。

## 复核条件

- 若引入不可信插件，必须重新设计隔离与 Capability 授权（进程/WASM）。
- 若需要跨 Engine/跨线程调用，需重新设计句柄与生命周期。