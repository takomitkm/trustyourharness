//! 旧格式 `ScopeState` JSON 的显式迁移（四层规格 §3.6，Phase B）。
//!
//! 旧格式 = composer-core `ScopeState` 的直接 serde 布局（审计 #6：L1 即 L2）。
//! 本模块用**纯 String 镜像 schema** 解析旧 JSON（本 crate 零 composer-core 依赖，
//! 该禁令由不写那行代码保证），转换到独立 [`PersistedScopeV1`]。
//!
//! 迁移纪律（规格 §3.6 六步 + 任务 B2）：
//! 1. 原始旧数据由调用方保留（本函数是纯函数——不写盘、失败不产生任何输出）；
//! 2. 解析失败（坏 JSON/未知 schema/未知枚举）明确报错，**不产生部分迁移产物**；
//! 3. 附件/引用身份逐一保留：旧格式无元数据 → 不编造（name/media_type 留空），
//!    可用性如实 Missing；`AssetStore` 元数据可用时经 resolver 恢复（Available）；
//!    引用保留原 ID + kind="unresolved"，禁静默删除；
//! 4. PendingReceipt 保留**完整**回执数据（不能只存 count）；
//! 5. 迁移产物经 [`PersistedScopeV1::validate`] 校验后才返回；
//! 6. 时间戳派生自 submissions 的 min/max（旧格式无 scope 级时间戳，不虚构其他来源）。
//!
//! 幂等：同输入恒同输出——迁移中断后重跑同一份旧数据得到相同产物，可安全重试。

use crate::content::{
    PersistedAssetAvailabilityV1, PersistedAssetV1, PersistedBlockV1, PersistedComposerContentV1,
    PersistedDocumentV1, PersistedInlineV1, PersistedReferenceV1, PersistedTextMarkV1,
};
use crate::envelope::PersistedEnvelopeV1;
use crate::scope::{
    PersistedDeliveryResultV1, PersistedDeliveryV1, PersistedDraftV1, PersistedPendingReceiptV1,
    PersistedReceiptV1, PersistedScopeV1, PersistedStatusV1, PersistedSubmissionV1,
};
use crate::ValidationError;
use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;

/// 旧格式 `schema` 字段的已知值（composer-core `ScopeState::new` 写 1）。
pub const LEGACY_SCHEMA_V1: u32 = 1;

// ————— 旧格式镜像 schema（形状对齐 composer-core state.rs 的 serde 布局）—————

/// 旧 `ScopeState`。字段名/嵌套与旧 serde 布局逐一对齐，类型全部弱化为 String/JSON
/// ——身份在新格式中重新成为独立命名空间，但迁移期必须逐字符保留原值。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LegacyScopeStateV1 {
    pub schema: u32,
    pub scope: String,
    pub revision: u64,
    pub draft: LegacyDraftV1,
    pub submissions: Vec<LegacySubmissionV1>,
    pub active_turn: Option<String>,
    /// 旧类型是 `BTreeSet<TurnId>`——serde 输出为**已排序** JSON 数组。
    pub finished_turns: Vec<String>,
    pub pending_receipts: Vec<LegacyPendingReceiptV1>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LegacyDraftV1 {
    pub generation: String,
    pub revision: u64,
    pub snapshot: LegacySnapshotV1,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LegacySnapshotV1 {
    pub text: String,
    pub attachment_ids: Vec<String>,
    pub reference_ids: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LegacySubmissionV1 {
    pub id: String,
    pub scope: String,
    pub source_generation: String,
    pub snapshot: LegacySnapshotV1,
    pub status: String,
    pub delivery: String,
    pub queued_for_turn: Option<String>,
    pub attempt: Option<String>,
    pub attempts: u32,
    pub created_at_ms: u64,
    pub reason: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LegacyPendingReceiptV1 {
    pub id: String,
    pub attempt: Option<String>,
    pub result: LegacyDeliveryResultV1,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "lowercase")]
pub enum LegacyDeliveryResultV1 {
    Accepted { receipt: LegacyReceiptV1 },
    Rejected { reason: String },
    Uncertain { reason: String },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LegacyReceiptV1 {
    pub id: String,
    pub scope: String,
    pub turn: String,
}

// ————— 迁移输入/输出 —————

/// AssetStore 元数据恢复钩子的查询单元（§3.6：旧附件元数据从原 AssetStore 尝试恢复）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegacyAssetMeta {
    pub name: String,
    pub media_type: String,
    pub size_bytes: u64,
    pub alt: Option<String>,
    pub send_as_file: bool,
    /// BlobStore 的内容寻址引用；旧格式本身没有，恢复到多少算多少（None=未恢复）。
    pub blob_hash: Option<String>,
}

/// 宿主提供的资产元数据解析器：AssetId → 已知元数据（None = 无法恢复 → Missing）。
pub type LegacyAssetResolver<'a> = dyn Fn(&str) -> Option<LegacyAssetMeta> + 'a;

/// 迁移产物：可直接入库的新格式信封 + 供验收对照的报告。
#[derive(Clone, Debug, PartialEq)]
pub struct LegacyMigration {
    pub envelope: PersistedEnvelopeV1,
    pub report: LegacyMigrationReport,
}

/// 迁移对照报告（写入 OUT 报告与迁移验收测试）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegacyMigrationReport {
    pub legacy_schema: u32,
    pub scope_id: String,
    /// 旧 submissions 条数 == 新 submissions 条数（身份校验之一）。
    pub submission_count: usize,
    /// 无法恢复元数据而标记 Missing 的附件数（草稿+全部 submissions）。
    pub attachments_missing: usize,
    /// 保留原 ID 的未解析引用数（草稿+全部 submissions）。
    pub references_unresolved: usize,
    /// 派生时间戳：min(submissions.created_at_ms)，无记录时 0。
    pub derived_created_at_ms: u64,
    /// 派生时间戳：max(submissions.created_at_ms)，无记录时 0。
    pub derived_updated_at_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LegacyMigrationError {
    /// 坏 JSON：不产生任何产物，调用方保留旧数据原样。
    CorruptJson(String),
    /// 旧 schema 不是本迁移器认识的版本（明确报错，不静默猜）。
    UnsupportedLegacySchema { found: u32 },
    /// JSON 合法但形状不符合旧格式（未知枚举值/缺字段等）。
    InvalidShape(String),
    /// 转换产物未通过新格式自校验（身份/引用/扩展卫生）。
    Validation(ValidationError),
}

impl std::fmt::Display for LegacyMigrationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LegacyMigrationError::CorruptJson(detail) => write!(f, "旧格式 JSON 解析失败: {detail}"),
            LegacyMigrationError::UnsupportedLegacySchema { found } => {
                write!(f, "不支持的旧 schema 版本 {found}（本迁移器支持 {LEGACY_SCHEMA_V1}）")
            }
            LegacyMigrationError::InvalidShape(detail) => write!(f, "旧格式形状不合法: {detail}"),
            LegacyMigrationError::Validation(error) => {
                write!(f, "迁移产物未通过校验: {}", error.problems.join("；"))
            }
        }
    }
}

/// 解析旧 `ScopeState` JSON 并迁移到独立持久化格式（纯函数：不写盘、可重试）。
///
/// `resolver`：宿主 AssetStore 元数据恢复钩子（Phase C 前通常 None → 全部 Missing）。
pub fn migrate_legacy_scope(
    bytes: &[u8],
    resolver: Option<&LegacyAssetResolver<'_>>,
) -> Result<LegacyMigration, LegacyMigrationError> {
    let legacy: LegacyScopeStateV1 = serde_json::from_slice(bytes)
        .map_err(|error| LegacyMigrationError::CorruptJson(error.to_string()))?;
    if legacy.schema != LEGACY_SCHEMA_V1 {
        return Err(LegacyMigrationError::UnsupportedLegacySchema {
            found: legacy.schema,
        });
    }
    let scope = migrate_parsed(legacy, resolver)?;
    let report = migration_report(&scope, report_inputs(&scope));
    let envelope = PersistedEnvelopeV1::new(scope);
    // 迁移产物必须先过新格式自校验（§3.6 第 5 步）——失败即整体失败，无部分产物。
    envelope
        .payload
        .validate()
        .map_err(LegacyMigrationError::Validation)?;
    Ok(LegacyMigration { envelope, report })
}

/// 已解析旧结构 → 新持久化 Scope（身份逐一保留）。
fn migrate_parsed(
    legacy: LegacyScopeStateV1,
    resolver: Option<&LegacyAssetResolver<'_>>,
) -> Result<PersistedScopeV1, LegacyMigrationError> {
    if legacy.scope.trim().is_empty() {
        return Err(LegacyMigrationError::InvalidShape("scope 为空".into()));
    }
    if legacy.draft.generation.trim().is_empty() {
        return Err(LegacyMigrationError::InvalidShape(
            "draft.generation 为空".into(),
        ));
    }
    let draft = PersistedDraftV1 {
        generation_id: legacy.draft.generation,
        draft_revision: legacy.draft.revision,
        content: migrate_snapshot(&legacy.draft.snapshot, resolver)?,
    };
    let mut submissions = Vec::with_capacity(legacy.submissions.len());
    for item in &legacy.submissions {
        if item.id.trim().is_empty() {
            return Err(LegacyMigrationError::InvalidShape(format!(
                "submission 空 id（scope={}）",
                legacy.scope
            )));
        }
        if item.scope != legacy.scope {
            return Err(LegacyMigrationError::InvalidShape(format!(
                "submission {} 的 scope {} 与台账 {} 不一致",
                item.id, item.scope, legacy.scope
            )));
        }
        submissions.push(PersistedSubmissionV1 {
            message_id: item.id.clone(),
            scope_id: item.scope.clone(),
            generation_id: item.source_generation.clone(),
            content: migrate_snapshot(&item.snapshot, resolver)?,
            delivery: parse_delivery(&item.delivery)?,
            status: parse_status(&item.status)?,
            queued_for_turn_id: item.queued_for_turn.clone(),
            attempt_id: item.attempt.clone(),
            attempts: item.attempts,
            created_at_ms: item.created_at_ms,
            reason: item.reason.clone(),
            // 旧格式不在 Submission 上存最终回执（回执数据只在 pending_receipts）——
            // 不编造，如实 None。
            receipt: None,
        });
    }
    let pending_receipts = legacy
        .pending_receipts
        .iter()
        .map(|pending| PersistedPendingReceiptV1 {
            message_id: pending.id.clone(),
            attempt_id: pending.attempt.clone(),
            result: match &pending.result {
                LegacyDeliveryResultV1::Accepted { receipt } => {
                    PersistedDeliveryResultV1::Accepted {
                        receipt: PersistedReceiptV1 {
                            message_id: receipt.id.clone(),
                            scope_id: receipt.scope.clone(),
                            turn_id: receipt.turn.clone(),
                        },
                    }
                }
                LegacyDeliveryResultV1::Rejected { reason } => {
                    PersistedDeliveryResultV1::Rejected {
                        reason: reason.clone(),
                    }
                }
                LegacyDeliveryResultV1::Uncertain { reason } => {
                    PersistedDeliveryResultV1::Uncertain {
                        reason: reason.clone(),
                    }
                }
            },
        })
        .collect();
    // 派生时间戳：旧格式没有 scope 级 created/updated，取 submissions 的 min/max
    //（这是从旧数据**推导**而非虚构来源；无记录时 0 并在报告中如实反映）。
    let created = legacy
        .submissions
        .iter()
        .map(|item| item.created_at_ms)
        .min()
        .unwrap_or(0);
    let updated = legacy
        .submissions
        .iter()
        .map(|item| item.created_at_ms)
        .max()
        .unwrap_or(0);
    Ok(PersistedScopeV1 {
        scope_id: legacy.scope,
        store_revision: legacy.revision,
        draft,
        submissions,
        active_turn_id: legacy.active_turn,
        finished_turn_ids: legacy.finished_turns,
        pending_receipts,
        created_at_ms: created,
        updated_at_ms: updated,
        extensions: serde_json::Map::new(),
    })
}

/// 旧快照 → 新内容：身份保留 + 诚实标注（§3.6 迁移规则表）。
fn migrate_snapshot(
    snapshot: &LegacySnapshotV1,
    resolver: Option<&LegacyAssetResolver<'_>>,
) -> Result<PersistedComposerContentV1, LegacyMigrationError> {
    // 附件：优先从 resolver 恢复元数据；恢复不到 → Missing + 空 metadata（不编造）。
    let mut attachments_missing = 0usize;
    let mut assets = Vec::with_capacity(snapshot.attachment_ids.len());
    let mut seen_assets = std::collections::BTreeSet::new();
    for id in &snapshot.attachment_ids {
        if id.trim().is_empty() || !seen_assets.insert(id.as_str()) {
            return Err(LegacyMigrationError::InvalidShape(format!(
                "附件 ID 重复或为空: {id}"
            )));
        }
        let meta = resolver.and_then(|resolve| resolve(id));
        let (name, media_type, size_bytes, alt, send_as_file, blob_hash, availability) =
            match meta {
                Some(meta) => (
                    meta.name,
                    meta.media_type,
                    meta.size_bytes,
                    meta.alt,
                    meta.send_as_file,
                    meta.blob_hash,
                    PersistedAssetAvailabilityV1::Available,
                ),
                None => {
                    attachments_missing += 1;
                    (
                        String::new(),
                        String::new(),
                        0,
                        None,
                        false,
                        None,
                        PersistedAssetAvailabilityV1::Missing,
                    )
                }
            };
        assets.push(PersistedAssetV1 {
            id: id.clone(),
            blob_hash,
            name,
            media_type,
            size_bytes,
            alt,
            send_as_file,
            availability,
            version: 1,
        });
    }
    // 引用：保留原 ID + 未解析状态（禁静默删除；详情缺失不编造）。
    let mut references_unresolved = 0usize;
    let mut references = Vec::with_capacity(snapshot.reference_ids.len());
    let mut seen_references = std::collections::BTreeSet::new();
    for id in &snapshot.reference_ids {
        if id.trim().is_empty() || !seen_references.insert(id.as_str()) {
            return Err(LegacyMigrationError::InvalidShape(format!(
                "引用 ID 重复或为空: {id}"
            )));
        }
        references_unresolved += 1;
        references.push(PersistedReferenceV1 {
            id: id.clone(),
            kind: "unresolved".into(),
            label: None,
            value: JsonValue::Null,
            version: 1,
        });
    }
    let content = PersistedComposerContentV1 {
        document: PersistedDocumentV1 {
            version: 1,
            blocks: legacy_text_blocks(&snapshot.text),
        },
        assets,
        references,
    };
    // 报告计数借内容算（此处只返回 content，计数在 report_inputs 重算——保持纯函数单一出口）。
    let _ = (attachments_missing, references_unresolved);
    Ok(content)
}

/// 旧纯文本 → 文档块：整段文本放进单个 Paragraph/Text（无损——plain_text 投影
/// 恒等于原文，含换行；**不**按 \n 拆段——那是解释，不是迁移）。
fn legacy_text_blocks(text: &str) -> Vec<PersistedBlockV1> {
    vec![PersistedBlockV1::Paragraph {
        node_id: "n0".into(),
        children: vec![PersistedInlineV1::Text {
            node_id: "n0:t0".into(),
            text: text.to_string(),
            marks: Vec::<PersistedTextMarkV1>::new(),
        }],
    }]
}

fn parse_status(raw: &str) -> Result<PersistedStatusV1, LegacyMigrationError> {
    match raw {
        "queued" => Ok(PersistedStatusV1::Queued),
        "sending" => Ok(PersistedStatusV1::Sending),
        "accepted" => Ok(PersistedStatusV1::Accepted),
        "rejected" => Ok(PersistedStatusV1::Rejected),
        "uncertain" => Ok(PersistedStatusV1::Uncertain),
        "cancelled" => Ok(PersistedStatusV1::Cancelled),
        other => Err(LegacyMigrationError::InvalidShape(format!(
            "未知 status: {other}"
        ))),
    }
}

fn parse_delivery(raw: &str) -> Result<PersistedDeliveryV1, LegacyMigrationError> {
    match raw {
        "start" => Ok(PersistedDeliveryV1::Start),
        "steer" => Ok(PersistedDeliveryV1::Steer),
        other => Err(LegacyMigrationError::InvalidShape(format!(
            "未知 delivery: {other}"
        ))),
    }
}

fn count_missing_and_unresolved(scope: &PersistedScopeV1) -> (usize, usize) {
    let mut missing = 0;
    let mut unresolved = 0;
    let mut tally = |content: &PersistedComposerContentV1| {
        for asset in &content.assets {
            if asset.availability == PersistedAssetAvailabilityV1::Missing {
                missing += 1;
            }
        }
        for reference in &content.references {
            if reference.kind == "unresolved" {
                unresolved += 1;
            }
        }
    };
    tally(&scope.draft.content);
    for submission in &scope.submissions {
        tally(&submission.content);
    }
    (missing, unresolved)
}

fn report_inputs(scope: &PersistedScopeV1) -> (u32, usize, usize, usize) {
    let (missing, unresolved) = count_missing_and_unresolved(scope);
    (1, scope.submissions.len(), missing, unresolved)
}

fn migration_report(
    scope: &PersistedScopeV1,
    inputs: (u32, usize, usize, usize),
) -> LegacyMigrationReport {
    LegacyMigrationReport {
        legacy_schema: inputs.0,
        scope_id: scope.scope_id.clone(),
        submission_count: inputs.1,
        attachments_missing: inputs.2,
        references_unresolved: inputs.3,
        derived_created_at_ms: scope.created_at_ms,
        derived_updated_at_ms: scope.updated_at_ms,
    }
}

// ————— 测试（任务 B2 的 12 类用例）—————

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scope::PersistedStatusV1;

    /// 构造与 composer-core serde 布局逐字段一致的旧 JSON（手动书写，作为冻结样本）。
    fn legacy_json(submissions: &str, pending: &str, active_turn: &str, finished_turns: &str) -> String {
        format!(
            r#"{{
                "schema": 1,
                "scope": "demo/main",
                "revision": 7,
                "draft": {{
                    "generation": "gen-3",
                    "revision": 2,
                    "snapshot": {{
                        "text": "你好世界",
                        "attachment_ids": ["asset-001"],
                        "reference_ids": ["ref-001"]
                    }}
                }},
                "submissions": [{submissions}],
                "active_turn": {active_turn},
                "finished_turns": [{finished_turns}],
                "pending_receipts": [{pending}]
            }}"#,
            submissions = submissions,
            pending = pending,
            active_turn = active_turn,
            finished_turns = finished_turns,
        )
    }

    fn empty_submissions() -> String {
        String::new()
    }

    fn queued_submission(id: &str) -> String {
        format!(
            r#"{{
                "id": "{id}",
                "scope": "demo/main",
                "source_generation": "gen-0",
                "snapshot": {{"text": "消息{id}", "attachment_ids": [], "reference_ids": []}},
                "status": "queued",
                "delivery": "start",
                "queued_for_turn": null,
                "attempt": null,
                "attempts": 0,
                "created_at_ms": 100,
                "reason": null
            }}"#
        )
    }

    fn accepted_submission(id: &str) -> String {
        format!(
            r#"{{
                "id": "{id}",
                "scope": "demo/main",
                "source_generation": "gen-0",
                "snapshot": {{"text": "已受理", "attachment_ids": [], "reference_ids": []}},
                "status": "accepted",
                "delivery": "start",
                "queued_for_turn": "turn-1",
                "attempt": "a1",
                "attempts": 1,
                "created_at_ms": 200,
                "reason": null
            }}"#
        )
    }

    fn pending_accepted_receipt(id: &str) -> String {
        format!(
            r#"{{"id": "{id}", "attempt": "a2", "result": {{"status": "accepted", "receipt": {{"id": "{id}", "scope": "demo/main", "turn": "turn-1"}}}}}}"#
        )
    }

    /// 1. 空 Scope：无 submissions、空文本草稿、无附件引用。
    #[test]
    fn empty_scope_migrates() {
        let json = r#"{
            "schema": 1, "scope": "s", "revision": 0,
            "draft": {"generation": "gen-0", "revision": 0,
                "snapshot": {"text": "", "attachment_ids": [], "reference_ids": []}},
            "submissions": [], "active_turn": null, "finished_turns": [],
            "pending_receipts": []
        }"#;
        let migration = migrate_legacy_scope(json.as_bytes(), None).unwrap();
        assert_eq!(migration.report.submission_count, 0);
        assert_eq!(migration.report.attachments_missing, 0);
        assert_eq!(migration.report.references_unresolved, 0);
        assert_eq!(migration.envelope.payload.draft.generation_id, "gen-0");
        assert_eq!(migration.envelope.payload.store_revision, 0);
    }

    /// 2. 普通 Draft：文本 + 附件身份保留（无 AssetStore → Missing）。
    #[test]
    fn plain_draft_keeps_text_and_marks_assets_missing() {
        let json = legacy_json(&empty_submissions(), "", "null", "");
        let migration = migrate_legacy_scope(json.as_bytes(), None).unwrap();
        let draft = &migration.envelope.payload.draft;
        assert_eq!(draft.generation_id, "gen-3");
        assert_eq!(draft.draft_revision, 2);
        assert_eq!(draft.content.document.blocks.len(), 1);
        match &draft.content.document.blocks[0] {
            PersistedBlockV1::Paragraph { children, .. } => match &children[0] {
                PersistedInlineV1::Text { text, .. } => assert_eq!(text, "你好世界"),
                other => panic!("期望 Text 节点，得到 {other:?}"),
            },
            other => panic!("期望 Paragraph，得到 {other:?}"),
        }
        assert_eq!(draft.content.assets.len(), 1);
        let asset = &draft.content.assets[0];
        assert_eq!(asset.id, "asset-001");
        assert_eq!(asset.availability, PersistedAssetAvailabilityV1::Missing);
        assert_eq!(asset.name, "", "元数据缺失不得编造");
        assert_eq!(migration.report.attachments_missing, 1);
    }

    /// 3. 多条 Submission：数量与身份逐一保留。
    #[test]
    fn multiple_submissions_keep_count_and_identity() {
        let json = legacy_json(
            &format!("{},{}", queued_submission("m1"), queued_submission("m2")),
            "",
            "null",
            "",
        );
        let migration = migrate_legacy_scope(json.as_bytes(), None).unwrap();
        assert_eq!(migration.report.submission_count, 2);
        let ids: Vec<&str> = migration
            .envelope
            .payload
            .submissions
            .iter()
            .map(|item| item.message_id.as_str())
            .collect();
        assert_eq!(ids, vec!["m1", "m2"]);
        // FIFO 顺序保持（消息顺序即契约）。
        assert_eq!(
            migration.envelope.payload.submissions[0].content
                .document
                .blocks[0],
            PersistedBlockV1::Paragraph {
                node_id: "n0".into(),
                children: vec![PersistedInlineV1::Text {
                    node_id: "n0:t0".into(),
                    text: "消息m1".into(),
                    marks: Vec::new(),
                }],
            }
        );
    }

    /// 4. 已 Accepted 的 Submission：状态/attempt/轮次引用保留；最终回执旧格式未存 → 如实 None。
    #[test]
    fn accepted_submission_keeps_state_without_fabricated_receipt() {
        let json = legacy_json(&accepted_submission("m1"), "", "null", "");
        let migration = migrate_legacy_scope(json.as_bytes(), None).unwrap();
        let submission = &migration.envelope.payload.submissions[0];
        assert_eq!(submission.status, PersistedStatusV1::Accepted);
        assert_eq!(submission.attempt_id.as_deref(), Some("a1"));
        assert_eq!(submission.queued_for_turn_id.as_deref(), Some("turn-1"));
        assert_eq!(submission.attempts, 1);
        assert!(submission.receipt.is_none(), "旧格式未存回执，不得编造");
    }

    /// 5. Pending Receipt：完整回执数据保留（不是 count）。
    #[test]
    fn pending_receipt_keeps_full_data() {
        let json = legacy_json(&queued_submission("m1"), &pending_accepted_receipt("m1"), "null", "");
        let migration = migrate_legacy_scope(json.as_bytes(), None).unwrap();
        let pending = &migration.envelope.payload.pending_receipts;
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].message_id, "m1");
        assert_eq!(pending[0].attempt_id.as_deref(), Some("a2"));
        match &pending[0].result {
            PersistedDeliveryResultV1::Accepted { receipt } => {
                assert_eq!(receipt.message_id, "m1");
                assert_eq!(receipt.scope_id, "demo/main");
                assert_eq!(receipt.turn_id, "turn-1");
            }
            other => panic!("期望 Accepted 回执，得到 {other:?}"),
        }
    }

    /// 6. 活跃 Turn + 7. 历史 Turn：轮次账本保留。
    #[test]
    fn turn_bookkeeping_is_preserved() {
        let json = legacy_json(
            &accepted_submission("m1"),
            "",
            "\"turn-2\"",
            "\"turn-1\"",
        );
        let migration = migrate_legacy_scope(json.as_bytes(), None).unwrap();
        let scope = &migration.envelope.payload;
        assert_eq!(scope.active_turn_id.as_deref(), Some("turn-2"));
        assert_eq!(scope.finished_turn_ids, vec!["turn-1".to_string()]);
    }

    /// 8. 缺失附件：无 resolver → Missing + 身份保留；有 resolver → 元数据恢复。
    #[test]
    fn resolver_restores_metadata_else_missing() {
        let json = legacy_json(&empty_submissions(), "", "null", "");
        // 无 resolver：Missing。
        let without = migrate_legacy_scope(json.as_bytes(), None).unwrap();
        assert_eq!(
            without.envelope.payload.draft.content.assets[0].availability,
            PersistedAssetAvailabilityV1::Missing
        );
        // 有 resolver：从 AssetStore 恢复元数据。
        let with = migrate_legacy_scope(json.as_bytes(), Some(&|id: &str| {
            (id == "asset-001").then(|| LegacyAssetMeta {
                name: "diagram.png".into(),
                media_type: "image/png".into(),
                size_bytes: 42,
                alt: Some("图".into()),
                send_as_file: true,
                blob_hash: Some("sha256:abc".into()),
            })
        }))
        .unwrap();
        let asset = &with.envelope.payload.draft.content.assets[0];
        assert_eq!(asset.availability, PersistedAssetAvailabilityV1::Available);
        assert_eq!(asset.name, "diagram.png");
        assert_eq!(asset.blob_hash.as_deref(), Some("sha256:abc"));
        assert_eq!(with.report.attachments_missing, 0);
    }

    /// 9. 损坏 JSON：明确报错、无产物（调用方保留旧数据）。
    #[test]
    fn corrupt_json_errors_without_output() {
        let error = migrate_legacy_scope(b"{ not json", None).unwrap_err();
        assert!(matches!(error, LegacyMigrationError::CorruptJson(_)), "{error}");
    }

    /// 10. 不支持的 schema 版本：明确报错。
    #[test]
    fn unsupported_schema_version_is_rejected() {
        let json = r#"{
            "schema": 99, "scope": "s", "revision": 0,
            "draft": {"generation": "g", "revision": 0,
                "snapshot": {"text": "", "attachment_ids": [], "reference_ids": []}},
            "submissions": [], "active_turn": null, "finished_turns": [],
            "pending_receipts": []
        }"#;
        let error = migrate_legacy_scope(json.as_bytes(), None).unwrap_err();
        assert_eq!(
            error,
            LegacyMigrationError::UnsupportedLegacySchema { found: 99 },
            "{error}"
        );
    }

    /// 11. 重复迁移：确定性/幂等——同输入恒同输出（中断后重跑安全）。
    #[test]
    fn duplicate_migration_is_deterministic() {
        let json = legacy_json(&queued_submission("m1"), &pending_accepted_receipt("m1"), "null", "");
        let first = migrate_legacy_scope(json.as_bytes(), None).unwrap();
        let second = migrate_legacy_scope(json.as_bytes(), None).unwrap();
        assert_eq!(first, second);
        // 旧字节本身不受迁移影响（纯函数契约）。
        assert!(serde_json::from_slice::<LegacyScopeStateV1>(json.as_bytes()).is_ok());
    }

    /// 12. 迁移中断后的恢复：中途失败不留半成品，重跑完整成功；
    /// 且未知枚举值整体失败（无部分迁移产物覆盖旧数据）。
    #[test]
    fn interrupted_migration_leaves_no_partial_output() {
        // 形状损坏（未知 status）：整体失败，不返回任何 scope。
        let broken = legacy_json(
            r#"{"id": "m1", "scope": "demo/main", "source_generation": "gen-0",
                "snapshot": {"text": "x", "attachment_ids": [], "reference_ids": []},
                "status": "quantum", "delivery": "start", "queued_for_turn": null,
                "attempt": null, "attempts": 0, "created_at_ms": 1, "reason": null}"#,
            "",
            "null",
            "",
        );
        let error = migrate_legacy_scope(broken.as_bytes(), None).unwrap_err();
        assert!(
            matches!(error, LegacyMigrationError::InvalidShape(_)),
            "{error}"
        );
        // 「中断恢复」语义：同一份旧数据在新会话里重跑 → 与一次性迁移结果完全一致。
        let good = legacy_json(&queued_submission("m1"), "", "null", "");
        let recovered = migrate_legacy_scope(good.as_bytes(), None).unwrap();
        let fresh = migrate_legacy_scope(good.as_bytes(), None).unwrap();
        assert_eq!(recovered, fresh);
    }

    /// 补充：迁移产物的时间戳派生自 submissions（min/max），无记录时 0。
    #[test]
    fn timestamps_are_derived_from_submissions() {
        let json = legacy_json(
            &format!("{},{}", queued_submission("m1"), accepted_submission("m2")),
            "",
            "null",
            "",
        );
        let migration = migrate_legacy_scope(json.as_bytes(), None).unwrap();
        assert_eq!(migration.report.derived_created_at_ms, 100);
        assert_eq!(migration.report.derived_updated_at_ms, 200);
        let empty = migrate_legacy_scope(
            r#"{"schema": 1, "scope": "s", "revision": 0,
                "draft": {"generation": "g", "revision": 0,
                    "snapshot": {"text": "", "attachment_ids": [], "reference_ids": []}},
                "submissions": [], "active_turn": null, "finished_turns": [],
                "pending_receipts": []}"#
                .as_bytes(),
            None,
        )
        .unwrap();
        assert_eq!(empty.report.derived_created_at_ms, 0);
        assert_eq!(empty.report.derived_updated_at_ms, 0);
    }

    /// 补充：引用身份保留 + 未解析状态（禁静默删除）。
    #[test]
    fn references_keep_identity_and_unresolved_state() {
        let json = legacy_json(&empty_submissions(), "", "null", "");
        let migration = migrate_legacy_scope(json.as_bytes(), None).unwrap();
        let reference = &migration.envelope.payload.draft.content.references[0];
        assert_eq!(reference.id, "ref-001");
        assert_eq!(reference.kind, "unresolved");
        assert_eq!(reference.value, JsonValue::Null);
        assert_eq!(migration.report.references_unresolved, 1);
    }

    /// 补充：新旧消息数量校验 + 跨 scope submission 拒绝（身份一致性）。
    #[test]
    fn cross_scope_submission_is_rejected() {
        let foreign = queued_submission("m1").replace("\"scope\": \"demo/main\"", "\"scope\": \"other\"");
        let json = legacy_json(&foreign, "", "null", "");
        let error = migrate_legacy_scope(json.as_bytes(), None).unwrap_err();
        assert!(matches!(error, LegacyMigrationError::InvalidShape(_)), "{error}");
    }

    /// 补充：信封可编码（迁移产物可直接入库）。
    #[test]
    fn migrated_envelope_encodes() {
        let json = legacy_json(&queued_submission("m1"), "", "null", "");
        let migration = migrate_legacy_scope(json.as_bytes(), None).unwrap();
        let bytes = migration.envelope.encode().unwrap();
        let back = PersistedEnvelopeV1::decode(&bytes).unwrap();
        assert_eq!(back, migration.envelope);
    }
}
