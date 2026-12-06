# 03 · Scheme Runtime Evaluation（Phase 1）

- **日期**：2026-12-07
- **分支**：`rewrite/scheme` @ `62889af`（证据 run 47697101740）
- **证据**：GitHub Actions `scheme-poc-eval.yml` run
  [47697101740](https://github.com/takomitkm/trustyourharness/actions/runs/47697101740) ✅ success；
  artifact `scheme-runtime-eval`（`runtime-eval.log`、`probes.log`）。
- **纪律**：本文件只报告真实跑过的结果。没有 dev header 的 Guile embedding 记为 SKIP，
  不写成 PASS；发行版 CLI 探针不等于 Rust embedding。

## 1. 候选与结论

| 候选 | 真实测试 | 结果 | 评价 |
|---|---|---|---|
| **Steel 0.8.3（steel-core crate，lib 名 `steel`）** | `cargo run -p runtime-eval` 的 Steel embedding 测试 | **PASS**：初始化 + `eval` + Rust→Scheme + Scheme→Rust 注册调用 + 函数重定义 + Scheme 错误不崩宿主 + 无限循环被 `InterruptHandler` 打断 | **选为 POC Runtime**。纯 Rust、可 embed、双向 FFI 可用、MIT/Apache-2.0、API 在 1.0 前可能变化但已有明确 embedding 测试 |
| Guile 3（C shim via `cc`） | 同一二进制中 `guile` feature 的 C shim；当前 ubuntu-latest 缺 `libguile.h` | **SKIP / 不可验证**：包探测只看到 `libguile-3.0.so.1`，没有 dev 头文件；feature 关闭，不伪称 PASS | 可作为后续 C FFI 备选；本次 POC 不选。要评估须提供带 dev headers 的环境 |
| Chez Scheme | CLI 探针（非 embedding） | 部分通过：`eval`/macro 输出 42 / `macro-ok` ×2；错误探测脚本自身的 `(error "boom")` 参数写法触发编译警告，不是 embedding 失败，也不算通过 | 缺稳定 Rust embedding crate；CLI 探针不能证明 Rust 集成。不选 |
| Racket | CLI 探针（非 embedding） | 通过：42 / `macro-ok` ×2 / `caught-error` | 生态成熟但 embedding 路径不是当前 Rust workspace 的轻量选择；CLI 通过不等于 Rust embedding。不选 |

**ADR**：见 [`../adr/0001-scheme-runtime-selection.md`](../adr/0001-scheme-runtime-selection.md)。本次选择
**Steel 0.8.3** 作为 POC 的 Scheme Runtime；不选 Guile/Chez/Racket 的理由是"当前缺少可复现的
Rust embedding 证据"，不是语言能力比较。

## 2. Steel embedding 证据（原样摘录）

```text
PASS  steel:init+eval+redefine  eval/双向/redefine/error/timeout all ok
SKIP  guile:embedding  (feature `guile` off; libguile dev headers unavailable on runner)
PASS  steel:timings  init=1.233904903s first_eval=1.4284ms 1000_calls=929.847µs
```

完整日志：`poc/eval/runtime-eval.log`（artifact）。逐项含义：

1. `Engine::new()` 成功初始化。
2. `engine.run("(define (add1 x) (+ x 1))")` + `call_function_by_name_with_args` 返回 `IntV(42)`。
3. `engine.register_fn("rust:double", |x: isize| x * 2)` → Scheme 调 `(rust:double 21)` 返回 42。
   （Rust→Scheme 调用与 Scheme→Rust 回调均真实发生。）
4. 重定义 `f`：先返回 11，重定义后返回 12（运行时自修改的最小形态）。
5. `(car 1)` 返回 `Err(SteelErr)`，Rust host 未 panic。
6. `InterruptHandler`（300ms）打断无限循环，`run` 返回 `Err`。
7. 性能初测：init 1.23s、首次 eval 1.43ms、1000 次函数调用合计 0.93ms（单次约 0.93µs）。
   样本量小（单次 init / 1000 次调用），属于**初步测量**，不作性能结论。

## 3. Guile / Chez / Racket 证据（原样摘录）

`probes.log` 关键部分：

```text
== embedded libraries ==
	libguile-3.0.so.1 (libc6,x86-64) => /usr/lib/x86_64-linux-gnu/libguile-3.0.so.1
== package files (libs/headers) ==
-- guile-3.0
-- libguile-3.0-dev
-- chezscheme
-- racket
/usr/lib/x86_64-linux-gnu/libracketcs.a
== chez CLI probe ==
42
macro-ok
macro-ok
Warning in compile: possible incorrect argument count in call (error "boom") at line 5, char 51 of /tmp/chez-probe.scm
caught-error#<void>
== racket CLI probe ==
42
macro-ok
macro-ok
caught-error
```

解释：
- Guile：运行库在、dev 头文件不在 → `build.rs` 在 Linux 也只打印
  `cargo:rustc-env=POC_GUILE_SHIM=disabled`，C shim 不编译；二进制打印 SKIP。
- Chez：`42` 和两次 `macro-ok` 是 CLI 探针真实输出；错误探测告警源于探针脚本的
  `(error "boom")` 在该 Chez 版本不按预期抛异常（不是 Rust 集成失败），因此不作为 embedding 证据。
- Racket：CLI 探针三项通过；同样只证明语言可用，不证明 Rust embedding。

## 4. 许可证与分发

| Runtime | 许可证证据 | 备注 |
|---|---|---|
| Steel | crate 元数据 `license = "MIT OR Apache-2.0"`；上游 README 自称 "An embeddable and extensible scheme dialect built in Rust"，并提示 1.0 前 API 可能变化 | 与本项目 GPL-3.0-only 兼容（Apache-2.0 / MIT 可再分发） |
| Guile | GNU Guile 是 GPL 系列（运行库/头文件需单独审计） | 需要 dev headers 的环境才能实证；未在本 POC 定选 |
| Chez / Racket | 发行版/CLI 探针，未做 license 与打包审计 | 不作为本次候选结论依据 |

## 5. WASM/隔离说明

- Steel POC 是**原生 Rust embedding**；本次不做 WASM 路线（任务书 §14：先证明原生架构成立）。
- `InterruptHandler` 能打断无限循环，这是**执行中断**，不是沙箱隔离。
- `Engine::new_sandboxed()` 在 Steel 源码存在（禁用 dylib 加载），但本 POC 未做不可信插件
  隔离验证；不能宣称"支持不可信 Plugin"。

## 6. 失败与修复记录

1. 第一次 eval workflow `47696312377`：安装步骤 `libguile-3.0-dev` 不存在 → 整 job FAIL。
   修复：探测并用 `apt-cache show` 逐个安装可包；缺 Guile headers 不阻塞 Steel 证据。
2. 随后一次 workflow `47696589345`：job 表面 success，但 `runtime-eval.log` 里 C 编译
   `fatal error: libguile.h: No such file or directory`（管道没设 `pipefail`，且 build 未 gate）。
   这是**假绿**：货物成功被当成证据。
   修复：`cc` 改 optional `guile` feature、build.rs 按 feature gating；所有 `| tee` 前加
   `set -o pipefail`；Chez 探针宏语法修正。
3. 最终 run `47697101740` 的 artifact 才是本评估采用的证据。

## 7. 结论与下一步

- Steel 0.8.3 满足 POC-01/02/03/04 的最小能力要求，并有初步时间测量。
- 下一步进入 Phase 2（Minimal Host），新增独立 crate（不并入任何既有 crate），
  封装 `Engine` 生命周期、eval、Rust↔Scheme 双向调用、错误/超时。
- Guile/Chez/Racket 保留在评估文档中；若后续要正式选型，需要带 dev headers 的独立验证。