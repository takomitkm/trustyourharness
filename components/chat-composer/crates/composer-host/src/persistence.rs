//! Domain ↔ Persistence Codec（四层规格 §3.5，Phase B）。
//!
//! 放置裁定（四层文档职责表）：`composer-session-format` 零 core 依赖是硬约束，
//! 所以需要同时摸到 L1（`ScopeState`）与 L2（`PersistedScopeV1`）的 codec 放在
//! Host 侧（本模块）——Host 是唯一合法同时见到两层的适配层。
//!
//! 纪律（§3.5）：
//! - 序列化不依赖 Domain 字段布局：走 `PersistedEnvelopeV1` 信封（自描述格式+版本）；
//! - 解码先识别格式和版本；不支持的版本明确报错（不静默回退 legacy）；
//! - 校验所有身份和引用（信封 `validate` + 本模块身份一致性复核）；
//! - 不静默删除未知扩展（L2 extensions 通道）；迁移失败不覆盖旧数据（纯函数）。
//!
//! 旧格式（legacy ScopeState JSON）的读取走 [`decode_scope_auto`] 的显式回退：
//! 信封解析成功 → 新格式；版本/格式闸门失败 → **终局错误**；其余解析失败 →
//! 尝试 legacy 迁移（session-format `migrate_legacy_scope`），两侧都失败才报错。

use composer_bridge_protocol::v2::effect::PERSIST_PAYLOAD_FORMAT_V1;
use composer_core::content::ComposerContent;
use composer_core::ids::{
    AttemptId, Delivery, DeliveryResult, GenerationId, MessageId, Receipt, ScopeId, Status, TurnId,
};
use composer_core::state::{Draft, PendingReceipt, Submission, ScopeState};
use composer_session_format::content::{
    PersistedAssetAvailabilityV1, PersistedAssetV1, PersistedBlockV1, PersistedComposerContentV1,
    PersistedDocumentV1, PersistedInlineV1, PersistedReferenceV1, PersistedTextMarkV1,
};
use composer_session_format::envelope::PersistedEnvelopeV1;
use composer_session_format::scope::{
    PersistedDeliveryResultV1, PersistedDeliveryV1, PersistedDraftV1, PersistedPendingReceiptV1,
    PersistedReceiptV1, PersistedScopeV1, PersistedStatusV1, PersistedSubmissionV1,
};
use composer_session_format::ValidationError;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PersistenceError {
    /// 信封解析/格式/版本闸门失败（§3.5：明确报错）。
    Envelope(String),
    /// 转换产物未通过持久化层自校验。
    Validation(ValidationError),
    /// 恢复的 Domain 内容未通过 L1 内容校验（core ContentError）。
    ContentValidation(String),
    /// 身份一致性复核失败（scope/回执身份与台账不符）。
    InvalidIdentity(String),
    /// 自动探测：信封与 legacy 两侧都失败（附两侧错误，便于诊断）。
    LegacyFallback { envelope: String, legacy: String },
}

impl std::fmt::Display for PersistenceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PersistenceError::Envelope(detail) => write!(f, "持久化信封错误: {detail}"),
            PersistenceError::Validation(error) => {
                write!(f, "持久化校验失败: {}", error.problems.join("；"))
            }
            PersistenceError::ContentValidation(reason) => {
                write!(f, "恢复内容校验失败: {reason}")
            }
            PersistenceError::InvalidIdentity(detail) => write!(f, "身份不一致: {detail}"),
            PersistenceError::LegacyFallback { envelope, legacy } => {
                write!(f, "新旧格式均无法解析（信封: {envelope}；legacy: {legacy}）")
            }
        }
    }
}

// ————— 内容半区：ComposerContent ↔ PersistedComposerContentV1（B1 显式字段映射）—————

/// L1 内容 → L2 持久化内容。逐字段显式映射；实体版本：
/// document 用 Domain 文档版本；资产/引用记录首次入库记 version=1。
pub fn content_to_persisted(content: &ComposerContent) -> PersistedComposerContentV1 {
    PersistedComposerContentV1 {
        document: PersistedDocumentV1 {
            version: content.document.version,
            blocks: content
                .document
                .blocks
                .iter()
                .map(block_to_persisted)
                .collect(),
        },
        assets: content
            .assets
            .iter()
            .map(|asset| PersistedAssetV1 {
                id: asset.id.as_str().to_string(),
                // Domain 不带 blob_hash（BlobHash 属 BlobStore 层，§3.4）——入库时 None，
                // 由宿主在资产登记时补齐。
                blob_hash: None,
                name: asset.name.clone(),
                media_type: asset.media_type.clone(),
                size_bytes: asset.size_bytes,
                alt: asset.alt.clone(),
                send_as_file: asset.send_as_file,
                availability: match asset.availability {
                    composer_core::content::AssetAvailability::Available => {
                        PersistedAssetAvailabilityV1::Available
                    }
                    composer_core::content::AssetAvailability::Missing => {
                        PersistedAssetAvailabilityV1::Missing
                    }
                },
                version: 1,
            })
            .collect(),
        references: content
            .references
            .iter()
            .map(|reference| PersistedReferenceV1 {
                id: reference.id.as_str().to_string(),
                kind: reference.kind.clone(),
                label: reference.label.clone(),
                value: reference.value.clone(),
                version: 1,
            })
            .collect(),
    }
}

/// L2 持久化内容 → L1 内容（反向恢复；调用方随后 `validate()`）。
pub fn persisted_to_content(persisted: &PersistedComposerContentV1) -> ComposerContent {
    ComposerContent {
        document: composer_core::content::ComposerDocument {
            version: persisted.document.version,
            blocks: persisted.document.blocks.iter().map(block_from_persisted).collect(),
        },
        assets: persisted
            .assets
            .iter()
            .map(|asset| composer_core::content::AssetDescriptor {
                id: composer_core::ids::AssetId::new(asset.id.as_str()),
                name: asset.name.clone(),
                media_type: asset.media_type.clone(),
                size_bytes: asset.size_bytes,
                alt: asset.alt.clone(),
                send_as_file: asset.send_as_file,
                availability: match asset.availability {
                    PersistedAssetAvailabilityV1::Available => {
                        composer_core::content::AssetAvailability::Available
                    }
                    PersistedAssetAvailabilityV1::Missing => {
                        composer_core::content::AssetAvailability::Missing
                    }
                },
            })
            .collect(),
        references: persisted
            .references
            .iter()
            .map(|reference| composer_core::content::ReferenceDescriptor {
                id: composer_core::ids::ReferenceId::new(reference.id.as_str()),
                kind: reference.kind.clone(),
                label: reference.label.clone(),
                value: reference.value.clone(),
            })
            .collect(),
    }
}

fn block_to_persisted(block: &composer_core::content::BlockNode) -> PersistedBlockV1 {
    use composer_core::content::BlockNode;
    match block {
        BlockNode::Paragraph { id, children } => PersistedBlockV1::Paragraph {
            node_id: id.as_str().to_string(),
            children: children.iter().map(inline_to_persisted).collect(),
        },
        BlockNode::Heading { id, level, children } => PersistedBlockV1::Heading {
            node_id: id.as_str().to_string(),
            level: *level,
            children: children.iter().map(inline_to_persisted).collect(),
        },
        BlockNode::Quote { id, children } => PersistedBlockV1::Quote {
            node_id: id.as_str().to_string(),
            children: children.iter().map(block_to_persisted).collect(),
        },
        BlockNode::Custom {
            id,
            namespace,
            node_type,
            version,
            data,
        } => PersistedBlockV1::Custom {
            node_id: id.as_str().to_string(),
            namespace: namespace.clone(),
            node_type: node_type.clone(),
            version: *version,
            data: data.clone(),
        },
    }
}

fn inline_to_persisted(inline: &composer_core::content::InlineNode) -> PersistedInlineV1 {
    use composer_core::content::{InlineNode, TextMark};
    match inline {
        InlineNode::Text { id, text, marks } => PersistedInlineV1::Text {
            node_id: id.as_str().to_string(),
            text: text.clone(),
            marks: marks
                .iter()
                .map(|mark| match mark {
                    TextMark::Bold => PersistedTextMarkV1::Bold,
                    TextMark::Italic => PersistedTextMarkV1::Italic,
                    TextMark::Underline => PersistedTextMarkV1::Underline,
                    TextMark::Strikethrough => PersistedTextMarkV1::Strikethrough,
                    TextMark::Code => PersistedTextMarkV1::Code,
                })
                .collect(),
        },
        InlineNode::HardBreak { id } => PersistedInlineV1::HardBreak {
            node_id: id.as_str().to_string(),
        },
        InlineNode::Mention {
            id,
            reference_id,
            label,
        } => PersistedInlineV1::Mention {
            node_id: id.as_str().to_string(),
            reference_id: reference_id.as_str().to_string(),
            label: label.clone(),
        },
        InlineNode::Attachment { id, asset_id } => PersistedInlineV1::Attachment {
            node_id: id.as_str().to_string(),
            asset_id: asset_id.as_str().to_string(),
        },
        InlineNode::Custom {
            id,
            namespace,
            node_type,
            version,
            data,
        } => PersistedInlineV1::Custom {
            node_id: id.as_str().to_string(),
            namespace: namespace.clone(),
            node_type: node_type.clone(),
            version: *version,
            data: data.clone(),
        },
    }
}

fn block_from_persisted(block: &PersistedBlockV1) -> composer_core::content::BlockNode {
    use composer_core::content::BlockNode;
    match block {
        PersistedBlockV1::Paragraph { node_id, children } => BlockNode::Paragraph {
            id: composer_core::ids::DocumentNodeId::new(node_id.as_str()),
            children: children.iter().map(inline_from_persisted).collect(),
        },
        PersistedBlockV1::Heading {
            node_id,
            level,
            children,
        } => BlockNode::Heading {
            id: composer_core::ids::DocumentNodeId::new(node_id.as_str()),
            level: *level,
            children: children.iter().map(inline_from_persisted).collect(),
        },
        PersistedBlockV1::Quote { node_id, children } => BlockNode::Quote {
            id: composer_core::ids::DocumentNodeId::new(node_id.as_str()),
            children: children.iter().map(block_from_persisted).collect(),
        },
        PersistedBlockV1::Custom {
            node_id,
            namespace,
            node_type,
            version,
            data,
        } => BlockNode::Custom {
            id: composer_core::ids::DocumentNodeId::new(node_id.as_str()),
            namespace: namespace.clone(),
            node_type: node_type.clone(),
            version: *version,
            data: data.clone(),
        },
    }
}

fn inline_from_persisted(inline: &PersistedInlineV1) -> composer_core::content::InlineNode {
    use composer_core::content::{InlineNode, TextMark};
    match inline {
        PersistedInlineV1::Text {
            node_id,
            text,
            marks,
        } => InlineNode::Text {
            id: composer_core::ids::DocumentNodeId::new(node_id.as_str()),
            text: text.clone(),
            marks: marks
                .iter()
                .map(|mark| match mark {
                    PersistedTextMarkV1::Bold => TextMark::Bold,
                    PersistedTextMarkV1::Italic => TextMark::Italic,
                    PersistedTextMarkV1::Underline => TextMark::Underline,
                    PersistedTextMarkV1::Strikethrough => TextMark::Strikethrough,
                    PersistedTextMarkV1::Code => TextMark::Code,
                })
                .collect(),
        },
        PersistedInlineV1::HardBreak { node_id } => InlineNode::HardBreak {
            id: composer_core::ids::DocumentNodeId::new(node_id.as_str()),
        },
        PersistedInlineV1::Mention {
            node_id,
            reference_id,
            label,
        } => InlineNode::Mention {
            id: composer_core::ids::DocumentNodeId::new(node_id.as_str()),
            reference_id: composer_core::ids::ReferenceId::new(reference_id.as_str()),
            label: label.clone(),
        },
        PersistedInlineV1::Attachment { node_id, asset_id } => InlineNode::Attachment {
            id: composer_core::ids::DocumentNodeId::new(node_id.as_str()),
            asset_id: composer_core::ids::AssetId::new(asset_id.as_str()),
        },
        PersistedInlineV1::Custom {
            node_id,
            namespace,
            node_type,
            version,
            data,
        } => InlineNode::Custom {
            id: composer_core::ids::DocumentNodeId::new(node_id.as_str()),
            namespace: namespace.clone(),
            node_type: node_type.clone(),
            version: *version,
            data: data.clone(),
        },
    }
}

// ————— Scope 级 codec —————

/// L1 台账 → L2 持久化 Scope（encode 半区）。
///
/// PendingReceipt **完整**保留回执数据；时间戳从 submissions 的 min/max 派生
///（Domain 台账无 scope 级时间戳——推导而非虚构，与 legacy 迁移同一政策）。
pub fn domain_to_persisted(state: &ScopeState) -> Result<PersistedScopeV1, PersistenceError> {
    let draft_content = ComposerContent::from_snapshot(&state.draft.snapshot);
    let submissions = state
        .submissions
        .iter()
        .map(|submission| PersistedSubmissionV1 {
            message_id: submission.id.as_str().to_string(),
            scope_id: submission.scope.as_str().to_string(),
            generation_id: submission.source_generation.as_str().to_string(),
            content: content_to_persisted(&ComposerContent::from_snapshot(&submission.snapshot)),
            delivery: match submission.delivery {
                Delivery::Start => PersistedDeliveryV1::Start,
                Delivery::Steer => PersistedDeliveryV1::Steer,
            },
            status: match submission.status {
                Status::Queued => PersistedStatusV1::Queued,
                Status::Sending => PersistedStatusV1::Sending,
                Status::Accepted => PersistedStatusV1::Accepted,
                Status::Rejected => PersistedStatusV1::Rejected,
                Status::Uncertain => PersistedStatusV1::Uncertain,
                Status::Cancelled => PersistedStatusV1::Cancelled,
            },
            queued_for_turn_id: submission
                .queued_for_turn
                .as_ref()
                .map(|turn| turn.as_str().to_string()),
            attempt_id: submission
                .attempt
                .as_ref()
                .map(|attempt| attempt.as_str().to_string()),
            attempts: submission.attempts,
            created_at_ms: submission.created_at_ms,
            reason: submission.reason.clone(),
            // Domain Submission 不携带最终回执（与 legacy 同一事实边界）——如实 None。
            receipt: None,
        })
        .collect();
    let pending_receipts = state
        .pending_receipts
        .iter()
        .map(|pending| PersistedPendingReceiptV1 {
            message_id: pending.id.as_str().to_string(),
            attempt_id: pending
                .attempt
                .as_ref()
                .map(|attempt| attempt.as_str().to_string()),
            result: match &pending.result {
                DeliveryResult::Accepted { receipt } => PersistedDeliveryResultV1::Accepted {
                    receipt: PersistedReceiptV1 {
                        message_id: receipt.id.as_str().to_string(),
                        scope_id: receipt.scope.as_str().to_string(),
                        turn_id: receipt.turn.as_str().to_string(),
                    },
                },
                DeliveryResult::Rejected { reason } => {
                    PersistedDeliveryResultV1::Rejected { reason: reason.clone() }
                }
                DeliveryResult::Uncertain { reason } => {
                    PersistedDeliveryResultV1::Uncertain { reason: reason.clone() }
                }
            },
        })
        .collect();
    let created = state
        .submissions
        .iter()
        .map(|submission| submission.created_at_ms)
        .min()
        .unwrap_or(0);
    let scope = PersistedScopeV1 {
        scope_id: state.scope.as_str().to_string(),
        store_revision: state.revision,
        draft: PersistedDraftV1 {
            generation_id: state.draft.generation.as_str().to_string(),
            draft_revision: state.draft.revision,
            content: content_to_persisted(&draft_content),
        },
        submissions,
        active_turn_id: state
            .active_turn
            .as_ref()
            .map(|turn| turn.as_str().to_string()),
        finished_turn_ids: state
            .finished_turns
            .iter()
            .map(|turn| turn.as_str().to_string())
            .collect(),
        pending_receipts,
        created_at_ms: created,
        updated_at_ms: state
            .submissions
            .iter()
            .map(|submission| submission.created_at_ms)
            .max()
            .unwrap_or(created),
        extensions: serde_json::Map::new(),
    };
    scope
        .validate()
        .map_err(PersistenceError::Validation)?;
    Ok(scope)
}

/// L2 持久化 Scope → L1 台账（decode 半区；身份一致性复核）。
pub fn persisted_to_domain(scope: &PersistedScopeV1) -> Result<ScopeState, PersistenceError> {
    scope
        .validate()
        .map_err(PersistenceError::Validation)?;
    if scope.scope_id.trim().is_empty() {
        return Err(PersistenceError::InvalidIdentity("scope_id 为空".into()));
    }
    let expected_scope = scope.scope_id.clone();
    let submissions = scope
        .submissions
        .iter()
        .map(|submission| {
            if submission.scope_id != expected_scope {
                return Err(PersistenceError::InvalidIdentity(format!(
                    "submission {} 的 scope {} 与台账 {} 不一致",
                    submission.message_id, submission.scope_id, expected_scope
                )));
            }
            let content = persisted_to_content(&submission.content);
            content.validate().map_err(|error| {
                PersistenceError::ContentValidation(error.reason().to_string())
            })?;
            Ok(Submission {
                id: MessageId::new(submission.message_id.as_str()),
                scope: ScopeId::new(expected_scope.as_str()),
                source_generation: GenerationId::new(submission.generation_id.as_str()),
                snapshot: content.to_snapshot(),
                status: match submission.status {
                    PersistedStatusV1::Queued => Status::Queued,
                    PersistedStatusV1::Sending => Status::Sending,
                    PersistedStatusV1::Accepted => Status::Accepted,
                    PersistedStatusV1::Rejected => Status::Rejected,
                    PersistedStatusV1::Uncertain => Status::Uncertain,
                    PersistedStatusV1::Cancelled => Status::Cancelled,
                },
                delivery: match submission.delivery {
                    PersistedDeliveryV1::Start => Delivery::Start,
                    PersistedDeliveryV1::Steer => Delivery::Steer,
                },
                queued_for_turn: submission
                    .queued_for_turn_id
                    .as_ref()
                    .map(|turn| TurnId::new(turn.as_str())),
                attempt: submission
                    .attempt_id
                    .as_ref()
                    .map(|attempt| AttemptId::new(attempt.as_str())),
                attempts: submission.attempts,
                created_at_ms: submission.created_at_ms,
                reason: submission.reason.clone(),
            })
        })
        .collect::<Result<Vec<_>, PersistenceError>>()?;
    let pending_receipts = scope
        .pending_receipts
        .iter()
        .map(|pending| {
            let result = match &pending.result {
                PersistedDeliveryResultV1::Accepted { receipt } => {
                    // 回执业务身份验证（规格 §3.5/任务 B3：DeliveryResult 必须核身份）。
                    if receipt.message_id != pending.message_id
                        || receipt.scope_id != expected_scope
                        || receipt.turn_id.trim().is_empty()
                    {
                        return Err(PersistenceError::InvalidIdentity(format!(
                            "pending 回执身份不一致: message={} scope={} turn={}",
                            receipt.message_id, receipt.scope_id, receipt.turn_id
                        )));
                    }
                    DeliveryResult::Accepted {
                        receipt: Receipt {
                            id: MessageId::new(receipt.message_id.as_str()),
                            scope: ScopeId::new(receipt.scope_id.as_str()),
                            turn: TurnId::new(receipt.turn_id.as_str()),
                        },
                    }
                }
                PersistedDeliveryResultV1::Rejected { reason } => {
                    DeliveryResult::Rejected { reason: reason.clone() }
                }
                PersistedDeliveryResultV1::Uncertain { reason } => {
                    DeliveryResult::Uncertain { reason: reason.clone() }
                }
            };
            Ok(PendingReceipt {
                id: MessageId::new(pending.message_id.as_str()),
                attempt: pending
                    .attempt_id
                    .as_ref()
                    .map(|attempt| AttemptId::new(attempt.as_str())),
                result,
            })
        })
        .collect::<Result<Vec<_>, PersistenceError>>()?;
    let draft_content = persisted_to_content(&scope.draft.content);
    draft_content.validate().map_err(|error| {
        PersistenceError::ContentValidation(error.reason().to_string())
    })?;
    Ok(ScopeState {
        schema: 1,
        scope: ScopeId::new(scope.scope_id.as_str()),
        revision: scope.store_revision,
        draft: Draft {
            generation: GenerationId::new(scope.draft.generation_id.as_str()),
            revision: scope.draft.draft_revision,
            snapshot: draft_content.to_snapshot(),
        },
        submissions,
        active_turn: scope
            .active_turn_id
            .as_ref()
            .map(|turn| TurnId::new(turn.as_str())),
        finished_turns: scope
            .finished_turn_ids
            .iter()
            .map(|turn| TurnId::new(turn.as_str()))
            .collect(),
        pending_receipts,
    })
}

/// encode_scope（§3.5）：Domain → 信封字节（自描述格式+版本，CAS payload 正本）。
pub fn encode_scope(state: &ScopeState) -> Result<Vec<u8>, PersistenceError> {
    let scope = domain_to_persisted(state)?;
    let envelope = PersistedEnvelopeV1::new(scope);
    envelope.encode().map_err(PersistenceError::Envelope)
}

/// decode_scope（§3.5）：信封字节 → Domain。非新格式/不支持版本明确报错。
pub fn decode_scope(bytes: &[u8]) -> Result<ScopeState, PersistenceError> {
    let envelope =
        PersistedEnvelopeV1::decode(bytes).map_err(PersistenceError::Envelope)?;
    persisted_to_domain(&envelope.payload)
}

/// 自动探测读取路径（迁移期专用）：新格式优先；**版本/格式闸门错误是终局**；
/// 其余（无 format 字段的旧 ScopeState JSON）显式走 legacy 迁移。
#[derive(Debug)]
pub enum ScopeDecodeSource {
    /// 新格式（信封）直读。
    NewFormat(ScopeState),
    /// 旧格式迁移成功（附迁移报告，供验收对照/OUT 报告）。
    LegacyMigrated {
        state: ScopeState,
        report: composer_session_format::LegacyMigrationReport,
    },
}

pub fn decode_scope_auto(bytes: &[u8]) -> Result<ScopeDecodeSource, PersistenceError> {
    match PersistedEnvelopeV1::decode(bytes) {
        Ok(envelope) => Ok(ScopeDecodeSource::NewFormat(persisted_to_domain(
            &envelope.payload,
        )?)),
        Err(envelope_error) => {
            // 格式/版本闸门是显式失败——不静默回退 legacy（§3.5）。
            if envelope_error.contains("未知持久化格式")
                || envelope_error.contains("不支持的持久化格式版本")
            {
                return Err(PersistenceError::Envelope(envelope_error));
            }
            match composer_session_format::migrate_legacy_scope(bytes, None) {
                Ok(migration) => Ok(ScopeDecodeSource::LegacyMigrated {
                    state: persisted_to_domain(&migration.envelope.payload)?,
                    report: migration.report,
                }),
                Err(legacy_error) => Err(PersistenceError::LegacyFallback {
                    envelope: envelope_error,
                    legacy: legacy_error.to_string(),
                }),
            }
        }
    }
}

/// Persist payload 的自描述格式标记（与协议层 `PERSIST_PAYLOAD_FORMAT_V1` 同源；
/// 此处 re-export 供 Mapper 组装 `EffectDtoV2::Persist`，避免字面量双写）。
pub fn persist_payload_format() -> &'static str {
    PERSIST_PAYLOAD_FORMAT_V1
}

#[cfg(test)]
mod tests {
    use super::*;
    use composer_core::ids::GenerationId;
    use composer_core::state::Snapshot;
    use composer_session_format::LegacyMigrationReport;

    fn state() -> ScopeState {
        ScopeState::new(ScopeId::new("demo/main"), GenerationId::new("gen-0"))
    }

    fn accepted_receipt(id: &str, scope: &str, turn: &str) -> DeliveryResult {
        DeliveryResult::Accepted {
            receipt: Receipt {
                id: MessageId::new(id),
                scope: ScopeId::new(scope),
                turn: TurnId::new(turn),
            },
        }
    }

    /// 空台账往返：身份/revision/代次保持。
    #[test]
    fn empty_state_roundtrips() {
        let original = state();
        let bytes = encode_scope(&original).unwrap();
        let back = decode_scope(&bytes).unwrap();
        assert_eq!(back.scope, original.scope);
        assert_eq!(back.revision, original.revision);
        assert_eq!(back.draft, original.draft);
        assert!(back.submissions.is_empty());
    }

    /// 富内容往返：多段文本/附件/引用身份逐一保持（CAS revision 不变）。
    #[test]
    fn rich_state_roundtrips_with_identity() {
        let mut original = state();
        original.revision = 42;
        original.edit(Snapshot {
            text: "第一段\n第二段".into(),
            attachment_ids: vec!["asset-001".into()],
            reference_ids: vec!["ref-001".into()],
        });
        let bytes = encode_scope(&original).unwrap();
        let back = decode_scope(&bytes).unwrap();
        assert_eq!(back.revision, 42);
        assert_eq!(back.draft.snapshot, original.draft.snapshot);
        // 持久化层记录了 Missing 附件与未解析引用（身份保留）。
        let persisted = domain_to_persisted(&original).unwrap();
        assert_eq!(persisted.draft.content.assets.len(), 1);
        assert_eq!(
            persisted.draft.content.assets[0].availability,
            PersistedAssetAvailabilityV1::Missing
        );
        assert_eq!(persisted.draft.content.references.len(), 1);
        assert_eq!(persisted.draft.content.references[0].kind, "unresolved");
    }

    /// Submission/Attempt/回执/Turn 全账本往返：PendingReceipt 完整数据（不是 count）。
    #[test]
    fn ledger_roundtrip_keeps_full_receipt_data() {
        let mut original = state();
        original.edit(Snapshot::text("A"));
        original
            .handoff(MessageId::new("m1"), GenerationId::new("gen-1"), Delivery::Start, 100)
            .unwrap();
        original.begin_turn(TurnId::new("turn-1"));
        original.pending_receipts.push(PendingReceipt {
            id: MessageId::new("m1"),
            attempt: Some(AttemptId::new("a1")),
            result: accepted_receipt("m1", "demo/main", "turn-1"),
        });
        let bytes = encode_scope(&original).unwrap();
        let persisted = domain_to_persisted(&original).unwrap();
        assert_eq!(persisted.pending_receipts.len(), 1);
        match &persisted.pending_receipts[0].result {
            PersistedDeliveryResultV1::Accepted { receipt } => {
                assert_eq!(receipt.turn_id, "turn-1");
                assert_eq!(receipt.scope_id, "demo/main");
            }
            other => panic!("期望完整 Accepted 回执，得到 {other:?}"),
        }
        let back = decode_scope(&bytes).unwrap();
        assert_eq!(back.pending_receipts, original.pending_receipts);
        assert_eq!(back.submissions.len(), 1);
        assert_eq!(back.submissions[0].status, Status::Queued);
        assert_eq!(back.active_turn, original.active_turn);
    }

    /// 跨 scope 的 submission 被身份复核拒绝（decode 半区纪律）。
    #[test]
    fn cross_scope_submission_is_rejected_on_decode() {
        let mut original = state();
        original.edit(Snapshot::text("A"));
        original
            .handoff(MessageId::new("m1"), GenerationId::new("gen-1"), Delivery::Start, 1)
            .unwrap();
        let mut scope = domain_to_persisted(&original).unwrap();
        if let Some(submission) = scope.submissions.first_mut() {
            submission.scope_id = "other".into();
        }
        let error = persisted_to_domain(&scope).unwrap_err();
        assert!(matches!(error, PersistenceError::InvalidIdentity(_)), "{error}");
    }

    /// 版本闸门：不支持的持久化版本明确报错（不静默回退）。
    #[test]
    fn unsupported_format_version_is_terminal() {
        let scope = domain_to_persisted(&state()).unwrap();
        let mut envelope = PersistedEnvelopeV1::new(scope);
        envelope.format_version = 99;
        let bytes = envelope.encode().unwrap();
        let error = decode_scope(&bytes).unwrap_err();
        assert!(matches!(error, PersistenceError::Envelope(_)), "{error}");
        // 自动探测同样终局：不静默走 legacy。
        let error = decode_scope_auto(&bytes).unwrap_err();
        assert!(matches!(error, PersistenceError::Envelope(_)), "{error}");
    }

    /// 未知格式：明确报错（不是 legacy）。
    #[test]
    fn unknown_format_is_terminal() {
        // 信封字段全部合法、仅 format 不是本实现的名字 → 格式闸门终局（不回退 legacy）。
        let mut envelope = PersistedEnvelopeV1::new(domain_to_persisted(&state()).unwrap());
        envelope.format = "something-else".into();
        let bytes = envelope.encode().unwrap();
        let error = decode_scope_auto(&bytes).unwrap_err();
        assert!(matches!(error, PersistenceError::Envelope(_)), "{error}");
        assert!(error.to_string().contains("未知持久化格式"), "{error}");
    }

    /// 自动探测：legacy ScopeState JSON（无 format 字段）→ 迁移恢复 + 报告。
    #[test]
    fn auto_decode_migrates_legacy_json() {
        let legacy = r#"{
            "schema": 1, "scope": "demo/main", "revision": 3,
            "draft": {"generation": "gen-0", "revision": 1,
                "snapshot": {"text": "旧草稿", "attachment_ids": [], "reference_ids": []}},
            "submissions": [{"id": "m1", "scope": "demo/main", "source_generation": "gen-0",
                "snapshot": {"text": "旧消息", "attachment_ids": [], "reference_ids": []},
                "status": "queued", "delivery": "start", "queued_for_turn": null,
                "attempt": null, "attempts": 0, "created_at_ms": 5, "reason": null}],
            "active_turn": null, "finished_turns": [], "pending_receipts": []
        }"#;
        let source = decode_scope_auto(legacy.as_bytes()).unwrap();
        match source {
            ScopeDecodeSource::LegacyMigrated { state, report } => {
                assert_eq!(state.scope.as_str(), "demo/main");
                assert_eq!(state.draft.snapshot.text, "旧草稿");
                assert_eq!(state.submissions.len(), 1);
                assert_eq!(state.submissions[0].id.as_str(), "m1");
                assert_eq!(report.submission_count, 1);
            }
            other => panic!("期望 LegacyMigrated，得到 {other:?}"),
        }
        // 新格式路径不受影响。
        let new_bytes = encode_scope(&state()).unwrap();
        assert!(matches!(
            decode_scope_auto(&new_bytes).unwrap(),
            ScopeDecodeSource::NewFormat(_)
        ));
    }

    /// 两侧都失败：报 LegacyFallback（附两侧错误），不产生任何状态。
    #[test]
    fn both_failures_report_fallback_error() {
        let error = decode_scope_auto(b"{ not json").unwrap_err();
        assert!(
            matches!(error, PersistenceError::LegacyFallback { .. }),
            "{error}"
        );
    }

    /// persisted→domain 后的台账可直接被 runtime 恢复语义接受（schema=1 合法）。
    #[test]
    fn decoded_state_is_runtime_shaped() {
        let mut original = state();
        original.edit(Snapshot::text("B"));
        original
            .handoff(MessageId::new("m2"), GenerationId::new("gen-2"), Delivery::Steer, 1)
            .unwrap();
        let back = decode_scope(&encode_scope(&original).unwrap()).unwrap();
        assert_eq!(back.submissions[0].delivery, Delivery::Steer);
        // source_generation = 交接时的草稿代次（gen-0）；新代次 gen-2 归还原后的草稿。
        assert_eq!(
            back.submissions[0].source_generation,
            GenerationId::new("gen-0")
        );
    }

    /// 报告类型可被外部引用（OUT 报告用）——编译期钉住导出面。
    #[test]
    fn migration_report_type_is_reexported() {
        fn assert_send(_: &dyn Fn(&LegacyMigrationReport) -> usize) {}
        assert_send(&|report: &LegacyMigrationReport| report.submission_count);
    }
}
