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

use composer_core::ids::{
    AttemptId, Delivery, DeliveryResult, GenerationId, MessageId, Receipt, ScopeId, Status, TurnId,
};
use composer_core::state::{ScopeState, Snapshot};
use composer_session_format::content::{
    PersistedAssetAvailabilityV1, PersistedAssetV1, PersistedBlockV1, PersistedComposerContentV1,
    PersistedDocumentV1, PersistedInlineV1, PersistedReferenceV1,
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

/// Snapshot（现行纯文本内容）→ PersistedComposerContentV1。
///
/// 现行 `Snapshot { text, attachment_ids, reference_ids }` 是旧形状：附件/引用只有 ID，
/// 没有元数据。迁移纪律：**不伪造元数据**——附件记为 Missing，引用保留身份与未解析状态。
pub fn domain_content_to_persisted(
    snapshot: &Snapshot,
) -> Result<PersistedComposerContentV1, MappingError> {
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
    let mut text = String::new();
    for block in &content.document.blocks {
        if !text.is_empty() {
            text.push('\n');
        }
        if let PersistedBlockV1::Paragraph { children, .. } = block {
            for inline in children {
                if let PersistedInlineV1::Text { text: part, .. } = inline {
                    text.push_str(part);
                }
            }
        }
    }
    Snapshot {
        text,
        attachment_ids: content.assets.iter().map(|a| a.id.clone()).collect(),
        reference_ids: content.references.iter().map(|r| r.id.clone()).collect(),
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
}
