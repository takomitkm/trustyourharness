//! Minimal Scheme Host（Phase 2）：只封装 Steel Engine，不合并/改写任何既有模块。
//! 职责：eval、注册 Rust 函数、调用 Scheme 函数、错误隔离、超时。

use std::time::Duration;

use steel::rvals::{FromSteelVal, IntoSteelVal, SteelVal};
use steel::steel_vm::engine::Engine;
use steel::steel_vm::interrupt::InterruptHandler;
use steel::steel_vm::register_fn::{RegisterFn, Wrapper};

#[derive(Debug)]
pub struct HostError(String);

impl std::fmt::Display for HostError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for HostError {}

pub struct SchemeHost {
    engine: Engine,
}

impl SchemeHost {
    pub fn new() -> Self {
        Self { engine: Engine::new() }
    }

    /// 运行时求值；返回最后一个值（无值返回 void）。
    pub fn eval(&mut self, source: &str) -> Result<SteelVal, HostError> {
        let values = self
            .engine
            .run(source.to_string())
            .map_err(|e| HostError(format!("eval: {e:?}")))?;
        Ok(values.into_iter().next_back().unwrap_or(SteelVal::Void))
    }

    /// 注: 类型由 Steel 的 IntoSteelVal/FromSteelVal 决定，POC 的 DTO 映射在 binding 层。
    pub fn register_fn<Args, Ret, F>(&mut self, name: &'static str, func: F) -> &mut Self
    where
        Engine: RegisterFn<F, Wrapper<Args>, Ret>,
    {
        self.engine.register_fn(name, func);
        self
    }

    pub fn register_value(&mut self, name: &str, value: SteelVal) -> &mut Self {
        self.engine.register_value(name, value);
        self
    }

    pub fn call<T: FromSteelVal>(&mut self, name: &str, args: Vec<SteelVal>) -> Result<T, HostError> {
        let value = self
            .engine
            .call_function_by_name_with_args(name, args)
            .map_err(|e| HostError(format!("call {name}: {e:?}")))?;
        T::from_steelval(&value).map_err(|e| HostError(format!("convert {name}: {e:?}")))
    }

    /// 在限定时间内求值；超时返回 Err（不杀进程）。
    pub fn eval_with_timeout(&mut self, source: &str, timeout: Duration) -> Result<SteelVal, HostError> {
        let guard = InterruptHandler::new(&mut self.engine, timeout);
        guard.run_with_timeout(|| self.eval(source))
    }

    pub fn engine_mut(&mut self) -> &mut Engine {
        &mut self.engine
    }
}

impl Default for SchemeHost {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eval_and_call() {
        let mut host = SchemeHost::new();
        host.eval("(define (add1 x) (+ x 1))").unwrap();
        let out: isize = host.call("add1", vec![SteelVal::IntV(41)]).unwrap();
        assert_eq!(out, 42);
    }

    #[test]
    fn rust_function_and_error_isolation() {
        let mut host = SchemeHost::new();
        host.register_fn("rust:double", |x: isize| x * 2);
        let out: isize = host.eval("(rust:double 21)").unwrap().try_into().unwrap();
        assert_eq!(out, 42);
        assert!(host.eval("(car 1)").is_err());
    }

    #[test]
    fn timeout_is_error() {
        let mut host = SchemeHost::new();
        let result = host.eval_with_timeout("(define (loop) (loop)) (loop)", Duration::from_millis(300));
        assert!(result.is_err());
    }
}
