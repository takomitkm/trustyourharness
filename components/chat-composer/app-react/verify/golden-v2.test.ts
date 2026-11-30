/**
 * Bridge V2 协议 Golden Fixtures 的 TS 半区（Phase B，规格 §4.9/§10.3）。
 *
 * `golden/*.json` 是 Rust serde 的**实际输出**（`composer-host/tests/golden.rs`
 * 逐字节钉住）。本测试用 TS 运行时校验器（protocol-v2.ts）解析同一批文件：
 * - 类型/结构/枚举逐一通过显式校验（不是 JSON.parse 了就完事）；
 * - 规范化（键排序）回写与原文**深比对**——TS 形状与 Rust serde 输出一致由同一份
 *   字节约束，不靠人工对照。
 * 另外钉住跨语言常量与只读视图纪律（persist payload 格式标记 / snapshot 无队列）。
 *
 * 运行：node --test verify/golden-v2.test.ts（进 app-react 的 test 脚本，CI 执行）。
 */

import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { fileURLToPath } from "node:url";
import {
  PERSIST_PAYLOAD_FORMAT_V2,
  assertProtocolVersion,
  parseBridgeRequest,
  parseEffectDto,
  parseEffectOutcome,
  parsePersistedEnvelope,
  parseSnapshotDto,
} from "../src/composer/protocol-v2.ts";

const goldenUrl = new URL("../../golden/", import.meta.url);

function canonical(value: unknown): string {
  return JSON.stringify(sortDeep(value));
}

function sortDeep(value: unknown): unknown {
  if (Array.isArray(value)) return value.map(sortDeep);
  if (typeof value === "object" && value !== null) {
    const out: Record<string, unknown> = {};
    for (const key of Object.keys(value as Record<string, unknown>).sort()) {
      const child = (value as Record<string, unknown>)[key];
      // Rust Option<T> 的 serde 形状是 null——与缺席等价（TS 校验器归一为
      // undefined，JSON.stringify 丢键）——比对前两侧一起归一掉 null 键。
      if (child === null) continue;
      out[key] = sortDeep(child);
    }
    return out;
  }
  return value;
}

function loadFixture(name: string): { raw: string; parsed: Record<string, unknown> } {
  const raw = readFileSync(new URL(name, goldenUrl), "utf-8");
  return { raw, parsed: JSON.parse(raw) };
}

function assertCanonicalRoundtrip(name: string, parsed: unknown, raw: string): void {
  assert.equal(
    canonical(parsed),
    canonical(JSON.parse(raw)),
    `${name}：TS 校验器重建的形状与 Rust serde 输出不一致`,
  );
}

test("golden fixtures 目录非空且覆盖全部协议面", () => {
  const files = readdirSync(fileURLToPath(goldenUrl)).filter((name) => name.endsWith(".json"));
  const required = [
    "edit-event.json",
    "submit-event.json",
    "snapshot.json",
    "persist-effect.json",
    "deliver-effect.json",
    "schedule-timeout-effect.json",
    "cancel-timeout-effect.json",
    "lookup-effect.json",
    "cancel-all-lookups-effect.json",
    "persisted-scope.json",
    "ack-persisted.json",
    "ack-delivered-accepted.json",
    "ack-delivered-rejected.json",
    "ack-delivered-uncertain.json",
    "ack-timeout.json",
    "ack-lookup-returned.json",
    "persist-payload-meta.json",
  ];
  for (const name of required) {
    assert.ok(files.includes(name), `缺 golden fixture: ${name}`);
  }
});

test("UI 事件 golden（edit/submit）通过 TS 校验且深比对一致", () => {
  for (const name of ["edit-event.json", "submit-event.json"]) {
    const { raw, parsed } = loadFixture(name);
    const request = parseBridgeRequest(parsed);
    assert.equal(request.protocol_version, 2);
    assert.ok(request.payload.type === "edit" || request.payload.type === "submit");
    // 富文本面：多段 + 附件 + 引用（任务 B4 覆盖项）在两种事件里都必须完整。
    assert.ok(request.payload.content.document.blocks.length >= 3, `${name} 应含多段`);
    assert.equal(request.payload.content.assets.length, 1);
    assert.equal(request.payload.content.references.length, 1);
    assertCanonicalRoundtrip(name, request, raw);
  }
});

test("snapshot golden：只读视图 + 无 pending 队列 + 深比对一致", () => {
  const { raw, parsed } = loadFixture("snapshot.json");
  const snapshot = parseSnapshotDto(parsed);
  assert.equal(snapshot.protocol_version, 2);
  assert.equal(snapshot.runtime.pending_receipt_count, 1);
  assert.ok(!("pending_receipts" in snapshot.runtime), "禁止暴露队列");
  assert.equal(snapshot.scope.submissions.length, 2);
  assert.equal(snapshot.scope.submissions[0].status, "accepted");
  // Domain Submission 不携带最终回执（golden 如实为 null）——UI 视图如实 None。
  assert.equal(snapshot.scope.submissions[0].receipt, undefined);
  assertCanonicalRoundtrip("snapshot.json", snapshot, raw);
});

test("effect golden（六种 Effect）逐一通过 TS 校验", () => {
  const effectFixtures = [
    "persist-effect.json",
    "deliver-effect.json",
    "schedule-timeout-effect.json",
    "cancel-timeout-effect.json",
    "lookup-effect.json",
    "cancel-all-lookups-effect.json",
  ];
  for (const name of effectFixtures) {
    const { raw, parsed } = loadFixture(name);
    const effect = parseEffectDto(parsed);
    assertCanonicalRoundtrip(name, effect, raw);
  }
});

test("persist effect 的 payload 是自描述信封且可独立解析", () => {
  const { parsed } = loadFixture("persist-effect.json");
  const effect = parseEffectDto(parsed);
  assert.equal(effect.type, "persist");
  if (effect.type !== "persist") throw new TypeError("unreachable");
  assert.equal(effect.payload_format, PERSIST_PAYLOAD_FORMAT_V2);
  const envelope = parsePersistedEnvelope(JSON.parse(effect.payload));
  assert.equal(envelope.format, "composer-scope");
  assert.equal(envelope.payload.submissions.length, 2);
});

test("ack golden（五种 outcome）逐一通过 TS 校验", () => {
  const ackFixtures = [
    ["ack-persisted.json", "persisted"],
    ["ack-delivered-accepted.json", "delivered"],
    ["ack-delivered-rejected.json", "delivered"],
    ["ack-delivered-uncertain.json", "delivered"],
    ["ack-timeout.json", "timed_out"],
    ["ack-lookup-returned.json", "lookup_returned"],
  ] as const;
  for (const [name, kind] of ackFixtures) {
    const { raw, parsed } = loadFixture(name);
    assertProtocolVersion(parsed.protocol_version);
    const outcome = parseEffectOutcome(parsed.outcome);
    assert.equal(outcome.type, kind, `${name} 的 outcome 类型`);
    const ack = parsed as { protocol_version: number; ref_id: number; outcome: unknown };
    assertCanonicalRoundtrip(name, { ...ack, outcome }, raw);
  }
});

test("delivered-accepted 回执身份三字段齐全（映射层身份验证的 TS 对应面）", () => {
  const { parsed } = loadFixture("ack-delivered-accepted.json");
  const outcome = parseEffectOutcome(parsed.outcome);
  assert.equal(outcome.type, "delivered");
  if (outcome.type !== "delivered") throw new TypeError("unreachable");
  assert.equal(outcome.result.status, "accepted");
  if (outcome.result.status !== "accepted") throw new TypeError("unreachable");
  assert.equal(outcome.result.receipt.message_id, "m1");
  assert.equal(outcome.result.receipt.scope_id, "demo/main");
  assert.ok(outcome.result.receipt.turn_id.length > 0, "回执 turn 不得为空");
});

test("persisted-scope golden（L2 信封）通过 TS 校验且完整回执数据在位", () => {
  const { raw, parsed } = loadFixture("persisted-scope.json");
  const envelope = parsePersistedEnvelope(parsed);
  assert.equal(envelope.format, "composer-scope");
  assert.equal(envelope.format_version, 1);
  // PendingReceipt 完整数据（不是 count）——规格明令。
  assert.equal(envelope.payload.pending_receipts.length, 1);
  assert.equal(envelope.payload.pending_receipts[0].result.status, "uncertain");
  assert.equal(envelope.payload.submissions.length, 2);
  assert.ok(envelope.payload.finished_turn_ids.includes("turn-1"));
  assertCanonicalRoundtrip("persisted-scope.json", envelope, raw);
});

test("persist-payload-meta：三处格式标记常量跨语言一致", () => {
  const { parsed } = loadFixture("persist-payload-meta.json");
  assert.equal(parsed.payload_format, PERSIST_PAYLOAD_FORMAT_V2);
  assert.equal(parsed.payload_format_matches_effect_constant, true);
  assert.equal(parsed.payload_format_matches_persistence, true);
});

test("版本闸门：protocol_version ≠ 2 明确失败（§4.1）", () => {
  const { parsed } = loadFixture("edit-event.json");
  const mutated = { ...parsed, protocol_version: 1 };
  assert.throws(() => parseBridgeRequest(mutated), /协议版本不匹配/);
});
