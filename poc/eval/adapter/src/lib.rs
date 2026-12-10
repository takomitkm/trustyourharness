//! S4 适配层：把 SchemeHost 的插件注册镜像进 Composer 的服务面
//! （`composer-plugin-api` 的 Commands / Slots / CompletionSources / PromptContext）。
//!
//! 边界纪律：本 crate 是**新增适配层**，不修改/不合并任何既有 crate；
//! Host 仍只暴露 `core:*` 与 JSON 反射，不把 SteelVal 漏给 Composer。
//!
//! 线程模型：Steel `Engine` 内部用 `Rc`，不是 `Send/Sync`；而 Composer 的
//! `CommandHandler`/`CompletionSource.fetch` 要求 `Send+Sync`。适配层把 Host 放进
//! **thread-local 单例**，ZST handler 经 TLS 回到同一 Engine：
//! - wasm32（app-web 目标）单线程，天然满足；
//! - native 必须在安装 Host 的同一线程调用命令/候选源（文档化约束）。

use std::cell::RefCell;
use std::mem::ManuallyDrop;
use std::sync::Arc;

use composer_plugin_api::{
    CandidateDto, CommandHandler, Commands, CompletionSource, CompletionSources, Context,
    PromptContext, Slots, TriggerKind, ViewContribution,
};
use scheme_host::SchemeHost;
use serde_json::Value;

#[cfg(test)]
mod tests;

thread_local! {
    // Steel Engine 在线程 TLS 析构阶段 drop 会 panic（CI 实测 SIGABRT）；
    // 用 ManuallyDrop 故意保持进程级存活（wasm32 单线程=进程级，native 同线程复用）。
    pub(crate) static HOST: RefCell<Option<ManuallyDrop<SchemeHost>>> = const { RefCell::new(None) };
}

/// reflection_json 中 BTreeMap 序列化为 object、Vec 序列化为 array；
/// 适配层对两者都接受，避免形状差异导致静默丢弃注册。
fn entries<'a>(value: &'a Value) -> Vec<&'a Value> {
    match value {
        Value::Array(list) => list.iter().collect(),
        Value::Object(map) => map.values().collect(),
        _ => vec![],
    }
}

#[derive(Debug)]
pub enum AdapterError {
    Host(String),
    Json(String),
    NoHost,
}

impl std::fmt::Display for AdapterError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AdapterError::Host(s) => write!(f, "host: {s}"),
            AdapterError::Json(s) => write!(f, "json: {s}"),
            AdapterError::NoHost => write!(f, "no scheme host installed on this thread"),
        }
    }
}
impl std::error::Error for AdapterError {}

/// ZST handler：经 TLS 回到同一 Engine 调用 Scheme 函数。
struct SchemeCommand {
    function: &'static str,
}

impl CommandHandler for SchemeCommand {
    fn invoke(&self, payload: &Value) -> Result<Value, String> {
        HOST.with(|cell| {
            let mut borrow = cell.borrow_mut();
            let host = borrow.as_mut().ok_or("no scheme host installed")?;
            // Composer 命令面统一 JSON：Scheme 插件按字段取值（core:json-field），
            // 与 Rust CommandHandler 的 payload.get(...) 同语义。
            let arg = serde_json::to_string(payload).map_err(|e| e.to_string())?;
            let out = host
                .call_string(self.function, vec![arg])
                .map_err(|e| e.to_string())?;
            Ok(serde_json::from_str::<Value>(&out).unwrap_or(Value::String(out)))
        })
    }
}

/// Scheme completion source → Composer `CompletionSource`（ZST 捕获，TLS 调用）。
fn make_completion_source(
    name: String,
    trigger: String,
    function: &'static str,
) -> CompletionSource {
    let kinds: Vec<TriggerKind> = match trigger.as_str() {
        "/" | "slash" => vec![TriggerKind::Slash],
        "@" | "reference" => vec![TriggerKind::Reference],
        _ => vec![],
    };
    CompletionSource {
        name,
        triggers: kinds,
        fetch: Arc::new(move |query: &str| {
            HOST.with(|cell| {
                let mut borrow = cell.borrow_mut();
                let Some(host) = borrow.as_mut() else {
                    return vec![];
                };
                let raw = host
                    .call_string(function, vec![query.to_string()])
                    .unwrap_or_default();
                // 两种形状：纯字符串（label=insert_text）或
                // {label, insert_text} 对象（@ 引用要写回 @ 前缀，label 不带）。
                let values: Vec<Value> = serde_json::from_str(&raw).unwrap_or_default();
                values
                    .into_iter()
                    .filter_map(|value| match value {
                        Value::String(label) => Some(CandidateDto {
                            insert_text: label.clone(),
                            label,
                        }),
                        Value::Object(map) => {
                            let label = map.get("label")?.as_str()?.to_string();
                            let insert_text = map
                                .get("insert_text")
                                .and_then(|v| v.as_str())
                                .unwrap_or(&label)
                                .to_string();
                            Some(CandidateDto { label, insert_text })
                        }
                        _ => None,
                    })
                    .collect()
            })
        }),
    }
}

/// 适配层无状态；`sync` 把 Host 安装到 TLS 并返回镜像后的 Composer Context。
pub struct SchemeComposerAdapter;

impl SchemeComposerAdapter {
    pub fn new() -> Self {
        Self
    }

    /// 把 `host` 的插件注册镜像进标准 Composer 服务面。
    pub fn sync(&self, host: SchemeHost) -> Result<Context, AdapterError> {
        let reflection = host
            .reflection_json()
            .map_err(|e| AdapterError::Host(e.to_string()))?;
        let doc: Value =
            serde_json::from_str(&reflection).map_err(|e| AdapterError::Json(e.to_string()))?;

        let mut ctx = Context::new();
        ctx.provide(Arc::new(Commands::default()))
            .map_err(AdapterError::Host)?;
        ctx.provide(Arc::new(Slots::default()))
            .map_err(AdapterError::Host)?;
        ctx.provide(Arc::new(CompletionSources::default()))
            .map_err(AdapterError::Host)?;
        ctx.provide(Arc::new(PromptContext::default()))
            .map_err(AdapterError::Host)?;

        // 命令：Scheme 函数名以 'static 存在（POC 生命周期=进程级）。
        let commands = ctx.get::<Commands>().expect("just provided");
        let mut plugin_ids: Vec<String> = vec![];
        if let Some(value) = doc.get("commands") {
            for entry in entries(value) {
                let name = entry["name"].as_str().unwrap_or("");
                let function = entry["function"].as_str().unwrap_or("");
                let owner = entry["owner"].as_str().unwrap_or("").to_string();
                if name.is_empty() || function.is_empty() {
                    continue;
                }
                if !owner.is_empty() && !plugin_ids.contains(&owner) {
                    plugin_ids.push(owner);
                }
                let function: &'static str = Box::leak(function.to_string().into_boxed_str());
                commands
                    .register(name, Arc::new(SchemeCommand { function }))
                    .map_err(AdapterError::Host)?;
            }
        }

        let slots = ctx.get::<Slots>().expect("just provided");
        if let Some(map) = doc.get("views").and_then(|v| v.as_object()) {
            for (slot, entries) in map {
                let Some(entries) = entries.as_array() else {
                    continue;
                };
                for entry in entries {
                    let action = entry["action"].as_str().unwrap_or("");
                    slots.register_view(
                        entry["owner"].as_str().unwrap_or(""),
                        ViewContribution {
                            slot: composer_plugin_api::SlotId(slot.clone()),
                            component: entry["component"].as_str().unwrap_or("").to_string(),
                            label: entry["label"].as_str().unwrap_or("").to_string(),
                            action: if action.is_empty() {
                                None
                            } else {
                                Some(composer_plugin_api::CommandId(action.to_string()))
                            },
                            props: Value::Null,
                            order: entry["order"].as_i64().unwrap_or(0) as i32,
                            plugin: String::new(),
                        },
                    );
                }
            }
        }
        for id in &plugin_ids {
            slots.note_plugin(id);
        }

        let sources = ctx.get::<CompletionSources>().expect("just provided");
        if let Some(value) = doc.get("completion_sources") {
            // 按注册序号恢复插件装载顺序（Rust 版顺序 = 注册顺序；BTreeMap 按 key 会打乱）。
            let mut ordered = entries(value);
            ordered.sort_by_key(|entry| entry["seq"].as_u64().unwrap_or(u64::MAX));
            for entry in ordered {
                let key = entry["key"].as_str().unwrap_or("");
                let trigger = entry["trigger"].as_str().unwrap_or("");
                let function = entry["function"].as_str().unwrap_or("");
                if key.is_empty() || function.is_empty() {
                    continue;
                }
                let function: &'static str = Box::leak(function.to_string().into_boxed_str());
                sources.register(make_completion_source(
                    key.to_string(),
                    trigger.to_string(),
                    function,
                ));
            }
        }

        let prompt = ctx.get::<PromptContext>().expect("just provided");
        if let Some(list) = doc.get("prompt_contexts").and_then(|v| v.as_array()) {
            for entry in list {
                let owner = entry["owner"].as_str().unwrap_or("");
                let value: Value = entry["value"]
                    .as_str()
                    .and_then(|s| serde_json::from_str(s).ok())
                    .unwrap_or(Value::Null);
                let owner: &'static str = Box::leak(owner.to_string().into_boxed_str());
                prompt.register(owner, value);
            }
        }

        // 把已解析的骨架先存回 host（保活函数定义），再安装到 TLS。
        HOST.with(|cell| {
            *cell.borrow_mut() = Some(ManuallyDrop::new(host));
        });
        Ok(ctx)
    }

    /// 取回当前线程安装的 Host（测试/卸载用）。
    pub fn take_host(&self) -> Result<ManuallyDrop<SchemeHost>, AdapterError> {
        HOST.with(|cell| cell.borrow_mut().take().ok_or(AdapterError::NoHost))
    }
}

impl Default for SchemeComposerAdapter {
    fn default() -> Self {
        Self::new()
    }
}
