//! Wasm 桥 V2 内核（四层规格 §9「所有 Host 使用统一 V2 协议」，Phase D）。
//!
//! 与 V1（lib.rs `BridgeCore`）的关系：
//! - 同一套 Runtime/时钟/身份注入与 ref 配对纪律（幂等 ack/UnknownRef/OutcomeMismatch）；
//! - 事件/回执面换成 V2 DTO：`BridgeRequestDto`/`AckRequestDto`/`SnapshotDtoV2`/
//!   `EffectDtoV2`——**无 ScopeState 直通**（规格 §12.1/§12.2）；
//! - 映射全部走 composer-host 的集中 Mapper（§4.9：不在 Host 各自手写）；
//! - 持久化 payload 走独立 Persistence Codec（信封自描述，宿主不解构）；
//! - 恢复走 `decode_scope_auto`（新格式直读 + legacy 显式迁移）。
//!
//! 结构不挂 `#[wasm_bindgen]`（native 可测）；`lib.rs` 的 `WasmBridgeV2` 门面委托。

use composer_bridge_protocol::v2::{
    AckRequestDto, BridgeRequestDto, EffectDtoV2, PROTOCOL_VERSION,
};
use composer_core::state::ScopeState;
use composer_host::mapper::{
    domain_effect_to_dto, domain_to_snapshot_dto, dto_event_to_domain_event,
    dto_outcome_to_domain_event, RuntimeInputs,
};
use composer_runtime::{Clock, Effect, Event, IdGen, Runtime};
use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

struct FnClock(Mutex<Box<dyn Fn() -> u64 + Send>>);
impl Clock for FnClock {
    fn now_ms(&self) -> u64 {
        (self.0.lock().unwrap())()
    }
}

struct FnIds(Mutex<Box<dyn FnMut() -> String + Send>>);
impl IdGen for FnIds {
    fn next_id(&mut self) -> String {
        (self.0.lock().unwrap())()
    }
}

/// 带 ref 的 V2 Effect（宿主执行后必须 ack；Cancel* fire-and-forget）。
#[derive(Clone, Debug, Serialize)]
pub struct EffectRefV2 {
    pub ref_id: u64,
    pub effect: EffectDtoV2,
}

/// V2 dispatch/ack 结果（只读快照 + 效果序列；顺序即契约：Persist 先于同批 Deliver）。
#[derive(Clone, Debug, Serialize)]
pub struct DispatchResultV2 {
    pub snapshot: composer_bridge_protocol::v2::snapshot::SnapshotDtoV2,
    pub effects: Vec<EffectRefV2>,
}

/// V2 桥内核。
pub struct BridgeV2Core {
    runtime: Runtime,
    clock: Arc<FnClock>,
    ids: Arc<Mutex<FnIds>>,
    revision: u64,
    next_ref: u64,
    persist_revision: u64,
    pending: BTreeMap<u64, Effect>,
}

impl BridgeV2Core {
    pub fn new(
        config: composer_runtime::RuntimeConfig,
        state: ScopeState,
        clock: Box<dyn Fn() -> u64 + Send>,
        ids: Box<dyn FnMut() -> String + Send>,
    ) -> Self {
        BridgeV2Core {
            runtime: Runtime::restore_from_persisted(config, state),
            clock: Arc::new(FnClock(Mutex::new(clock))),
            ids: Arc::new(Mutex::new(FnIds(Mutex::new(ids)))),
            revision: 0,
            next_ref: 0,
            persist_revision: 0,
            pending: BTreeMap::new(),
        }
    }

    pub fn persist_revision(&self) -> u64 {
        self.persist_revision
    }

    /// 只读快照（不推进 revision——dispatch/ack 每次发射 +1）。
    pub fn snapshot_view(&self) -> composer_bridge_protocol::v2::snapshot::SnapshotDtoV2 {
        self.emit_snapshot()
    }

    pub fn pending_effect_count(&self) -> usize {
        self.pending.len()
    }

    fn runtime_inputs(&self) -> RuntimeInputs {
        RuntimeInputs {
            admitting: self.runtime.is_admitting(),
            paused: self.runtime.is_paused(),
            closed: self.runtime.is_closed(),
            busy_mode: self.runtime.busy_mode(),
            pending_receipt_count: self.runtime.pending_receipt_count(),
        }
    }

    fn emit_snapshot(&self) -> composer_bridge_protocol::v2::snapshot::SnapshotDtoV2 {
        domain_to_snapshot_dto(self.runtime.state(), self.revision, self.runtime_inputs())
    }

    fn run(&mut self, event: Event) -> DispatchResultV2 {
        let clock = self.clock.clone();
        let ids = self.ids.clone();
        let mut ids_guard = ids.lock().unwrap();
        let effects = self.runtime.step(event, &*clock, &mut *ids_guard);
        drop(ids_guard);
        self.revision += 1;
        let state = self.runtime.state().clone();
        let refs = effects
            .into_iter()
            .map(|effect| self.assign_ref(effect, &state))
            .collect();
        DispatchResultV2 {
            snapshot: self.emit_snapshot(),
            effects: refs,
        }
    }

    fn assign_ref(&mut self, effect: Effect, state: &ScopeState) -> EffectRefV2 {
        let needs_ref = matches!(
            effect,
            Effect::Persist(_)
                | Effect::Deliver { .. }
                | Effect::ScheduleTimeout { .. }
                | Effect::Lookup { .. }
        );
        let dto = domain_effect_to_dto(&effect, state)
            .expect("V1 效果集内的 Effect 必可映射（非法身份在运行链外拦截）");
        if needs_ref {
            self.next_ref += 1;
            let ref_id = self.next_ref;
            self.pending.insert(ref_id, effect.clone());
            EffectRefV2 { ref_id, effect: dto }
        } else {
            EffectRefV2 { ref_id: 0, effect: dto }
        }
    }

    /// V2 请求入口：版本闸门 → base_draft/内容校验 → runtime 事件 → 排空一次。
    pub fn dispatch_v2(&mut self, request: BridgeRequestDto) -> Result<DispatchResultV2, String> {
        let state = self.runtime.state().clone();
        let event =
            dto_event_to_domain_event(&request, &state).map_err(|error| error.to_string())?;
        Ok(self.run(event))
    }

    /// V2 回执入口：幂等（UnknownRef/OutcomeMismatch/身份不符显式报错）。
    /// 引用消费纪律与 V1 一致：映射校验**成功后才消费**；persist_revision 仅在
    /// Persisted{ok:true} 后递增（FM23：ok=false 用同一 expected 重试）。
    pub fn ack_v2(&mut self, ack: AckRequestDto) -> Result<DispatchResultV2, String> {
        let effect = self
            .pending
            .get(&ack.ref_id)
            .cloned()
            .ok_or_else(|| "UnknownRef".to_string())?;
        let state = self.runtime.state().clone();
        let persist_success = matches!(
            (&effect, &ack.outcome),
            (Effect::Persist(_), composer_bridge_protocol::v2::outcome::EffectOutcomeDtoV2::Persisted { ok: true })
        );
        let internal = dto_outcome_to_domain_event(&effect, ack.outcome, &state)
            .map_err(|error| {
                if matches!(error, composer_host::mapper::MapperError::OutcomeMismatch) {
                    "OutcomeMismatch".to_string()
                } else {
                    error.to_string()
                }
            })?;
        self.pending.remove(&ack.ref_id);
        if persist_success {
            self.persist_revision += 1;
        }
        Ok(self.run(internal))
    }
}

// ————— 测试（native；覆盖 V2 面的关键契约）—————

#[cfg(test)]
mod tests {
    use super::*;
    use composer_bridge_protocol::v2::common::DraftVersionDto;
    use composer_bridge_protocol::v2::content::{
        AssetDto, BlockNodeDto, ComposerContentDto, ComposerDocumentDto, InlineNodeDto,
    };
    use composer_bridge_protocol::v2::event::ComposerEventDtoV2;
    use composer_bridge_protocol::v2::outcome::EffectOutcomeDtoV2;
    use composer_bridge_protocol::v2::snapshot::SnapshotDtoV2;
    use composer_core::ids::{GenerationId, ScopeId};

    fn config() -> composer_runtime::RuntimeConfig {
        composer_runtime::RuntimeConfig {
            scope: ScopeId::new("demo/main"),
            send_timeout_ms: 1500,
        }
    }

    fn fresh() -> BridgeV2Core {
        BridgeV2Core::new(
            config(),
            ScopeState::new(ScopeId::new("demo/main"), GenerationId::new("gen-0")),
            Box::new(|| 100),
            Box::new(|| "id-0".into()),
        )
    }

    fn edit_request(text: &str, generation: &str, revision: u64) -> BridgeRequestDto {
        BridgeRequestDto {
            protocol_version: PROTOCOL_VERSION,
            request_id: "r1".into(),
            payload: ComposerEventDtoV2::Edit {
                base_draft: DraftVersionDto { generation_id: generation.into(), revision },
                content: ComposerContentDto {
                    document: ComposerDocumentDto {
                        version: 1,
                        blocks: vec![BlockNodeDto::Paragraph {
                            node_id: "n0".into(),
                            children: vec![InlineNodeDto::Text {
                                node_id: "n0:t0".into(),
                                text: text.into(),
                                marks: Vec::new(),
                            }],
                        }],
                    },
                    assets: Vec::new(),
                    references: Vec::new(),
                },
            },
        }
    }

    /// Edit → Persist 效果：payload 是自描述信封（宿主不解构），快照无 ScopeState 直通。
    #[test]
    fn edit_dispatch_emits_opaque_persist() {
        let mut bridge = fresh();
        let result = bridge.dispatch_v2(edit_request("你好", "gen-0", 0)).unwrap();
        assert_eq!(result.snapshot.scope.draft.content.document.blocks.len(), 1);
        assert_eq!(result.effects.len(), 1);
        match &result.effects[0].effect {
            EffectDtoV2::Persist { payload_format, payload, .. } => {
                assert_eq!(payload_format, "application/vnd.harness.composer-scope+json;version=1");
                // payload 可被独立 codec 解码（测试代为验证；宿主不解构）。
                let scope = composer_host::persistence::decode_scope(payload.as_bytes()).unwrap();
                assert_eq!(scope.draft.snapshot.text, "你好");
            }
            other => panic!("期望 Persist，得到 {other:?}"),
        }
        let json = serde_json::to_string(&result.snapshot).unwrap();
        assert!(!json.contains("pending_receipts\":"), "只读视图不暴露队列");
        let _ : SnapshotDtoV2 = serde_json::from_str(&json).unwrap();
    }

    /// ack(Persisted ok) → persist_revision 前移；Submit 交接 → Deliver 效果带内容。
    #[test]
    fn ack_then_submit_hands_off_with_content() {
        let mut bridge = fresh();
        let result = bridge.dispatch_v2(edit_request("A", "gen-0", 0)).unwrap();
        let ref_id = result.effects[0].ref_id;
        bridge
            .ack_v2(AckRequestDto {
                protocol_version: PROTOCOL_VERSION,
                ref_id,
                outcome: EffectOutcomeDtoV2::Persisted { ok: true },
            })
            .unwrap();
        assert_eq!(bridge.persist_revision(), 1);
        // Submit（base_draft 已随 Edit 前移到 rev1）。
        let submit = BridgeRequestDto {
            protocol_version: PROTOCOL_VERSION,
            request_id: "r2".into(),
            payload: ComposerEventDtoV2::Submit {
                base_draft: DraftVersionDto { generation_id: "gen-0".into(), revision: 1 },
                content: composer_bridge_protocol::v2::ComposerContentDto {
                    document: ComposerDocumentDto { version: 1, blocks: Vec::new() },
                    assets: Vec::new(),
                    references: Vec::new(),
                },
            },
        };
        let submit_result = bridge.dispatch_v2(submit).unwrap();
        // Submit 只产 Persist；Deliver 在 Persist ack 后的排空结果里泵出（与 V1 冒烟一致）。
        let persist_ref = submit_result.effects[0].ref_id;
        let ack_result = bridge
            .ack_v2(AckRequestDto {
                protocol_version: PROTOCOL_VERSION,
                ref_id: persist_ref,
                outcome: EffectOutcomeDtoV2::Persisted { ok: true },
            })
            .unwrap();
        assert!(bridge.pending_effect_count() >= 1, "Persist ack 后 Deliver 待回执");
        let deliver = ack_result.effects.iter().find(|effect_ref| matches!(effect_ref.effect, EffectDtoV2::Deliver { .. }));
        let deliver = deliver.expect("Persist ack 必泵出 Deliver");
        match &deliver.effect {
            EffectDtoV2::Deliver { message_id, content, .. } => {
                assert_eq!(message_id, "id-0");
                // Deliver 必带完整内容（§4.3——不依赖此前 Edit 是否已送达）。
                match &content.document.blocks[0] {
                    BlockNodeDto::Paragraph { children, .. } => match &children[0] {
                        InlineNodeDto::Text { text, .. } => assert_eq!(text, "A"),
                        other => panic!("期望 Text，得到 {other:?}"),
                    },
                    other => panic!("期望 Paragraph，得到 {other:?}"),
                }
                // 资产面：AssetDto 形状（无字节字段）。
                let _ = AssetDto {
                    id: "a".into(),
                    name: String::new(),
                    media_type: String::new(),
                    size_bytes: 0,
                    alt: None,
                    send_as_file: false,
                    availability: composer_bridge_protocol::v2::content::AssetAvailabilityDto::Available,
                };
            }
            other => panic!("期望 Deliver，得到 {other:?}"),
        }
    }

    /// 过期 base_draft：明确失败（不覆盖新一代草稿）。
    #[test]
    fn stale_base_draft_is_rejected() {
        let mut bridge = fresh();
        bridge.dispatch_v2(edit_request("A", "gen-0", 0)).unwrap();
        let stale = BridgeRequestDto {
            protocol_version: PROTOCOL_VERSION,
            request_id: "r2".into(),
            payload: ComposerEventDtoV2::Edit {
                base_draft: DraftVersionDto { generation_id: "gen-0".into(), revision: 0 },
                content: composer_bridge_protocol::v2::ComposerContentDto {
                    document: ComposerDocumentDto { version: 1, blocks: Vec::new() },
                    assets: Vec::new(),
                    references: Vec::new(),
                },
            },
        };
        let error = bridge.dispatch_v2(stale).unwrap_err();
        assert!(error.contains("base_draft 过期"), "{error}");
    }

    /// 回执身份验证：错消息回执被拒（引用不消费——修复语义保持）。
    #[test]
    fn mismatched_receipt_identity_is_rejected_without_consuming_ref() {
        let mut bridge = fresh();
        bridge.dispatch_v2(edit_request("A", "gen-0", 0)).unwrap();
        bridge.dispatch_v2(BridgeRequestDto {
            protocol_version: PROTOCOL_VERSION,
            request_id: "r2".into(),
            payload: ComposerEventDtoV2::Submit {
                base_draft: DraftVersionDto { generation_id: "gen-0".into(), revision: 1 },
                content: composer_bridge_protocol::v2::ComposerContentDto {
                    document: ComposerDocumentDto { version: 1, blocks: Vec::new() },
                    assets: Vec::new(),
                    references: Vec::new(),
                },
            },
        }).unwrap();
        // Submit 只产 Persist；ack 后 Deliver 才泵出。
        let submit_persist_ref = bridge
            .pending
            .iter()
            .find(|(_, effect)| matches!(effect, Effect::Persist(_)))
            .map(|(ref_id, _)| *ref_id)
            .expect("Submit persist pending");
        bridge
            .ack_v2(AckRequestDto {
                protocol_version: PROTOCOL_VERSION,
                ref_id: submit_persist_ref,
                outcome: EffectOutcomeDtoV2::Persisted { ok: true },
            })
            .unwrap();
        let deliver_ref = bridge
            .pending
            .iter()
            .find(|(_, effect)| matches!(effect, Effect::Deliver { .. }))
            .map(|(ref_id, _)| *ref_id)
            .expect("Deliver pending");
        let wrong = AckRequestDto {
            protocol_version: PROTOCOL_VERSION,
            ref_id: deliver_ref,
            outcome: EffectOutcomeDtoV2::Delivered {
                result: composer_bridge_protocol::v2::outcome::DeliveryResultDto::Accepted {
                    receipt: composer_bridge_protocol::v2::outcome::ReceiptDto {
                        message_id: "wrong".into(),
                        scope_id: "demo/main".into(),
                        turn_id: "turn-1".into(),
                    },
                },
            },
        };
        let error = bridge.ack_v2(wrong).unwrap_err();
        assert!(error.contains("身份"), "{error}");
        assert!(bridge.pending.contains_key(&deliver_ref), "映射失败不消费引用（§8）");
    }

    /// 版本闸门：protocol_version ≠ 2 明确失败。
    #[test]
    fn version_gate_rejects() {
        let mut bridge = fresh();
        let mut request = edit_request("A", "gen-0", 0);
        request.protocol_version = 1;
        let error = bridge.dispatch_v2(request).unwrap_err();
        assert!(error.contains("协议版本不匹配"), "{error}");
    }
}
