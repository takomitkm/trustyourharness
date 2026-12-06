//! POC 端到端演示（Phase 7）：初始化 → 加载 Plugin A/B → 调用链 → Hook → Advice →
//! Command → Mode → 自修改/回滚 → 卸载清理。所有断言失败返回 Err，不吞成 PASS。

pub const PLUGIN_A_MANIFEST: &str = include_str!("../../plugins/message-formatting/manifest.toml");
pub const PLUGIN_A_SOURCE: &str = include_str!("../../plugins/message-formatting/main.scm");
pub const PLUGIN_B_MANIFEST: &str = include_str!("../../plugins/message-processing/manifest.toml");
pub const PLUGIN_B_SOURCE: &str = include_str!("../../plugins/message-processing/main.scm");

pub fn run_demo() -> Result<(), String> {
    let mut host = scheme_host::SchemeHost::new();
    let mut checks: Vec<(String, bool, String)> = Vec::new();
    let mut check = |name: &str, ok: bool, detail: String| {
        checks.push((name.to_string(), ok, detail));
    };

    let html = host
        .call_string("core:render-markdown", vec!["**hello**".into()])
        .map_err(|e| format!("render markdown: {e}"))?;
    check(
        "POC-05 Scheme 调用 Rust Markdown",
        html.contains("<strong>hello</strong>"),
        html.clone(),
    );

    host.load_plugin(PLUGIN_A_MANIFEST, PLUGIN_A_SOURCE)
        .map_err(|e| format!("load A: {e}"))?;
    host.load_plugin(PLUGIN_B_MANIFEST, PLUGIN_B_SOURCE)
        .map_err(|e| format!("load B: {e}"))?;
    check(
        "POC-07 两个插件已加载",
        host.list_plugins() == vec!["message-formatting", "message-processing"],
        format!("{:?}", host.list_plugins()),
    );

    let reflection = host
        .reflection_json()
        .map_err(|e| format!("reflection: {e}"))?;
    check(
        "POC-06/13 反射含函数/命令/Hook/Advice/Mode",
        reflection.contains("plugin:process-message")
            && reflection.contains("process-message")
            && reflection.contains("message-formatted")
            && reflection.contains("plugin:advice-format")
            && reflection.contains("message-mode"),
        reflection[..reflection.len().min(200)].to_string(),
    );

    let processed = host
        .call_string("plugin:process-message", vec!["**hi**".into()])
        .map_err(|e| format!("process: {e}"))?;
    check(
        "POC-05 插件链真实调用",
        processed.contains("[formatted]") && processed.contains("<strong>hi</strong>"),
        processed.clone(),
    );

    let hook_out = host
        .run_hook("message-formatted", "ping")
        .map_err(|e| format!("hook: {e}"))?;
    check(
        "POC-09 Hook 执行",
        hook_out == vec!["[hook] ping".to_string()],
        format!("{hook_out:?}"),
    );

    let advised = host
        .call_advised("plugin:format-message", vec!["hi".into()])
        .map_err(|e| format!("advised: {e}"))?;
    check(
        "POC-10 Advice 包装函数",
        advised.starts_with("[advised] ") && advised.contains("<p>hi</p>"),
        advised.clone(),
    );
    host.remove_advice("plugin:format-message", "message-processing")
        .map_err(|e| format!("remove advice: {e}"))?;
    let plain = host
        .call_advised("plugin:format-message", vec!["hi".into()])
        .map_err(|e| format!("plain advice: {e}"))?;
    check(
        "POC-10 Advice 移除后恢复",
        !plain.starts_with("[advised] ") && plain.contains("<p>hi</p>"),
        plain.clone(),
    );

    let cmd = host
        .run_command("process-message", vec!["cmd".into()])
        .map_err(|e| format!("command: {e}"))?;
    check(
        "POC-11 Command 执行",
        cmd.contains("[formatted]") && cmd.contains("<p>cmd</p>"),
        cmd.clone(),
    );

    host.enable_mode("message-mode")
        .map_err(|e| format!("enable mode: {e}"))?;
    let mode_on = host
        .reflection_json()
        .map_err(|e| format!("mode reflection: {e}"))?;
    host.disable_mode("message-mode")
        .map_err(|e| format!("disable mode: {e}"))?;
    check(
        "POC-12 Mode 启用/禁用",
        mode_on.contains("message-mode") && mode_on.contains("\"enabled\": true"),
        mode_on[..mode_on.len().min(160)].to_string(),
    );

    let old = "(define (poc:greet x) (string-append \"hello \" x))";
    let new = "(define (poc:greet x) (string-append \"hi \" x))";
    host.define_tracked_function("poc:greet", old)
        .map_err(|e| format!("define greet: {e}"))?;
    let before = host
        .call_string("poc:greet", vec!["poc".into()])
        .map_err(|e| format!("greet before: {e}"))?;
    host.propose_change("poc:greet", new)
        .map_err(|e| format!("propose: {e}"))?;
    host.activate_change("poc:greet")
        .map_err(|e| format!("activate: {e}"))?;
    let after = host
        .call_string("poc:greet", vec!["poc".into()])
        .map_err(|e| format!("greet after: {e}"))?;
    host.rollback_change("poc:greet")
        .map_err(|e| format!("rollback: {e}"))?;
    let rolled = host
        .call_string("poc:greet", vec!["poc".into()])
        .map_err(|e| format!("greet rolled: {e}"))?;
    check(
        "POC-15/16 重定义/激活/回滚",
        before == "hello poc" && after == "hi poc" && rolled == "hello poc",
        format!("{before:?} -> {after:?} -> {rolled:?}"),
    );
    let audit = host.audit_json().map_err(|e| format!("audit: {e}"))?;
    check(
        "POC-16 审计记录",
        audit.contains("candidate.activate") && audit.contains("candidate.rollback"),
        audit[..audit.len().min(160)].to_string(),
    );

    check(
        "POC-14 Scheme 错误隔离",
        host.eval("(car 1)").is_err(),
        "eval(car 1) returned Ok".into(),
    );

    host.unload_plugin("message-processing")
        .map_err(|e| format!("unload B: {e}"))?;
    let after_unload = host.call_string("plugin:process-message", vec!["x".into()]);
    let reflection_after = host
        .reflection_json()
        .map_err(|e| format!("reflection after unload: {e}"))?;
    check(
        "POC-08 卸载清理（函数不可调用/注册对象移除）",
        after_unload.is_err() && !reflection_after.contains("process-message"),
        format!("call_err={}", after_unload.is_err()),
    );

    host.unload_plugin("message-formatting")
        .map_err(|e| format!("unload A: {e}"))?;
    check(
        "POC-08 全部卸载后插件列表清空",
        host.list_plugins().is_empty(),
        format!("{:?}", host.list_plugins()),
    );

    let failed = checks.iter().filter(|(_, ok, _)| !ok).count();
    for (name, ok, detail) in &checks {
        println!("{} {} — {}", if *ok { "PASS" } else { "FAIL" }, name, detail);
    }
    println!("\n{}/{} checks passed", checks.len() - failed, checks.len());
    if failed > 0 {
        return Err(format!("{failed} POC checks failed"));
    }
    Ok(())
}
