//! Bridge V2 Mapper（四层规格 §4.9，Phase B）。
//!
//! 放置裁定：四层文档职责表裁定「v2 零 core 依赖；**Mapper 在 Host 侧**」——
//! 规格原文把 mapper 放 `composer-bridge-protocol/src/v2/mapper.rs`，但那会让
//! 协议 crate 在 DTO 之外新增对 composer-core 的映射逻辑（v1 已经如此，V2 的
//! DTO 层独立性由 include_str 静态断言钉死）。本模块是唯一映射点，Host 不许
//! 各自手写映射（§4.9）。
//!
//! 纪律：
//! - 有校验可能失败的转换一律 `Result`；
//! - ID 转换必须验证（空 ID/非法身份 → 明确错误）；
//! - Effect ↔ Outcome 身份配对保持（回执必须核 message/scope/turn 身份）；
//! - 协议版本不匹配明确失败（[`MapperError::ProtocolVersionMismatch`]）；
//! - Persist payload 走独立 Persistence Codec（[`crate::persistence`]）——payload
//!   对 Host 不透明，只做 CAS 存取。
//!
//! 不许出现的形状（规格 §12）：`SnapshotDtoV2 { state: ScopeState }`、
//! `EffectDtoV2::Persist { state: ScopeState }`、DTO 直接携带内部
//! Delivery/DeliveryResult/Receipt——本模块是它们唯一的翻译层。

use composer_bridge_protocol::v2::common::{BusyEnterDtoV2, SubmissionStatusDtoV2};
use composer_bridge_protocol::v2::content::{
    AssetAvailabilityDto, AssetDto, BlockNodeDto, ComposerContentDto, ComposerDocumentDto,
    InlineNodeDto, ReferenceDto, TextMarkDto,
};
use composer_bridge_protocol::v2::effect::EffectDtoV2;
use composer_bridge_protocol::v2::event::ComposerEventDtoV2;
use composer_bridge_protocol::v2::outcome::{DeliveryDto, DeliveryResultDto, EffectOutcomeDtoV2};
use composer_bridge_protocol::v2::snapshot::{
    DraftViewDto, RuntimeViewDto, ScopeSnapshotDto, SnapshotDtoV2, SubmissionViewDto,
};
use composer_bridge_protocol::v2::{AckRequestDto, BridgeRequestDto, PROTOCOL_VERSION};
use composer_core::content::{
    AssetAvailability, AssetDescriptor, BlockNode, ComposerContent, ComposerDocument,
    InlineNode, ReferenceDescriptor, TextMark,
};
use composer_core::ids::{
    AssetId, AttemptId, DocumentNodeId, MessageId, Receipt, ReferenceId, TurnId,
};
use composer_core::state::{ScopeState, Snapshot};
use composer_runtime::{BusyEnter, Effect, Event};

use crate::persistence::{encode_scope, persist_payload_format, PersistenceError};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MapperError {
    /// 协议身份非法（空 ID / 空 scope 等）。
    IdInvalid(String),
    /// 内容校验失败（§2.6 九条；原因取自 core 的 ContentError）。
    ContentInvalid(String),
    /// Effect 引用的 submission 在台账中不存在。
    UnknownSubmission(String),
    /// 回执与 Effect 形状不匹配（对齐 V1 AckError::OutcomeMismatch）。
    OutcomeMismatch,
    /// 回执业务身份验证失败（message/scope/turn 与台账不符）。
    ReceiptIdentityMismatch(String),
    /// 协议版本闸门（§4.1）。
    ProtocolVersionMismatch { received: u32, supported: u32 },
    /// 持久化 codec 失败（Persist payload 组装）。
    Persistence(PersistenceError),
}

impl std::fmt::Display for MapperError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MapperError::IdInvalid(detail) => write!(f, "协议身份非法: {detail}"),
            MapperError::ContentInvalid(detail) => write!(f, "内容校验失败: {detail}"),
            MapperError::UnknownSubmission(id) => write!(f, "Effect 引用不存在的消息: {id}"),
            MapperError::OutcomeMismatch => write!(f, "回执与 Effect 形状不匹配"),
            MapperError::ReceiptIdentityMismatch(detail) => {
                write!(f, "回执业务身份验证失败: {detail}")
            }
            MapperError::ProtocolVersionMismatch { received, supported } => {
                write!(f, "协议版本不匹配: 收到 {received}，支持 {supported}")
            }
            MapperError::Persistence(error) => write!(f, "持久化编码失败: {error}"),
        }
    }
}

impl From<PersistenceError> for MapperError {
    fn from(value: PersistenceError) -> Self {
        MapperError::Persistence(value)
    }
}

/// 快照发射所需的 runtime 门控输入（ComposerHost/Runtime 的只读投影）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RuntimeInputs {
    pub admitting: bool,
    pub paused: bool,
    pub closed: bool,
    pub busy_mode: BusyEnter,
    pub pending_receipt_count: usize,
}

/// Persist payload（格式标记 + 不透明 payload 字符串）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistPayload {
    pub payload_format: &'static str,
    pub payload: String,
}

// ————— ① domain_to_snapshot_dto —————

/// Domain 台账 → V2 只读快照（UI 视图；禁暴露 pending 队列/Ledger/Schema）。
pub fn domain_to_snapshot_dto(
    state: &ScopeState,
    revision: u64,
    runtime: RuntimeInputs,
) -> SnapshotDtoV2 {
    SnapshotDtoV2 {
        protocol_version: PROTOCOL_VERSION,
        revision,
        runtime: RuntimeViewDto {
            admitting: runtime.admitting,
            paused: runtime.paused,
            closed: runtime.closed,
            busy_mode: match runtime.busy_mode {
                BusyEnter::Queue => BusyEnterDtoV2::Queue,
                BusyEnter::Steer => BusyEnterDtoV2::Steer,
            },
            pending_receipt_count: runtime.pending_receipt_count,
        },
        scope: ScopeSnapshotDto {
            scope_id: state.scope.as_str().to_string(),
            draft: DraftViewDto {
                generation_id: state.draft.generation.as_str().to_string(),
                revision: state.draft.revision,
                content: domain_to_content_dto(&ComposerContent::from_snapshot(
                    &state.draft.snapshot,
                )),
            },
            submissions: state
                .submissions
                .iter()
                .map(|submission| SubmissionViewDto {
                    message_id: submission.id.as_str().to_string(),
                    content: domain_to_content_dto(&ComposerContent::from_snapshot(
                        &submission.snapshot,
                    )),
                    status: match submission.status {
                        composer_core::ids::Status::Queued => SubmissionStatusDtoV2::Queued,
                        composer_core::ids::Status::Sending => SubmissionStatusDtoV2::Sending,
                        composer_core::ids::Status::Accepted => SubmissionStatusDtoV2::Accepted,
                        composer_core::ids::Status::Rejected => SubmissionStatusDtoV2::Rejected,
                        composer_core::ids::Status::Uncertain => SubmissionStatusDtoV2::Uncertain,
                        composer_core::ids::Status::Cancelled => SubmissionStatusDtoV2::Cancelled,
                    },
                    delivery: match submission.delivery {
                        composer_core::ids::Delivery::Start => DeliveryDto::Start,
                        composer_core::ids::Delivery::Steer => DeliveryDto::Steer,
                    },
                    attempt_id: submission
                        .attempt
                        .as_ref()
                        .map(|attempt| attempt.as_str().to_string()),
                    attempts: submission.attempts,
                    created_at_ms: submission.created_at_ms,
                    reason: submission.reason.clone(),
                    // Domain Submission 不携带最终回执——UI 视图如实 None（不编造）。
                    receipt: None,
                })
                .collect(),
            active_turn_id: state
                .active_turn
                .as_ref()
                .map(|turn| turn.as_str().to_string()),
            finished_turn_ids: state
                .finished_turns
                .iter()
                .map(|turn| turn.as_str().to_string())
                .collect(),
        },
    }
}

// ————— ② domain_to_content_dto —————

/// L1 内容 → L3 内容 DTO（显式字段映射；禁止 type alias 直通）。
pub fn domain_to_content_dto(content: &ComposerContent) -> ComposerContentDto {
    ComposerContentDto {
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
    }
}

fn block_to_dto(block: &BlockNode) -> BlockNodeDto {
    match block {
        BlockNode::Paragraph { id, children } => BlockNodeDto::Paragraph {
            node_id: id.as_str().to_string(),
            children: children.iter().map(inline_to_dto).collect(),
        },
        BlockNode::Heading { id, level, children } => BlockNodeDto::Heading {
            node_id: id.as_str().to_string(),
            level: *level,
            children: children.iter().map(inline_to_dto).collect(),
        },
        BlockNode::Quote { id, children } => BlockNodeDto::Quote {
            node_id: id.as_str().to_string(),
            children: children.iter().map(block_to_dto).collect(),
        },
        BlockNode::Custom {
            id,
            namespace,
            node_type,
            version,
            data,
        } => BlockNodeDto::Custom {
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
            marks: marks
                .iter()
                .map(|mark| match mark {
                    TextMark::Bold => TextMarkDto::Bold,
                    TextMark::Italic => TextMarkDto::Italic,
                    TextMark::Underline => TextMarkDto::Underline,
                    TextMark::Strikethrough => TextMarkDto::Strikethrough,
                    TextMark::Code => TextMarkDto::Code,
                })
                .collect(),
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

// ————— ③ dto_to_domain_content —————

/// L3 内容 DTO → L1 内容（有校验，全部 Result）。
pub fn dto_to_domain_content(dto: &ComposerContentDto) -> Result<ComposerContent, MapperError> {
    let blocks = dto
        .document
        .blocks
        .iter()
        .map(block_from_dto)
        .collect::<Result<Vec<_>, MapperError>>()?;
    let mut assets = Vec::with_capacity(dto.assets.len());
    for asset in &dto.assets {
        require_non_empty(&asset.id, "asset id")?;
        assets.push(AssetDescriptor {
            id: AssetId::new(asset.id.as_str()),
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
    let mut references = Vec::with_capacity(dto.references.len());
    for reference in &dto.references {
        require_non_empty(&reference.id, "reference id")?;
        references.push(ReferenceDescriptor {
            id: ReferenceId::new(reference.id.as_str()),
            kind: reference.kind.clone(),
            label: reference.label.clone(),
            value: reference.value.clone(),
        });
    }
    let content = ComposerContent {
        document: ComposerDocument {
            version: dto.document.version,
            blocks,
        },
        assets,
        references,
    };
    content
        .validate()
        .map_err(|error| MapperError::ContentInvalid(error.reason().to_string()))?;
    Ok(content)
}

fn block_from_dto(block: &BlockNodeDto) -> Result<BlockNode, MapperError> {
    Ok(match block {
        BlockNodeDto::Paragraph { node_id, children } => BlockNode::Paragraph {
            id: node_id_from(node_id)?,
            children: children
                .iter()
                .map(inline_from_dto)
                .collect::<Result<Vec<_>, MapperError>>()?,
        },
        BlockNodeDto::Heading {
            node_id,
            level,
            children,
        } => BlockNode::Heading {
            id: node_id_from(node_id)?,
            level: *level,
            children: children
                .iter()
                .map(inline_from_dto)
                .collect::<Result<Vec<_>, MapperError>>()?,
        },
        BlockNodeDto::Quote { node_id, children } => BlockNode::Quote {
            id: node_id_from(node_id)?,
            children: children
                .iter()
                .map(block_from_dto)
                .collect::<Result<Vec<_>, MapperError>>()?,
        },
        BlockNodeDto::Custom {
            node_id,
            namespace,
            node_type,
            version,
            data,
        } => BlockNode::Custom {
            id: node_id_from(node_id)?,
            namespace: namespace.clone(),
            node_type: node_type.clone(),
            version: *version,
            data: data.clone(),
        },
    })
}

fn inline_from_dto(inline: &InlineNodeDto) -> Result<InlineNode, MapperError> {
    Ok(match inline {
        InlineNodeDto::Text {
            node_id,
            text,
            marks,
        } => InlineNode::Text {
            id: node_id_from(node_id)?,
            text: text.clone(),
            marks: marks
                .iter()
                .map(|mark| match mark {
                    TextMarkDto::Bold => TextMark::Bold,
                    TextMarkDto::Italic => TextMark::Italic,
                    TextMarkDto::Underline => TextMark::Underline,
                    TextMarkDto::Strikethrough => TextMark::Strikethrough,
                    TextMarkDto::Code => TextMark::Code,
                })
                .collect(),
        },
        InlineNodeDto::HardBreak { node_id } => InlineNode::HardBreak {
            id: node_id_from(node_id)?,
        },
        InlineNodeDto::Mention {
            node_id,
            reference_id,
            label,
        } => {
            require_non_empty(reference_id, "mention reference_id")?;
            InlineNode::Mention {
                id: node_id_from(node_id)?,
                reference_id: ReferenceId::new(reference_id.as_str()),
                label: label.clone(),
            }
        }
        InlineNodeDto::Attachment { node_id, asset_id } => {
            require_non_empty(asset_id, "attachment asset_id")?;
            InlineNode::Attachment {
                id: node_id_from(node_id)?,
                asset_id: AssetId::new(asset_id.as_str()),
            }
        }
        InlineNodeDto::Custom {
            node_id,
            namespace,
            node_type,
            version,
            data,
        } => InlineNode::Custom {
            id: node_id_from(node_id)?,
            namespace: namespace.clone(),
            node_type: node_type.clone(),
            version: *version,
            data: data.clone(),
        },
    })
}

fn node_id_from(raw: &str) -> Result<DocumentNodeId, MapperError> {
    require_non_empty(raw, "node_id")?;
    Ok(DocumentNodeId::new(raw))
}

fn require_non_empty(raw: &str, what: &str) -> Result<(), MapperError> {
    if raw.trim().is_empty() {
        Err(MapperError::IdInvalid(format!("{what} 为空")))
    } else {
        Ok(())
    }
}

// ————— ④ domain_effect_to_dto —————

/// 内部 Effect → V2 Effect DTO。
///
/// `state` 是该 Effect 产生时的台账快照（runtime step 的产物）——Deliver 需要
/// 从中取消息内容（规格 §4.8：Deliver 必带 content）；Persist 的 payload 走
/// 独立 Persistence Codec（自描述格式标记，Host 不解构）。
pub fn domain_effect_to_dto(
    effect: &Effect,
    state: &ScopeState,
) -> Result<EffectDtoV2, MapperError> {
    Ok(match effect {
        Effect::Persist(persist_state) => {
            let payload = encode_scope(persist_state)?;
            EffectDtoV2::Persist {
                expected_revision: persist_state.revision,
                // CAS next = expected + 1（与 V1 BridgeCore persist_revision 递增语义一致）。
                next_revision: persist_state.revision.saturating_add(1),
                payload_format: persist_payload_format().to_string(),
                payload: String::from_utf8(payload)
                    .map_err(|_| MapperError::Persistence(PersistenceError::Envelope(
                        "payload 不是 UTF-8 JSON".into(),
                    )))?,
            }
        }
        Effect::Deliver {
            id,
            attempt,
            delivery,
            turn,
        } => {
            let submission = state
                .submissions
                .iter()
                .find(|item| &item.id == id)
                .ok_or_else(|| MapperError::UnknownSubmission(id.as_str().to_string()))?;
            EffectDtoV2::Deliver {
                message_id: id.as_str().to_string(),
                attempt_id: attempt.as_str().to_string(),
                delivery: match delivery {
                    composer_core::ids::Delivery::Start => DeliveryDto::Start,
                    composer_core::ids::Delivery::Steer => DeliveryDto::Steer,
                },
                turn_id: turn.as_ref().map(|turn| turn.as_str().to_string()),
                content: domain_to_content_dto(&ComposerContent::from_snapshot(
                    &submission.snapshot,
                )),
            }
        }
        Effect::ScheduleTimeout {
            id,
            attempt,
            deadline_ms,
        } => EffectDtoV2::ScheduleTimeout {
            message_id: id.as_str().to_string(),
            attempt_id: attempt.as_str().to_string(),
            deadline_ms: *deadline_ms,
        },
        Effect::CancelTimeout { id, attempt } => EffectDtoV2::CancelTimeout {
            message_id: id.as_str().to_string(),
            attempt_id: attempt.as_str().to_string(),
        },
        Effect::Lookup { id } => EffectDtoV2::Lookup {
            message_id: id.as_str().to_string(),
        },
        Effect::CancelAllLookups => EffectDtoV2::CancelAllLookups,
    })
}

// ————— ⑤ dto_outcome_to_domain_event —————

/// AckRequestDto 版本闸门（§4.1：明确失败）。
pub fn validate_ack_version(ack: &AckRequestDto) -> Result<(), MapperError> {
    if ack.protocol_version == PROTOCOL_VERSION {
        Ok(())
    } else {
        Err(MapperError::ProtocolVersionMismatch {
            received: ack.protocol_version,
            supported: PROTOCOL_VERSION,
        })
    }
}

/// BridgeRequestDto 版本闸门（§4.1：明确失败）。
pub fn validate_request_version(request: &BridgeRequestDto) -> Result<(), MapperError> {
    if request.protocol_version == PROTOCOL_VERSION {
        Ok(())
    } else {
        Err(MapperError::ProtocolVersionMismatch {
            received: request.protocol_version,
            supported: PROTOCOL_VERSION,
        })
    }
}

/// V2 回执 + 未决 Effect → runtime 事件（Host ack 路径的映射半区）。
///
/// 身份配对与验证（任务 B3）：形状不匹配 → OutcomeMismatch；Delivered/LookupReturned
/// 的 Accepted 回执必须通过业务身份验证（message/scope/turn 与台账一致）——
/// 与 core `validate_result` 同级的防线，在映射层就拒绝错配回执。
pub fn dto_outcome_to_domain_event(
    pending_effect: &Effect,
    outcome: EffectOutcomeDtoV2,
    state: &ScopeState,
) -> Result<Event, MapperError> {
    Ok(match (pending_effect, outcome) {
        (Effect::Persist(_), EffectOutcomeDtoV2::Persisted { ok }) => Event::Persisted { ok },
        (
            Effect::Deliver {
                id,
                attempt,
                delivery,
                ..
            },
            EffectOutcomeDtoV2::Delivered { result },
        ) => Event::DeliverResult {
            id: MessageId::new(id.as_str()),
            attempt: AttemptId::new(attempt.as_str()),
            result: validated_domain_result(id, delivery, result, state)?,
        },
        (
            Effect::ScheduleTimeout { id, attempt, .. },
            EffectOutcomeDtoV2::TimedOut,
        ) => Event::AttemptTimeout {
            id: MessageId::new(id.as_str()),
            attempt: AttemptId::new(attempt.as_str()),
        },
        (Effect::Lookup { id }, EffectOutcomeDtoV2::LookupReturned { result }) => {
            Event::LookupResult {
                id: MessageId::new(id.as_str()),
                result: validated_lookup_result(id, result, state)?,
            }
        }
        _ => return Err(MapperError::OutcomeMismatch),
    })
}

/// Delivered 回执 → core DeliveryResult（Accepted 必须核业务身份；Rejected/Uncertain 直通）。
fn validated_domain_result(
    id: &MessageId,
    delivery: &composer_core::ids::Delivery,
    result: DeliveryResultDto,
    state: &ScopeState,
) -> Result<composer_core::ids::DeliveryResult, MapperError> {
    let _ = delivery; // delivery 形状已由 Effect 决定，回执不重复携带
    map_result(id, result, state)
}

/// LookupReturned 回执 → core DeliveryResult（同一身份验证纪律）。
fn validated_lookup_result(
    id: &MessageId,
    result: DeliveryResultDto,
    state: &ScopeState,
) -> Result<composer_core::ids::DeliveryResult, MapperError> {
    map_result(id, result, state)
}

fn map_result(
    id: &MessageId,
    result: DeliveryResultDto,
    state: &ScopeState,
) -> Result<composer_core::ids::DeliveryResult, MapperError> {
    Ok(match result {
        DeliveryResultDto::Accepted { receipt } => {
            if receipt.message_id != id.as_str() {
                return Err(MapperError::ReceiptIdentityMismatch(format!(
                    "回执 message_id {} 与 Effect {} 不一致",
                    receipt.message_id,
                    id.as_str()
                )));
            }
            if receipt.scope_id != state.scope.as_str() {
                return Err(MapperError::ReceiptIdentityMismatch(format!(
                    "回执 scope {} 与台账 {} 不一致",
                    receipt.scope_id,
                    state.scope.as_str()
                )));
            }
            if receipt.turn_id.trim().is_empty() {
                return Err(MapperError::ReceiptIdentityMismatch(
                    "回执 turn 为空".into(),
                ));
            }
            composer_core::ids::DeliveryResult::Accepted {
                receipt: Receipt {
                    id: id.clone(),
                    scope: state.scope.clone(),
                    turn: TurnId::new(receipt.turn_id.as_str()),
                },
            }
        }
        DeliveryResultDto::Rejected { reason } => {
            composer_core::ids::DeliveryResult::Rejected { reason }
        }
        DeliveryResultDto::Uncertain { reason } => {
            composer_core::ids::DeliveryResult::Uncertain { reason }
        }
    })
}

// ————— ⑥ domain_to_persisted_payload —————

/// Domain 台账 → Persist payload（格式标记 + 不透明字符串）。
///
/// 这是 `EffectDtoV2::Persist` payload 的唯一正本来源：payload 由独立 Persistence
/// Codec 编码（信封自描述格式+版本），Host 只做 CAS 存取、不解构内部形状。
pub fn domain_to_persisted_payload(state: &ScopeState) -> Result<PersistPayload, MapperError> {
    let bytes = encode_scope(state)?;
    let payload = String::from_utf8(bytes).map_err(|_| {
        MapperError::Persistence(PersistenceError::Envelope(
            "payload 不是 UTF-8 JSON".into(),
        ))
    })?;
    Ok(PersistPayload {
        payload_format: persist_payload_format(),
        payload,
    })
}

// ————— UI 事件半区（Edit/Submit 携带完整内容的映射，Phase B 供 Golden 测试钉形状）—————

/// UI Edit/Submit DTO → runtime Event（base_draft 版本检查 + 完整内容转换）。
///
/// 返回值同时给出转换后的内容：Host 据此构造 `Event::Edit`（Snapshot 投影）——
/// Submit 的完整内容在 Core 侧由 runtime 复核 base_draft 后从当前草稿交接。
pub fn dto_event_to_domain_event(
    request: &BridgeRequestDto,
    state: &ScopeState,
) -> Result<Event, MapperError> {
    validate_request_version(request)?;
    match &request.payload {
        ComposerEventDtoV2::Edit {
            base_draft,
            content,
        } => {
            verify_base_draft(base_draft, state)?;
            let domain_content = dto_to_domain_content(content)?;
            Ok(Event::Edit {
                snapshot: domain_content.to_snapshot(),
            })
        }
        ComposerEventDtoV2::Submit { base_draft, content } => {
            verify_base_draft(base_draft, state)?;
            // Submit 必须可转换且内容非空（与 core handoff 的 has_content 纪律一致；
            // 真正的交接在 runtime 内复核 base_draft 后发生）。
            let domain_content = dto_to_domain_content(content)?;
            if !domain_content.has_content() {
                return Err(MapperError::ContentInvalid("提交内容为空".into()));
            }
            Ok(Event::Submit)
        }
        ComposerEventDtoV2::SetBusyMode { mode } => Ok(Event::SetBusyMode(match mode {
            composer_bridge_protocol::v2::common::BusyEnterDtoV2::Queue => BusyEnter::Queue,
            composer_bridge_protocol::v2::common::BusyEnterDtoV2::Steer => BusyEnter::Steer,
        })),
        ComposerEventDtoV2::BeginTurn { turn_id } => Ok(Event::BeginTurn(TurnId::new(turn_id.as_str()))),
        ComposerEventDtoV2::EndTurn { turn_id } => Ok(Event::EndTurn(TurnId::new(turn_id.as_str()))),
        ComposerEventDtoV2::Restore { message_id } => Ok(Event::Restore {
            id: MessageId::new(message_id.as_str()),
        }),
        ComposerEventDtoV2::Retry { message_id } => Ok(Event::Retry {
            id: MessageId::new(message_id.as_str()),
        }),
        ComposerEventDtoV2::Remove { message_id } => Ok(Event::Remove {
            id: MessageId::new(message_id.as_str()),
        }),
        ComposerEventDtoV2::Flush => Ok(Event::Flush),
        ComposerEventDtoV2::Resume => Ok(Event::Resume),
        ComposerEventDtoV2::Close => Ok(Event::Close),
    }
}

/// base_draft 过期检查（§7.1：过期编辑器快照不得进入 Core）。
fn verify_base_draft(
    base_draft: &composer_bridge_protocol::v2::common::DraftVersionDto,
    state: &ScopeState,
) -> Result<(), MapperError> {
    if base_draft.generation_id != state.draft.generation.as_str()
        || base_draft.revision != state.draft.revision
    {
        return Err(MapperError::ContentInvalid(format!(
            "base_draft 过期: 协议带 gen={} rev={}，台账 gen={} rev={}",
            base_draft.generation_id,
            base_draft.revision,
            state.draft.generation.as_str(),
            state.draft.revision
        )));
    }
    Ok(())
}

/// Snapshot 的降级投影（V1 共存期对拍用）：V2 快照 → 旧 Snapshot 形状。
/// 仅用于 V1/V2 并存期的行为等价对拍，不是 V2 主路径。
pub fn snapshot_view_to_legacy_snapshot(view: &DraftViewDto) -> Result<Snapshot, MapperError> {
    let content = dto_to_domain_content(&view.content)?;
    Ok(content.to_snapshot())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::persistence::decode_scope;
    use composer_bridge_protocol::v2::common::DraftVersionDto;
    use composer_bridge_protocol::v2::outcome::ReceiptDto;
    use composer_core::ids::{GenerationId, ScopeId};

    fn state() -> ScopeState {
        ScopeState::new(ScopeId::new("demo/main"), GenerationId::new("gen-0"))
    }

    fn inputs() -> RuntimeInputs {
        RuntimeInputs {
            admitting: true,
            paused: false,
            closed: false,
            busy_mode: BusyEnter::Queue,
            pending_receipt_count: 0,
        }
    }

    fn rich_content() -> ComposerContent {
        let mut content = ComposerContent::from_plain_text("第一段\n第二段");
        content.assets.push(AssetDescriptor {
            id: AssetId::new("asset-001"),
            name: "diagram.png".into(),
            media_type: "image/png".into(),
            size_bytes: 123,
            alt: Some("图".into()),
            send_as_file: false,
            availability: AssetAvailability::Available,
        });
        content.references.push(ReferenceDescriptor {
            id: ReferenceId::new("ref-001"),
            kind: "code-comment".into(),
            label: Some("main.rs:L20".into()),
            value: serde_json::json!({ "path": "src/main.rs" }),
        });
        content
            .document
            .blocks[0] = BlockNode::Paragraph {
            id: DocumentNodeId::new("n0"),
            children: vec![
                InlineNode::Text {
                    id: DocumentNodeId::new("n0:t"),
                    text: "第一段".into(),
                    marks: vec![TextMark::Bold],
                },
                InlineNode::Attachment {
                    id: DocumentNodeId::new("n0:a"),
                    asset_id: AssetId::new("asset-001"),
                },
            ],
        };
        content.document.blocks.push(BlockNode::Paragraph {
            id: DocumentNodeId::new("n1"),
            children: vec![InlineNode::Mention {
                id: DocumentNodeId::new("n1:m"),
                reference_id: ReferenceId::new("ref-001"),
                label: "main.rs:L20".into(),
            }],
        });
        content
    }

    /// ②↔③ 内容 DTO 往返：身份与形状逐一保持。
    #[test]
    fn content_dto_roundtrip_keeps_identity() {
        let content = rich_content();
        let dto = domain_to_content_dto(&content);
        let back = dto_to_domain_content(&dto).unwrap();
        assert_eq!(back, content);
    }

    /// 空节点 ID：明确失败（ID 验证纪律）。
    #[test]
    fn empty_node_id_is_rejected() {
        let mut dto = domain_to_content_dto(&ComposerContent::from_plain_text("x"));
        if let BlockNodeDto::Paragraph { node_id, .. } = &mut dto.document.blocks[0] {
            *node_id = "  ".into();
        }
        let error = dto_to_domain_content(&dto).unwrap_err();
        assert!(matches!(error, MapperError::IdInvalid(_)), "{error}");
    }

    /// 悬空附件：内容校验失败（ContentInvalid）。
    #[test]
    fn dangling_asset_in_dto_is_rejected() {
        let mut dto = domain_to_content_dto(&ComposerContent::from_plain_text("x"));
        dto.document.blocks[0] = BlockNodeDto::Paragraph {
            node_id: "n0".into(),
            children: vec![InlineNodeDto::Attachment {
                node_id: "n0:a".into(),
                asset_id: "ghost".into(),
            }],
        };
        let error = dto_to_domain_content(&dto).unwrap_err();
        assert!(matches!(error, MapperError::ContentInvalid(_)), "{error}");
    }

    /// ① 快照 DTO：版本/门控/待回执计数进视图，且无 ScopeState 直通。
    #[test]
    fn snapshot_dto_has_readonly_view_shape() {
        let mut original = state();
        original.edit(Snapshot::text("草稿"));
        let snapshot = domain_to_snapshot_dto(&original, 7, inputs());
        assert_eq!(snapshot.protocol_version, 2);
        assert_eq!(snapshot.revision, 7);
        assert_eq!(snapshot.runtime.pending_receipt_count, 0);
        assert_eq!(snapshot.scope.draft.generation_id, "gen-0");
        assert_eq!(
            snapshot.scope.draft.content.document.blocks[0],
            BlockNodeDto::Paragraph {
                node_id: "n0".into(),
                children: vec![InlineNodeDto::Text {
                    node_id: "n0:t0".into(),
                    text: "草稿".into(),
                    marks: Vec::new(),
                }],
            }
        );
        // JSON 不允许出现内部字段名（§4.4 禁暴露清单的映射侧验证）。
        let value = serde_json::to_value(&snapshot).unwrap();
        assert!(value["scope"].get("pending_receipts").is_none());
    }

    /// ④ Persist Effect：payload 走独立 codec，格式标记正确，payload 可独立解码。
    #[test]
    fn persist_effect_payload_roundtrips_via_codec() {
        let mut original = state();
        original.edit(Snapshot::text("A"));
        original.revision = 41;
        let effect = Effect::Persist(Box::new(original.clone()));
        let dto = domain_effect_to_dto(&effect, &original).unwrap();
        match &dto {
            EffectDtoV2::Persist {
                expected_revision,
                next_revision,
                payload_format,
                payload,
            } => {
                assert_eq!(*expected_revision, 41);
                assert_eq!(*next_revision, 42);
                assert_eq!(payload_format, "application/vnd.harness.composer-scope+json;version=1");
                // payload 可被独立 codec 解码（Host 不解构，测试代为验证）。
                let back = decode_scope(payload.as_bytes()).unwrap();
                assert_eq!(back.draft.snapshot.text, "A");
            }
            other => panic!("期望 Persist，得到 {other:?}"),
        }
        // ⑥ domain_to_persisted_payload 与 ④ 同源。
        let payload = domain_to_persisted_payload(&original).unwrap();
        assert_eq!(payload.payload_format, persist_payload_format());
        let dto2 = EffectDtoV2::Persist {
            expected_revision: 41,
            next_revision: 42,
            payload_format: payload.payload_format.to_string(),
            payload: payload.payload,
        };
        assert_eq!(dto, dto2);
    }

    /// ④ Deliver Effect：内容取自台账消息；未知消息明确失败。
    #[test]
    fn deliver_effect_carries_submission_content() {
        let mut original = state();
        original.edit(Snapshot {
            text: "消息".into(),
            attachment_ids: vec!["a1".into()],
            reference_ids: Vec::new(),
        });
        original
            .handoff(MessageId::new("m1"), GenerationId::new("gen-1"), composer_core::ids::Delivery::Start, 1)
            .unwrap();
        let effect = Effect::Deliver {
            id: MessageId::new("m1"),
            attempt: AttemptId::new("a1"),
            delivery: composer_core::ids::Delivery::Start,
            turn: None,
        };
        let dto = domain_effect_to_dto(&effect, &original).unwrap();
        match &dto {
            EffectDtoV2::Deliver {
                message_id,
                attempt_id,
                content,
                ..
            } => {
                assert_eq!(message_id, "m1");
                assert_eq!(attempt_id, "a1");
                let back = dto_to_domain_content(content).unwrap();
                assert_eq!(back.plain_text(), "消息");
                assert_eq!(back.assets[0].id.as_str(), "a1");
            }
            other => panic!("期望 Deliver，得到 {other:?}"),
        }
        let unknown = Effect::Deliver {
            id: MessageId::new("ghost"),
            attempt: AttemptId::new("a1"),
            delivery: composer_core::ids::Delivery::Start,
            turn: None,
        };
        assert_eq!(
            domain_effect_to_dto(&unknown, &original).unwrap_err(),
            MapperError::UnknownSubmission("ghost".into())
        );
    }

    /// ⑤ 回执身份验证：正确回执 → 事件；错消息/跨 scope/空 turn → 明确失败。
    #[test]
    fn delivered_outcome_validates_receipt_identity() {
        let mut original = state();
        original.edit(Snapshot::text("A"));
        original
            .handoff(MessageId::new("m1"), GenerationId::new("gen-1"), composer_core::ids::Delivery::Start, 1)
            .unwrap();
        let effect = Effect::Deliver {
            id: MessageId::new("m1"),
            attempt: AttemptId::new("a1"),
            delivery: composer_core::ids::Delivery::Start,
            turn: None,
        };
        let good = EffectOutcomeDtoV2::Delivered {
            result: DeliveryResultDto::Accepted {
                receipt: ReceiptDto {
                    message_id: "m1".into(),
                    scope_id: "demo/main".into(),
                    turn_id: "turn-1".into(),
                },
            },
        };
        let event = dto_outcome_to_domain_event(&effect, good, &original).unwrap();
        match event {
            Event::DeliverResult { id, attempt, result } => {
                assert_eq!(id, MessageId::new("m1"));
                assert_eq!(attempt, AttemptId::new("a1"));
                match result {
                    composer_core::ids::DeliveryResult::Accepted { receipt } => {
                        assert_eq!(receipt.turn.as_str(), "turn-1");
                    }
                    other => panic!("期望 Accepted，得到 {other:?}"),
                }
            }
            other => panic!("期望 DeliverResult，得到 {other:?}"),
        }
        // 错消息身份。
        let wrong_message = EffectOutcomeDtoV2::Delivered {
            result: DeliveryResultDto::Accepted {
                receipt: ReceiptDto {
                    message_id: "m2".into(),
                    scope_id: "demo/main".into(),
                    turn_id: "turn-1".into(),
                },
            },
        };
        assert!(matches!(
            dto_outcome_to_domain_event(&effect, wrong_message, &original),
            Err(MapperError::ReceiptIdentityMismatch(_))
        ));
        // 跨 scope。
        let wrong_scope = EffectOutcomeDtoV2::Delivered {
            result: DeliveryResultDto::Accepted {
                receipt: ReceiptDto {
                    message_id: "m1".into(),
                    scope_id: "other".into(),
                    turn_id: "turn-1".into(),
                },
            },
        };
        assert!(matches!(
            dto_outcome_to_domain_event(&effect, wrong_scope, &original),
            Err(MapperError::ReceiptIdentityMismatch(_))
        ));
        // 空 turn。
        let empty_turn = EffectOutcomeDtoV2::Delivered {
            result: DeliveryResultDto::Accepted {
                receipt: ReceiptDto {
                    message_id: "m1".into(),
                    scope_id: "demo/main".into(),
                    turn_id: "  ".into(),
                },
            },
        };
        assert!(matches!(
            dto_outcome_to_domain_event(&effect, empty_turn, &original),
            Err(MapperError::ReceiptIdentityMismatch(_))
        ));
    }

    /// ⑤ 形状不匹配：OutcomeMismatch（对齐 V1 纪律）。
    #[test]
    fn outcome_shape_mismatch_is_rejected() {
        let original = state();
        let effect = Effect::Persist(Box::new(original.clone()));
        let outcome = EffectOutcomeDtoV2::TimedOut;
        assert_eq!(
            dto_outcome_to_domain_event(&effect, outcome, &original).unwrap_err(),
            MapperError::OutcomeMismatch
        );
        // Cancel 类 Effect 无回执语义：任何 outcome 都不匹配。
        let cancel = Effect::CancelAllLookups;
        let outcome = EffectOutcomeDtoV2::Persisted { ok: true };
        assert_eq!(
            dto_outcome_to_domain_event(&cancel, outcome, &original).unwrap_err(),
            MapperError::OutcomeMismatch
        );
    }

    /// ⑤ Persisted/TimedOut/LookupReturned 映射。
    #[test]
    fn persisted_timeout_lookup_outcomes_map_to_events() {
        let original = state();
        let persist = Effect::Persist(Box::new(original.clone()));
        let event = dto_outcome_to_domain_event(
            &persist,
            EffectOutcomeDtoV2::Persisted { ok: false },
            &original,
        )
        .unwrap();
        assert!(matches!(event, Event::Persisted { ok: false }));

        let schedule = Effect::ScheduleTimeout {
            id: MessageId::new("m1"),
            attempt: AttemptId::new("a1"),
            deadline_ms: 99,
        };
        let event = dto_outcome_to_domain_event(&schedule, EffectOutcomeDtoV2::TimedOut, &original)
            .unwrap();
        assert!(matches!(event, Event::AttemptTimeout { .. }));

        let lookup = Effect::Lookup {
            id: MessageId::new("m1"),
        };
        let event = dto_outcome_to_domain_event(
            &lookup,
            EffectOutcomeDtoV2::LookupReturned {
                result: DeliveryResultDto::Uncertain { reason: "lost".into() },
            },
            &original,
        )
        .unwrap();
        match event {
            Event::LookupResult { id, result } => {
                assert_eq!(id, MessageId::new("m1"));
                assert!(matches!(
                    result,
                    composer_core::ids::DeliveryResult::Uncertain { .. }
                ));
            }
            other => panic!("期望 LookupResult，得到 {other:?}"),
        }
    }

    /// 协议版本闸门：请求/回执版本不匹配明确失败。
    #[test]
    fn protocol_version_gates_fail_explicitly() {
        let request = BridgeRequestDto {
            protocol_version: 1,
            request_id: "r1".into(),
            payload: ComposerEventDtoV2::Flush,
        };
        assert_eq!(
            validate_request_version(&request).unwrap_err(),
            MapperError::ProtocolVersionMismatch { received: 1, supported: 2 }
        );
        let ack = AckRequestDto {
            protocol_version: 3,
            ref_id: 1,
            outcome: EffectOutcomeDtoV2::Persisted { ok: true },
        };
        assert_eq!(
            validate_ack_version(&ack).unwrap_err(),
            MapperError::ProtocolVersionMismatch { received: 3, supported: 2 }
        );
    }

    /// UI Edit 事件：base_draft 过期明确失败；匹配 + 内容非法 → ContentInvalid。
    #[test]
    fn dto_edit_event_checks_base_draft_and_content() {
        let mut original = state();
        original.draft.revision = 3;
        let ok_content = domain_to_content_dto(&ComposerContent::from_plain_text("新文本"));
        let request = BridgeRequestDto {
            protocol_version: 2,
            request_id: "r1".into(),
            payload: ComposerEventDtoV2::Edit {
                base_draft: DraftVersionDto {
                    generation_id: "gen-0".into(),
                    revision: 3,
                },
                content: ok_content,
            },
        };
        let event = dto_event_to_domain_event(&request, &original).unwrap();
        match event {
            Event::Edit { snapshot } => assert_eq!(snapshot.text, "新文本"),
            other => panic!("期望 Edit，得到 {other:?}"),
        }
        // 过期 base_draft。
        let stale = BridgeRequestDto {
            protocol_version: 2,
            request_id: "r2".into(),
            payload: ComposerEventDtoV2::Edit {
                base_draft: DraftVersionDto {
                    generation_id: "gen-0".into(),
                    revision: 2,
                },
                content: domain_to_content_dto(&ComposerContent::from_plain_text("过期")),
            },
        };
        assert!(matches!(
            dto_event_to_domain_event(&stale, &original),
            Err(MapperError::ContentInvalid(_))
        ));
    }

    /// UI Submit 事件：完整内容必填且非空（不依赖此前 document-changed）。
    #[test]
    fn dto_submit_event_requires_full_nonempty_content() {
        let original = state();
        let request = BridgeRequestDto {
            protocol_version: 2,
            request_id: "r1".into(),
            payload: ComposerEventDtoV2::Submit {
                base_draft: DraftVersionDto {
                    generation_id: "gen-0".into(),
                    revision: 0,
                },
                content: domain_to_content_dto(&ComposerContent::from_plain_text("完整内容")),
            },
        };
        assert!(matches!(
            dto_event_to_domain_event(&request, &original),
            Ok(Event::Submit)
        ));
        let empty = BridgeRequestDto {
            protocol_version: 2,
            request_id: "r2".into(),
            payload: ComposerEventDtoV2::Submit {
                base_draft: DraftVersionDto {
                    generation_id: "gen-0".into(),
                    revision: 0,
                },
                content: domain_to_content_dto(&ComposerContent::from_plain_text("")),
            },
        };
        assert!(matches!(
            dto_event_to_domain_event(&empty, &original),
            Err(MapperError::ContentInvalid(_))
        ));
    }
}
