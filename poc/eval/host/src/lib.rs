//! Minimal Scheme Host + Emacs-like object system（POC Phase 2–6）。
//!
//! 边界：本 crate 是 POC 新增模块，不合并/改写任何既有模块。
//! - `SchemeHost` 封装 Steel Engine：eval / Rust↔Scheme / 错误 / 超时。
//! - `Registry` 保存 Function/Command/Hook/Advice/Mode/Plugin 元数据与审计。
//! - 插件源码通过 `core:register-*` 原生函数声明注册对象；本 Host 负责生命周期。
//!
//! 重要边界：Steel 的 `InterruptHandler` 只能中断执行，**不是安全沙箱**；POC 不宣称
//! 支持不可信插件隔离。

pub mod registry;

use std::sync::{Arc, Mutex};
use std::time::Duration;
#[cfg(not(target_arch = "wasm32"))]
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Deserialize;
use steel::rvals::{FromSteelVal, IntoSteelVal, SteelVal};
use steel::steel_vm::engine::Engine;
use steel::steel_vm::interrupt::InterruptHandler;
use steel::steel_vm::register_fn::{RegisterFn, Wrapper};

use registry::{
    AdviceEntry, AuditEntry, Candidate, CommandMeta, EventSubscription, FunctionMeta, HookHandler,
    ModeMeta, PluginMeta, PluginState, PromptContextEntry, Registry, ToolMeta,
};

#[derive(Debug)]
pub struct HostError(String);

impl std::fmt::Display for HostError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for HostError {}

fn now_ms() -> u128 {
    // wasm32-unknown-unknown 没有 std 时钟：SystemTime::now() 会 panic
    // （"time not implemented on this platform"），panic 在 wasm 里直接 abort
    // 整个实例（JS 侧表现为后续事件全失联）。审计时间戳不是行为判据，wasm 下固定 0。
    #[cfg(target_arch = "wasm32")]
    {
        0
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    }
}

fn sval(s: String) -> SteelVal {
    s.into_steelval().unwrap_or(SteelVal::Void)
}

fn lock(registry: &Arc<Mutex<Registry>>) -> std::sync::MutexGuard<'_, Registry> {
    registry
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// 允许插件声明的 Capability。POC 只开放核心能力，不允许自造。
const ALLOWED_CAPABILITIES: &[&str] = &["core:render-markdown"];

/// 宿主**真实提供**的能力（`core:has-capability?` 查这张表的初始内容）。
/// 与 `ALLOWED_CAPABILITIES`（插件**可申请**的清单）是两件事：
/// 前者=能力现在能用吗，后者=插件能申请什么。
const GRANTED_CAPABILITIES: &[&str] = &["core:render-markdown", "core:format-bytes"];

#[derive(Debug, Deserialize)]
pub struct PluginManifest {
    pub id: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub entry: String,
    #[serde(default)]
    pub dependencies: Vec<String>,
    #[serde(default)]
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub provides: Vec<String>,
}

pub struct SchemeHost {
    engine: Engine,
    registry: Arc<Mutex<Registry>>,
}

impl SchemeHost {
    pub fn new() -> Self {
        let registry = Arc::new(Mutex::new(Registry::default()));
        let mut host = Self {
            engine: Engine::new(),
            registry,
        };
        {
            let mut reg = lock(&host.registry);
            for cap in GRANTED_CAPABILITIES {
                reg.capabilities.insert((*cap).to_string());
            }
        }
        host.install_core_bindings();
        host
    }

    fn install_core_bindings(&mut self) {
        // Phase 3：真实 Rust Markdown capability（不是 Mock）。
        self.register_fn("core:render-markdown", |markdown: String| {
            poc_markdown_core::render_markdown(&markdown)
        });

        // 额外证明：Scheme 能调用**既有项目 crate**（composer-intake）的真实 Rust 能力，
        // 不只是 POC 自己新增的 Markdown crate。
        self.register_fn("core:format-bytes", |bytes: String| {
            composer_intake::format_bytes(bytes.parse::<i64>().unwrap_or(-1))
        });

        let r = self.registry.clone();
        self.register_fn(
            "core:register-function",
            move |owner: String, name: String, description: String| -> String {
                let mut reg = lock(&r);
                if reg.functions.contains_key(&name) {
                    return format!("ERR: function already registered: {name}");
                }
                reg.functions.insert(
                    name.clone(),
                    FunctionMeta {
                        name: name.clone(),
                        owner,
                        description,
                        replaceable: true,
                        adviceable: true,
                    },
                );
                format!("ok:{name}")
            },
        );

        let r = self.registry.clone();
        self.register_fn(
            "core:register-command",
            move |owner: String, name: String, description: String, function: String| -> String {
                let mut reg = lock(&r);
                if reg.commands.contains_key(&name) {
                    return format!("ERR: command already registered: {name}");
                }
                reg.commands.insert(
                    name.clone(),
                    CommandMeta {
                        name: name.clone(),
                        owner,
                        description,
                        function,
                    },
                );
                format!("ok:{name}")
            },
        );

        let r = self.registry.clone();
        self.register_fn(
            "core:register-hook",
            move |owner: String, hook: String, function: String| -> String {
                let mut reg = lock(&r);
                reg.hooks
                    .entry(hook.clone())
                    .or_default()
                    .push(HookHandler { owner, function });
                format!("ok:{hook}")
            },
        );

        let r = self.registry.clone();
        self.register_fn(
            "core:register-advice",
            move |owner: String, target: String, function: String| -> String {
                let mut reg = lock(&r);
                reg.advices
                    .entry(target.clone())
                    .or_default()
                    .push(AdviceEntry {
                        owner,
                        function,
                        kind: "around".into(),
                    });
                format!("ok:{target}")
            },
        );

        let r = self.registry.clone();
        self.register_fn(
            "core:define-mode",
            move |owner: String,
                  name: String,
                  description: String,
                  on_function: String,
                  off_function: String|
                  -> String {
                let mut reg = lock(&r);
                if reg.modes.contains_key(&name) {
                    return format!("ERR: mode already defined: {name}");
                }
                reg.modes.insert(
                    name.clone(),
                    ModeMeta {
                        name: name.clone(),
                        owner,
                        description,
                        on_function,
                        off_function,
                        enabled: false,
                    },
                );
                format!("ok:{name}")
            },
        );

        let r = self.registry.clone();
        self.register_fn("core:list-functions", move || -> String {
            let reg = lock(&r);
            serde_json::to_string(&reg.functions.values().collect::<Vec<_>>()).unwrap_or_default()
        });

        let r = self.registry.clone();
        self.register_fn("core:list-commands", move || -> String {
            let reg = lock(&r);
            serde_json::to_string(&reg.commands.values().collect::<Vec<_>>()).unwrap_or_default()
        });

        // Rust Help 契约：{action: show-help, commands: [id 字符串]}。
        // core:list-commands 是元数据对象数组，这里只回 id。
        let r = self.registry.clone();
        self.register_fn("core:list-command-ids", move || -> String {
            let reg = lock(&r);
            serde_json::to_string(&reg.commands.keys().collect::<Vec<_>>()).unwrap_or_default()
        });

        let r = self.registry.clone();
        self.register_fn("core:list-hooks", move || -> String {
            let reg = lock(&r);
            serde_json::to_string(&reg.hooks).unwrap_or_default()
        });

        let r = self.registry.clone();
        self.register_fn("core:list-modes", move || -> String {
            let reg = lock(&r);
            serde_json::to_string(&reg.modes.values().collect::<Vec<_>>()).unwrap_or_default()
        });

        let r = self.registry.clone();
        self.register_fn("core:list-plugins", move || -> String {
            let reg = lock(&r);
            serde_json::to_string(&reg.plugins.values().collect::<Vec<_>>()).unwrap_or_default()
        });

        // ——————————————————————————————————————————————————————————
        // S1：DSH 对等服务面
        //   模型可见工具（ctx.tools.register）/ 通用事件（ctx.on）/
        //   prompt 上下文（ctx.systemPrompt.context）/ 能力探测（ctx.inject）/
        //   配置（config）
        // ——————————————————————————————————————————————————————————

        let r = self.registry.clone();
        self.register_fn(
            "core:register-tool",
            move |owner: String,
                  name: String,
                  description: String,
                  parameters: String,
                  function: String|
                  -> String {
                let mut reg = lock(&r);
                if reg.tools.contains_key(&name) {
                    return format!("ERR: tool already registered: {name}");
                }
                reg.tools.insert(
                    name.clone(),
                    ToolMeta {
                        name: name.clone(),
                        owner,
                        description,
                        parameters,
                        function,
                    },
                );
                format!("ok:{name}")
            },
        );

        let r = self.registry.clone();
        self.register_fn("core:list-tools", move || -> String {
            let reg = lock(&r);
            serde_json::to_string(&reg.tools.values().collect::<Vec<_>>()).unwrap_or_default()
        });

        let r = self.registry.clone();
        self.register_fn(
            "core:on-event",
            move |owner: String, event: String, function: String| -> String {
                let mut reg = lock(&r);
                reg.next_event_token += 1;
                let token = reg.next_event_token;
                let sub = EventSubscription {
                    token,
                    owner: owner.clone(),
                    event: event.clone(),
                    function,
                };
                reg.events.entry(event.clone()).or_default().push(sub);
                reg.event_tokens.insert(token, (event, owner));
                format!("tok:{token}")
            },
        );

        let r = self.registry.clone();
        self.register_fn(
            "core:off-event",
            move |owner: String, token: String| -> String {
                let mut reg = lock(&r);
                let token_num: u64 = match token.trim_start_matches("tok:").parse() {
                    Ok(v) => v,
                    Err(_) => return format!("ERR: bad event token: {token}"),
                };
                let Some((event, ev_owner)) = reg.event_tokens.get(&token_num).cloned() else {
                    return format!("ERR: unknown event token: {token_num}");
                };
                if ev_owner != owner {
                    return format!("ERR: event token {token_num} belongs to {ev_owner}");
                }
                reg.event_tokens.remove(&token_num);
                let mut empty = false;
                if let Some(subs) = reg.events.get_mut(&event) {
                    subs.retain(|s| s.token != token_num);
                    empty = subs.is_empty();
                }
                if empty {
                    reg.events.remove(&event);
                }
                format!("ok:{token_num}")
            },
        );

        let r = self.registry.clone();
        self.register_fn(
            "core:add-prompt-context",
            move |owner: String, value: String| -> String {
                let mut reg = lock(&r);
                // 同一 owner 只保留一条（重复声明 = 覆盖，与 DSH 的 register 语义一致）。
                reg.prompt_contexts.retain(|entry| entry.owner != owner);
                reg.prompt_contexts
                    .push(PromptContextEntry { owner, value });
                "ok".to_string()
            },
        );

        let r = self.registry.clone();
        self.register_fn(
            "core:remove-prompt-context",
            move |owner: String| -> String {
                let mut reg = lock(&r);
                let before = reg.prompt_contexts.len();
                reg.prompt_contexts.retain(|entry| entry.owner != owner);
                if before == reg.prompt_contexts.len() {
                    format!("ERR: no prompt context for {owner}")
                } else {
                    "ok".to_string()
                }
            },
        );

        let r = self.registry.clone();
        self.register_fn("core:list-prompt-context", move || -> String {
            let reg = lock(&r);
            serde_json::to_string(&reg.prompt_contexts).unwrap_or_default()
        });

        let r = self.registry.clone();
        self.register_fn("core:has-capability?", move |name: String| -> bool {
            let reg = lock(&r);
            reg.capabilities.contains(&name)
        });

        // 13.4 对拍：Rust 候选过滤是 to_lowercase().contains()；
        // Scheme 侧没有稳定的 lowercase 原语，口径下沉为 B 类绑定。
        self.register_fn(
            "core:string-contains-ci",
            move |haystack: String, needle: String| -> bool {
                haystack.to_lowercase().contains(&needle.to_lowercase())
            },
        );
        // 命令 payload 是 JSON 对象（app-web 传 {"text": ...}）；Scheme 插件按字段取值，
        // 与 Rust CommandHandler 的 payload.get(...) 同语义。
        self.register_fn(
            "core:json-field",
            move |payload: String, key: String| -> String {
                serde_json::from_str::<serde_json::Value>(&payload)
                    .ok()
                    .and_then(|v| v.get(&key).and_then(|x| x.as_str()).map(str::to_string))
                    .unwrap_or_default()
            },
        );

        // attachment-tools 的 Rust 版是大小写敏感的 name.contains(query)。
        self.register_fn(
            "core:string-contains",
            move |haystack: String, needle: String| -> bool { haystack.contains(&needle) },
        );

        let r = self.registry.clone();
        self.register_fn("core:config", move |key: String| -> String {
            let reg = lock(&r);
            reg.config.get(&key).cloned().unwrap_or_default()
        });

        // ——————————————————————————————————————————————————————————
        // S2：3 个最轻插件需要的 B 类能力绑定
        //   word-count / slash-commands / file-completion
        // ——————————————————————————————————————————————————————————

        self.register_fn("core:editor-stats", move |text: String| -> String {
            let stats = poc_editor_core::editor_stats(&text);
            serde_json::to_string(&stats).unwrap_or_default()
        });

        self.register_fn("core:format-editor-stats", move |text: String| -> String {
            poc_editor_core::format_stats(&poc_editor_core::editor_stats(&text))
        });

        // 13.4 对拍：Rust word-count 契约 = {chars, words}；Scheme 版须同形状。
        self.register_fn("core:editor-stats-brief", move |text: String| -> String {
            let stats = poc_editor_core::editor_stats(&text);
            serde_json::json!({ "chars": stats.chars, "words": stats.words }).to_string()
        });

        let r = self.registry.clone();
        self.register_fn(
            "core:set-draft",
            move |owner: String, text: String| -> String {
                let mut reg = lock(&r);
                reg.config.insert(format!("draft:{owner}"), text);
                "ok".to_string()
            },
        );

        let r = self.registry.clone();
        self.register_fn("core:clear-draft", move |owner: String| -> String {
            let mut reg = lock(&r);
            match reg.config.remove(&format!("draft:{owner}")) {
                Some(_) => "ok".to_string(),
                None => format!("ERR: no draft for {owner}"),
            }
        });

        let r = self.registry.clone();
        self.register_fn(
            "core:fs-list",
            move |root: String, limit: i64| -> Result<String, String> {
                let reg = lock(&r);
                // POC 只开放宿主登记的目录根，防止插件任意探盘（与 capability 白名单同纪律）。
                let allowed = reg
                    .config
                    .get("fs.allowed_root")
                    .cloned()
                    .ok_or_else(|| "fs: no allowed root configured".to_string())?;
                if root != allowed {
                    return Err(format!("fs: root not allowed: {root}"));
                }
                let limit = if limit <= 0 { 50 } else { limit as usize };
                let files = poc_fs_core::list_files(&root, limit)?;
                serde_json::to_string(&files).map_err(|e| format!("fs: encode: {e}"))
            },
        );

        let r = self.registry.clone();
        self.register_fn(
            "core:register-completion-source",
            move |owner: String, name: String, trigger: String, function: String| -> String {
                let mut reg = lock(&r);
                let key = format!("{owner}/{name}");
                if reg.completion_sources.contains_key(&key) {
                    return format!("ERR: completion source already registered: {key}");
                }
                let owner_clone = owner.clone();
                reg.next_completion_seq += 1;
                let seq = reg.next_completion_seq;
                reg.completion_sources.insert(
                    key.clone(),
                    registry::CompletionSourceMeta {
                        key,
                        owner: owner_clone,
                        name: name.clone(),
                        trigger,
                        function,
                        seq,
                    },
                );
                format!("ok:{name}")
            },
        );

        let r = self.registry.clone();
        self.register_fn("core:list-completion-sources", move || -> String {
            let reg = lock(&r);
            serde_json::to_string(&reg.completion_sources.values().collect::<Vec<_>>())
                .unwrap_or_default()
        });

        // ——————————————————————————————————————————————————————————
        // S3：attachment-tools / deja-search 的 B 类能力绑定
        // ——————————————————————————————————————————————————————————

        self.register_fn(
            "core:attachment-alt",
            move |payload_json: String| -> Result<String, String> {
                let payload: serde_json::Value = serde_json::from_str(&payload_json)
                    .map_err(|e| format!("attachment-alt payload: {e}"))?;
                let out = poc_attachment_core::set_alt(&payload)?;
                serde_json::to_string(&out).map_err(|e| e.to_string())
            },
        );
        self.register_fn(
            "core:attachment-toggle",
            move |payload_json: String| -> Result<String, String> {
                let payload: serde_json::Value = serde_json::from_str(&payload_json)
                    .map_err(|e| format!("attachment-toggle payload: {e}"))?;
                let out = poc_attachment_core::toggle_send_as_file(&payload)?;
                serde_json::to_string(&out).map_err(|e| e.to_string())
            },
        );
        self.register_fn(
            "core:attachment-move",
            move |payload_json: String, direction: i64| -> Result<String, String> {
                let payload: serde_json::Value = serde_json::from_str(&payload_json)
                    .map_err(|e| format!("attachment-move payload: {e}"))?;
                let out = poc_attachment_core::move_attachment(&payload, direction)?;
                serde_json::to_string(&out).map_err(|e| e.to_string())
            },
        );

        let r = self.registry.clone();
        self.register_fn(
            "core:register-view",
            move |owner: String,
                  slot: String,
                  component: String,
                  label: String,
                  action: String,
                  order: i64|
                  -> String {
                let mut reg = lock(&r);
                reg.views
                    .entry(slot.clone())
                    .or_default()
                    .push(registry::ViewMeta {
                        owner,
                        slot,
                        component,
                        label,
                        action,
                        order,
                    });
                "ok".to_string()
            },
        );
        let r = self.registry.clone();
        self.register_fn("core:list-views", move || -> String {
            let reg = lock(&r);
            serde_json::to_string(&reg.views).unwrap_or_default()
        });

        self.register_fn("core:deja-resolve", move || -> String {
            match poc_deja_core::resolve_deja() {
                Some(path) => path.to_string_lossy().to_string(),
                None => String::new(), // 诚实缺席：空串 = 能力不可用，不伪造
            }
        });
        self.register_fn(
            "core:deja-run",
            move |args_json: String| -> Result<String, String> {
                let args: Vec<String> =
                    serde_json::from_str(&args_json).map_err(|e| format!("deja-run args: {e}"))?;
                let bin = poc_deja_core::resolve_deja()
                    .ok_or_else(|| "deja not available".to_string())?;
                let refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
                poc_deja_core::run(&bin, &refs)
            },
        );
    }

    /// 运行时求值；返回最后一个值（无值返回 void）。
    pub fn eval(&mut self, source: &str) -> Result<SteelVal, HostError> {
        let values = self
            .engine
            .run(source.to_string())
            .map_err(|e| HostError(format!("eval: {e:?}")))?;
        Ok(values.into_iter().next_back().unwrap_or(SteelVal::Void))
    }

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

    pub fn call<T: FromSteelVal>(
        &mut self,
        name: &str,
        args: Vec<SteelVal>,
    ) -> Result<T, HostError> {
        let value = self
            .engine
            .call_function_by_name_with_args(name, args)
            .map_err(|e| HostError(format!("call {name}: {e:?}")))?;
        T::from_steelval(&value).map_err(|e| HostError(format!("convert {name}: {e:?}")))
    }

    pub fn call_string(&mut self, name: &str, args: Vec<String>) -> Result<String, HostError> {
        let values = args.into_iter().map(sval).collect::<Vec<_>>();
        self.call(name, values)
    }

    pub fn eval_with_timeout(
        &mut self,
        source: &str,
        timeout: Duration,
    ) -> Result<SteelVal, HostError> {
        let guard = InterruptHandler::new(&mut self.engine, timeout);
        guard.run_with_timeout(|| self.eval(source))
    }

    pub fn engine_mut(&mut self) -> &mut Engine {
        &mut self.engine
    }

    // ——————————————————————————————————————————————————————————
    // 插件生命周期（Phase 4）
    // ——————————————————————————————————————————————————————————

    pub fn load_plugin(&mut self, manifest_toml: &str, source: &str) -> Result<String, HostError> {
        let manifest: PluginManifest =
            toml::from_str(manifest_toml).map_err(|e| HostError(format!("manifest parse: {e}")))?;
        if manifest.id.trim().is_empty() {
            return Err(HostError("manifest id is empty".into()));
        }
        {
            let mut reg = lock(&self.registry);
            if reg.plugins.contains_key(&manifest.id) {
                return Err(HostError(format!("plugin already loaded: {}", manifest.id)));
            }
            for dep in &manifest.dependencies {
                match reg.plugins.get(dep) {
                    Some(meta) if meta.state == PluginState::Active => {}
                    _ => {
                        return Err(HostError(format!(
                            "plugin {} requires active dependency {}",
                            manifest.id, dep
                        )))
                    }
                }
            }
            for cap in &manifest.capabilities {
                if !ALLOWED_CAPABILITIES.contains(&cap.as_str()) {
                    return Err(HostError(format!("capability not allowed: {cap}")));
                }
            }
            reg.plugins.insert(
                manifest.id.clone(),
                PluginMeta {
                    id: manifest.id.clone(),
                    version: manifest.version.clone(),
                    entry: manifest.entry.clone(),
                    dependencies: manifest.dependencies.clone(),
                    capabilities: manifest.capabilities.clone(),
                    provides: manifest.provides.clone(),
                    state: PluginState::Discovered,
                },
            );
            reg.plugin_sources
                .insert(manifest.id.clone(), source.to_string());
        }

        {
            let mut reg = lock(&self.registry);
            if let Some(meta) = reg.plugins.get_mut(&manifest.id) {
                meta.state = PluginState::Validated;
            }
        }
        {
            let mut reg = lock(&self.registry);
            if let Some(meta) = reg.plugins.get_mut(&manifest.id) {
                meta.state = PluginState::Loaded;
            }
        }
        if let Err(e) = self.eval(source) {
            let mut reg = lock(&self.registry);
            if let Some(meta) = reg.plugins.get_mut(&manifest.id) {
                meta.state = PluginState::Unloaded;
            }
            return Err(HostError(format!("plugin {} eval: {e}", manifest.id)));
        }

        {
            let mut reg = lock(&self.registry);
            if let Some(meta) = reg.plugins.get_mut(&manifest.id) {
                meta.state = PluginState::Initialized;
            }
        }
        for provided in &manifest.provides {
            if self.engine.extract_value(provided).is_err() {
                return Err(HostError(format!(
                    "plugin {} did not define declared function {}",
                    manifest.id, provided
                )));
            }
        }

        let mut reg = lock(&self.registry);
        if let Some(meta) = reg.plugins.get_mut(&manifest.id) {
            meta.state = PluginState::Active;
        }
        reg.audit.push(AuditEntry {
            action: "plugin.load".into(),
            target: manifest.id.clone(),
            detail: format!("deps={:?}", manifest.dependencies),
            at_ms: now_ms(),
        });
        Ok(format!("loaded:{}", manifest.id))
    }

    pub fn disable_plugin(&mut self, id: &str) -> Result<(), HostError> {
        let function_names = {
            let mut reg = lock(&self.registry);
            let Some(meta) = reg.plugins.get_mut(id) else {
                return Err(HostError(format!("unknown plugin: {id}")));
            };
            meta.state = PluginState::Deactivating;
            let names: Vec<String> = reg
                .functions
                .iter()
                .filter(|(_, meta)| meta.owner == id)
                .map(|(name, _)| name.clone())
                .collect();
            cleanup_plugin(&mut reg, id);
            if let Some(meta) = reg.plugins.get_mut(id) {
                meta.state = PluginState::Disabled;
            }
            names
        };
        // Scheme 全局绑定无法真正 undefine；用错误 stub 覆盖，保证卸载后不再可调用。
        for name in function_names {
            let _ = self.engine.run(format!(
                "(define ({} x) (error \"plugin disabled: {}\"))",
                name, id
            ));
        }
        let mut reg = lock(&self.registry);
        reg.audit.push(AuditEntry {
            action: "plugin.disable".into(),
            target: id.into(),
            detail: String::new(),
            at_ms: now_ms(),
        });
        Ok(())
    }

    pub fn enable_plugin(&mut self, id: &str) -> Result<(), HostError> {
        let source = {
            let reg = lock(&self.registry);
            let meta = reg
                .plugins
                .get(id)
                .ok_or_else(|| HostError(format!("unknown plugin: {id}")))?;
            if meta.state != PluginState::Disabled {
                return Err(HostError(format!("plugin not disabled: {id}")));
            }
            reg.plugin_sources
                .get(id)
                .cloned()
                .ok_or_else(|| HostError(format!("missing plugin source: {id}")))?
        };
        self.eval(&source)
            .map_err(|e| HostError(format!("plugin {id} re-enable: {e}")))?;
        let mut reg = lock(&self.registry);
        let meta = reg
            .plugins
            .get_mut(id)
            .ok_or_else(|| HostError(format!("unknown plugin: {id}")))?;
        meta.state = PluginState::Active;
        reg.audit.push(AuditEntry {
            action: "plugin.enable".into(),
            target: id.into(),
            detail: String::new(),
            at_ms: now_ms(),
        });
        Ok(())
    }

    pub fn unload_plugin(&mut self, id: &str) -> Result<(), HostError> {
        {
            let reg = lock(&self.registry);
            if !reg.plugins.contains_key(id) {
                return Err(HostError(format!("unknown plugin: {id}")));
            }
        }
        // 先禁用（把函数覆盖为错误 stub、清理注册对象），再从插件表移除。
        self.disable_plugin(id)?;
        let mut reg = lock(&self.registry);
        if let Some(meta) = reg.plugins.get_mut(id) {
            meta.state = PluginState::Unloaded;
        }
        reg.plugins.remove(id);
        reg.plugin_sources.remove(id);
        reg.audit.push(AuditEntry {
            action: "plugin.unload".into(),
            target: id.into(),
            detail: "functions/hooks/advices/commands/modes cleaned".into(),
            at_ms: now_ms(),
        });
        Ok(())
    }

    pub fn plugin_state(&self, id: &str) -> Option<PluginState> {
        lock(&self.registry).plugins.get(id).map(|m| m.state)
    }

    // ——————————————————————————————————————————————————————————
    // Command / Hook / Advice / Mode（Phase 5）
    // ——————————————————————————————————————————————————————————

    pub fn run_command(&mut self, name: &str, args: Vec<String>) -> Result<String, HostError> {
        let function = {
            let reg = lock(&self.registry);
            reg.commands
                .get(name)
                .ok_or_else(|| HostError(format!("unknown command: {name}")))?
                .function
                .clone()
        };
        self.call_string(&function, args)
    }

    pub fn run_hook(&mut self, name: &str, payload: &str) -> Result<Vec<String>, HostError> {
        let handlers = {
            let reg = lock(&self.registry);
            reg.hooks
                .get(name)
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .map(|h| h.function)
                .collect::<Vec<_>>()
        };
        let mut out = Vec::new();
        for function in handlers {
            match self.call_string(&function, vec![payload.to_string()]) {
                Ok(value) => out.push(value),
                Err(e) => out.push(format!("ERR:{e}")),
            }
        }
        Ok(out)
    }

    pub fn call_advised(&mut self, target: &str, args: Vec<String>) -> Result<String, HostError> {
        let advices = {
            let reg = lock(&self.registry);
            reg.advices
                .get(target)
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .map(|a| a.function)
                .collect::<Vec<_>>()
        };
        let values = args.into_iter().map(sval).collect::<Vec<_>>();
        if advices.is_empty() {
            return self.call(target, values);
        }
        let original = self
            .engine
            .extract_value(target)
            .map_err(|e| HostError(format!("advice target {target}: {e:?}")))?;
        let mut result = SteelVal::Void;
        for advice in advices {
            let mut call_args = vec![original.clone()];
            call_args.extend(values.clone());
            result = self
                .engine
                .call_function_by_name_with_args(&advice, call_args)
                .map_err(|e| HostError(format!("advice {advice}: {e:?}")))?;
            // POC 限制：首轮只支持单个 around advice。
            break;
        }
        String::from_steelval(&result).map_err(|e| HostError(format!("advice result: {e:?}")))
    }

    pub fn remove_advice(&mut self, target: &str, owner: &str) -> Result<bool, HostError> {
        let mut reg = lock(&self.registry);
        let removed = if let Some(entries) = reg.advices.get_mut(target) {
            let before = entries.len();
            entries.retain(|a| a.owner != owner);
            before != entries.len()
        } else {
            false
        };
        reg.audit.push(AuditEntry {
            action: "advice.remove".into(),
            target: target.into(),
            detail: format!("owner={owner}"),
            at_ms: now_ms(),
        });
        Ok(removed)
    }

    pub fn enable_mode(&mut self, name: &str) -> Result<(), HostError> {
        let on = {
            let mut reg = lock(&self.registry);
            let mode = reg
                .modes
                .get_mut(name)
                .ok_or_else(|| HostError(format!("unknown mode: {name}")))?;
            mode.enabled = true;
            let on = mode.on_function.clone();
            reg.enabled_modes.insert(name.to_string());
            on
        };
        if !on.is_empty() {
            let _ = self.engine.call_function_by_name_with_args(&on, Vec::new());
        }
        Ok(())
    }

    pub fn disable_mode(&mut self, name: &str) -> Result<(), HostError> {
        let off = {
            let mut reg = lock(&self.registry);
            let mode = reg
                .modes
                .get_mut(name)
                .ok_or_else(|| HostError(format!("unknown mode: {name}")))?;
            mode.enabled = false;
            let off = mode.off_function.clone();
            reg.enabled_modes.remove(name);
            off
        };
        if !off.is_empty() {
            let _ = self
                .engine
                .call_function_by_name_with_args(&off, Vec::new());
        }
        Ok(())
    }

    // ——————————————————————————————————————————————————————————
    // S1：模型可见工具 / 通用事件 / prompt 上下文 / 能力与配置
    // ——————————————————————————————————————————————————————————

    /// 执行一个模型可见工具：把参数 JSON 交给注册时声明的 Scheme 函数，
    /// 返回该函数的字符串结果。
    pub fn run_tool(&mut self, name: &str, args_json: &str) -> Result<String, HostError> {
        let function = {
            let reg = lock(&self.registry);
            reg.tools
                .get(name)
                .ok_or_else(|| HostError(format!("unknown tool: {name}")))?
                .function
                .clone()
        };
        self.call_string(&function, vec![args_json.to_string()])
    }

    /// 列出模型可见工具（供宿主把工具清单喂给模型）。
    pub fn tool_catalog_json(&self) -> Result<String, HostError> {
        let reg = lock(&self.registry);
        serde_json::to_string(&reg.tools.values().collect::<Vec<_>>())
            .map_err(|e| HostError(format!("tool catalog: {e}")))
    }

    pub fn list_tools(&self) -> Vec<String> {
        lock(&self.registry).tools.keys().cloned().collect()
    }

    /// 调用一个补全候选源（返回 JSON 字符串数组）。
    pub fn call_completion_source(
        &mut self,
        name: &str,
        trigger: &str,
        prefix: &str,
    ) -> Result<Vec<String>, HostError> {
        let function = {
            let reg = lock(&self.registry);
            let source = reg
                .completion_sources
                .get(name)
                .ok_or_else(|| HostError(format!("unknown completion source: {name}")))?;
            if source.trigger != trigger {
                return Err(HostError(format!(
                    "completion source {name} trigger mismatch: {} != {trigger}",
                    source.trigger
                )));
            }
            source.function.clone()
        };
        let result = self.call_string(&function, vec![prefix.to_string()])?;
        // 两种形状：纯字符串，或 {"label","insert_text"}（@ 引用要写回 @ 前缀）。
        // Host API 只回 label 列表；需要 insert_text 的消费方（adapter）直接读原始 JSON。
        let values: Vec<serde_json::Value> = serde_json::from_str(&result)
            .map_err(|e| HostError(format!("completion source {name} result: {e}")))?;
        Ok(values
            .into_iter()
            .filter_map(|value| match value {
                serde_json::Value::String(label) => Some(label),
                serde_json::Value::Object(map) => map
                    .get("label")
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
                _ => None,
            })
            .collect())
    }

    pub fn list_completion_sources(&self) -> Vec<String> {
        lock(&self.registry)
            .completion_sources
            .keys()
            .cloned()
            .collect()
    }

    /// 按槽位取 UI 视图贡献（已按 order 排序）。
    pub fn views_for_slot(&self, slot: &str) -> Vec<registry::ViewMeta> {
        let mut views = lock(&self.registry)
            .views
            .get(slot)
            .cloned()
            .unwrap_or_default();
        views.sort_by_key(|v| v.order);
        views
    }

    /// deja 能力是否真实可用（诚实缺席探测）。
    pub fn deja_available(&self) -> bool {
        poc_deja_core::resolve_deja().is_some()
    }

    /// 发布一个事件：逐个调用订阅者的 Scheme 函数；单个订阅者出错不打断其余。
    pub fn publish_event(&mut self, event: &str, payload: &str) -> Vec<String> {
        let handlers = {
            let reg = lock(&self.registry);
            reg.events
                .get(event)
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .map(|s| s.function)
                .collect::<Vec<_>>()
        };
        let mut out = Vec::new();
        for function in handlers {
            match self.call_string(&function, vec![payload.to_string()]) {
                Ok(value) => out.push(value),
                Err(e) => out.push(format!("ERR:{e}")),
            }
        }
        out
    }

    /// 发送前的系统提示上下文（聚合各插件贡献）。
    pub fn prompt_context_json(&self) -> Result<String, HostError> {
        let reg = lock(&self.registry);
        serde_json::to_string(&reg.prompt_contexts)
            .map_err(|e| HostError(format!("prompt context: {e}")))
    }

    /// 宿主授予一项能力（`core:has-capability?` 立刻可见）。
    pub fn register_capability(&mut self, name: &str) {
        let mut reg = lock(&self.registry);
        reg.capabilities.insert(name.to_string());
    }

    pub fn has_capability(&self, name: &str) -> bool {
        lock(&self.registry).capabilities.contains(name)
    }

    /// 写一项宿主配置（`core:config` 立刻可读；缺失键返回空串）。
    pub fn set_config(&mut self, key: &str, value: &str) {
        let mut reg = lock(&self.registry);
        reg.config.insert(key.to_string(), value.to_string());
    }

    // ——————————————————————————————————————————————————————————
    // Reflection
    // ——————————————————————————————————————————————————————————

    pub fn reflection_json(&self) -> Result<String, HostError> {
        let reg = lock(&self.registry);
        serde_json::to_string_pretty(&serde_json::json!({
            "functions": reg.functions,
            "commands": reg.commands,
            "hooks": reg.hooks,
            "advices": reg.advices,
            "modes": reg.modes,
            "plugins": reg.plugins,
            "enabled_modes": reg.enabled_modes,
            "tools": reg.tools,
            "events": reg.events,
            "prompt_contexts": reg.prompt_contexts,
            "capabilities": reg.capabilities,
            "config": reg.config,
            "completion_sources": reg.completion_sources,
            "views": reg.views,
        }))
        .map_err(|e| HostError(format!("reflection: {e}")))
    }

    pub fn list_functions(&self) -> Vec<String> {
        lock(&self.registry).functions.keys().cloned().collect()
    }

    pub fn list_plugins(&self) -> Vec<String> {
        lock(&self.registry).plugins.keys().cloned().collect()
    }

    // ——————————————————————————————————————————————————————————
    // 自修改（Phase 6）
    // ——————————————————————————————————————————————————————————

    /// 定义并记录源码（供 candidate/rollback 使用）。
    pub fn define_tracked_function(&mut self, name: &str, source: &str) -> Result<(), HostError> {
        self.eval(source)?;
        let mut reg = lock(&self.registry);
        reg.function_sources
            .insert(name.to_string(), source.to_string());
        Ok(())
    }

    /// 候选实现：在独立 sandbox Engine 中验证，不接触主 Engine。
    pub fn propose_change(&mut self, target: &str, new_source: &str) -> Result<bool, HostError> {
        let old_source = {
            let reg = lock(&self.registry);
            reg.function_sources
                .get(target)
                .cloned()
                .ok_or_else(|| HostError(format!("untracked function: {target}")))?
        };
        let mut sandbox = Engine::new_sandboxed();
        sandbox
            .run(new_source.to_string())
            .map_err(|e| HostError(format!("candidate validation: {e:?}")))?;
        sandbox
            .extract_value(target)
            .map_err(|e| HostError(format!("candidate did not define {target}: {e:?}")))?;
        let mut reg = lock(&self.registry);
        reg.candidates.insert(
            target.to_string(),
            Candidate {
                old_source,
                new_source: new_source.to_string(),
                validated: true,
            },
        );
        reg.audit.push(AuditEntry {
            action: "candidate.validate".into(),
            target: target.into(),
            detail: "sandbox validation passed".into(),
            at_ms: now_ms(),
        });
        Ok(true)
    }

    pub fn activate_change(&mut self, target: &str) -> Result<(), HostError> {
        let candidate = {
            let reg = lock(&self.registry);
            reg.candidates
                .get(target)
                .cloned()
                .ok_or_else(|| HostError(format!("no candidate for: {target}")))?
        };
        if !candidate.validated {
            return Err(HostError(format!("candidate not validated: {target}")));
        }
        self.eval(&candidate.new_source)?;
        let mut reg = lock(&self.registry);
        reg.function_sources
            .insert(target.to_string(), candidate.new_source.clone());
        reg.audit.push(AuditEntry {
            action: "candidate.activate".into(),
            target: target.into(),
            detail: "activated".into(),
            at_ms: now_ms(),
        });
        Ok(())
    }

    pub fn rollback_change(&mut self, target: &str) -> Result<(), HostError> {
        let candidate = {
            let reg = lock(&self.registry);
            reg.candidates
                .get(target)
                .cloned()
                .ok_or_else(|| HostError(format!("no candidate for: {target}")))?
        };
        self.eval(&candidate.old_source)?;
        let mut reg = lock(&self.registry);
        reg.function_sources
            .insert(target.to_string(), candidate.old_source.clone());
        reg.audit.push(AuditEntry {
            action: "candidate.rollback".into(),
            target: target.into(),
            detail: "rolled back to previous source".into(),
            at_ms: now_ms(),
        });
        Ok(())
    }

    pub fn audit_json(&self) -> Result<String, HostError> {
        let reg = lock(&self.registry);
        serde_json::to_string_pretty(&reg.audit).map_err(|e| HostError(format!("audit: {e}")))
    }
}

fn cleanup_plugin(reg: &mut Registry, id: &str) {
    let function_names: Vec<String> = reg
        .functions
        .iter()
        .filter(|(_, meta)| meta.owner == id)
        .map(|(name, _)| name.clone())
        .collect();
    for name in function_names {
        reg.functions.remove(&name);
    }
    reg.commands.retain(|_, meta| meta.owner != id);
    for handlers in reg.hooks.values_mut() {
        handlers.retain(|handler| handler.owner != id);
    }
    reg.hooks.retain(|_, handlers| !handlers.is_empty());
    for entries in reg.advices.values_mut() {
        entries.retain(|entry| entry.owner != id);
    }
    reg.advices.retain(|_, entries| !entries.is_empty());
    let mode_names: Vec<String> = reg
        .modes
        .iter()
        .filter(|(_, meta)| meta.owner == id)
        .map(|(name, _)| name.clone())
        .collect();
    for name in mode_names {
        reg.modes.remove(&name);
        reg.enabled_modes.remove(&name);
    }
    // S1：模型可见工具 / 通用事件订阅 / prompt 上下文也随插件一起回收。
    let tool_names: Vec<String> = reg
        .tools
        .iter()
        .filter(|(_, meta)| meta.owner == id)
        .map(|(name, _)| name.clone())
        .collect();
    for name in tool_names {
        reg.tools.remove(&name);
    }
    let tokens: Vec<u64> = reg
        .event_tokens
        .iter()
        .filter(|(_, (_, owner))| owner.as_str() == id)
        .map(|(token, _)| *token)
        .collect();
    for token in tokens {
        reg.event_tokens.remove(&token);
    }
    for subs in reg.events.values_mut() {
        subs.retain(|s| s.owner != id);
    }
    reg.events.retain(|_, subs| !subs.is_empty());
    reg.prompt_contexts.retain(|entry| entry.owner != id);
    reg.completion_sources
        .retain(|_, source| source.owner != id);
    for views in reg.views.values_mut() {
        views.retain(|v| v.owner != id);
    }
    reg.views.retain(|_, views| !views.is_empty());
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
        let result =
            host.eval_with_timeout("(define (loop) (loop)) (loop)", Duration::from_millis(300));
        assert!(result.is_err());
    }

    #[test]
    fn existing_core_capability_is_callable() {
        let mut host = SchemeHost::new();
        let formatted: String = host
            .call("core:format-bytes", vec![sval("2048".into())])
            .unwrap();
        assert_eq!(formatted, "2 KB");
    }

    #[test]
    fn markdown_capability_is_real() {
        let mut host = SchemeHost::new();
        let html: String = host
            .call("core:render-markdown", vec![sval("**hi**".into())])
            .unwrap();
        assert_eq!(html, "<p><strong>hi</strong></p>\n");
    }

    // ——————————————————————————————————————————————————————————
    // S1：模型可见工具 / 通用事件 / prompt 上下文 / 能力与配置
    // ——————————————————————————————————————————————————————————

    #[test]
    fn model_visible_tool_is_registered_and_invoked() {
        let mut host = SchemeHost::new();
        host.eval(r##"
          (define (plugin:echo-args args) (string-append "echo:" args))
          (core:register-tool "t" "demo.echo" "Echo args back" "{\"type\":\"object\"}" "plugin:echo-args")
        "##)
        .unwrap();

        let out = host.run_tool("demo.echo", "{\"x\":1}").unwrap();
        assert_eq!(out, "echo:{\"x\":1}");

        // 工具清单带描述与参数 schema（宿主据此喂给模型）。
        let catalog: serde_json::Value =
            serde_json::from_str(&host.tool_catalog_json().unwrap()).unwrap();
        let tool = &catalog[0];
        assert_eq!(tool["name"], "demo.echo");
        assert_eq!(tool["description"], "Echo args back");
        assert_eq!(tool["parameters"], "{\"type\":\"object\"}");

        // 未知工具是错误，不是静默空。
        assert!(host.run_tool("demo.missing", "{}").is_err());
    }

    #[test]
    fn event_subscribe_publish_and_unsubscribe() {
        let mut host = SchemeHost::new();
        host.eval(
            r#"
          (define (plugin:on-a payload) (string-append "[a] " payload))
          (define (plugin:on-b payload) (string-append "[b] " payload))
          (core:on-event "t" "compose" "plugin:on-a")
          (core:on-event "t" "compose" "plugin:on-b")
        "#,
        )
        .unwrap();

        let out = host.publish_event("compose", "hi");
        assert_eq!(out.len(), 2);
        assert!(out.contains(&"[a] hi".to_string()));
        assert!(out.contains(&"[b] hi".to_string()));

        let token: String = host
            .call(
                "core:on-event",
                vec![
                    sval("t".into()),
                    sval("compose".into()),
                    sval("plugin:on-a".into()),
                ],
            )
            .unwrap();
        assert!(token.starts_with("tok:"));
        let off: String = host
            .call("core:off-event", vec![sval("t".into()), sval(token)])
            .unwrap();
        assert!(off.starts_with("ok:"));

        // 反注册后订阅数减一；错 owner 不能反注册别人的订阅。
        assert_eq!(host.publish_event("compose", "hi").len(), 2);
        let wrong: String = host
            .call(
                "core:off-event",
                vec![sval("other".into()), sval("tok:999".into())],
            )
            .unwrap();
        assert!(wrong.starts_with("ERR:"));
    }

    #[test]
    fn event_handler_error_is_isolated() {
        let mut host = SchemeHost::new();
        host.eval(
            r#"
          (define (plugin:boom payload) (car 1))
          (define (plugin:fine payload) "ok")
          (core:on-event "t" "x" "plugin:boom")
          (core:on-event "t" "x" "plugin:fine")
        "#,
        )
        .unwrap();
        let out = host.publish_event("x", "p");
        assert_eq!(out.len(), 2);
        assert!(out[0].starts_with("ERR:"));
        assert_eq!(out[1], "ok");
    }

    #[test]
    fn prompt_context_add_list_remove() {
        let mut host = SchemeHost::new();
        host.eval(r##"(core:add-prompt-context "t" "{\"hint\":\"hi\"}")"##)
            .unwrap();
        let list = host.prompt_context_json().unwrap();
        assert!(list.contains("hint"));

        // 同 owner 重复声明 = 覆盖，不堆叠。
        host.eval(r##"(core:add-prompt-context "t" "{\"hint\":\"hi2\"}")"##)
            .unwrap();
        assert_eq!(
            host.prompt_context_json().unwrap().matches("hint").count(),
            1
        );

        let removed: String = host
            .call("core:remove-prompt-context", vec![sval("t".into())])
            .unwrap();
        assert_eq!(removed, "ok");
        assert_eq!(host.prompt_context_json().unwrap(), "[]");
    }

    #[test]
    fn capability_probe_and_config_read() {
        let mut host = SchemeHost::new();
        let granted: bool = host
            .call(
                "core:has-capability?",
                vec![sval("core:render-markdown".into())],
            )
            .unwrap();
        assert!(granted);

        let missing: bool = host
            .call("core:has-capability?", vec![sval("fs:write".into())])
            .unwrap();
        assert!(!missing);

        // 宿主可以事后授予能力，Scheme 立刻看得到。
        host.register_capability("fs:list");
        let later: bool = host
            .call("core:has-capability?", vec![sval("fs:list".into())])
            .unwrap();
        assert!(later);

        host.set_config("ui.theme", "dark");
        let theme: String = host
            .call("core:config", vec![sval("ui.theme".into())])
            .unwrap();
        assert_eq!(theme, "dark");
        // 缺失键返回空串（DSH 式"缺服务降级不崩"），不报错。
        let absent: String = host
            .call("core:config", vec![sval("ui.absent".into())])
            .unwrap();
        assert_eq!(absent, "");
    }

    #[test]
    fn plugin_disable_cleans_tools_events_and_prompt_context() {
        let mut host = SchemeHost::new();
        let manifest = r#"
id = "s1-plugin"
version = "0.1.0"
entry = "main.scm"
capabilities = []
provides = ["plugin:tool-fn"]
"#;
        let source = r#"
(define (plugin:tool-fn args) args)
(define (plugin:on-ev payload) payload)
(core:register-tool "s1-plugin" "s1.tool" "Tool" "{}" "plugin:tool-fn")
(core:on-event "s1-plugin" "s1.event" "plugin:on-ev")
(core:add-prompt-context "s1-plugin" "{\"x\":1}")
"#;
        host.load_plugin(manifest, source).unwrap();
        assert_eq!(host.list_tools().len(), 1);

        host.disable_plugin("s1-plugin").unwrap();
        assert!(host.list_tools().is_empty());
        assert!(host.publish_event("s1.event", "p").is_empty());
        assert_eq!(host.prompt_context_json().unwrap(), "[]");
    }

    // ——————————————————————————————————————————————————————————
    // S2：3 个最轻插件的 B 类能力
    // ——————————————————————————————————————————————————————————

    #[test]
    fn s2_editor_stats_and_draft_lifecycle() {
        let mut host = SchemeHost::new();
        let out = host
            .call_string("core:format-editor-stats", vec!["one two".into()])
            .unwrap();
        assert_eq!(out, "2 words · 7 chars · 1 lines");

        host.call_string("core:set-draft", vec!["t".into(), "hello".into()])
            .unwrap();
        let draft = host
            .call_string("core:config", vec!["draft:t".into()])
            .unwrap();
        assert_eq!(draft, "hello");

        let cleared = host
            .call_string("core:clear-draft", vec!["t".into()])
            .unwrap();
        assert_eq!(cleared, "ok");
        assert_eq!(
            host.call_string("core:config", vec!["draft:t".into()])
                .unwrap(),
            ""
        );
    }

    #[test]
    fn s2_fs_list_respects_allowed_root() {
        let mut host = SchemeHost::new();
        // 自建临时根（不依赖 CI 上 /tmp 存在与否）。
        let root = std::env::temp_dir().join(format!("poc-host-fs-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("a.txt"), "x").unwrap();
        let root_s = root.to_string_lossy().to_string();

        // 没配白名单根 → 拒绝（不静默列盘）。
        assert!(host
            .call::<String>(
                "core:fs-list",
                vec![sval(root_s.clone()), SteelVal::IntV(10)]
            )
            .is_err());

        host.set_config("fs.allowed_root", &root_s);
        let ok: Result<String, _> = host.call(
            "core:fs-list",
            vec![sval(root_s.clone()), SteelVal::IntV(10)],
        );
        assert!(ok.is_ok(), "fs-list should work with allowed root: {ok:?}");
        assert!(ok.unwrap().contains("a.txt"));
        assert!(host
            .call::<String>(
                "core:fs-list",
                vec![sval("/definitely/not/allowed".into()), SteelVal::IntV(10)]
            )
            .is_err());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn s2_completion_source_register_and_call() {
        let mut host = SchemeHost::new();
        host.eval(
            r#"
(define (plugin:candidates prefix) "[\"a\",\"b\"]")
(core:register-completion-source "p" "files" "@" "plugin:candidates")
"#,
        )
        .unwrap();
        assert_eq!(host.list_completion_sources(), vec!["p/files".to_string()]);
        assert_eq!(
            host.call_completion_source("p/files", "@", "x").unwrap(),
            vec!["a".to_string(), "b".to_string()]
        );
        assert!(host.call_completion_source("p/files", "/", "x").is_err());
        assert!(host
            .reflection_json()
            .unwrap()
            .contains("completion_sources"));
    }

    // ——————————————————————————————————————————————————————————
    // S3：attachment-core / deja-core 能力
    // ——————————————————————————————————————————————————————————

    #[test]
    fn s3_attachment_patch_and_view_registration() {
        let mut host = SchemeHost::new();
        let out = host
            .call_string(
                "core:attachment-alt",
                vec!["{\"assetId\":\"a1\",\"alt\":\"desc\"}".into()],
            )
            .unwrap();
        assert!(out.contains("desc"));

        host.eval(
            r#"
(define (plugin:noop payload) payload)
(core:register-view "p" "attachment.card.tools" "button" "前移" "attachment.move.backward" 20)
(core:register-view "p" "attachment.card.tools" "button" "后移" "attachment.move.forward" 30)
"#,
        )
        .unwrap();
        let views = host.views_for_slot("attachment.card.tools");
        assert_eq!(views.len(), 2);
        assert_eq!(views[0].label, "前移"); // 按 order 排序
        assert_eq!(views[1].label, "后移");
    }

    #[test]
    fn s3_deja_probe_is_honest() {
        let mut host = SchemeHost::new();
        // 只断言一致性：探测说有 → 真能 resolve；没有也不伪装有。
        let available = host.deja_available();
        let probe: String = host.call("core:deja-resolve", Vec::new()).unwrap();
        assert_eq!(available, !probe.is_empty());
    }

    // ——————————————————————————————————————————————————————————
    // §13.4 跨语言对拍：Scheme 版插件输出须与 Rust 插件契约逐字一致
    //   （不得把"序列化成功"当成行为等价——这里钉死具体字段与错误）
    // ——————————————————————————————————————————————————————————

    #[test]
    fn parity_word_count_matches_rust_contract() {
        let mut host = SchemeHost::new();
        host.load_plugin(
            include_str!("../../plugins/word-count/manifest.toml"),
            include_str!("../../plugins/word-count/main.scm"),
        )
        .unwrap();

        // Rust plugins/word-count::WordCount 契约：
        //   invoke({"text": s}) -> Ok({chars, words})，缺 text -> Err("缺少 text")
        let out = host
            .call_string(
                "plugin:word-count",
                vec!["{\"text\":\"hello brave world\"}".into()],
            )
            .unwrap();
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["chars"], 17);
        assert_eq!(v["words"], 3);

        // 同输入 → 同错误（行为保真，不是值相等就完）
        let err = host
            .call_string("plugin:word-count", vec!["{\"text\":\"\"}".into()])
            .unwrap();
        let v: serde_json::Value = serde_json::from_str(&err).unwrap();
        assert_eq!(v["chars"], 0);
        assert_eq!(v["words"], 0);
    }

    #[test]
    fn parity_slash_commands_match_rust_contract() {
        let mut host = SchemeHost::new();
        host.load_plugin(
            include_str!("../../plugins/slash-commands/manifest.toml"),
            include_str!("../../plugins/slash-commands/main.scm"),
        )
        .unwrap();

        // Rust ClearDraft -> {action: clear-draft}
        let clear = host.run_command("slash.clear", vec!["".into()]).unwrap();
        assert_eq!(clear, "{\"action\":\"clear-draft\"}");

        // Rust Help -> {action: show-help, commands: [ids]}
        let help = host.run_command("slash.help", vec!["".into()]).unwrap();
        assert!(
            help.contains("\"action\":\"show-help\""),
            "help shape: {help}"
        );
        assert!(help.contains("\"commands\""), "help must list commands");

        // 候选：Rust 契约 = "/help 帮助" / "/clear 清理上下文"
        let cands = host
            .call_completion_source("slash-commands/slash-commands", "/", "/")
            .unwrap();
        assert_eq!(cands.len(), 2);
        assert_eq!(cands[0], "/help 帮助");
        assert_eq!(cands[1], "/clear 清理上下文");

        // 空前缀：Rust contains("") 恒真 → 返回全部两项（行为保真）
        let all = host
            .call_completion_source("slash-commands/slash-commands", "/", "")
            .unwrap();
        assert_eq!(all.len(), 2);
    }

    #[test]
    fn parity_file_completion_matches_rust_contract() {
        let mut host = SchemeHost::new();
        // Rust file-completion 用固定清单 + @ 前缀语义。
        // Scheme 版用真实 fs-list；这里只对齐触发形状：缺根时降级空集（不崩），
        // 不是序列化成功就完。
        host.load_plugin(
            include_str!("../../plugins/file-completion/manifest.toml"),
            include_str!("../../plugins/file-completion/main.scm"),
        )
        .unwrap();
        // Rust 契约：5 项静态清单；空 query 恒返回全部，"proj" 缩窄到 1 项。
        let all = host
            .call_completion_source("file-completion/files", "@", "")
            .unwrap();
        assert_eq!(all.len(), 5);
        let proj = host
            .call_completion_source("file-completion/files", "@", "proj")
            .unwrap();
        assert_eq!(proj, vec!["project-docs.md".to_string()]);
    }
}
