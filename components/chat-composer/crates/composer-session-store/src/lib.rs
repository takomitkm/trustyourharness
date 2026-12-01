//! composer-session-store：Domain ↔ Persistence 的显式映射（Bridge V2 Phase B，规格 §3.5）。
//!
//! 分层纪律：**映射不放在持久化 crate 里**——`composer-session-format` 零 core 依赖
//! （规格 §3 的硬要求）；转换由本 crate 完成（上层 Adapter / Store Service）。
//!
//! 三个职责：
//! 1. `domain_to_persisted` / `persisted_to_domain`：显式字段映射 + 身份校验；
//! 2. `LegacyScopeStateV1`：旧格式（ScopeState 直接 serde）→ 新格式的迁移；
//! 3. 迁移纪律：**旧数据不伪造**——旧格式没有的附件元数据/引用详情不编造，
//!    缺附件标 Missing、未解析引用保留身份。

use composer_core::content::{
    AssetAvailability, AssetDescriptor, BlockNode, ComposerContent, ComposerDocument, InlineNode,
    ReferenceDescriptor, TextMark,
};
use composer_core::ids::{
    AssetId, AttemptId, Delivery, DeliveryResult, DocumentNodeId, GenerationId, MessageId, Receipt,
    ReferenceId, ScopeId, Status, TurnId,
};
use composer_core::state::{ScopeState, Snapshot};
use composer_session_format::content::{
    PersistedAssetAvailabilityV1, PersistedAssetV1, PersistedBlockV1, PersistedComposerContentV1,
    PersistedDocumentV1, PersistedInlineV1, PersistedReferenceV1, PersistedTextMarkV1,
};
use composer_session_format::envelope::{PersistedEnvelopeV1, PERSISTED_FORMAT};
use composer_session_format::scope::{
    PersistedDeliveryResultV1, PersistedDeliveryV1, PersistedDraftV1, PersistedPendingReceiptV1,
    PersistedReceiptV1, PersistedScopeV1, PersistedStatusV1, PersistedSubmissionV1,
};

/// 映射失败（身份不合法 / 结构对不上）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MappingError {
    EmptyIdentity(&'static str),
    UnknownStatus(String),
    UnknownDelivery(String),
    UnknownAvailability(String),
    UnknownMark(String),
    /// 旧数据缺字段（迁移时不能伪造 → 明确缺失）。
    MissingLegacyField(&'static str),
    /// 内容结构校验失败（悬空引用 / 重复 ID / 扩展越界）。
    InvalidContent(String),
}

impl std::fmt::Display for MappingError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MappingError::EmptyIdentity(what) => write!(f, "{what} 为空"),
            MappingError::UnknownStatus(value) => write!(f, "未知状态 '{value}'"),
            MappingError::UnknownDelivery(value) => write!(f, "未知投递模式 '{value}'"),
            MappingError::UnknownAvailability(value) => write!(f, "未知资产可用性 '{value}'"),
            MappingError::UnknownMark(value) => write!(f, "未知文本标记 '{value}'"),
            MappingError::MissingLegacyField(what) => write!(f, "旧数据缺少字段：{what}"),
            MappingError::InvalidContent(reason) => write!(f, "内容结构不合法：{reason}"),
        }
    }
}

impl std::error::Error for MappingError {}

// ——————————————————————————————————————————————————————————————
// Domain → Persistence
// ——————————————————————————————————————————————————————————————

/// ScopeState → PersistedScopeV1（显式字段映射）。
pub fn domain_to_persisted(state: &ScopeState) -> Result<PersistedScopeV1, MappingError> {
    if state.scope.as_str().trim().is_empty() {
        return Err(MappingError::EmptyIdentity("scope_id"));
    }
    let draft = PersistedDraftV1 {
        generation_id: state.draft.generation.as_str().to_string(),
        draft_revision: state.draft.revision,
        content: domain_content_to_persisted(&state.draft.snapshot)?,
    };
    let submissions = state
        .submissions
        .iter()
        .map(domain_submission_to_persisted)
        .collect::<Result<Vec<_>, _>>()?;
    let pending_receipts = state
        .pending_receipts
        .iter()
        .map(|entry| {
            Ok(PersistedPendingReceiptV1 {
                message_id: entry.id.as_str().to_string(),
                attempt_id: entry.attempt.as_ref().map(|a| a.as_str().to_string()),
                result: delivery_result_to_persisted(&entry.result)?,
            })
        })
        .collect::<Result<Vec<_>, MappingError>>()?;
    Ok(PersistedScopeV1 {
        scope_id: state.scope.as_str().to_string(),
        store_revision: state.revision,
        draft,
        submissions,
        active_turn_id: state.active_turn.as_ref().map(|t| t.as_str().to_string()),
        finished_turn_ids: state.finished_turns.iter().map(|t| t.as_str().to_string()).collect(),
        pending_receipts,
        created_at_ms: 0,
        updated_at_ms: 0,
        extensions: serde_json::Map::new(),
    })
}

/// Snapshot → PersistedComposerContentV1。
///
/// Phase C：`snapshot.content` 存在时做结构化内容的完整映射（块/行内/标记/资产/引用）；
/// 否则退回旧形状（纯文本 + 只有 ID 的附件/引用）：迁移纪律**不伪造元数据**——
/// 附件记为 Missing，引用保留身份与未解析状态。
pub fn domain_content_to_persisted(
    snapshot: &Snapshot,
) -> Result<PersistedComposerContentV1, MappingError> {
    if let Some(content) = &snapshot.content {
        content
            .validate()
            .map_err(|error| MappingError::InvalidContent(error.reason().to_string()))?;
        return Ok(persisted_content_from_domain(content));
    }
    let assets = snapshot
        .attachment_ids
        .iter()
        .map(|id| PersistedAssetV1 {
            id: id.clone(),
            blob_hash: None,
            name: id.clone(),
            media_type: "application/octet-stream".to_string(),
            size_bytes: 0,
            alt: None,
            send_as_file: false,
            // 旧格式没有可用性信息 → Missing（不伪装成 Available）。
            availability: PersistedAssetAvailabilityV1::Missing,
            version: 1,
        })
        .collect();
    let references = snapshot
        .reference_ids
        .iter()
        .map(|id| PersistedReferenceV1 {
            id: id.clone(),
            kind: "unresolved".to_string(),
            label: None,
            // 旧格式只有 ID → 保留身份 + 未解析状态（不编造详情）。
            value: serde_json::json!({ "unresolved": true }),
            version: 1,
        })
        .collect();
    Ok(PersistedComposerContentV1 {
        document: PersistedDocumentV1 {
            version: 1,
            blocks: vec![PersistedBlockV1::Paragraph {
                node_id: "n0".to_string(),
                children: vec![PersistedInlineV1::Text {
                    node_id: "n0:t0".to_string(),
                    text: snapshot.text.clone(),
                    marks: Vec::new(),
                }],
            }],
        },
        assets,
        references,
    })
}

fn persisted_content_from_domain(content: &ComposerContent) -> PersistedComposerContentV1 {
    PersistedComposerContentV1 {
        document: PersistedDocumentV1 {
            version: content.document.version,
            blocks: content.document.blocks.iter().map(block_to_persisted).collect(),
        },
        assets: content
            .assets
            .iter()
            .map(|asset| PersistedAssetV1 {
                id: asset.id.as_str().to_string(),
                // 本应用的字节存在 AssetStore（按 asset id），不写 blob hash。
                blob_hash: None,
                name: asset.name.clone(),
                media_type: asset.media_type.clone(),
                size_bytes: asset.size_bytes,
                alt: asset.alt.clone(),
                send_as_file: asset.send_as_file,
                availability: match asset.availability {
                    AssetAvailability::Available => PersistedAssetAvailabilityV1::Available,
                    AssetAvailability::Missing => PersistedAssetAvailabilityV1::Missing,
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

fn block_to_persisted(block: &BlockNode) -> PersistedBlockV1 {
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

fn inline_to_persisted(inline: &InlineNode) -> PersistedInlineV1 {
    match inline {
        InlineNode::Text { id, text, marks } => PersistedInlineV1::Text {
            node_id: id.as_str().to_string(),
            text: text.clone(),
            marks: marks.iter().map(|mark| mark_to_persisted(*mark)).collect(),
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

fn mark_to_persisted(mark: TextMark) -> PersistedTextMarkV1 {
    match mark {
        TextMark::Bold => PersistedTextMarkV1::Bold,
        TextMark::Italic => PersistedTextMarkV1::Italic,
        TextMark::Underline => PersistedTextMarkV1::Underline,
        TextMark::Strikethrough => PersistedTextMarkV1::Strikethrough,
        TextMark::Code => PersistedTextMarkV1::Code,
    }
}

fn mark_from_persisted(mark: PersistedTextMarkV1) -> TextMark {
    match mark {
        PersistedTextMarkV1::Bold => TextMark::Bold,
        PersistedTextMarkV1::Italic => TextMark::Italic,
        PersistedTextMarkV1::Underline => TextMark::Underline,
        PersistedTextMarkV1::Strikethrough => TextMark::Strikethrough,
        PersistedTextMarkV1::Code => TextMark::Code,
    }
}

fn domain_submission_to_persisted(
    submission: &composer_core::state::Submission,
) -> Result<PersistedSubmissionV1, MappingError> {
    Ok(PersistedSubmissionV1 {
        message_id: submission.id.as_str().to_string(),
        scope_id: submission.scope.as_str().to_string(),
        generation_id: submission.source_generation.as_str().to_string(),
        content: domain_content_to_persisted(&submission.snapshot)?,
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
        queued_for_turn_id: submission.queued_for_turn.as_ref().map(|t| t.as_str().to_string()),
        attempt_id: submission.attempt.as_ref().map(|a| a.as_str().to_string()),
        attempts: submission.attempts,
        created_at_ms: submission.created_at_ms,
        reason: submission.reason.clone(),
        receipt: None,
    })
}

fn delivery_result_to_persisted(
    result: &composer_core::ids::DeliveryResult,
) -> Result<PersistedDeliveryResultV1, MappingError> {
    Ok(match result {
        DeliveryResult::Accepted { receipt } => {
            PersistedDeliveryResultV1::Accepted {
                receipt: PersistedReceiptV1 {
                    message_id: receipt.id.as_str().to_string(),
                    scope_id: receipt.scope.as_str().to_string(),
                    turn_id: receipt.turn.as_str().to_string(),
                },
            }
        }
        DeliveryResult::Rejected { reason } => {
            PersistedDeliveryResultV1::Rejected {
                reason: reason.clone(),
            }
        }
        DeliveryResult::Uncertain { reason } => {
            PersistedDeliveryResultV1::Uncertain {
                reason: reason.clone(),
            }
        }
    })
}

// ——————————————————————————————————————————————————————————————
// Persistence → Domain
// ——————————————————————————————————————————————————————————————

/// PersistedScopeV1 → ScopeState（显式映射 + 身份校验）。
pub fn persisted_to_domain(persisted: &PersistedScopeV1) -> Result<ScopeState, MappingError> {
    if persisted.scope_id.trim().is_empty() {
        return Err(MappingError::EmptyIdentity("scope_id"));
    }
    let scope = ScopeId::new(persisted.scope_id.clone());
    let draft = composer_core::state::Draft {
        generation: GenerationId::new(persisted.draft.generation_id.clone()),
        revision: persisted.draft.draft_revision,
        snapshot: persisted_content_to_domain(&persisted.draft.content),
    };
    let mut submissions = Vec::with_capacity(persisted.submissions.len());
    for item in &persisted.submissions {
        submissions.push(composer_core::state::Submission {
            id: MessageId::new(item.message_id.clone()),
            scope: ScopeId::new(item.scope_id.clone()),
            source_generation: GenerationId::new(item.generation_id.clone()),
            snapshot: persisted_content_to_domain(&item.content),
            status: match item.status {
                PersistedStatusV1::Queued => Status::Queued,
                PersistedStatusV1::Sending => Status::Sending,
                PersistedStatusV1::Accepted => Status::Accepted,
                PersistedStatusV1::Rejected => Status::Rejected,
                PersistedStatusV1::Uncertain => Status::Uncertain,
                PersistedStatusV1::Cancelled => Status::Cancelled,
            },
            delivery: match item.delivery {
                PersistedDeliveryV1::Start => Delivery::Start,
                PersistedDeliveryV1::Steer => Delivery::Steer,
            },
            queued_for_turn: item.queued_for_turn_id.as_ref().map(|t| TurnId::new(t.clone())),
            attempt: item.attempt_id.as_ref().map(|a| AttemptId::new(a.clone())),
            attempts: item.attempts,
            created_at_ms: item.created_at_ms,
            reason: item.reason.clone(),
        });
    }
    let mut pending_receipts = Vec::with_capacity(persisted.pending_receipts.len());
    for entry in &persisted.pending_receipts {
        let result = match &entry.result {
            PersistedDeliveryResultV1::Accepted { receipt } => {
                DeliveryResult::Accepted {
                    receipt: Receipt {
                        id: MessageId::new(receipt.message_id.clone()),
                        scope: ScopeId::new(receipt.scope_id.clone()),
                        turn: TurnId::new(receipt.turn_id.clone()),
                    },
                }
            }
            PersistedDeliveryResultV1::Rejected { reason } => {
                DeliveryResult::Rejected {
                    reason: reason.clone(),
                }
            }
            PersistedDeliveryResultV1::Uncertain { reason } => {
                DeliveryResult::Uncertain {
                    reason: reason.clone(),
                }
            }
        };
        pending_receipts.push(composer_core::state::PendingReceipt {
            id: MessageId::new(entry.message_id.clone()),
            attempt: entry.attempt_id.as_ref().map(|a| AttemptId::new(a.clone())),
            result,
        });
    }
    Ok(ScopeState {
        schema: 1,
        scope,
        revision: persisted.store_revision,
        draft,
        submissions,
        active_turn: persisted.active_turn_id.as_ref().map(|t| TurnId::new(t.clone())),
        finished_turns: persisted
            .finished_turn_ids
            .iter()
            .map(|t| TurnId::new(t.clone()))
            .collect(),
        pending_receipts,
    })
}

/// PersistedComposerContentV1 → Snapshot（现行内容形状）。
///
/// 结构化文档的**纯文本投影**——现行运行链只认 text + id 数组（Phase C 之前的形状）。
fn persisted_content_to_domain(content: &PersistedComposerContentV1) -> Snapshot {
    let blocks: Vec<BlockNode> = content
        .document
        .blocks
        .iter()
        .map(block_from_persisted)
        .collect();
    let assets = content
        .assets
        .iter()
        .map(|asset| AssetDescriptor {
            id: AssetId::new(asset.id.clone()),
            name: asset.name.clone(),
            media_type: asset.media_type.clone(),
            size_bytes: asset.size_bytes,
            alt: asset.alt.clone(),
            send_as_file: asset.send_as_file,
            availability: match asset.availability {
                PersistedAssetAvailabilityV1::Available => AssetAvailability::Available,
                PersistedAssetAvailabilityV1::Missing => AssetAvailability::Missing,
            },
        })
        .collect();
    let references = content
        .references
        .iter()
        .map(|reference| ReferenceDescriptor {
            id: ReferenceId::new(reference.id.clone()),
            kind: reference.kind.clone(),
            label: reference.label.clone(),
            value: reference.value.clone(),
        })
        .collect();
    // Phase C：content 是结构化事实，text 由它派生（§2.7）。
    Snapshot::from_content(ComposerContent {
        document: ComposerDocument {
            version: content.document.version,
            blocks,
        },
        assets,
        references,
    })
}

fn block_from_persisted(block: &PersistedBlockV1) -> BlockNode {
    match block {
        PersistedBlockV1::Paragraph { node_id, children } => BlockNode::Paragraph {
            id: DocumentNodeId::new(node_id.clone()),
            children: children.iter().map(inline_from_persisted).collect(),
        },
        PersistedBlockV1::Heading {
            node_id,
            level,
            children,
        } => BlockNode::Heading {
            id: DocumentNodeId::new(node_id.clone()),
            level: *level,
            children: children.iter().map(inline_from_persisted).collect(),
        },
        PersistedBlockV1::Quote { node_id, children } => BlockNode::Quote {
            id: DocumentNodeId::new(node_id.clone()),
            children: children.iter().map(block_from_persisted).collect(),
        },
        PersistedBlockV1::Custom {
            node_id,
            namespace,
            node_type,
            version,
            data,
        } => BlockNode::Custom {
            id: DocumentNodeId::new(node_id.clone()),
            namespace: namespace.clone(),
            node_type: node_type.clone(),
            version: *version,
            data: data.clone(),
        },
    }
}

fn inline_from_persisted(inline: &PersistedInlineV1) -> InlineNode {
    match inline {
        PersistedInlineV1::Text {
            node_id,
            text,
            marks,
        } => InlineNode::Text {
            id: DocumentNodeId::new(node_id.clone()),
            text: text.clone(),
            marks: marks.iter().map(|mark| mark_from_persisted(*mark)).collect(),
        },
        PersistedInlineV1::HardBreak { node_id } => InlineNode::HardBreak {
            id: DocumentNodeId::new(node_id.clone()),
        },
        PersistedInlineV1::Mention {
            node_id,
            reference_id,
            label,
        } => InlineNode::Mention {
            id: DocumentNodeId::new(node_id.clone()),
            reference_id: ReferenceId::new(reference_id.clone()),
            label: label.clone(),
        },
        PersistedInlineV1::Attachment { node_id, asset_id } => InlineNode::Attachment {
            id: DocumentNodeId::new(node_id.clone()),
            asset_id: AssetId::new(asset_id.clone()),
        },
        PersistedInlineV1::Custom {
            node_id,
            namespace,
            node_type,
            version,
            data,
        } => InlineNode::Custom {
            id: DocumentNodeId::new(node_id.clone()),
            namespace: namespace.clone(),
            node_type: node_type.clone(),
            version: *version,
            data: data.clone(),
        },
    }
}

// ——————————————————————————————————————————————————————————————
// Legacy 迁移（规格 §3.6）
// ——————————————————————————————————————————————————————————————

/// 迁移结果：旧数据 → 新数据 + 迁移报告。
#[derive(Clone, Debug, PartialEq)]
pub struct MigrationReport {
    pub scope_id: String,
    pub messages: usize,
    pub drafts: usize,
    /// 缺元数据被标 Missing 的附件数（不伪造）。
    pub assets_marked_missing: usize,
    /// 保留身份但未解析的引用数。
    pub references_unresolved: usize,
    /// 旧数据里根本没有的字段（诚实记录，不补造）。
    pub missing_fields: Vec<&'static str>,
}

/// 旧格式（ScopeState 直接 serde 的 JSON）→ 新格式信封。
///
/// 迁移纪律（规格 §3.6）：
/// - 保留草稿、submission 身份/数量/顺序、轮次、原格式确有的回执；
/// - 不存在的回执或元数据**不伪造**——缺附件用 Missing，未解析引用保留身份；
/// - 旧记录中没有的字段进 `missing_fields` 报告，不静默填 0 假装有。
pub fn migrate_legacy_scope_json(bytes: &[u8]) -> Result<(PersistedEnvelopeV1, MigrationReport), String> {
    let legacy: ScopeState = serde_json::from_slice(bytes)
        .map_err(|error| format!("旧格式记录解析失败: {error}"))?;
    let persisted = domain_to_persisted(&legacy).map_err(|error| error.to_string())?;
    let mut missing_fields: Vec<&'static str> = Vec::new();
    let mut assets_marked_missing = 0usize;
    let mut references_unresolved = 0usize;
    for asset in &persisted.draft.content.assets {
        if asset.availability == PersistedAssetAvailabilityV1::Missing {
            assets_marked_missing += 1;
        }
    }
    for reference in &persisted.draft.content.references {
        if reference.kind == "unresolved" {
            references_unresolved += 1;
        }
    }
    for submission in &persisted.submissions {
        for asset in &submission.content.assets {
            if asset.availability == PersistedAssetAvailabilityV1::Missing {
                assets_marked_missing += 1;
            }
        }
        for reference in &submission.content.references {
            if reference.kind == "unresolved" {
                references_unresolved += 1;
            }
        }
    }
    // 旧格式确实没有的字段（诚实记录）。
    missing_fields.push("asset_metadata(名称/类型/大小/blob 引用)");
    missing_fields.push("reference_details(结构化 value)");
    missing_fields.push("submission_receipt(旧格式不存回执)");
    missing_fields.push("created_at_ms/updated_at_ms");
    let report = MigrationReport {
        scope_id: persisted.scope_id.clone(),
        messages: persisted.submissions.len(),
        drafts: 1,
        assets_marked_missing,
        references_unresolved,
        missing_fields,
    };
    Ok((PersistedEnvelopeV1::new(persisted), report))
}

/// 新格式信封 → Domain（往返用）。
pub fn envelope_to_domain(envelope: &PersistedEnvelopeV1) -> Result<ScopeState, MappingError> {
    persisted_to_domain(&envelope.payload)
}

/// Domain → 新格式信封（往返用）。
pub fn domain_to_envelope(state: &ScopeState) -> Result<PersistedEnvelopeV1, MappingError> {
    Ok(PersistedEnvelopeV1::new(domain_to_persisted(state)?))
}

// ——————————————————————————————————————————————————————————————
// 迁移写路径（规格 §3.6：验证通过才写独立新位置；旧字节全程只读）
// ——————————————————————————————————————————————————————————————

/// 迁移验收结果：新格式信封 + 字节 + 报告（**不落盘**，供调用方先验证）。
#[derive(Clone, Debug)]
pub struct MigrationOutcome {
    pub envelope: PersistedEnvelopeV1,
    /// 编码后的新格式字节（已通过重新解码比对）。
    pub persisted_bytes: Vec<u8>,
    pub report: MigrationReport,
}

/// 旧 → 新 → 验证：编码后**重新解码**并比对完整信封（身份/数量/状态）。
///
/// 完成标准（3）的落点：不以「反序列化不报错」当作等价。
pub fn migrate_and_verify(bytes: &[u8]) -> Result<MigrationOutcome, String> {
    let (envelope, report) = migrate_legacy_scope_json(bytes)?;
    let persisted_bytes = envelope.encode()?;
    let decoded = PersistedEnvelopeV1::decode(&persisted_bytes)
        .map_err(|error| format!("迁移结果重新解码失败: {error}"))?;
    if decoded != envelope {
        return Err("迁移结果重新解码后与迁移结果不一致".into());
    }
    Ok(MigrationOutcome {
        envelope,
        persisted_bytes,
        report,
    })
}

/// 旧文件 → 独立新位置（原子写）：旧文件全程只读；验证通过才写；失败不留半成品。
///
/// 纪律（规格 §3.6 + 计划任务 06 完成标准 2）：
/// - 先读旧字节 → 迁移 → 重新解码验证 → 才写；
/// - 写用「同目录临时文件 + rename」：中断只会留下临时文件，新位置要么不存在要么完整；
/// - 写完回读校验，并再次确认旧文件逐字节未变；
/// - 任何失败（旧数据损坏 / 版本不支持 / 写失败）都不改旧字节、不留错误的新数据。
#[cfg(not(target_arch = "wasm32"))]
pub fn migrate_legacy_file_to(
    legacy_path: &std::path::Path,
    new_path: &std::path::Path,
) -> Result<MigrationReport, String> {
    let legacy_bytes = std::fs::read(legacy_path)
        .map_err(|error| format!("读取旧记录失败（{}）: {error}", legacy_path.display()))?;
    let outcome = migrate_and_verify(&legacy_bytes)?;
    write_bytes_atomically(new_path, &outcome.persisted_bytes)?;
    // 回读校验：新位置确实能解码，且与迁移结果一致（不以"写成功"当通过）。
    let stored = std::fs::read(new_path)
        .map_err(|error| format!("回读新位置失败（{}）: {error}", new_path.display()))?;
    let decoded = PersistedEnvelopeV1::decode(&stored)?;
    if decoded != outcome.envelope {
        return Err("新位置回读与迁移结果不一致".into());
    }
    let legacy_after = std::fs::read(legacy_path)
        .map_err(|error| format!("迁移后回读旧记录失败: {error}"))?;
    if legacy_after != legacy_bytes {
        return Err("旧记录在迁移过程中被改动（违反只读纪律）".into());
    }
    Ok(outcome.report)
}

/// 同目录临时文件 + rename（同一目录内 rename 为原子替换）。
#[cfg(not(target_arch = "wasm32"))]
fn write_bytes_atomically(path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    let file_name = path
        .file_name()
        .ok_or("新位置缺少文件名")?
        .to_string_lossy()
        .into_owned();
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(std::path::Path::new("."));
    let tmp = parent.join(format!(".{file_name}.migrating"));
    std::fs::write(&tmp, bytes)
        .map_err(|error| format!("写临时文件失败（{}）: {error}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|error| {
        let _ = std::fs::remove_file(&tmp);
        format!("替换新位置失败（{}）: {error}", path.display())
    })?;
    Ok(())
}

/// 格式标识（便于调用方断言"我写的是哪个格式"）。
pub const FORMAT: &str = PERSISTED_FORMAT;

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_state() -> ScopeState {
        let mut state = ScopeState::new(ScopeId::new("demo/main"), GenerationId::new("gen-0"));
        state.edit(Snapshot {
            text: "草稿".into(),
            attachment_ids: vec!["a1".into()],
            reference_ids: vec!["r1".into()],
            content: None,
        });
        state
            .handoff(
                MessageId::new("m1"),
                GenerationId::new("g1"),
                Delivery::Start,
                100,
            )
            .unwrap();
        state.begin_next(AttemptId::new("at1"));
        state
            .settle(
                &MessageId::new("m1"),
                Some(&AttemptId::new("at1")),
                DeliveryResult::Rejected {
                    reason: "拒绝".into(),
                },
            )
            .unwrap();
        state
    }

    #[test]
    fn domain_to_persisted_roundtrip_keeps_identity_and_count() {
        let state = sample_state();
        let persisted = domain_to_persisted(&state).unwrap();
        assert_eq!(persisted.scope_id, "demo/main");
        assert_eq!(persisted.submissions.len(), 1, "submission 数量保留");
        assert_eq!(persisted.submissions[0].message_id, "m1", "消息身份保留");
        assert_eq!(persisted.submissions[0].status, PersistedStatusV1::Rejected);
        let back = persisted_to_domain(&persisted).unwrap();
        assert_eq!(back.submissions.len(), 1);
        assert_eq!(back.submissions[0].id.as_str(), "m1");
        assert_eq!(back.submissions[0].status, Status::Rejected);
        // 交接后草稿已清空（FM01）——内容在 submission 里，不在草稿里。
        assert_eq!(back.draft.snapshot.text, "", "交接后草稿为空（FM01）");
        assert_eq!(
            back.submissions[0].snapshot.text, "草稿",
            "提交内容随 submission 往返保留"
        );
    }

    #[test]
    fn legacy_migration_does_not_fabricate_metadata() {
        let state = sample_state();
        let legacy_bytes = serde_json::to_vec(&state).unwrap();
        let (envelope, report) = migrate_legacy_scope_json(&legacy_bytes).unwrap();
        assert_eq!(envelope.format, FORMAT);
        assert_eq!(envelope.format_version, 1);
        assert_eq!(report.messages, 1, "消息数量保留");
        assert!(
            report.assets_marked_missing >= 1,
            "旧格式没有附件元数据 → 标 Missing（不伪造）"
        );
        assert!(
            report.references_unresolved >= 1,
            "旧格式没有引用详情 → 保留身份 + 未解析状态"
        );
        assert!(
            report.missing_fields.iter().any(|f| f.contains("asset_metadata")),
            "缺失字段如实报告"
        );
        // 新格式重新解码后关键业务状态一致（不以"不报错"当等价）。
        let back = envelope_to_domain(&envelope).unwrap();
        assert_eq!(back.submissions.len(), 1);
        assert_eq!(back.submissions[0].status, Status::Rejected);
    }

    #[test]
    fn new_format_is_not_accepted_as_legacy() {
        // 新格式**不该**被 legacy 迁移入口吞下——它是不同格式，报错要明确。
        let state = sample_state();
        let legacy_bytes = serde_json::to_vec(&state).unwrap();
        let (envelope, _) = migrate_legacy_scope_json(&legacy_bytes).unwrap();
        let new_bytes = serde_json::to_vec(&envelope).unwrap();
        let error = migrate_legacy_scope_json(&new_bytes).unwrap_err();
        assert!(
            error.contains("解析失败"),
            "新格式走 legacy 入口必须明确报错：{error}"
        );
    }

    #[test]
    fn new_format_decodes_through_its_own_envelope() {
        // 新格式走自己的入口：解码成功 + 往返稳定。
        let state = sample_state();
        let legacy_bytes = serde_json::to_vec(&state).unwrap();
        let (envelope, report) = migrate_legacy_scope_json(&legacy_bytes).unwrap();
        let new_bytes = envelope.encode().unwrap();
        let decoded = composer_session_format::envelope::PersistedEnvelopeV1::decode(&new_bytes)
            .unwrap();
        assert_eq!(decoded, envelope, "新格式往返稳定");
        assert_eq!(decoded.payload.submissions.len(), report.messages);
    }

    #[test]
    fn empty_scope_identity_is_rejected() {
        let mut state = ScopeState::new(ScopeId::new("  "), GenerationId::new("g0"));
        state.edit(Snapshot::text("x"));
        assert!(matches!(
            domain_to_persisted(&state),
            Err(MappingError::EmptyIdentity("scope_id"))
        ));
    }

    #[test]
    fn corrupt_legacy_bytes_are_rejected_not_overwritten() {
        let error = migrate_legacy_scope_json(b"{ not json").unwrap_err();
        assert!(error.contains("解析失败"), "{error}");
    }

    #[test]
    fn migrate_and_verify_reencodes_and_matches() {
        let state = sample_state();
        let legacy_bytes = serde_json::to_vec(&state).unwrap();
        let outcome = migrate_and_verify(&legacy_bytes).unwrap();
        let decoded =
            composer_session_format::envelope::PersistedEnvelopeV1::decode(&outcome.persisted_bytes)
                .unwrap();
        assert_eq!(decoded, outcome.envelope, "写出的字节重新解码必须与迁移结果一致");
        assert_eq!(outcome.envelope.format_version, 1);
        assert_eq!(outcome.report.messages, outcome.envelope.payload.submissions.len());
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "composer-session-store-{tag}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn file_migration_writes_only_valid_new_location_and_keeps_legacy_bytes() {
        let state = sample_state();
        let legacy_bytes = serde_json::to_vec(&state).unwrap();
        let dir = temp_dir("file-migration");
        let legacy_path = dir.join("legacy.json");
        let new_path = dir.join("scope-v1.json");
        std::fs::write(&legacy_path, &legacy_bytes).unwrap();

        let report = migrate_legacy_file_to(&legacy_path, &new_path).unwrap();
        assert_eq!(report.messages, 1);
        assert_eq!(std::fs::read(&legacy_path).unwrap(), legacy_bytes, "旧字节逐字节不变");
        let stored = std::fs::read(&new_path).unwrap();
        let decoded = composer_session_format::envelope::PersistedEnvelopeV1::decode(&stored).unwrap();
        assert_eq!(decoded.payload.scope_id, "demo/main");
        assert_eq!(decoded.payload.submissions.len(), 1);
        assert!(!dir.join(".scope-v1.json.migrating").exists(), "临时文件已换入正式位置");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn interrupted_migration_retry_recovers() {
        let state = sample_state();
        let legacy_bytes = serde_json::to_vec(&state).unwrap();
        let dir = temp_dir("interrupted-retry");
        let legacy_path = dir.join("legacy.json");
        let new_path = dir.join("scope-v1.json");
        std::fs::write(&legacy_path, &legacy_bytes).unwrap();
        // 模拟「上次迁移在写临时文件后被打断」：留下半截临时文件，新位置不存在。
        std::fs::write(dir.join(".scope-v1.json.migrating"), b"{\"partial\":").unwrap();
        assert!(!new_path.exists());

        let report = migrate_legacy_file_to(&legacy_path, &new_path).unwrap();
        assert_eq!(report.messages, 1);
        assert_eq!(std::fs::read(&legacy_path).unwrap(), legacy_bytes, "重试不损坏旧字节");
        let stored = std::fs::read(&new_path).unwrap();
        assert!(
            composer_session_format::envelope::PersistedEnvelopeV1::decode(&stored).is_ok(),
            "重试后的新位置必须是完整记录"
        );
        assert!(!dir.join(".scope-v1.json.migrating").exists(), "重试换入后无残留临时文件");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn corrupt_legacy_does_not_touch_existing_new_location() {
        let dir = temp_dir("corrupt-legacy");
        let legacy_path = dir.join("legacy.json");
        let new_path = dir.join("scope-v1.json");
        std::fs::write(&legacy_path, b"{ broken legacy").unwrap();
        let sentinel = b"existing valid record kept".to_vec();
        std::fs::write(&new_path, &sentinel).unwrap();

        let error = migrate_legacy_file_to(&legacy_path, &new_path).unwrap_err();
        assert!(error.contains("解析失败"), "{error}");
        assert_eq!(std::fs::read(&new_path).unwrap(), sentinel, "失败重试不得覆盖已有新位置");
        assert_eq!(std::fs::read(&legacy_path).unwrap(), b"{ broken legacy");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn missing_legacy_file_is_an_error_and_writes_nothing() {
        let dir = temp_dir("missing-legacy");
        let new_path = dir.join("scope-v1.json");
        let error = migrate_legacy_file_to(&dir.join("absent.json"), &new_path).unwrap_err();
        assert!(error.contains("读取旧记录失败"), "{error}");
        assert!(!new_path.exists(), "源不存在时不得产出新记录");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rich_content_roundtrip_keeps_structure_and_marks() {
        // Phase C：结构化内容 domain ↔ persisted 往返（顺序/身份/标记/资产可用性）。
        let mut content = ComposerContent::from_plain_text("第一段");
        content.document.blocks.push(BlockNode::Paragraph {
            id: DocumentNodeId::new("n1"),
            children: vec![InlineNode::Text {
                id: DocumentNodeId::new("n1:t0"),
                text: "加粗与斜体".into(),
                marks: vec![TextMark::Bold, TextMark::Italic],
            }],
        });
        content.assets.push(AssetDescriptor {
            id: AssetId::new("a1"),
            name: "note.txt".into(),
            media_type: "text/plain".into(),
            size_bytes: 12,
            alt: None,
            send_as_file: false,
            availability: AssetAvailability::Available,
        });
        let snapshot = Snapshot::from_content(content.clone());
        let persisted = domain_content_to_persisted(&snapshot).unwrap();
        assert_eq!(persisted.document.blocks.len(), 2);
        assert_eq!(
            persisted.document.blocks[1],
            PersistedBlockV1::Paragraph {
                node_id: "n1".into(),
                children: vec![PersistedInlineV1::Text {
                    node_id: "n1:t0".into(),
                    text: "加粗与斜体".into(),
                    marks: vec![PersistedTextMarkV1::Bold, PersistedTextMarkV1::Italic],
                }],
            },
            "标记与顺序落盘形状正确"
        );
        assert_eq!(
            persisted.assets[0].availability,
            PersistedAssetAvailabilityV1::Available,
            "可用性如实落盘（不伪装 Missing）"
        );
        let back = persisted_content_to_domain(&persisted);
        assert_eq!(back.content.as_ref().unwrap(), &content);
        assert_eq!(back.text, "第一段\n加粗与斜体");
        assert_eq!(back.attachment_ids, vec!["a1".to_string()]);
    }
}
