use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginState {
    Discovered,
    Validated,
    Loaded,
    Initialized,
    Active,
    Deactivating,
    Disabled,
    Unloaded,
}

#[derive(Clone, Debug, Serialize)]
pub struct FunctionMeta {
    pub name: String,
    pub owner: String,
    pub description: String,
    pub replaceable: bool,
    pub adviceable: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct CommandMeta {
    pub name: String,
    pub owner: String,
    pub description: String,
    pub function: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct HookHandler {
    pub owner: String,
    pub function: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct AdviceEntry {
    pub owner: String,
    pub function: String,
    pub kind: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct ModeMeta {
    pub name: String,
    pub owner: String,
    pub description: String,
    pub on_function: String,
    pub off_function: String,
    pub enabled: bool,
}

/// 模型可见工具（DSH `ctx.tools.register(defineTool)` 对等面）：名字 + 描述 +
/// 参数 JSON Schema + 执行体所在的 Scheme 函数名。
#[derive(Clone, Debug, Serialize)]
pub struct ToolMeta {
    pub name: String,
    pub owner: String,
    pub description: String,
    pub parameters: String,
    pub function: String,
}

/// 通用事件订阅（DSH `ctx.on(event)` 对等面）：token 可反注册。
#[derive(Clone, Debug, Serialize)]
pub struct EventSubscription {
    pub token: u64,
    pub owner: String,
    pub event: String,
    pub function: String,
}

/// UI 视图贡献（DSH 插件的 slot 贡献对等面）。
#[derive(Clone, Debug, Serialize)]
pub struct ViewMeta {
    pub owner: String,
    pub slot: String,
    pub component: String,
    pub label: String,
    pub action: String,
    pub order: i64,
}

/// 补全候选源（DSH 的 completion source 对等面）：trigger 与 Scheme 函数。
#[derive(Clone, Debug, Serialize)]
pub struct CompletionSourceMeta {
    pub key: String,
    pub owner: String,
    pub name: String,
    pub trigger: String,
    pub function: String,
    /// 注册序号：BTreeMap 按 key 排序会打乱插件装载顺序（Rust 版是注册顺序），
    /// 消费方（adapter）按 seq 升序恢复。
    pub seq: u64,
}

/// 发送前的系统提示上下文贡献（DSH `ctx.systemPrompt.context` 对等面）。
#[derive(Clone, Debug, Serialize)]
pub struct PromptContextEntry {
    pub owner: String,
    pub value: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct PluginMeta {
    pub id: String,
    pub version: String,
    pub entry: String,
    pub dependencies: Vec<String>,
    pub capabilities: Vec<String>,
    pub provides: Vec<String>,
    pub state: PluginState,
}

#[derive(Clone, Debug, Serialize)]
pub struct AuditEntry {
    pub action: String,
    pub target: String,
    pub detail: String,
    pub at_ms: u128,
}

#[derive(Clone, Debug)]
pub struct Candidate {
    pub old_source: String,
    pub new_source: String,
    pub validated: bool,
}

#[derive(Default)]
pub struct Registry {
    pub functions: BTreeMap<String, FunctionMeta>,
    pub commands: BTreeMap<String, CommandMeta>,
    pub hooks: BTreeMap<String, Vec<HookHandler>>,
    pub advices: BTreeMap<String, Vec<AdviceEntry>>,
    pub modes: BTreeMap<String, ModeMeta>,
    pub enabled_modes: BTreeSet<String>,
    pub plugins: BTreeMap<String, PluginMeta>,
    pub plugin_sources: BTreeMap<String, String>,
    pub function_sources: BTreeMap<String, String>,
    pub candidates: BTreeMap<String, Candidate>,
    pub audit: Vec<AuditEntry>,
    // ——— S1：DSH 对等服务面 ———
    pub tools: BTreeMap<String, ToolMeta>,
    pub events: BTreeMap<String, Vec<EventSubscription>>,
    /// token → (event, owner)：供 `core:off-event` 反注册。
    pub event_tokens: BTreeMap<u64, (String, String)>,
    pub next_event_token: u64,
    pub prompt_contexts: Vec<PromptContextEntry>,
    /// 宿主**已授予**的能力（`core:has-capability?` 查这张表）。
    pub capabilities: BTreeSet<String>,
    /// 宿主配置（`core:config` 读这张表；缺失键返回空串，不报错）。
    pub config: BTreeMap<String, String>,
    // ——— S2：3 个最轻插件的能力面 ———
    /// 补全候选源（owner/name → 元数据）。
    pub completion_sources: BTreeMap<String, CompletionSourceMeta>,
    /// 下一个补全源注册序号。
    pub next_completion_seq: u64,
    /// UI 视图贡献（owner/slot → 列表）。
    pub views: BTreeMap<String, Vec<ViewMeta>>,
}
