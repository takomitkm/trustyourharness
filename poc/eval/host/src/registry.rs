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
}
