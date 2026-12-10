//! POC 端到端演示（Phase 7）：初始化 → 加载 Plugin A/B → 调用链 → Hook → Advice →
//! Command → Mode → 自修改/回滚 → 卸载清理。所有断言失败返回 Err，不吞成 PASS。

pub const PLUGIN_A_MANIFEST: &str = include_str!("../../plugins/message-formatting/manifest.toml");
pub const PLUGIN_A_SOURCE: &str = include_str!("../../plugins/message-formatting/main.scm");
pub const PLUGIN_B_MANIFEST: &str = include_str!("../../plugins/message-processing/manifest.toml");
pub const PLUGIN_B_SOURCE: &str = include_str!("../../plugins/message-processing/main.scm");
pub const PLUGIN_C_MANIFEST: &str = include_str!("../../plugins/message-tools/manifest.toml");
pub const PLUGIN_C_SOURCE: &str = include_str!("../../plugins/message-tools/main.scm");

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

    let existing_core = host
        .call_string("core:format-bytes", vec!["2048".into()])
        .map_err(|e| format!("format-bytes: {e}"))?;
    check(
        "POC-04 Scheme 调用既有 Rust Core（composer-intake）",
        existing_core == "2 KB",
        existing_core.clone(),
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
        "eval(car 1) should return Err".into(),
    );

    // POC-08：禁用/启用插件（B 依赖 A，两者都需重新可用）+ 状态机
    let state_active =
        host.plugin_state("message-processing") == Some(scheme_host::registry::PluginState::Active);
    host.disable_plugin("message-processing")
        .map_err(|e| format!("disable B: {e}"))?;
    let state_disabled = host.plugin_state("message-processing")
        == Some(scheme_host::registry::PluginState::Disabled);
    let disabled = host
        .call_string("plugin:process-message", vec!["x".into()])
        .is_err();
    host.enable_plugin("message-processing")
        .map_err(|e| format!("enable B: {e}"))?;
    let state_enabled =
        host.plugin_state("message-processing") == Some(scheme_host::registry::PluginState::Active);
    let enabled = host
        .call_string("plugin:process-message", vec!["x".into()])
        .map(|s| s.contains("[formatted]"))
        .unwrap_or(false);
    check(
        "POC-08 禁用/启用",
        state_active && state_disabled && state_enabled && disabled && enabled,
        format!(
            "active={state_active} disabled_state={state_disabled} enabled_state={state_enabled} disabled_err={disabled} enabled={enabled}"
        ),
    );

    // POC-08/14 故障注入：缺依赖、未授权 capability、坏候选都必须拒绝。
    let mut guard = scheme_host::SchemeHost::new();
    let missing_dep = guard
        .load_plugin(PLUGIN_B_MANIFEST, PLUGIN_B_SOURCE)
        .is_err();
    let bad_manifest = PLUGIN_A_MANIFEST.replace("core:render-markdown", "fs:write");
    let bad_capability = guard.load_plugin(&bad_manifest, PLUGIN_A_SOURCE).is_err();
    guard
        .define_tracked_function("poc:bad", "(define (poc:bad x) x)")
        .map_err(|e| format!("fault fixture define: {e}"))?;
    let bad_candidate = guard
        .propose_change("poc:bad", "(define (poc:bad x")
        .is_err();
    check(
        "POC-08/14 故障注入（缺依赖/未授权能力/坏候选）",
        missing_dep && bad_capability && bad_candidate,
        format!("missing_dep={missing_dep} bad_cap={bad_capability} bad_candidate={bad_candidate}"),
    );

    host.unload_plugin("message-processing")
        .map_err(|e| format!("unload B: {e}"))?;
    let after_unload = host.call_string("plugin:process-message", vec!["x".into()]);
    let reflection_after = host
        .reflection_json()
        .map_err(|e| format!("reflection after unload: {e}"))?;
    check(
        "POC-08 卸载清理（函数不可调用/注册对象移除/状态移除）",
        after_unload.is_err()
            && !reflection_after.contains("process-message")
            && host.plugin_state("message-processing").is_none(),
        format!("call_err={}", after_unload.is_err()),
    );

    host.unload_plugin("message-formatting")
        .map_err(|e| format!("unload A: {e}"))?;
    check(
        "POC-08 全部卸载后插件列表清空",
        host.list_plugins().is_empty(),
        format!("{:?}", host.list_plugins()),
    );

    // ——————————————————————————————————————————————————————————
    // S1：模型可见工具 / 通用事件 / prompt 上下文 / 能力探测 / 配置
    // ——————————————————————————————————————————————————————————
    host.load_plugin(PLUGIN_C_MANIFEST, PLUGIN_C_SOURCE)
        .map_err(|e| format!("load C: {e}"))?;

    let tool_out = host
        .run_tool("message.summarize", "{\"text\":\"hi\"}")
        .map_err(|e| format!("run tool: {e}"))?;
    let tool_catalog = host
        .tool_catalog_json()
        .map_err(|e| format!("tool catalog: {e}"))?;
    check(
        "S1 模型可见工具注册并执行（DSH ctx.tools 对等面）",
        tool_out == "[tool] {\"text\":\"hi\"}"
            && tool_catalog.contains("message.summarize")
            && tool_catalog.contains("Summarize a message payload"),
        format!(
            "{tool_out} | {}",
            &tool_catalog[..tool_catalog.len().min(120)]
        ),
    );

    let event_out = host.publish_event("message-compose", "hi");
    check(
        "S1 通用事件订阅与发布（DSH ctx.on 对等面）",
        event_out == vec!["[event] hi".to_string()],
        format!("{event_out:?}"),
    );

    let prompt_ctx = host
        .prompt_context_json()
        .map_err(|e| format!("prompt context: {e}"))?;
    check(
        "S1 prompt 上下文贡献（DSH systemPrompt.context 对等面）",
        prompt_ctx.contains("message-tools") && prompt_ctx.contains("source"),
        prompt_ctx.clone(),
    );

    let capability_report = host
        .call_string("plugin:capabilities-report", vec![])
        .map_err(|e| format!("capability report: {e}"))?;
    check(
        "S1 能力探测与缺服务降级（DSH ctx.inject 对等面）",
        capability_report == "markdown:yes fs:no",
        format!("report={capability_report}"),
    );

    host.set_config("ui.theme", "dark");
    let theme = host
        .call_string("core:config", vec!["ui.theme".into()])
        .map_err(|e| format!("config: {e}"))?;
    let absent = host
        .call_string("core:config", vec!["ui.absent".into()])
        .map_err(|e| format!("config absent: {e}"))?;
    check(
        "S1 宿主配置读取（缺键返回空串，不报错）",
        theme == "dark" && absent.is_empty(),
        format!("theme={theme} absent={absent:?}"),
    );

    host.unload_plugin("message-tools")
        .map_err(|e| format!("unload C: {e}"))?;
    let tools_after = host.list_tools();
    let events_after = host.publish_event("message-compose", "hi");
    let prompt_after = host
        .prompt_context_json()
        .map_err(|e| format!("prompt context after: {e}"))?;
    check(
        "S1 卸载清理（工具/事件订阅/prompt 上下文一并回收）",
        tools_after.is_empty() && events_after.is_empty() && prompt_after == "[]",
        format!("tools={tools_after:?} events={events_after:?} prompt={prompt_after}"),
    );

    // ——————————————————————————————————————————————————————————
    // S2：3 个最轻插件的 Scheme 版（word-count / slash-commands / file-completion）
    // ——————————————————————————————————————————————————————————
    host.load_plugin(
        include_str!("../../plugins/word-count/manifest.toml"),
        include_str!("../../plugins/word-count/main.scm"),
    )
    .map_err(|e| format!("load word-count: {e}"))?;
    host.load_plugin(
        include_str!("../../plugins/slash-commands/manifest.toml"),
        include_str!("../../plugins/slash-commands/main.scm"),
    )
    .map_err(|e| format!("load slash-commands: {e}"))?;
    host.load_plugin(
        include_str!("../../plugins/file-completion/manifest.toml"),
        include_str!("../../plugins/file-completion/main.scm"),
    )
    .map_err(|e| format!("load file-completion: {e}"))?;

    let wc = host
        .run_command("wordcount.current", vec!["{\"text\":\"one two\"}".into()])
        .map_err(|e| format!("wordcount: {e}"))?;
    let wc_fmt = host
        .run_command("wordcount.format", vec!["{\"text\":\"one two\"}".into()])
        .map_err(|e| format!("wordcount format: {e}"))?;
    check(
        "S2 Scheme word-count 命令（JSON 消费面 + 人读格式）",
        wc.contains("\"words\":2")
            && wc.contains("\"chars\":7")
            && wc_fmt == "2 words · 7 chars · 1 lines",
        format!("{wc} | {wc_fmt}"),
    );

    let set = host
        .call_string(
            "core:set-draft",
            vec!["slash-commands".into(), "draft".into()],
        )
        .map_err(|e| format!("set draft: {e}"))?;
    let cleared = host
        .run_command("slash.clear", vec!["".into()])
        .map_err(|e| format!("slash.clear: {e}"))?;
    check(
        "S2 Scheme slash.clear 行为保真（Rust 契约：返回 clear-draft 动作）",
        set == "ok" && cleared == "{\"action\":\"clear-draft\"}",
        format!("set={set} cleared={cleared}"),
    );

    let slash_candidates = host
        .call_completion_source("slash-commands/slash-commands", "/", "/")
        .map_err(|e| format!("slash candidates: {e}"))?;
    check(
        "S2 Scheme slash 候选源（/ 触发，与 Rust 契约一致）",
        slash_candidates == vec!["/help 帮助".to_string(), "/clear 清理上下文".to_string()],
        format!("{slash_candidates:?}"),
    );

    let sources = host.list_completion_sources();
    check(
        "S2 三个 Scheme 插件的候选源已注册",
        sources.len() == 2
            && sources.contains(&"slash-commands/slash-commands".to_string())
            && sources.contains(&"file-completion/files".to_string()),
        format!("{sources:?}"),
    );

    // 文件候选源：与 Rust 契约一致（5 项静态清单，大小写不敏感 contains）。
    let file_all = host
        .call_completion_source("file-completion/files", "@", "")
        .map_err(|e| format!("file candidates: {e}"))?;
    let file_proj = host
        .call_completion_source("file-completion/files", "@", "proj")
        .map_err(|e| format!("file candidates: {e}"))?;
    check(
        "S2 Scheme file-completion 候选（5 项 + 过滤缩窄，与 Rust 一致）",
        file_all.len() == 5 && file_proj == vec!["project-docs.md".to_string()],
        format!("all={file_all:?} proj={file_proj:?}"),
    );

    // ——————————————————————————————————————————————————————————
    // S3：attachment-tools / deja-search 的 Scheme 版
    // ——————————————————————————————————————————————————————————
    host.load_plugin(
        include_str!("../../plugins/attachment-tools/manifest.toml"),
        include_str!("../../plugins/attachment-tools/main.scm"),
    )
    .map_err(|e| format!("load attachment-tools: {e}"))?;
    host.load_plugin(
        include_str!("../../plugins/deja-search/manifest.toml"),
        include_str!("../../plugins/deja-search/main.scm"),
    )
    .map_err(|e| format!("load deja-search: {e}"))?;

    let alt = host
        .run_command(
            "attachment.alt.set",
            vec!["{\"assetId\":\"a1\",\"alt\":\"desc\"}".into()],
        )
        .map_err(|e| format!("attachment.alt: {e}"))?;
    check(
        "S3 Scheme attachment.alt.set（Rust CORE 产补丁）",
        alt.contains("\"alt\":\"desc\"") && alt.contains("a1"),
        alt.clone(),
    );

    let moved = host
        .run_command(
            "attachment.move.forward",
            vec![
                "{\"assetId\":\"a1\",\"order\":[{\"nodeId\":\"n0\",\"assetId\":\"a0\"},{\"nodeId\":\"n1\",\"assetId\":\"a1\"},{\"nodeId\":\"n2\",\"assetId\":\"a2\"}]}"
                    .into(),
            ],
        )
        .map_err(|e| format!("attachment.move: {e}"))?;
    check(
        "S3 Scheme attachment.move.forward（钳制/边界在 CORE）",
        moved.contains("\"removeFrom\":1") && moved.contains("\"insertAt\":2"),
        moved.clone(),
    );

    let card_views = host.views_for_slot("attachment.card.tools");
    let body_views = host.views_for_slot("attachment.card.body");
    check(
        "S3 Scheme 附件 UI 视图贡献（按 order 排序）",
        card_views.len() == 3 && body_views.len() == 1 && card_views[0].label == "压缩/原图",
        format!("card={} body={}", card_views.len(), body_views.len()),
    );

    let deja_state = host
        .call_string("plugin:deja-init", vec![])
        .map_err(|e| format!("deja init: {e}"))?;
    let deja_consistent = deja_state == "registered" || deja_state == "skip";
    let tool_names = host.list_tools();
    let deja_tool_ok = if deja_state == "registered" {
        tool_names.contains(&"deja.session_search".to_string())
    } else {
        !tool_names.contains(&"deja.session_search".to_string())
    };
    check(
        "S3 Scheme deja-search 降级纪律（缺二进制诚实缺席，有则补模型可见工具）",
        deja_consistent && deja_tool_ok,
        format!("state={deja_state} tools={tool_names:?}"),
    );

    let failed = checks.iter().filter(|(_, ok, _)| !ok).count();
    for (name, ok, detail) in &checks {
        println!(
            "{} {} — {}",
            if *ok { "PASS" } else { "FAIL" },
            name,
            detail
        );
    }
    println!("\n{}/{} checks passed", checks.len() - failed, checks.len());
    if failed > 0 {
        return Err(format!("{failed} POC checks failed"));
    }
    Ok(())
}

/// POC 性能初测（Phase 7）。只在 Linux/CI 运行（内存读 /proc）。
pub fn run_bench() -> Result<String, String> {
    use std::time::Instant;

    fn pct(values: &[f64]) -> (f64, f64, f64) {
        if values.is_empty() {
            return (0.0, 0.0, 0.0);
        }
        let mut sorted = values.to_vec();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let pick = |p: f64| {
            let idx = ((sorted.len() as f64 - 1.0) * p).round() as usize;
            sorted[idx.min(sorted.len() - 1)]
        };
        (pick(0.50), pick(0.95), pick(0.99))
    }

    let mut init_us = Vec::new();
    for _ in 0..5 {
        let t = Instant::now();
        let _host = scheme_host::SchemeHost::new();
        init_us.push(t.elapsed().as_secs_f64() * 1e6);
    }

    let mut host = scheme_host::SchemeHost::new();
    host.eval("(define (poc:echo x) (string-append x \"!\"))")
        .map_err(|e| format!("bench define: {e}"))?;

    let mut call_us = Vec::new();
    for _ in 0..1000 {
        let t = Instant::now();
        host.call_string("poc:echo", vec!["x".into()])
            .map_err(|e| format!("bench call: {e}"))?;
        call_us.push(t.elapsed().as_secs_f64() * 1e6);
    }

    let mut render_us = Vec::new();
    for _ in 0..1000 {
        let t = Instant::now();
        host.call_string("core:render-markdown", vec!["**x**".into()])
            .map_err(|e| format!("bench render: {e}"))?;
        render_us.push(t.elapsed().as_secs_f64() * 1e6);
    }

    host.load_plugin(PLUGIN_A_MANIFEST, PLUGIN_A_SOURCE)
        .map_err(|e| format!("bench load A: {e}"))?;
    host.load_plugin(PLUGIN_B_MANIFEST, PLUGIN_B_SOURCE)
        .map_err(|e| format!("bench load B: {e}"))?;
    let mut hook_us = Vec::new();
    for _ in 0..300 {
        let t = Instant::now();
        host.run_hook("message-formatted", "x")
            .map_err(|e| format!("bench hook: {e}"))?;
        hook_us.push(t.elapsed().as_secs_f64() * 1e6);
    }
    let mut advice_us = Vec::new();
    for _ in 0..300 {
        let t = Instant::now();
        host.call_advised("plugin:format-message", vec!["x".into()])
            .map_err(|e| format!("bench advice: {e}"))?;
        advice_us.push(t.elapsed().as_secs_f64() * 1e6);
    }
    let mut plugin_us = Vec::new();
    for _ in 0..3 {
        let mut fresh = scheme_host::SchemeHost::new();
        let t = Instant::now();
        fresh
            .load_plugin(PLUGIN_A_MANIFEST, PLUGIN_A_SOURCE)
            .map_err(|e| format!("bench plugin load: {e}"))?;
        fresh
            .unload_plugin("message-formatting")
            .map_err(|e| format!("bench plugin unload: {e}"))?;
        plugin_us.push(t.elapsed().as_secs_f64() * 1e6);
    }

    let rss_before = rss_kb();
    for _ in 0..5000 {
        host.call_string("poc:echo", vec!["x".into()])
            .map_err(|e| format!("bench memory loop: {e}"))?;
    }
    let rss_after = rss_kb();
    let rss_delta = rss_after.saturating_sub(rss_before);

    let (i50, i95, i99) = pct(&init_us);
    let (c50, c95, c99) = pct(&call_us);
    let (r50, r95, r99) = pct(&render_us);
    let (h50, h95, h99) = pct(&hook_us);
    let (a50, a95, a99) = pct(&advice_us);
    let (p50, p95, p99) = pct(&plugin_us);
    Ok(format!(
        "BENCH init_us p50={i50:.0} p95={i95:.0} p99={i99:.0} n=5\n\
         BENCH call_us p50={c50:.2} p95={c95:.2} p99={c99:.2} n=1000\n\
         BENCH render_us p50={r50:.2} p95={r95:.2} p99={r99:.2} n=1000\n\
         BENCH hook_us p50={h50:.2} p95={h95:.2} p99={h99:.2} n=300\n\
         BENCH advice_us p50={a50:.2} p95={a95:.2} p99={a99:.2} n=300\n\
         BENCH plugin_load_unload_us p50={p50:.0} p95={p95:.0} p99={p99:.0} n=3\n\
         MEM rss_kb_before={rss_before} rss_kb_after={rss_after} delta={rss_delta}"
    ))
}

fn rss_kb() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("VmRSS:"))
                .and_then(|l| l.split_whitespace().nth(1))
                .and_then(|v| v.parse().ok())
        })
        .unwrap_or(0)
}
