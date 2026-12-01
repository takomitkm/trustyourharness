//! 任务 01 回归测试：共享 Runtime/Host 不会在写失败后派发。
//!
//! 失效模式清单（绑定每条用例）：
//! 1. **EndTurn 写未提交派发**：paused=false + queued 消息 + persist() 返回 false
//!    → `[Persist, Deliver]` 同批，Host 先执行 Deliver → 消息在落盘失败时已发出
//! 2. **Retry 写未提交派发**：paused=false + Rejected 消息 + persist() 返回 false
//!    → 同上，Deliver 在 Persisted(ok=false) 之前被执行
//! 3. **EndTurn 写成功后派发一次**：persist() 返回 true → deliver 恰好一次（守卫：修复不破坏成功路径）
//! 4. **Retry 写成功后派发一次**：同上（守卫）
//!
//! 红绿校准：修复前，用例 1/2 红（deliver 被调用），用例 3/4 绿；
//! 修复后，1–4 全绿。
//!
//! 测试设计说明：用例 1/2 用手工构造的 ScopeState（含 active_turn / Rejected 状态），
//! 不走 Submit 流程——因为 Submit 在 persist 失败后会置 paused=true，
//! 使后续 EndTurn/Retry 的 pump 提前返回，掩盖"同批 Persist+Deliver"的失效模式。

use composer_core::ids::{AttemptId, Delivery, DeliveryResult, MessageId, Receipt, ScopeId, Status, TurnId};
use composer_core::state::{ScopeState, Snapshot};
use composer_host::{ComposerHost, EffectExecutor, PersistOutcome};
use composer_runtime::{Clock, Event, IdGen, RuntimeConfig};
use std::cell::RefCell;

// —— 测试脚手架：可配置的执行器 ——

#[derive(Clone)]
struct FailingPersistExecutor {
    persist_ok: bool,
    deliver_count: RefCell<u32>,
    last_delivered: RefCell<Option<String>>,
}

impl FailingPersistExecutor {
    fn new(persist_ok: bool) -> Self {
        FailingPersistExecutor {
            persist_ok,
            deliver_count: RefCell::new(0),
            last_delivered: RefCell::new(None),
        }
    }

    fn deliver_count(&self) -> u32 {
        *self.deliver_count.borrow()
    }
}

impl EffectExecutor for FailingPersistExecutor {
    fn persist(&mut self, _state: &ScopeState) -> PersistOutcome {
        // 同步测试宿主：结果立即已知（真实异步宿主走 Deferred）。
        PersistOutcome::Immediate(self.persist_ok)
    }

    fn deliver(
        &mut self,
        id: &MessageId,
        _attempt: &AttemptId,
        _delivery: Delivery,
        _turn: Option<&TurnId>,
    ) -> DeliveryResult {
        *self.deliver_count.borrow_mut() += 1;
        *self.last_delivered.borrow_mut() = Some(id.to_string());
        DeliveryResult::Accepted {
            receipt: Receipt {
                id: id.clone(),
                scope: ScopeId::new("demo/main"),
                turn: TurnId::new("turn-1"),
            },
        }
    }

    fn schedule_timeout(&mut self, _id: &MessageId, _attempt: &AttemptId, _deadline_ms: u64) {}
    fn cancel_timeout(&mut self, _id: &MessageId, _attempt: &AttemptId) {}
}

struct FixedClock(RefCell<u64>);
impl Clock for FixedClock {
    fn now_ms(&self) -> u64 {
        *self.0.borrow()
    }
}

struct SeqIds(RefCell<u32>);
impl IdGen for SeqIds {
    fn next_id(&mut self) -> String {
        *self.0.borrow_mut() += 1;
        format!("id-{}", *self.0.borrow())
    }
}

fn config() -> RuntimeConfig {
    RuntimeConfig {
        scope: ScopeId::new("demo/main"),
        send_timeout_ms: 1500,
    }
}

fn fresh_host(
    state: ScopeState,
    executor: FailingPersistExecutor,
) -> ComposerHost<FailingPersistExecutor, FixedClock, SeqIds> {
    ComposerHost::new(
        config(),
        state,
        executor,
        FixedClock(RefCell::new(100)),
        SeqIds(RefCell::new(0)),
    )
}

/// 构造含 active_turn + 一条 Queued(Start) 消息的台账。
/// 模拟：用户在轮次中提交了消息，持久化已成功，轮次仍在运行。
fn state_with_queued_during_turn() -> ScopeState {
    let mut state = ScopeState::new(
        ScopeId::new("demo/main"),
        composer_core::ids::GenerationId::new("gen-0"),
    );
    state.begin_turn(TurnId::new("turn-1"));
    state.edit(Snapshot::text("A"));
    state.handoff(
        MessageId::new("m1"),
        composer_core::ids::GenerationId::new("g1"),
        Delivery::Start,
        100,
    )
    .unwrap();
    state
}

/// 构造含一条 Rejected 消息的台账。
fn state_with_rejected() -> ScopeState {
    let mut state = ScopeState::new(
        ScopeId::new("demo/main"),
        composer_core::ids::GenerationId::new("gen-0"),
    );
    state.edit(Snapshot::text("A"));
    state.handoff(
        MessageId::new("m1"),
        composer_core::ids::GenerationId::new("g1"),
        Delivery::Start,
        100,
    )
    .unwrap();
    let (_, attempt, _, _) = state.begin_next(AttemptId::new("a1")).unwrap();
    state
        .settle(
            &MessageId::new("m1"),
            Some(&attempt),
            DeliveryResult::Rejected { reason: "拒绝".into() },
        )
        .unwrap();
    state
}

// —— 用例 1：EndTurn 写未提交派发为零 ——

#[test]
fn task01_end_turn_dispatch_zero_when_persist_fails() {
    let mut host = fresh_host(state_with_queued_during_turn(), FailingPersistExecutor::new(false));
    host.dispatch(Event::EndTurn(TurnId::new("turn-1")));
    let deliver_count = host.executor_mut().deliver_count();
    assert_eq!(
        deliver_count, 0,
        "写未提交时 EndTurn 不得派发——旧行为：同批 [Persist, Deliver]，Deliver 先于 Persisted(ok=false) 执行"
    );
    assert!(host.is_paused(), "persist 失败后暂停");
    assert_eq!(
        host.state().submissions[0].status,
        Status::Queued,
        "写失败后消息保持 Queued（未派发）"
    );
}

// —— 用例 2：Retry 写未提交派发为零 ——

#[test]
fn task01_retry_dispatch_zero_when_persist_fails() {
    let mut host = fresh_host(state_with_rejected(), FailingPersistExecutor::new(false));
    host.dispatch(Event::Retry {
        id: MessageId::new("m1"),
    });
    let deliver_count = host.executor_mut().deliver_count();
    assert_eq!(
        deliver_count, 0,
        "写未提交时 Retry 不得派发——旧行为：同批 [Persist, Deliver]，Deliver 先于 Persisted(ok=false) 执行"
    );
    assert!(host.is_paused());
    assert_eq!(
        host.state().submissions[0].status,
        Status::Queued,
        "写失败后内存已交接为 Queued 但未派发（deliver=0）"
    );
}

// —— 用例 3：EndTurn 写成功后派发恰好一次 ——

#[test]
fn task01_end_turn_dispatch_exactly_once_when_persist_succeeds() {
    let mut host = fresh_host(state_with_queued_during_turn(), FailingPersistExecutor::new(true));
    host.dispatch(Event::EndTurn(TurnId::new("turn-1")));
    let deliver_count = host.executor_mut().deliver_count();
    assert_eq!(
        deliver_count, 1,
        "写成功后 EndTurn 派发恰好一次（守卫：修复不破坏成功路径）"
    );
    assert_eq!(
        host.state().submissions[0].status,
        Status::Accepted,
        "派发后宿主立即回执接纳：全链正确终态为 Accepted"
    );
}

// —— 用例 4：Retry 写成功后派发恰好一次 ——

#[test]
fn task01_retry_dispatch_exactly_once_when_persist_succeeds() {
    let mut host = fresh_host(state_with_rejected(), FailingPersistExecutor::new(true));
    host.dispatch(Event::Retry {
        id: MessageId::new("m1"),
    });
    let deliver_count = host.executor_mut().deliver_count();
    assert_eq!(
        deliver_count, 1,
        "写成功后 Retry 派发恰好一次（守卫：修复不破坏成功路径）"
    );
    assert_eq!(
        host.state().submissions[0].status,
        Status::Accepted,
        "重试后宿主立即回执接纳：全链正确终态为 Accepted"
    );
}


// —— Deferred 语义（真实异步宿主：IndexedDB 事务）——

/// 模拟真实异步宿主：persist 只"受理"（Deferred），结果由宿主稍后回灌。
#[derive(Clone)]
struct DeferredPersistExecutor {
    /// 已受理的落盘次数（宿主收到 Persist effect 的次数）。
    accepted: std::cell::Cell<u32>,
    deliver_count: std::cell::Cell<u32>,
}

impl DeferredPersistExecutor {
    fn new() -> Self {
        DeferredPersistExecutor {
            accepted: std::cell::Cell::new(0),
            deliver_count: std::cell::Cell::new(0),
        }
    }
}

impl EffectExecutor for DeferredPersistExecutor {
    fn persist(&mut self, _state: &ScopeState) -> PersistOutcome {
        self.accepted.set(self.accepted.get() + 1);
        PersistOutcome::Deferred
    }

    fn deliver(
        &mut self,
        id: &MessageId,
        _attempt: &AttemptId,
        _delivery: Delivery,
        _turn: Option<&TurnId>,
    ) -> DeliveryResult {
        self.deliver_count.set(self.deliver_count.get() + 1);
        DeliveryResult::Accepted {
            receipt: Receipt {
                id: id.clone(),
                scope: ScopeId::new("demo/main"),
                turn: TurnId::new("turn-1"),
            },
        }
    }

    fn schedule_timeout(&mut self, _id: &MessageId, _attempt: &AttemptId, _deadline_ms: u64) {}
    fn cancel_timeout(&mut self, _id: &MessageId, _attempt: &AttemptId) {}
}

/// Deferred 宿主：受理后**不**回灌 → 不得派发（回灌前引擎不知道落盘结果）。
#[test]
fn task01_deferred_host_does_not_dispatch_before_persisted_ack() {
    let clock = FixedClock(RefCell::new(100));
    let ids = SeqIds(RefCell::new(0));
    let mut host = ComposerHost::new(
        config(),
        ScopeState::new(ScopeId::new("demo/main"), composer_core::ids::GenerationId::new("gen-0")),
        DeferredPersistExecutor::new(),
        clock,
        ids,
    );
    host.dispatch(Event::Edit {
        snapshot: Snapshot::text("A"),
    });
    host.dispatch(Event::Submit);
    // 宿主已受理落盘，但尚未回灌结果。
    // Edit（草稿变更）与 Submit（交接）各产生一次 Persist。
    assert_eq!(host.executor_mut().accepted.get(), 2, "落盘已受理（Edit+Submit 两次）");
    assert_eq!(
        host.executor_mut().deliver_count.get(),
        0,
        "Deferred 未回灌前不得派发（写结果未知）"
    );
    // 回灌失败 → 仍不得派发。
    host.dispatch(Event::Persisted { ok: false });
    assert_eq!(
        host.executor_mut().deliver_count.get(),
        0,
        "落盘失败不得派发"
    );
    assert!(host.is_paused(), "落盘失败暂停（FM14）");
}

/// Deferred 宿主：回灌成功 → 才派发（恰好一次）。
#[test]
fn task01_deferred_host_dispatches_once_after_success_ack() {
    let clock = FixedClock(RefCell::new(100));
    let ids = SeqIds(RefCell::new(0));
    let mut host = ComposerHost::new(
        config(),
        ScopeState::new(ScopeId::new("demo/main"), composer_core::ids::GenerationId::new("gen-0")),
        DeferredPersistExecutor::new(),
        clock,
        ids,
    );
    host.dispatch(Event::Edit {
        snapshot: Snapshot::text("A"),
    });
    host.dispatch(Event::Submit);
    assert_eq!(host.executor_mut().deliver_count.get(), 0);
    host.dispatch(Event::Persisted { ok: true });
    assert_eq!(
        host.executor_mut().deliver_count.get(),
        1,
        "落盘确认后派发恰好一次"
    );
}
