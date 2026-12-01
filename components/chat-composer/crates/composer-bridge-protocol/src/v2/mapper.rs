//! V2 Mapper：Domain ↔ Bridge DTO 的显式转换（规格 §4.9）。
//!
//! **本文件是 V2 里唯一允许出现 core 内部类型的地方**（规格 §4.9 + §10.3 的架构约束
//! 测试："这些类型可以出现在 private Mapper 实现内部，但不得成为公开 JSON 契约的字段
//! 类型"）。DTO 文件（common/content/event/effect/outcome/snapshot）保持零 core 依赖。
//!
//! 所有有校验可能失败的转换用 `Result`；映射不在各 Host 重复实现（集中在此）。

use crate::v2::common::{BusyEnterDtoV2, DraftVersionDto, SubmissionStatusDtoV2};
use crate::v2::content::{
    AssetAvailabilityDto, AssetDto, ComposerContentDto, ComposerDocumentDto, InlineNodeDto,
    ReferenceDto, TextMarkDto,
};
use crate::v2::outcome::{DeliveryDto, DeliveryResultDto, ReceiptDto};
use crate::v2::snapshot::{
    DraftViewDto, RuntimeViewDto, ScopeSnapshotDto, SnapshotDtoV2, SubmissionViewDto,
};
use composer_core::content::{
    AssetAvailability, AssetDescriptor, BlockNode, ComposerContent, ComposerDocument, InlineNode,
    ReferenceDescriptor, TextMark,
};
use composer_core::ids::{
    AssetId, Delivery, DeliveryResult, DocumentNodeId, MessageId, Receipt, ReferenceId, ScopeId,
    Status, TurnId,
};
use composer_core::state::{Draft, ScopeState, Snapshot, Submission};
use serde_json::Value as JsonValue;

/// 映射失败。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MappingError {
    EmptyIdentity(&'static str),
    /// V2 DTO 里出现了不该有的内部类型（架构违规，编译期就该拦住）。
    InternalTypeLeak(&'static str),
    /// 内容结构校验失败（悬空引用 / 重复 ID / 扩展越界）。
    InvalidContent(String),
}

impl std::fmt::Display for MappingError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MappingError::EmptyIdentity(what) => write!(f, "{what} 为空"),
            MappingError::InternalTypeLeak(what) => {
                write!(f, "内部类型泄漏到公开契约：{what}")
            }
            MappingError::InvalidContent(reason) => write!(f, "内容结构不合法：{reason}"),
        }
    }
}

impl std::error::Error for MappingError {}

/// Domain 内容 → V2 内容 DTO。
///
/// Phase C：`Snapshot.content` 存在时做结构化内容的完整映射（块/行内/标记/资产/引用）；
/// 否则退回纯文本投影（旧调用方/旧记录的 V1 形状）。
pub fn domain_content_to_dto(snapshot: &Snapshot) -> Result<ComposerContentDto, MappingError> {
    if let Some(content) = &snapshot.content {
        return content_to_dto(content);
    }
    Ok(ComposerContentDto {
        document: ComposerDocumentDto {
            version: 1,
            blocks: vec![crate::v2::content::BlockNodeDto::Paragraph {
                node_id: "n0".to_string(),
                children: vec![InlineNodeDto::Text {
                    node_id: "n0:t0".to_string(),
                    text: snapshot.text.clone(),
                    marks: Vec::new(),
                }],
            }],
        },
        assets: snapshot
            .attachment_ids
            .iter()
            .map(|id| AssetDto {
                id: id.clone(),
                name: id.clone(),
                media_type: "application/octet-stream".to_string(),
                size_bytes: 0,
                alt: None,
                send_as_file: false,
                // 现行内容形状没有可用性信息 → Missing（不伪装 Available）。
                availability: AssetAvailabilityDto::Missing,
            })
            .collect(),
        references: snapshot
            .reference_ids
            .iter()
            .map(|id| ReferenceDto {
                id: id.clone(),
                kind: "unresolved".to_string(),
                label: None,
                value: JsonValue::Object(serde_json::Map::new()),
            })
            .collect(),
    })
}

fn content_to_dto(content: &ComposerContent) -> Result<ComposerContentDto, MappingError> {
    content
        .validate()
        .map_err(|error| MappingError::InvalidContent(error.reason().to_string()))?;
    Ok(ComposerContentDto {
        document: ComposerDocumentDto {
            version: content.document.version,
            blocks: content.document.blocks.iter().map(block_to_dto).collect(),
        },
        assets: content
            .assets
            .iter()
            .map(|asset| AssetDto {
                id: asset.id.as_str().to_string(),
                name: asset.name.clone(),
                media_type: asset.media_type.clone(),
                size_bytes: asset.size_bytes,
                alt: asset.alt.clone(),
                send_as_file: asset.send_as_file,
                availability: match asset.availability {
                    AssetAvailability::Available => AssetAvailabilityDto::Available,
                    AssetAvailability::Missing => AssetAvailabilityDto::Missing,
                },
            })
            .collect(),
        references: content
            .references
            .iter()
            .map(|reference| ReferenceDto {
                id: reference.id.as_str().to_string(),
                kind: reference.kind.clone(),
                label: reference.label.clone(),
                value: reference.value.clone(),
            })
            .collect(),
    })
}

fn block_to_dto(block: &BlockNode) -> crate::v2::content::BlockNodeDto {
    match block {
        BlockNode::Paragraph { id, children } => crate::v2::content::BlockNodeDto::Paragraph {
            node_id: id.as_str().to_string(),
            children: children.iter().map(inline_to_dto).collect(),
        },
        BlockNode::Heading { id, level, children } => crate::v2::content::BlockNodeDto::Heading {
            node_id: id.as_str().to_string(),
            level: *level,
            children: children.iter().map(inline_to_dto).collect(),
        },
        BlockNode::Quote { id, children } => crate::v2::content::BlockNodeDto::Quote {
            node_id: id.as_str().to_string(),
            children: children.iter().map(block_to_dto).collect(),
        },
        BlockNode::Custom {
            id,
            namespace,
            node_type,
            version,
            data,
        } => crate::v2::content::BlockNodeDto::Custom {
            node_id: id.as_str().to_string(),
            namespace: namespace.clone(),
            node_type: node_type.clone(),
            version: *version,
            data: data.clone(),
        },
    }
}

fn inline_to_dto(inline: &InlineNode) -> InlineNodeDto {
    match inline {
        InlineNode::Text { id, text, marks } => InlineNodeDto::Text {
            node_id: id.as_str().to_string(),
            text: text.clone(),
            marks: marks.iter().map(|mark| mark_to_dto(*mark)).collect(),
        },
        InlineNode::HardBreak { id } => InlineNodeDto::HardBreak {
            node_id: id.as_str().to_string(),
        },
        InlineNode::Mention {
            id,
            reference_id,
            label,
        } => InlineNodeDto::Mention {
            node_id: id.as_str().to_string(),
            reference_id: reference_id.as_str().to_string(),
            label: label.clone(),
        },
        InlineNode::Attachment { id, asset_id } => InlineNodeDto::Attachment {
            node_id: id.as_str().to_string(),
            asset_id: asset_id.as_str().to_string(),
        },
        InlineNode::Custom {
            id,
            namespace,
            node_type,
            version,
            data,
        } => InlineNodeDto::Custom {
            node_id: id.as_str().to_string(),
            namespace: namespace.clone(),
            node_type: node_type.clone(),
            version: *version,
            data: data.clone(),
        },
    }
}

fn mark_to_dto(mark: TextMark) -> TextMarkDto {
    match mark {
        TextMark::Bold => TextMarkDto::Bold,
        TextMark::Italic => TextMarkDto::Italic,
        TextMark::Underline => TextMarkDto::Underline,
        TextMark::Strikethrough => TextMarkDto::Strikethrough,
        TextMark::Code => TextMarkDto::Code,
    }
}

fn mark_from_dto(mark: TextMarkDto) -> TextMark {
    match mark {
        TextMarkDto::Bold => TextMark::Bold,
        TextMarkDto::Italic => TextMark::Italic,
        TextMarkDto::Underline => TextMark::Underline,
        TextMarkDto::Strikethrough => TextMark::Strikethrough,
        TextMarkDto::Code => TextMark::Code,
    }
}

/// V2 内容 DTO → Domain 快照：结构化内容完整映射（含标记/顺序/身份）。
pub fn dto_to_domain_content(content: &ComposerContentDto) -> Result<Snapshot, MappingError> {
    let mut blocks = Vec::with_capacity(content.document.blocks.len());
    for block in &content.document.blocks {
        blocks.push(block_from_dto(block)?);
    }
    let mut assets = Vec::with_capacity(content.assets.len());
    for asset in &content.assets {
        if asset.id.trim().is_empty() {
            return Err(MappingError::EmptyIdentity("asset_id"));
        }
        assets.push(AssetDescriptor {
            id: AssetId::new(asset.id.clone()),
            name: asset.name.clone(),
            media_type: asset.media_type.clone(),
            size_bytes: asset.size_bytes,
            alt: asset.alt.clone(),
            send_as_file: asset.send_as_file,
            availability: match asset.availability {
                AssetAvailabilityDto::Available => AssetAvailability::Available,
                AssetAvailabilityDto::Missing => AssetAvailability::Missing,
            },
        });
    }
    let mut references = Vec::with_capacity(content.references.len());
    for reference in &content.references {
        if reference.id.trim().is_empty() {
            return Err(MappingError::EmptyIdentity("reference_id"));
        }
        references.push(ReferenceDescriptor {
            id: ReferenceId::new(reference.id.clone()),
            kind: reference.kind.clone(),
            label: reference.label.clone(),
            value: reference.value.clone(),
        });
    }
    let domain = ComposerContent {
        document: ComposerDocument {
            version: content.document.version,
            blocks,
        },
        assets,
        references,
    };
    domain
        .validate()
        .map_err(|error| MappingError::InvalidContent(error.reason().to_string()))?;
    Ok(Snapshot::from_content(domain))
}

fn block_from_dto(block: &crate::v2::content::BlockNodeDto) -> Result<BlockNode, MappingError> {
    Ok(match block {
        crate::v2::content::BlockNodeDto::Paragraph { node_id, children } => BlockNode::Paragraph {
            id: node_id_from_dto(node_id)?,
            children: children
                .iter()
                .map(inline_from_dto)
                .collect::<Result<Vec<_>, _>>()?,
        },
        crate::v2::content::BlockNodeDto::Heading {
            node_id,
            level,
            children,
        } => BlockNode::Heading {
            id: node_id_from_dto(node_id)?,
            level: *level,
            children: children
                .iter()
                .map(inline_from_dto)
                .collect::<Result<Vec<_>, _>>()?,
        },
        crate::v2::content::BlockNodeDto::Quote { node_id, children } => BlockNode::Quote {
            id: node_id_from_dto(node_id)?,
            children: children
                .iter()
                .map(block_from_dto)
                .collect::<Result<Vec<_>, _>>()?,
        },
        crate::v2::content::BlockNodeDto::Custom {
            node_id,
            namespace,
            node_type,
            version,
            data,
        } => BlockNode::Custom {
            id: node_id_from_dto(node_id)?,
            namespace: namespace.clone(),
            node_type: node_type.clone(),
            version: *version,
            data: data.clone(),
        },
    })
}

fn inline_from_dto(inline: &InlineNodeDto) -> Result<InlineNode, MappingError> {
    Ok(match inline {
        InlineNodeDto::Text {
            node_id,
            text,
            marks,
        } => InlineNode::Text {
            id: node_id_from_dto(node_id)?,
            text: text.clone(),
            marks: marks.iter().map(|mark| mark_from_dto(*mark)).collect(),
        },
        InlineNodeDto::HardBreak { node_id } => InlineNode::HardBreak {
            id: node_id_from_dto(node_id)?,
        },
        InlineNodeDto::Mention {
            node_id,
            reference_id,
            label,
        } => {
            if reference_id.trim().is_empty() {
                return Err(MappingError::EmptyIdentity("reference_id"));
            }
            InlineNode::Mention {
                id: node_id_from_dto(node_id)?,
                reference_id: ReferenceId::new(reference_id.clone()),
                label: label.clone(),
            }
        }
        InlineNodeDto::Attachment { node_id, asset_id } => {
            if asset_id.trim().is_empty() {
                return Err(MappingError::EmptyIdentity("asset_id"));
            }
            InlineNode::Attachment {
                id: node_id_from_dto(node_id)?,
                asset_id: AssetId::new(asset_id.clone()),
            }
        }
        InlineNodeDto::Custom {
            node_id,
            namespace,
            node_type,
            version,
            data,
        } => InlineNode::Custom {
            id: node_id_from_dto(node_id)?,
            namespace: namespace.clone(),
            node_type: node_type.clone(),
            version: *version,
            data: data.clone(),
        },
    })
}

fn node_id_from_dto(value: &str) -> Result<DocumentNodeId, MappingError> {
    if value.trim().is_empty() {
        return Err(MappingError::EmptyIdentity("document_node_id"));
    }
    Ok(DocumentNodeId::new(value.to_string()))
}

/// Domain Draft → V2 DraftViewDto。
pub fn domain_draft_to_dto(draft: &Draft) -> Result<DraftViewDto, MappingError> {
    if draft.generation.as_str().trim().is_empty() {
        return Err(MappingError::EmptyIdentity("generation_id"));
    }
    Ok(DraftViewDto {
        generation_id: draft.generation.as_str().to_string(),
        revision: draft.revision,
        content: domain_content_to_dto(&draft.snapshot)?,
    })
}

/// Domain Submission → V2 SubmissionViewDto。
pub fn domain_submission_to_dto(
    submission: &Submission,
) -> Result<SubmissionViewDto, MappingError> {
    if submission.id.as_str().trim().is_empty() {
        return Err(MappingError::EmptyIdentity("message_id"));
    }
    Ok(SubmissionViewDto {
        message_id: submission.id.as_str().to_string(),
        content: domain_content_to_dto(&submission.snapshot)?,
        status: match submission.status {
            Status::Queued => SubmissionStatusDtoV2::Queued,
            Status::Sending => SubmissionStatusDtoV2::Sending,
            Status::Accepted => SubmissionStatusDtoV2::Accepted,
            Status::Rejected => SubmissionStatusDtoV2::Rejected,
            Status::Uncertain => SubmissionStatusDtoV2::Uncertain,
            Status::Cancelled => SubmissionStatusDtoV2::Cancelled,
        },
        delivery: match submission.delivery {
            Delivery::Start => DeliveryDto::Start,
            Delivery::Steer => DeliveryDto::Steer,
        },
        attempt_id: submission.attempt.as_ref().map(|a| a.as_str().to_string()),
        attempts: submission.attempts,
        created_at_ms: submission.created_at_ms,
        reason: submission.reason.clone(),
        receipt: None,
    })
}

/// Domain ScopeState → V2 ScopeSnapshotDto（UI 只读视图）。
pub fn domain_to_scope_dto(state: &ScopeState) -> Result<ScopeSnapshotDto, MappingError> {
    if state.scope.as_str().trim().is_empty() {
        return Err(MappingError::EmptyIdentity("scope_id"));
    }
    Ok(ScopeSnapshotDto {
        scope_id: state.scope.as_str().to_string(),
        draft: domain_draft_to_dto(&state.draft)?,
        submissions: state
            .submissions
            .iter()
            .map(domain_submission_to_dto)
            .collect::<Result<Vec<_>, _>>()?,
        active_turn_id: state.active_turn.as_ref().map(|t| t.as_str().to_string()),
        finished_turn_ids: state.finished_turns.iter().map(|t| t.as_str().to_string()).collect(),
    })
}

/// Domain ScopeState + 运行时门控 → V2 SnapshotDtoV2。
#[allow(clippy::too_many_arguments)]
pub fn domain_to_snapshot_dto(
    state: &ScopeState,
    protocol_version: u32,
    revision: u64,
    admitting: bool,
    paused: bool,
    closed: bool,
    busy_mode: composer_runtime::BusyEnter,
    pending_receipt_count: usize,
) -> Result<SnapshotDtoV2, MappingError> {
    Ok(SnapshotDtoV2 {
        protocol_version,
        revision,
        runtime: RuntimeViewDto {
            admitting,
            paused,
            closed,
            busy_mode: match busy_mode {
                composer_runtime::BusyEnter::Queue => BusyEnterDtoV2::Queue,
                composer_runtime::BusyEnter::Steer => BusyEnterDtoV2::Steer,
            },
            pending_receipt_count,
        },
        scope: domain_to_scope_dto(state)?,
    })
}

/// 内部 DeliveryResult → V2 DeliveryResultDto（回执方向）。
pub fn domain_delivery_result_to_dto(
    result: &DeliveryResult,
) -> Result<DeliveryResultDto, MappingError> {
    Ok(match result {
        DeliveryResult::Accepted { receipt } => DeliveryResultDto::Accepted {
            receipt: domain_receipt_to_dto(receipt),
        },
        DeliveryResult::Rejected { reason } => DeliveryResultDto::Rejected {
            reason: reason.clone(),
        },
        DeliveryResult::Uncertain { reason } => DeliveryResultDto::Uncertain {
            reason: reason.clone(),
        },
    })
}

fn domain_receipt_to_dto(receipt: &Receipt) -> ReceiptDto {
    ReceiptDto {
        message_id: receipt.id.as_str().to_string(),
        scope_id: receipt.scope.as_str().to_string(),
        turn_id: receipt.turn.as_str().to_string(),
    }
}

/// V2 DeliveryResultDto → 内部 DeliveryResult（**身份校验**：回执必须匹配本次 Effect）。
///
/// 规格 §4.7：映射时验证 receipt.message_id 与本次 Effect 的 MessageId 一致、
/// receipt.scope_id 与当前 Scope 一致、turn_id 合法——"不能因为 DTO JSON 合法，
/// 就认为回执在业务上合法"。
pub fn dto_to_domain_delivery_result(
    dto: &DeliveryResultDto,
    expected_message: &MessageId,
    expected_scope: &ScopeId,
) -> Result<DeliveryResult, MappingError> {
    match dto {
        DeliveryResultDto::Accepted { receipt } => {
            if receipt.message_id != expected_message.as_str() {
                return Err(MappingError::InternalTypeLeak("回执消息身份不匹配"));
            }
            if receipt.scope_id != expected_scope.as_str() {
                return Err(MappingError::InternalTypeLeak("回执会话身份不匹配"));
            }
            if receipt.turn_id.trim().is_empty() {
                return Err(MappingError::EmptyIdentity("turn_id"));
            }
            Ok(DeliveryResult::Accepted {
                receipt: Receipt {
                    id: MessageId::new(receipt.message_id.clone()),
                    scope: ScopeId::new(receipt.scope_id.clone()),
                    turn: TurnId::new(receipt.turn_id.clone()),
                },
            })
        }
        DeliveryResultDto::Rejected { reason } => Ok(DeliveryResult::Rejected {
            reason: reason.clone(),
        }),
        DeliveryResultDto::Uncertain { reason } => Ok(DeliveryResult::Uncertain {
            reason: reason.clone(),
        }),
    }
}

/// Domain 草稿版本 → V2 DraftVersionDto（Edit/Submit 的 base_draft）。
pub fn domain_draft_version_to_dto(draft: &Draft) -> DraftVersionDto {
    DraftVersionDto {
        generation_id: draft.generation.as_str().to_string(),
        revision: draft.revision,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use composer_core::ids::GenerationId;

    fn sample() -> ScopeState {
        let mut state = ScopeState::new(ScopeId::new("demo/main"), GenerationId::new("gen-0"));
        state.edit(Snapshot::text("你好"));
        state
            .handoff(
                MessageId::new("m1"),
                GenerationId::new("g1"),
                Delivery::Start,
                100,
            )
            .unwrap();
        state
    }

    #[test]
    fn scope_dto_exposes_only_view_fields() {
        let state = sample();
        let dto = domain_to_scope_dto(&state).unwrap();
        assert_eq!(dto.scope_id, "demo/main");
        assert_eq!(dto.submissions.len(), 1);
        assert_eq!(dto.submissions[0].message_id, "m1");
        assert_eq!(dto.draft.content.document.blocks.len(), 1);
        // 禁暴露：pending 队列 / ledger / 持久化版本字段不在 DTO 里。
        let json = serde_json::to_value(&dto).unwrap();
        assert!(json.get("pending_receipts").is_none());
        assert!(json.get("schema").is_none());
    }

    #[test]
    fn snapshot_dto_carries_runtime_gate_and_protocol_version() {
        let state = sample();
        let dto = domain_to_snapshot_dto(
            &state,
            2,
            7,
            true,
            false,
            false,
            composer_runtime::BusyEnter::Queue,
            0,
        )
        .unwrap();
        assert_eq!(dto.protocol_version, 2);
        assert_eq!(dto.revision, 7);
        assert!(dto.runtime.admitting);
        assert!(!dto.runtime.paused);
        assert_eq!(dto.runtime.busy_mode, BusyEnterDtoV2::Queue);
        assert_eq!(dto.runtime.pending_receipt_count, 0);
    }

    #[test]
    fn receipt_identity_mismatch_is_rejected() {
        let state = sample();
        let dto = DeliveryResultDto::Accepted {
            receipt: ReceiptDto {
                message_id: "other".into(),
                scope_id: "demo/main".into(),
                turn_id: "turn-1".into(),
            },
        };
        let error = dto_to_domain_delivery_result(
            &dto,
            &MessageId::new("m1"),
            &ScopeId::new("demo/main"),
        )
        .unwrap_err();
        assert!(error.to_string().contains("身份不匹配"), "{error}");
    }

    #[test]
    fn receipt_scope_mismatch_is_rejected() {
        let dto = DeliveryResultDto::Accepted {
            receipt: ReceiptDto {
                message_id: "m1".into(),
                scope_id: "other".into(),
                turn_id: "turn-1".into(),
            },
        };
        let error = dto_to_domain_delivery_result(
            &dto,
            &MessageId::new("m1"),
            &ScopeId::new("demo/main"),
        )
        .unwrap_err();
        assert!(error.to_string().contains("身份不匹配"), "{error}");
    }

    #[test]
    fn matching_receipt_maps_through() {
        let dto = DeliveryResultDto::Accepted {
            receipt: ReceiptDto {
                message_id: "m1".into(),
                scope_id: "demo/main".into(),
                turn_id: "turn-1".into(),
            },
        };
        let result = dto_to_domain_delivery_result(
            &dto,
            &MessageId::new("m1"),
            &ScopeId::new("demo/main"),
        )
        .unwrap();
        assert!(matches!(result, DeliveryResult::Accepted { .. }));
    }

    #[test]
    fn content_roundtrip_keeps_text_and_ids() {
        let mut snapshot = Snapshot::text("你好");
        snapshot.attachment_ids = vec!["a1".into()];
        snapshot.reference_ids = vec!["r1".into()];
        let dto = domain_content_to_dto(&snapshot).unwrap();
        let back = dto_to_domain_content(&dto).unwrap();
        assert_eq!(back.text, "你好");
        assert_eq!(back.attachment_ids, vec!["a1".to_string()]);
        assert_eq!(back.reference_ids, vec!["r1".to_string()]);
    }

    #[test]
    fn rich_content_roundtrip_keeps_marks_order_and_availability() {
        // Phase C：结构化内容（两段 + 标记 + 可用附件）domain ↔ DTO 往返不失真。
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
        assert_eq!(snapshot.text, "第一段\n加粗与斜体", "text 是 content 的派生投影");
        let dto = domain_content_to_dto(&snapshot).unwrap();
        let back = dto_to_domain_content(&dto).unwrap();
        assert_eq!(back.content.as_ref().unwrap(), &content, "结构/顺序/标记/可用性不变");
        assert_eq!(back.attachment_ids, vec!["a1".to_string()]);
    }
}
