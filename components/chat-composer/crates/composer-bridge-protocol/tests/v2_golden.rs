//! V2 Golden JSON 测试（规格 §10.3）：V2 实际 JSON 与**独立 fixture** 对比。
//!
//! 关键纪律："同一套类型自我序列化再反序列化**不算**跨端协议证明"——
//! fixture 是**手写的**期望 JSON（tests/fixtures/v2_golden.json），改 DTO 形状必须
//! 同步改 fixture，且测试会先红。

use composer_bridge_protocol::v2::common::{BusyEnterDtoV2, DraftVersionDto};
use composer_bridge_protocol::v2::content::{
    AssetAvailabilityDto, AssetDto, BlockNodeDto, ComposerContentDto, ComposerDocumentDto,
    InlineNodeDto, ReferenceDto, TextMarkDto,
};
use composer_bridge_protocol::v2::effect::EffectDtoV2;
use composer_bridge_protocol::v2::event::ComposerEventDtoV2;
use composer_bridge_protocol::v2::outcome::{
    DeliveryDto, DeliveryResultDto, EffectOutcomeDtoV2, ReceiptDto,
};
use composer_bridge_protocol::v2::snapshot::{
    DraftViewDto, RuntimeViewDto, ScopeSnapshotDto, SnapshotDtoV2, SubmissionViewDto,
};
use serde_json::{json, Value};

fn golden() -> Value {
    let raw = include_str!("fixtures/v2_golden.json");
    serde_json::from_str(raw).expect("golden fixture parses")
}

fn sample_content() -> ComposerContentDto {
    ComposerContentDto {
        document: ComposerDocumentDto {
            version: 1,
            blocks: vec![BlockNodeDto::Paragraph {
                node_id: "n0".into(),
                children: vec![InlineNodeDto::Text {
                    node_id: "n0:t0".into(),
                    text: "你好 Bridge".into(),
                    marks: vec![TextMarkDto::Bold],
                }],
            }],
        },
        assets: vec![AssetDto {
            id: "asset-001".into(),
            name: "diagram.png".into(),
            media_type: "image/png".into(),
            size_bytes: 12345,
            alt: None,
            send_as_file: false,
            availability: AssetAvailabilityDto::Available,
        }],
        references: vec![ReferenceDto {
            id: "ref-001".into(),
            kind: "code-comment".into(),
            label: Some("main.rs:L20".into()),
            value: json!({ "path": "src/main.rs", "line": 20 }),
        }],
    }
}

#[test]
fn snapshot_dto_matches_golden_json() {
    let expected = golden()["snapshot_dto_v2"].clone();
    let actual = serde_json::to_value(SnapshotDtoV2 {
        protocol_version: 2,
        revision: 7,
        runtime: RuntimeViewDto {
            admitting: true,
            paused: false,
            closed: false,
            busy_mode: BusyEnterDtoV2::Queue,
            pending_receipt_count: 0,
        },
        scope: ScopeSnapshotDto {
            scope_id: "demo/main".into(),
            draft: DraftViewDto {
                generation_id: "gen-1".into(),
                revision: 2,
                content: sample_content(),
            },
            submissions: vec![SubmissionViewDto {
                message_id: "m1".into(),
                content: ComposerContentDto {
                    document: ComposerDocumentDto {
                        version: 1,
                        blocks: vec![BlockNodeDto::Paragraph {
                            node_id: "n0".into(),
                            children: vec![InlineNodeDto::Text {
                                node_id: "n0:t0".into(),
                                text: "你好 Bridge".into(),
                                marks: vec![],
                            }],
                        }],
                    },
                    assets: vec![],
                    references: vec![],
                },
                status: composer_bridge_protocol::v2::common::SubmissionStatusDtoV2::Accepted,
                delivery: DeliveryDto::Start,
                attempt_id: Some("a1".into()),
                attempts: 1,
                created_at_ms: 100,
                reason: None,
                receipt: Some(ReceiptDto {
                    message_id: "m1".into(),
                    scope_id: "demo/main".into(),
                    turn_id: "turn-1".into(),
                }),
            }],
            active_turn_id: Some("turn-1".into()),
            finished_turn_ids: vec![],
        },
    })
    .expect("snapshot serializes");
    assert_eq!(actual, expected, "V2 snapshot JSON 与独立 fixture 不一致");
}

#[test]
fn event_dto_edit_matches_golden_json() {
    let expected = golden()["event_dto_v2_edit"].clone();
    let actual = serde_json::to_value(ComposerEventDtoV2::Edit {
        base_draft: DraftVersionDto {
            generation_id: "gen-1".into(),
            revision: 2,
        },
        content: ComposerContentDto {
            document: ComposerDocumentDto {
                version: 1,
                blocks: vec![],
            },
            assets: vec![],
            references: vec![],
        },
    })
    .expect("event serializes");
    assert_eq!(actual, expected, "V2 Edit 事件 JSON 与独立 fixture 不一致");
}

#[test]
fn event_dto_submit_matches_golden_json() {
    let expected = golden()["event_dto_v2_submit"].clone();
    let actual = serde_json::to_value(ComposerEventDtoV2::Submit {
        base_draft: DraftVersionDto {
            generation_id: "gen-1".into(),
            revision: 2,
        },
        content: ComposerContentDto {
            document: ComposerDocumentDto {
                version: 1,
                blocks: vec![],
            },
            assets: vec![],
            references: vec![],
        },
    })
    .expect("event serializes");
    assert_eq!(actual, expected, "V2 Submit 事件 JSON 与独立 fixture 不一致");
}

#[test]
fn effect_dto_persist_matches_golden_json() {
    let expected = golden()["effect_dto_v2_persist"].clone();
    let actual = serde_json::to_value(EffectDtoV2::Persist {
        expected_revision: 41,
        next_revision: 42,
        payload_format: "application/vnd.harness.composer-scope+json;version=1".into(),
        payload: "{\"format\":\"composer-scope\",\"format_version\":1}".into(),
    })
    .expect("effect serializes");
    assert_eq!(actual, expected, "V2 Persist Effect JSON 与独立 fixture 不一致");
}

#[test]
fn effect_dto_deliver_matches_golden_json() {
    let expected = golden()["effect_dto_v2_deliver"].clone();
    let actual = serde_json::to_value(EffectDtoV2::Deliver {
        message_id: "m1".into(),
        attempt_id: "a1".into(),
        delivery: DeliveryDto::Start,
        turn_id: None,
        content: ComposerContentDto {
            document: ComposerDocumentDto {
                version: 1,
                blocks: vec![],
            },
            assets: vec![],
            references: vec![],
        },
    })
    .expect("effect serializes");
    assert_eq!(actual, expected, "V2 Deliver Effect JSON 与独立 fixture 不一致");
}

#[test]
fn outcome_dto_matches_golden_json() {
    let expected = golden()["outcome_dto_v2_delivered"].clone();
    let actual = serde_json::to_value(EffectOutcomeDtoV2::Delivered {
        result: DeliveryResultDto::Accepted {
            receipt: ReceiptDto {
                message_id: "m1".into(),
                scope_id: "demo/main".into(),
                turn_id: "turn-1".into(),
            },
        },
    })
    .expect("outcome serializes");
    assert_eq!(actual, expected, "V2 Delivered 回执 JSON 与独立 fixture 不一致");

    let expected_persisted = golden()["outcome_dto_v2_persisted"].clone();
    let actual_persisted =
        serde_json::to_value(EffectOutcomeDtoV2::Persisted { ok: true }).expect("outcome serializes");
    assert_eq!(
        actual_persisted, expected_persisted,
        "V2 Persisted 回执 JSON 与独立 fixture 不一致"
    );
}
