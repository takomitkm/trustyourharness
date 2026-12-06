# 03 · Scheme Runtime Evaluation（Phase 1）

- **日期**：2026-12-07
- **分支**：`rewrite/scheme` @ `4164de9`（证据 commit；文档更新 `872e1da`）
- **证据**：GitHub Actions `scheme-poc-eval.yml` run
  [47706188152](https://github.com/takomitkm/trustyourharness/actions/runs/47706188152) ✅ success；
  artifact `scheme-runtime-eval`（`runtime-eval.log`、`probes.log`）与
  `scheme-runtime-eval-guile`（`runtime-eval-guile.log`、`guile-packages.log`）。
- **纪律**：本文件只报告真实跑过的结果。Guile embedding 在 ubuntu-22.04 专用 job 中真实 PASS；
  ubuntu-latest 主 `eval` job 没有 dev headers 时明确记 SKIP，不把 SKIP 当 PASS；
  发行版 CLI 探针不等于 Rust embedding。

## 1. 候选与结论

| 候选 | 真实测试 | 结果 | 评价 |
|---|---|---|---|
| **Steel 0.8.3（steel-core crate，lib 名 `steel`）** | `cargo run -p runtime-eval` 的 Steel embedding 测试 | **PASS**：初始化 + `eval` + Rust→Scheme + Scheme→Rust 注册调用 + 函数重定义 + Scheme 错误不崩宿主 + 无限循环被 `InterruptHandler` 打断 | **选为 POC Runtime**。纯 Rust、可 embed、双向 FFI 可用、MIT/Apache-2.0、API 在 1.0 前可能变化但已有明确 embedding 测试 |
| Guile 3（C shim via `cc`） | ubuntu-22.04 专用 job：`guile-3.0-dev` 3.0.7 + `--features guile`；C shim `poc_guile_*` | **PASS**：`PASS guile:embedding eval/Rust->Scheme/Scheme->Rust ok`。真实初始化、`scm_c_eval_string` eval、Rust→Scheme lambda 调用、Scheme→Rust `rust-add` 回调；run 47706188152 `eval-guile-2204` | 技术上可行，但需要系统级 dev headers + 手写 C shim；POC 优先纯 Rust/无系统依赖的 Steel，故不选 Guile |
| Chez Scheme | CLI 探针（非 embedding） | 部分通过：`eval`/macro 输出 42 / `macro-ok` ×2；错误探测脚本自身的 `(error "boom")` 参数写法触发编译警告，不是 embedding 失败，也不算通过 | 缺稳定 Rust embedding crate；CLI 探针不能证明 Rust 集成。不选 |
| Racket | CLI 探针（非 embedding） | 通过：42 / `macro-ok` ×2 / `caught-error` | 生态成熟但 embedding 路径不是当前 Rust workspace 的轻量选择；CLI 通过不等于 Rust embedding。不选 |

**ADR**：见 [`../adr/0001-scheme-runtime-selection.md`](../adr/0001-scheme-runtime-selection.md)。本次选择
**Steel 0.8.3** 作为 POC 的 Scheme Runtime。Guile 3.0.7 也完成了真实 Rust embedding（见 §3.1），
但它需要系统级 dev headers 和手写 C shim；Steel 是纯 Rust crate、无系统依赖，POC 取舍选 Steel。
Chez/Racket 仍只有 CLI 探针，没有可复现的 Rust embedding 证据。

## 2. Steel embedding 证据（原样摘录）

```text
PASS  steel:init+eval+redefine  eval/双向/redefine/error/timeout all ok
SKIP  guile:embedding  (feature `guile` off; libguile dev headers unavailable on runner)
PASS  steel:timings  init=1.990834451s first_eval=2.224979ms 1000_calls=1.451409ms
```

（以上来自主 `eval` job；Guile 的 PASS 来自独立的 `eval-guile-2204` job，见 §3.1。）

完整日志：`poc/eval/runtime-eval.log`（artifact）。逐项含义：

1. `Engine::new()` 成功初始化。
2. `engine.run("(define (add1 x) (+ x 1))")` + `call_function_by_name_with_args` 返回 `IntV(42)`。
3. `engine.register_fn("rust:double", |x: isize| x * 2)` → Scheme 调 `(rust:double 21)` 返回 42。
   （Rust→Scheme 调用与 Scheme→Rust 回调均真实发生。）
4. 重定义 `f`：先返回 11，重定义后返回 12（运行时自修改的最小形态）。
5. `(car 1)` 返回 `Err(SteelErr)`，Rust host 未 panic。
6. `InterruptHandler`（300ms）打断无限循环，`run` 返回 `Err`。
7. 性能初测：init 1.99s、首次 eval 2.22ms、1000 次函数调用合计 1.45ms（单次约 1.45µs）。
   样本量小（单次 init / 1000 次调用），属于**初步测量**，不作性能结论。

## 3. Guile / Chez / Racket 证据（原样摘录）

### 3.1 Guile 3：真实 Rust embedding（ubuntu-22.04 专用 job）

`eval-guile-2204` job 安装 `guile-3.0-dev` 3.0.7（头文件
`/usr/include/guile/3.0/libguile.h`），`build.rs` 在 `--features guile` 下编译
`c/guile_shim.c` 并链接 `guile-3.0`。关键日志：

```text
GUILE_DEV=available
...
PASS  guile:embedding  eval/Rust->Scheme/Scheme->Rust ok
```

覆盖的真实调用链：

1. `poc_guile_init()` → `scm_init_guile()`：Guile 在 Rust 进程主线程初始化。
2. `scm_c_eval_string("(+ 1 2)")` → `3`。
3. `scm_c_eval_string("(string-append \"hello\" \"-guile\")")` → `hello-guile`。
4. Rust → Scheme：`poc_guile_call_add(20, 22)` 调用 Scheme lambda → `42`。
5. Scheme → Rust：`poc_guile_register_add()` 注册 C gsubr；Scheme `(rust-add 2 3)` → `5`。

这是 Rust 通过 C ABI/shim **嵌入** Guile，不是 subprocess/CLI 冒充。未选为 POC Runtime 的
原因是需要系统级 dev headers + 手写 C shim 的部署成本，不是能力缺失。

### 3.2 Chez / Racket CLI 探针（非 embedding）

`probes.log` 关键部分（主 `eval` job，ubuntu-latest）：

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
- Guile：主 `eval` job 只有运行库、没有 dev 头文件，所以该 job 打印 SKIP；真实 PASS 见 §3.1。
- Chez：`42` 和两次 `macro-ok` 是 CLI 探针真实输出；错误探测告警源于探针脚本的
  `(error "boom")` 在该 Chez 版本不按预期抛异常（不是 Rust 集成失败），因此不作为 embedding 证据。
- Racket：CLI 探针三项通过；同样只证明语言可用，不证明 Rust embedding。

## 4. 许可证与分发

| Runtime | 许可证证据 | 备注 |
|---|---|---|
| Steel | crate 元数据 `license = "MIT OR Apache-2.0"`；上游 README 自称 "An embeddable and extensible scheme dialect built in Rust"，并提示 1.0 前 API 可能变化 | 与本项目 GPL-3.0-only 兼容（Apache-2.0 / MIT 可再分发） |
| Guile | GNU Guile 是 GPL 系列（运行库/头文件需单独审计） | 已完成真实 embedding（§3.1），但本 POC 未定选；分发前需单独审计 |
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
3. run `47705259711`：`eval-guile-2204` job 编译失败，Rust 报 `E0599`（`as_ptr` on `!`）与
   `E0277`（`?` on `CString`），原因是 `cstr` 闭包未声明 `Result` 返回类型且调用处把
   `CString` 当可 `?` 对象。修复：闭包显式返回 `Result<CString, String>`，每个表达式先绑定
   `CString` 再取 `as_ptr()`（commit `4164de9`）。
4. 最终 run `47706188152`：`eval`、`phase2`、`eval-guile-2204` 三个 job 全部 success；
   Guile 专用 job 真实打印 `PASS guile:embedding`，本评估采用的证据。

## 7. 结论与下一步

- Steel 0.8.3 满足 POC-01/02/03/04 的最小能力要求，并有初步时间测量。
- Guile 3.0.7 在 ubuntu-22.04 + `guile-3.0-dev` 的专用 job 完成真实 Rust embedding（PASS：
  eval、Rust→Scheme、Scheme→Rust）；未选是因为部署需要系统级 dev headers 与手写 C shim。
- Chez/Racket 仍只有 CLI 探针，不能作为 Rust embedding 证据。
- Phase 2 起进入 Minimal Host（见 [`04-POC-IMPLEMENTATION.md`](./04-POC-IMPLEMENTATION.md)）。