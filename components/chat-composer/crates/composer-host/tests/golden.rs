//! Bridge V2 协议 Golden Fixtures（四层规格 §4.9/§10.3，Phase B）。
//!
//! Rust serde 的**实际输出**逐字节钉进 `components/chat-composer/golden/*.json`，
//! TS 侧（app-react/verify/golden-v2.test.ts）用同一批文件做运行时解析+规范化
//! 回写比对——两个语言的协议形状由同一份字节约束，不靠人工对照。
//!
//! 再生成：`GOLDEN_UPDATE=1 cargo test -p composer-host --test golden`
//! （改动 DTO 形状时必须同步重生成并复核 TS 侧）。

use composer_bridge_protocol::v2::common::{BusyEnterDtoV2, DraftVersionDto, SubmissionStatusDtoV2};
use composer_bridge_protocol::v2::content::{
    AssetAvailabilityDto, AssetDto, BlockNodeDto, ComposerContentDto, ComposerDocumentDto,
    InlineNodeDto, ReferenceDto, TextMarkDto,
};
use composer_bridge_protocol::v2::effect::{EffectDtoV2, PERSIST_PAYLOAD_FORMAT_V1};
use composer_bridge_protocol::v2::event::ComposerEventDtoV2;
use composer_bridge_protocol::v2::outcome::{
    DeliveryDto, DeliveryResultDto, EffectOutcomeDtoV2, ReceiptDto,
};
use composer_bridge_protocol::v2::snapshot::{
    DraftViewDto, RuntimeViewDto, ScopeSnapshotDto, SnapshotDtoV2, SubmissionViewDto,
};
use composer_bridge_protocol::v2::{AckRequestDto, BridgeRequestDto};
use composer_core::content::ComposerContent;
use composer_core::ids::{
    AttemptId, Delivery, GenerationId, MessageId, Receipt, ScopeId, TurnId,
};
use composer_core::state::{PendingReceipt, Snapshot, ScopeState};
use composer_host::mapper::{
    domain_effect_to_dto, domain_to_persisted_payload, domain_to_snapshot_dto, RuntimeInputs,
};
use composer_host::persistence::{encode_scope, persist_payload_format};
use composer_runtime::{BusyEnter, Effect};
use std::path::PathBuf;

/// 富文本样本：多段 + 加粗 + 附件（正文内）+ Mention 引用（结构化 value）。
fn rich_content() -> ComposerContent {
    let mut content = ComposerContent {
        document: composer_core::content::ComposerDocument {
            version: 1,
            blocks: vec![
                composer_core::content::BlockNode::Paragraph {
                    id: composer_core::ids::DocumentNodeId::new("n0"),
                    children: vec![
                        composer_core::content::InlineNode::Text {
                            id: composer_core::ids::DocumentNodeId::new("n0:t0"),
                            text: "看这张图".into(),
                            marks: vec![composer_core::content::TextMark::Bold],
                        },
                        composer_core::content::InlineNode::Attachment {
                            id: composer_core::ids::DocumentNodeId::new("n0:a0"),
                            asset_id: composer_core::ids::AssetId::new("asset-001"),
                        },
                    ],
                },
                composer_core::content::BlockNode::Paragraph {
                    id: composer_core::ids::DocumentNodeId::new("n1"),
                    children: vec![
                        composer_core::content::InlineNode::Text {
                            id: composer_core::ids::DocumentNodeId::new("n1:t0"),
                            text: "参照 ".into(),
                            marks: Vec::new(),
                        },
                        composer_core::content::InlineNode::Mention {
                            id: composer_core::ids::DocumentNodeId::new("n1:m0"),
                            reference_id: composer_core::ids::ReferenceId::new("ref-001"),
                            label: "main.rs:L20".into(),
                        },
                    ],
                },
                composer_core::content::BlockNode::Quote {
                    id: composer_core::ids::DocumentNodeId::new("n2"),
                    children: vec![composer_core::content::BlockNode::Paragraph {
                        id: composer_core::ids::DocumentNodeId::new("n2:p0"),
                        children: vec![composer_core::content::InlineNode::Text {
                            id: composer_core::ids::DocumentNodeId::new("n2:p0:t0"),
                            text: "引用块".into(),
                            marks: vec![composer_core::content::TextMark::Italic],
                        }],
                    }],
                },
            ],
        },
        assets: vec![composer_core::content::AssetDescriptor {
            id: composer_core::ids::AssetId::new("asset-001"),
            name: "diagram.png".into(),
            media_type: "image/png".into(),
            size_bytes: 2048,
            alt: Some("架构图".into()),
            send_as_file: false,
            availability: composer_core::content::AssetAvailability::Available,
        }],
        references: vec![composer_core::content::ReferenceDescriptor {
            id: composer_core::ids::ReferenceId::new("ref-001"),
            kind: "code-comment".into(),
            label: Some("main.rs:L20".into()),
            value: serde_json::json!({ "path": "src/main.rs", "line": 20 }),
        }],
    };
    content.validate().expect("golden 样本必须合法");
    content
}

fn content_dto() -> ComposerContentDto {
    ComposerContentDto {
        document: ComposerDocumentDto {
            version: 1,
            blocks: vec![
                BlockNodeDto::Paragraph {
                    node_id: "n0".into(),
                    children: vec![
                        InlineNodeDto::Text {
                            node_id: "n0:t0".into(),
                            text: "看这张图".into(),
                            marks: vec![TextMarkDto::Bold],
                        },
                        InlineNodeDto::Attachment {
                            node_id: "n0:a0".into(),
                            asset_id: "asset-001".into(),
                        },
                    ],
                },
                BlockNodeDto::Paragraph {
                    node_id: "n1".into(),
                    children: vec![
                        InlineNodeDto::Text {
                            node_id: "n1:t0".into(),
                            text: "参照 ".into(),
                            marks: Vec::new(),
                        },
                        InlineNodeDto::Mention {
                            node_id: "n1:m0".into(),
                            reference_id: "ref-001".into(),
                            label: "main.rs:L20".into(),
                        },
                    ],
                },
                BlockNodeDto::Quote {
                    node_id: "n2".into(),
                    children: vec![BlockNodeDto::Paragraph {
                        node_id: "n2:p0".into(),
                        children: vec![InlineNodeDto::Text {
                            node_id: "n2:p0:t0".into(),
                            text: "引用块".into(),
                            marks: vec![TextMarkDto::Italic],
                        }],
                    }],
                },
            ],
        },
        assets: vec![AssetDto {
            id: "asset-001".into(),
            name: "diagram.png".into(),
            media_type: "image/png".into(),
            size_bytes: 2048,
            alt: Some("架构图".into()),
            send_as_file: false,
            availability: AssetAvailabilityDto::Available,
        }],
        references: vec![ReferenceDto {
            id: "ref-001".into(),
            kind: "code-comment".into(),
            label: Some("main.rs:L20".into()),
            value: serde_json::json!({ "path": "src/main.rs", "line": 20 }),
        }],
    }
}

/// 台账样本：一条 Accepted 消息（含回执）+ 一条 Queued；活跃/历史轮次；待回执。
fn ledger_state() -> ScopeState {
    let mut state = ScopeState::new(ScopeId::new("demo/main"), GenerationId::new("gen-0"));
    state.edit(Snapshot {
        text: "新草稿".into(),
        attachment_ids: vec!["asset-002".into()],
        reference_ids: vec!["ref-001".into()],
    });
    state.draft.revision = 3;
    // m1：已提交（从含附件的快照交接）。
    state.edit(Snapshot {
        text: "带图消息".into(),
        attachment_ids: vec!["asset-001".into()],
        reference_ids: Vec::new(),
    });
    state
        .handoff(MessageId::new("m1"), GenerationId::new("gen-1"), Delivery::Start, 1000)
        .expect("样本 handoff");
    state.begin_next(AttemptId::new("a1")).expect("样本 begin_next");
    state
        .settle(
            &MessageId::new("m1"),
            Some(&AttemptId::new("a1")),
            composer_core::ids::DeliveryResult::Accepted {
                receipt: Receipt {
                    id: MessageId::new("m1"),
                    scope: ScopeId::new("demo/main"),
                    turn: TurnId::new("turn-1"),
                },
            },
        )
        .expect("样本 settle");
    // turn-1 收尾后开 turn-2，再入队 m2（steer 挂到活跃轮次）。
    state.end_turn(&TurnId::new("turn-1"));
    assert!(state.begin_turn(TurnId::new("turn-2")));
    state.edit(Snapshot::text("排队消息"));
    state
        .handoff(MessageId::new("m2"), GenerationId::new("gen-2"), Delivery::Steer, 2000)
        .expect("样本 handoff 2");
    // 一条未落账的宿主回执（PendingReceipt 完整数据）。
    state.pending_receipts.push(PendingReceipt {
        id: MessageId::new("m2"),
        attempt: Some(AttemptId::new("a2")),
        result: composer_core::ids::DeliveryResult::Uncertain {
            reason: "传输层无响应".into(),
        },
    });
    state
}

fn inputs() -> RuntimeInputs {
    RuntimeInputs {
        admitting: true,
        paused: false,
        closed: false,
        busy_mode: BusyEnter::Queue,
        pending_receipt_count: 1,
    }
}

fn golden_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../golden")
}

/// 每个场景：名字 + 期望 JSON（pretty，serde 实际输出）。
fn scenarios() -> Vec<(&'static str, serde_json::Value)> {
    let state = ledger_state();
    let mut cases: Vec<(&'static str, serde_json::Value)> = Vec::new();

    // —— UI 事件（完整内容；覆盖 Edit/Submit/附件/引用/多段富文本）——
    cases.push((
        "edit-event",
        serde_json::to_value(&BridgeRequestDto {
            protocol_version: 2,
            request_id: "req-edit-1".into(),
            payload: ComposerEventDtoV2::Edit {
                base_draft: DraftVersionDto { generation_id: "gen-2".into(), revision: 3 },
                content: content_dto(),
            },
        })
        .unwrap(),
    ));
    cases.push((
        "submit-event",
        serde_json::to_value(&BridgeRequestDto {
            protocol_version: 2,
            request_id: "req-submit-1".into(),
            payload: ComposerEventDtoV2::Submit {
                base_draft: DraftVersionDto { generation_id: "gen-2".into(), revision: 3 },
                content: content_dto(),
            },
        })
        .unwrap(),
    ));

    // —— 快照（只读 UI 视图）——
    cases.push((
        "snapshot",
        serde_json::to_value(&domain_to_snapshot_dto(&state, 42, inputs())).unwrap(),
    ));

    // —— Effect（Persist payload 来自独立 codec 的真实编码）——
    let persist_effect = Effect::Persist(Box::new(state.clone()));
    cases.push((
        "persist-effect",
        serde_json::to_value(&domain_effect_to_dto(&persist_effect, &state).unwrap()).unwrap(),
    ));
    let deliver_effect = Effect::Deliver {
        id: MessageId::new("m1"),
        attempt: AttemptId::new("a1"),
        delivery: Delivery::Start,
        turn: Some(TurnId::new("turn-1")),
    };
    cases.push((
        "deliver-effect",
        serde_json::to_value(&domain_effect_to_dto(&deliver_effect, &state).unwrap()).unwrap(),
    ));
    cases.push((
        "schedule-timeout-effect",
        serde_json::to_value(&domain_effect_to_dto(
            &Effect::ScheduleTimeout {
                id: MessageId::new("m2"),
                attempt: AttemptId::new("a2"),
                deadline_ms: 5000,
            },
            &state,
        ).unwrap())
        .unwrap(),
    ));
    cases.push((
        "lookup-effect",
        serde_json::to_value(&domain_effect_to_dto(
            &Effect::Lookup { id: MessageId::new("m2") },
            &state,
        ).unwrap())
        .unwrap(),
    ));
    cases.push((
        "cancel-timeout-effect",
        serde_json::to_value(&domain_effect_to_dto(
            &Effect::CancelTimeout {
                id: MessageId::new("m2"),
                attempt: AttemptId::new("a2"),
            },
            &state,
        ).unwrap())
        .unwrap(),
    ));
    cases.push((
        "cancel-all-lookups-effect",
        serde_json::to_value(&domain_effect_to_dto(&Effect::CancelAllLookups, &state).unwrap()).unwrap(),
    ));

    // —— Persisted payload（L2 信封独立钉形状）——
    cases.push((
        "persisted-scope",
        serde_json::to_value(
            &composer_session_format::PersistedEnvelopeV1::decode(
                &encode_scope(&state).unwrap(),
            )
            .unwrap(),
        )
        .unwrap(),
    ));

    // —— ACK（四种 outcome + Lookup）——
    cases.push((
        "ack-persisted",
        serde_json::to_value(&AckRequestDto {
            protocol_version: 2,
            ref_id: 1,
            outcome: EffectOutcomeDtoV2::Persisted { ok: true },
        })
        .unwrap(),
    ));
    cases.push((
        "ack-delivered-accepted",
        serde_json::to_value(&AckRequestDto {
            protocol_version: 2,
            ref_id: 2,
            outcome: EffectOutcomeDtoV2::Delivered {
                result: DeliveryResultDto::Accepted {
                    receipt: ReceiptDto {
                        message_id: "m1".into(),
                        scope_id: "demo/main".into(),
                        turn_id: "turn-1".into(),
                    },
                },
            },
        })
        .unwrap(),
    ));
    cases.push((
        "ack-delivered-rejected",
        serde_json::to_value(&AckRequestDto {
            protocol_version: 2,
            ref_id: 3,
            outcome: EffectOutcomeDtoV2::Delivered {
                result: DeliveryResultDto::Rejected {
                    reason: "内容违反策略".into(),
                },
            },
        })
        .unwrap(),
    ));
    cases.push((
        "ack-delivered-uncertain",
        serde_json::to_value(&AckRequestDto {
            protocol_version: 2,
            ref_id: 4,
            outcome: EffectOutcomeDtoV2::Delivered {
                result: DeliveryResultDto::Uncertain {
                    reason: "传输层无响应".into(),
                },
            },
        })
        .unwrap(),
    ));
    cases.push((
        "ack-timeout",
        serde_json::to_value(&AckRequestDto {
            protocol_version: 2,
            ref_id: 5,
            outcome: EffectOutcomeDtoV2::TimedOut,
        })
        .unwrap(),
    ));
    cases.push((
        "ack-lookup-returned",
        serde_json::to_value(&AckRequestDto {
            protocol_version: 2,
            ref_id: 6,
            outcome: EffectOutcomeDtoV2::LookupReturned {
                result: DeliveryResultDto::Uncertain {
                    reason: "查询通道不可用".into(),
                },
            },
        })
        .unwrap(),
    ));

    // —— domain_to_persisted_payload（格式标记与 payload 同源钉死）——
    let payload = domain_to_persisted_payload(&state).unwrap();
    cases.push((
        "persist-payload-meta",
        serde_json::json!({
            "payload_format": payload.payload_format,
            "payload_format_matches_effect_constant":
                payload.payload_format == PERSIST_PAYLOAD_FORMAT_V1,
            "payload_format_matches_persistence": payload.payload_format == persist_payload_format(),
        }),
    ));

    cases
}

#[test]
fn golden_fixtures_match_serde_output() {
    let dir = golden_dir();
    std::fs::create_dir_all(&dir).expect("golden dir");
    let update = std::env::var("GOLDEN_UPDATE").as_deref() == Ok("1");
    for (name, value) in scenarios() {
        let actual =
            serde_json::to_string_pretty(&value).expect("fixture 序列化");
        let path = dir.join(format!("{name}.json"));
        if update {
            std::fs::write(&path, actual).expect("写入 golden");
            continue;
        }
        let expected = std::fs::read_to_string(&path).unwrap_or_else(|error| {
            panic!("golden 缺失 {name}.json（用 GOLDEN_UPDATE=1 生成）：{error}")
        });
        assert!(
            actual == expected,
            "golden 不匹配: {name}.json\n--- 期望（入库） ---\n{expected}\n--- 实际（serde） ---\n{actual}"
        );
    }
}

/// 台账样本的业务不变量自检（golden 依赖的样本本身必须合法）。
#[test]
fn ledger_sample_is_valid() {
    let state = ledger_state();
    assert_eq!(state.submissions.len(), 2);
    assert_eq!(state.submissions[0].status, composer_core::ids::Status::Accepted);
    assert_eq!(state.submissions[1].status, composer_core::ids::Status::Queued);
    assert_eq!(state.active_turn, Some(TurnId::new("turn-2")));
    assert!(state.finished_turns.contains(&TurnId::new("turn-1")));
    assert_eq!(state.pending_receipts.len(), 1);
    // Persist payload 可被独立 codec 解码回同一台账（身份不变）。
    let bytes = encode_scope(&state).unwrap();
    let back = composer_host::persistence::decode_scope(&bytes).unwrap();
    assert_eq!(back.submissions.len(), state.submissions.len());
    assert_eq!(back.draft.snapshot, state.draft.snapshot);
}
