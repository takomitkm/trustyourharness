//! 任务 06 验收：真实旧快照迁移演练。
//!
//! fixture 来源（provenance）：
//! - 由**旧版本 app-web 实际产出**：commit `813038a`（pre-Task-02；IDB 记录 = 裸 ScopeState
//!   JSON 字符串），GitHub Actions run `46592099896`
//!   （`.github/workflows/legacy-fixture-dump.yml`，chromium）。页面上真实走了一遍
//!   「提交 1（accepted）→ 提交 2（turn 活跃 → queued）→ 未提交草稿」，从 IndexedDB 读出记录。
//! - 脱敏：只改 scope 名（`legacy-fixture-…` → `legacy-demo`）与三条示例文案；
//!   身份 / 数量 / 顺序 / 状态 / 轮次 / 时间戳字段保持原样。
//!
//! 判据（计划任务 06 完成标准 1/2/3）：旧 → 新 → 恢复保留草稿、submission 身份/数量/顺序、
//! 轮次、原格式确有的字段；新格式重新解码后比较关键业务状态，不以「反序列化不报错」当等价。

use composer_core::ids::{Delivery, Status};
use composer_session_format::envelope::PersistedEnvelopeV1;
use composer_session_store::{
    envelope_to_domain, migrate_and_verify, migrate_legacy_file_to, migrate_legacy_scope_json,
};

const REAL_LEGACY: &[u8] = include_bytes!("fixtures/legacy-scope-v1-real.json");

#[test]
fn real_legacy_snapshot_migrates_and_restores_identities() {
    let outcome = migrate_and_verify(REAL_LEGACY).unwrap();
    // 完成标准 3：写出的字节重新解码必须与迁移结果一致（不只"不报错"）。
    let decoded = PersistedEnvelopeV1::decode(&outcome.persisted_bytes).unwrap();
    assert_eq!(decoded, outcome.envelope);

    let state = envelope_to_domain(&outcome.envelope).unwrap();
    assert_eq!(state.scope.as_str(), "legacy-demo");
    assert_eq!(state.submissions.len(), 2, "数量保留");

    // 顺序与身份（不重新编号、不丢 id）。
    assert_eq!(state.submissions[0].id.as_str(), "w-1a23055b957-20");
    assert_eq!(state.submissions[1].id.as_str(), "w-1a23055b979-42");

    // 状态身份：accepted / queued（queued_for_turn 也要保留）。
    assert_eq!(state.submissions[0].status, Status::Accepted);
    assert_eq!(state.submissions[0].delivery, Delivery::Start);
    assert_eq!(state.submissions[1].status, Status::Queued);
    assert_eq!(
        state.submissions[1]
            .queued_for_turn
            .as_ref()
            .unwrap()
            .as_str(),
        "turn-w-1a23055b957-20"
    );

    // 正文与草稿。
    assert_eq!(state.submissions[0].snapshot.text, "legacy message one");
    assert_eq!(state.submissions[1].snapshot.text, "legacy message two");
    assert_eq!(state.draft.snapshot.text, "legacy draft");
    assert_eq!(state.draft.revision, 19, "draft revision 保留");

    // 轮次。
    assert_eq!(
        state.active_turn.unwrap().as_str(),
        "turn-w-1a23055b957-20"
    );
    assert!(state.finished_turns.is_empty());

    // 报告：旧格式确实没有的字段如实报告；该快照无附件/引用 → 0 Missing（空集不伪造）。
    assert_eq!(outcome.report.messages, 2);
    assert_eq!(outcome.report.drafts, 1);
    assert_eq!(outcome.report.scope_id, "legacy-demo");
    assert!(
        outcome
            .report
            .missing_fields
            .iter()
            .any(|field| field.contains("submission_receipt")),
        "旧格式不存 submission 回执 → 报告缺失，不伪造：{:?}",
        outcome.report.missing_fields
    );
    assert_eq!(outcome.report.assets_marked_missing, 0);
    assert_eq!(outcome.report.references_unresolved, 0);
}

#[test]
fn real_legacy_snapshot_file_migration_is_atomic_and_retryable() {
    let dir = std::env::temp_dir().join(format!("composer-legacy-real-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let legacy_path = dir.join("composer-scope-legacy.json");
    let new_path = dir.join("composer-scope-v1.json");
    std::fs::write(&legacy_path, REAL_LEGACY).unwrap();

    // 首次迁移：新位置可解码，旧字节逐字节不变，临时文件已换入。
    let report = migrate_legacy_file_to(&legacy_path, &new_path).unwrap();
    assert_eq!(report.messages, 2);
    assert_eq!(std::fs::read(&legacy_path).unwrap(), REAL_LEGACY);
    let first = std::fs::read(&new_path).unwrap();
    assert!(PersistedEnvelopeV1::decode(&first).is_ok());
    assert!(!dir.join(".composer-scope-v1.json.migrating").exists());

    // 重试迁移：幂等（新位置字节一致），旧字节仍不变。
    let report_again = migrate_legacy_file_to(&legacy_path, &new_path).unwrap();
    assert_eq!(report_again, report);
    assert_eq!(std::fs::read(&new_path).unwrap(), first);
    assert_eq!(std::fs::read(&legacy_path).unwrap(), REAL_LEGACY);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn real_legacy_snapshot_is_not_mistaken_for_the_new_format() {
    // 旧记录走新格式入口必须明确报错（两个格式不互相吞）。
    let error = PersistedEnvelopeV1::decode(REAL_LEGACY).unwrap_err();
    assert!(error.contains("缺少 format"), "{error}");
    // 新格式走 legacy 入口也必须明确报错。
    let (envelope, _) = migrate_legacy_scope_json(REAL_LEGACY).unwrap();
    let new_bytes = envelope.encode().unwrap();
    let error = migrate_legacy_scope_json(&new_bytes).unwrap_err();
    assert!(error.contains("解析失败"), "{error}");
}