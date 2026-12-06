//! Phase 1：Scheme Runtime 选型的真实测试程序。
//!
//! 运行：`cargo run -p runtime-eval`（Linux/CI，需 libguile-3.0-dev）。
//! 产出：逐项 PASS/FAIL 与耗时；供 `docs/poc/03-SCHEME-RUNTIME-EVALUATION.md` 引用。
//!
//! 说明：
//! - Steel：真实 Rust embedding（Rust↔Scheme 双向、eval、redefine、错误、超时）。
//! - Guile：经 C shim 的真实 Rust embedding（eval、Rust→Scheme 调用、Scheme→Rust gsubr）。
//! - Chez / Racket：CLI 级探针（见 probes/run-probes.sh）；发行版无稳定 Rust 绑定。
//! - 本程序不把失败吞成 PASS：失败逐项打印，日志原样保留。

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::{Duration, Instant};

fn check(name: &str, f: impl FnOnce() -> Result<String, String>) {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(detail)) => println!("PASS  {name}  {detail}"),
        Ok(Err(detail)) => println!("FAIL  {name}  {detail}"),
        Err(_) => println!("FAIL  {name}  panic (see stderr)"),
    }
}

fn main() {
    println!("== runtime-eval (Phase 1) ==");
    println!(
        "target={} os={}",
        std::env::consts::ARCH,
        std::env::consts::OS
    );

    check("steel:init+eval+redefine", steel_embedding);
    #[cfg(all(target_os = "linux", feature = "guile"))]
    check("guile:embedding", guile_embedding);
    #[cfg(not(all(target_os = "linux", feature = "guile")))]
    println!(
        "SKIP  guile:embedding  (feature `guile` off; libguile dev headers unavailable on runner)"
    );

    check("steel:timings", steel_timings);
}

fn steel_embedding() -> Result<String, String> {
    use steel::steel_vm::engine::Engine;
    use steel::steel_vm::register_fn::RegisterFn;
    use steel::SteelVal;

    let mut engine = Engine::new();

    // 1) 运行时 define + 调用
    engine
        .run("(define (add1 x) (+ x 1))")
        .map_err(|e| format!("define failed: {e:?}"))?;
    let out = engine
        .call_function_by_name_with_args("add1", vec![SteelVal::IntV(41)])
        .map_err(|e| format!("call failed: {e:?}"))?;
    if out != SteelVal::IntV(42) {
        return Err(format!("add1(41) = {out:?}, expected IntV(42)"));
    }

    // 2) Rust -> Scheme：注册 Rust 闭包，由 Scheme 调用
    engine.register_fn("rust:double", |x: isize| x * 2);
    let vals = engine
        .run("(rust:double 21)")
        .map_err(|e| format!("rust:double failed: {e:?}"))?;
    let got = vals
        .last()
        .ok_or_else(|| "rust:double returned no values".to_string())?;
    if *got != SteelVal::IntV(42) {
        return Err(format!("rust:double 21 = {got:?}"));
    }

    // 3) 函数重定义（运行时自修改的最小形态）
    engine
        .run("(define (f x) (+ x 1))")
        .map_err(|e| format!("define f failed: {e:?}"))?;
    let a = engine
        .call_function_by_name_with_args("f", vec![SteelVal::IntV(10)])
        .map_err(|e| format!("f(10) failed: {e:?}"))?;
    engine
        .run("(define (f x) (+ x 2))")
        .map_err(|e| format!("redefine f failed: {e:?}"))?;
    let b = engine
        .call_function_by_name_with_args("f", vec![SteelVal::IntV(10)])
        .map_err(|e| format!("f(10) again failed: {e:?}"))?;
    if a != SteelVal::IntV(11) || b != SteelVal::IntV(12) {
        return Err(format!("redefine semantics: before={a:?} after={b:?}"));
    }

    // 4) Scheme 错误：返回 Err，宿主不崩溃
    let err = engine.run("(car 1)").unwrap_err();
    if err.to_string().is_empty() {
        return Err("error rendered empty".into());
    }

    // 5) 超时/无限循环：InterruptHandler 能打断
    use steel::steel_vm::interrupt::InterruptHandler;
    let mut loop_engine = Engine::new();
    let handler = InterruptHandler::new(&mut loop_engine, Duration::from_millis(300));
    let timed = handler.run_with_timeout(|| loop_engine.run("(define (loop) (loop)) (loop)"));
    if timed.is_err() {
        Ok("eval/双向/redefine/error/timeout all ok".into())
    } else {
        Err("infinite loop was not interrupted".into())
    }
}

fn steel_timings() -> Result<String, String> {
    use steel::steel_vm::engine::Engine;
    use steel::SteelVal;

    let t0 = Instant::now();
    let mut engine = Engine::new();
    let init = t0.elapsed();
    let t1 = Instant::now();
    engine
        .run("(define (inc x) (+ x 1))")
        .map_err(|e| format!("warmup failed: {e:?}"))?;
    let first = t1.elapsed();
    let t2 = Instant::now();
    for _ in 0..1000 {
        engine
            .call_function_by_name_with_args("inc", vec![SteelVal::IntV(1)])
            .map_err(|e| format!("call failed: {e:?}"))?;
    }
    let calls = t2.elapsed();
    Ok(format!(
        "init={init:?} first_eval={first:?} 1000_calls={calls:?}"
    ))
}

#[cfg(all(target_os = "linux", feature = "guile"))]
fn guile_embedding() -> Result<String, String> {
    use std::ffi::{CStr, CString};
    use std::os::raw::{c_char, c_long};

    extern "C" {
        fn poc_guile_init();
        fn poc_guile_eval_long(expr: *const c_char) -> c_long;
        fn poc_guile_eval_string(expr: *const c_char) -> *mut c_char;
        fn poc_guile_call_add(a: c_long, b: c_long) -> c_long;
        fn poc_guile_register_add();
        fn free(ptr: *mut std::os::raw::c_void);
    }

    let cstr = |s: &str| -> Result<CString, String> {
        CString::new(s).map_err(|e| format!("cstring: {e}"))
    };

    unsafe {
        // 必须在主线程初始化一次 Guile。
        poc_guile_init();
        let add_expr = cstr("(+ 1 2)")?;
        let v = poc_guile_eval_long(add_expr.as_ptr());
        if v != 3 {
            return Err(format!("guile (+ 1 2) = {v}"));
        }
        let string_expr = cstr("(string-append \"hello\" \"-guile\")")?;
        let s_ptr = poc_guile_eval_string(string_expr.as_ptr());
        if s_ptr.is_null() {
            return Err("guile string eval returned null".into());
        }
        let s = CStr::from_ptr(s_ptr).to_string_lossy().to_string();
        free(s_ptr as *mut _);
        if s != "hello-guile" {
            return Err(format!("guile string eval = {s:?}"));
        }
        // Rust -> Scheme：调用 Scheme 定义的 lambda
        let sum = poc_guile_call_add(20, 22);
        if sum != 42 {
            return Err(format!("guile call add(20,22) = {sum}"));
        }
        // Scheme -> Rust：注册 C 函数（由 Rust 侧链接进 shim）后从 Scheme 调用
        poc_guile_register_add();
        let rust_add_expr = cstr("(rust-add 2 3)")?;
        let v = poc_guile_eval_long(rust_add_expr.as_ptr());
        if v != 5 {
            return Err(format!("guile rust-add(2,3) = {v}"));
        }
    }
    Ok("eval/Rust->Scheme/Scheme->Rust ok".into())
}
