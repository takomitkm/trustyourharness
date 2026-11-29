/**
 * Bridge V2 协议 TS 镜像（四层规格 §4，Phase B Golden Fixtures 的 TS 半区）。
 *
 * 与 Rust `composer-bridge-protocol/src/v2/` 逐字段对齐；形状一致性**不靠人工对照**，
 * 由 `verify/golden-v2.test.ts` 对 `golden/*.json`（Rust serde 实际输出）做运行时
 * 校验 + 规范化回写比对钉死。本文件只放类型与校验器，不放业务逻辑。
 *
 * 纪律（与 Rust 侧一致）：字符串身份、tagged enum（type/status 大写下划线）、
 * 无 Blob 字节、无 object URL、SnapshotDtoV2 是只读视图（无 pending 队列）。
 */

// ————— 公共小类型（v2/common.rs） —————

export interface DraftVersionDtoV2 {
  generation_id: string;
  revision: number;
}

export type BusyEnterDtoV2 = "queue" | "steer";

export type SubmissionStatusDtoV2 =
  | "queued"
  | "sending"
  | "accepted"
  | "rejected"
  | "uncertain"
  | "cancelled";

// ————— 内容 DTO（v2/content.rs） —————

export type TextMarkDtoV2 = "bold" | "italic" | "underline" | "strikethrough" | "code";

export type BlockNodeDtoV2 =
  | { type: "paragraph"; node_id: string; children: InlineNodeDtoV2[] }
  | { type: "heading"; node_id: string; level: number; children: InlineNodeDtoV2[] }
  | { type: "quote"; node_id: string; children: BlockNodeDtoV2[] }
  | {
      type: "custom";
      node_id: string;
      namespace: string;
      node_type: string;
      version: number;
      data: JsonValueV2;
    };

export type InlineNodeDtoV2 =
  | { type: "text"; node_id: string; text: string; marks: TextMarkDtoV2[] }
  | { type: "hard_break"; node_id: string }
  | { type: "mention"; node_id: string; reference_id: string; label: string }
  | { type: "attachment"; node_id: string; asset_id: string }
  | {
      type: "custom";
      node_id: string;
      namespace: string;
      node_type: string;
      version: number;
      data: JsonValueV2;
    };

export type AssetAvailabilityDtoV2 = "available" | "missing";

export interface AssetDtoV2 {
  id: string;
  name: string;
  media_type: string;
  size_bytes: number;
  alt?: string;
  send_as_file: boolean;
  availability: AssetAvailabilityDtoV2;
}

export interface ReferenceDtoV2 {
  id: string;
  kind: string;
  label?: string;
  value: JsonValueV2;
}

export interface ComposerContentDtoV2 {
  document: ComposerDocumentDtoV2;
  assets: AssetDtoV2[];
  references: ReferenceDtoV2[];
}

export interface ComposerDocumentDtoV2 {
  version: number;
  blocks: BlockNodeDtoV2[];
}

// ————— UI 事件（v2/event.rs） —————

export type ComposerEventDtoV2 =
  | { type: "edit"; base_draft: DraftVersionDtoV2; content: ComposerContentDtoV2 }
  | { type: "submit"; base_draft: DraftVersionDtoV2; content: ComposerContentDtoV2 }
  | { type: "set_busy_mode"; mode: BusyEnterDtoV2 }
  | { type: "begin_turn"; turn_id: string }
  | { type: "end_turn"; turn_id: string }
  | { type: "restore"; message_id: string }
  | { type: "retry"; message_id: string }
  | { type: "remove"; message_id: string }
  | { type: "flush" }
  | { type: "resume" }
  | { type: "close" };

export interface BridgeRequestDtoV2 {
  protocol_version: number;
  request_id: string;
  payload: ComposerEventDtoV2;
}

// ————— Effect（v2/effect.rs） —————

export const PERSIST_PAYLOAD_FORMAT_V2 =
  "application/vnd.harness.composer-scope+json;version=1";

export type EffectDtoV2 =
  | {
      type: "persist";
      expected_revision: number;
      next_revision: number;
      payload_format: string;
      payload: string;
    }
  | {
      type: "deliver";
      message_id: string;
      attempt_id: string;
      delivery: DeliveryDtoV2;
      turn_id?: string;
      content: ComposerContentDtoV2;
    }
  | {
      type: "schedule_timeout";
      message_id: string;
      attempt_id: string;
      deadline_ms: number;
    }
  | { type: "cancel_timeout"; message_id: string; attempt_id: string }
  | { type: "lookup"; message_id: string }
  | { type: "cancel_all_lookups" };

// ————— 回执方向（v2/outcome.rs） —————

export type DeliveryDtoV2 = "start" | "steer";

export interface ReceiptDtoV2 {
  message_id: string;
  scope_id: string;
  turn_id: string;
}

export type DeliveryResultDtoV2 =
  | { status: "accepted"; receipt: ReceiptDtoV2 }
  | { status: "rejected"; reason: string }
  | { status: "uncertain"; reason: string };

export type EffectOutcomeDtoV2 =
  | { type: "persisted"; ok: boolean }
  | { type: "delivered"; result: DeliveryResultDtoV2 }
  | { type: "timed_out" }
  | { type: "lookup_returned"; result: DeliveryResultDtoV2 };

export interface AckRequestDtoV2 {
  protocol_version: number;
  ref_id: number;
  outcome: EffectOutcomeDtoV2;
}

// ————— 快照（v2/snapshot.rs） —————

export interface SnapshotDtoV2 {
  protocol_version: number;
  revision: number;
  runtime: RuntimeViewDtoV2;
  scope: ScopeSnapshotDtoV2;
}

export interface RuntimeViewDtoV2 {
  admitting: boolean;
  paused: boolean;
  closed: boolean;
  busy_mode: BusyEnterDtoV2;
  pending_receipt_count: number;
}

export interface ScopeSnapshotDtoV2 {
  scope_id: string;
  draft: DraftViewDtoV2;
  submissions: SubmissionViewDtoV2[];
  active_turn_id?: string;
  finished_turn_ids: string[];
}

export interface DraftViewDtoV2 {
  generation_id: string;
  revision: number;
  content: ComposerContentDtoV2;
}

export interface SubmissionViewDtoV2 {
  message_id: string;
  content: ComposerContentDtoV2;
  status: SubmissionStatusDtoV2;
  delivery: DeliveryDtoV2;
  attempt_id?: string;
  attempts: number;
  created_at_ms: number;
  reason?: string;
  receipt?: ReceiptDtoV2;
}

// ————— 持久化信封（session-format，persist payload 的内部形状） —————

export interface PersistedEnvelopeV1 {
  format: string;
  format_version: number;
  payload: PersistedScopeV1;
}

export interface PersistedScopeV1 {
  scope_id: string;
  store_revision: number;
  draft: {
    generation_id: string;
    draft_revision: number;
    content: PersistedComposerContentV1;
  };
  submissions: {
    message_id: string;
    scope_id: string;
    generation_id: string;
    content: PersistedComposerContentV1;
    delivery: "start" | "steer";
    status: SubmissionStatusDtoV2;
    queued_for_turn_id?: string;
    attempt_id?: string;
    attempts: number;
    created_at_ms: number;
    reason?: string;
    receipt?: { message_id: string; scope_id: string; turn_id: string };
  }[];
  active_turn_id?: string;
  finished_turn_ids: string[];
  pending_receipts: {
    message_id: string;
    attempt_id?: string;
    result:
      | { status: "accepted"; receipt: { message_id: string; scope_id: string; turn_id: string } }
      | { status: "rejected"; reason: string }
      | { status: "uncertain"; reason: string };
  }[];
  created_at_ms: number;
  updated_at_ms: number;
  extensions: Record<string, JsonValueV2>;
}

export interface PersistedComposerContentV1 {
  document: { version: number; blocks: PersistedBlockV1[] };
  assets: {
    id: string;
    blob_hash?: string;
    name: string;
    media_type: string;
    size_bytes: number;
    alt?: string;
    send_as_file: boolean;
    availability: "available" | "missing";
    version: number;
  }[];
  references: {
    id: string;
    kind: string;
    label?: string;
    value: JsonValueV2;
    version: number;
  }[];
}

export type PersistedBlockV1 =
  | { type: "paragraph"; node_id: string; children: PersistedInlineV1[] }
  | { type: "heading"; node_id: string; level: number; children: PersistedInlineV1[] }
  | { type: "quote"; node_id: string; children: PersistedBlockV1[] }
  | {
      type: "custom";
      node_id: string;
      namespace: string;
      node_type: string;
      version: number;
      data: JsonValueV2;
    };

export type PersistedInlineV1 =
  | { type: "text"; node_id: string; text: string; marks: string[] }
  | { type: "hard_break"; node_id: string }
  | { type: "mention"; node_id: string; reference_id: string; label: string }
  | { type: "attachment"; node_id: string; asset_id: string }
  | {
      type: "custom";
      node_id: string;
      namespace: string;
      node_type: string;
      version: number;
      data: JsonValueV2;
    };

export type JsonValueV2 =
  | null
  | boolean
  | number
  | string
  | JsonValueV2[]
  | { [key: string]: JsonValueV2 };

// ————— 运行时校验器（golden 回写比对的规范化入口） —————

function isObject(value: JsonValueV2 | unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function expectString(value: unknown, field: string): string {
  if (typeof value !== "string") throw new TypeError(`${field} 应为 string，得到 ${typeof value}`);
  return value;
}

function expectNumber(value: unknown, field: string): number {
  if (typeof value !== "number") throw new TypeError(`${field} 应为 number，得到 ${typeof value}`);
  return value;
}

function expectBoolean(value: unknown, field: string): boolean {
  if (typeof value !== "boolean") throw new TypeError(`${field} 应为 boolean，得到 ${typeof value}`);
  return value;
}

/** 协议版本闸门（§4.1）：不匹配明确失败。 */
export function assertProtocolVersion(protocol_version: unknown, supported = 2): void {
  if (protocol_version !== supported) {
    throw new TypeError(`协议版本不匹配: 收到 ${protocol_version}，支持 ${supported}`);
  }
}

export function parseTextMark(value: unknown): TextMarkDtoV2 {
  const marks: TextMarkDtoV2[] = ["bold", "italic", "underline", "strikethrough", "code"];
  if (typeof value !== "string" || !marks.includes(value as TextMarkDtoV2)) {
    throw new TypeError(`未知 text mark: ${String(value)}`);
  }
  return value as TextMarkDtoV2;
}

export function parseInlineNode(value: unknown): InlineNodeDtoV2 {
  if (!isObject(value)) throw new TypeError("inline 节点应为对象");
  switch (expectString(value.type, "inline.type")) {
    case "text":
      return {
        type: "text",
        node_id: expectString(value.node_id, "text.node_id"),
        text: expectString(value.text, "text.text"),
        marks: (value.marks as unknown[]).map(parseTextMark),
      };
    case "hard_break":
      return { type: "hard_break", node_id: expectString(value.node_id, "hard_break.node_id") };
    case "mention":
      return {
        type: "mention",
        node_id: expectString(value.node_id, "mention.node_id"),
        reference_id: expectString(value.reference_id, "mention.reference_id"),
        label: expectString(value.label, "mention.label"),
      };
    case "attachment":
      return {
        type: "attachment",
        node_id: expectString(value.node_id, "attachment.node_id"),
        asset_id: expectString(value.asset_id, "attachment.asset_id"),
      };
    case "custom":
      return {
        type: "custom",
        node_id: expectString(value.node_id, "custom.node_id"),
        namespace: expectString(value.namespace, "custom.namespace"),
        node_type: expectString(value.node_type, "custom.node_type"),
        version: expectNumber(value.version, "custom.version"),
        data: value.data as JsonValueV2,
      };
    default:
      throw new TypeError(`未知 inline 节点类型: ${String(value.type)}`);
  }
}

export function parseBlockNode(value: unknown): BlockNodeDtoV2 {
  if (!isObject(value)) throw new TypeError("block 节点应为对象");
  switch (expectString(value.type, "block.type")) {
    case "paragraph":
      return {
        type: "paragraph",
        node_id: expectString(value.node_id, "paragraph.node_id"),
        children: (value.children as unknown[]).map(parseInlineNode),
      };
    case "heading":
      return {
        type: "heading",
        node_id: expectString(value.node_id, "heading.node_id"),
        level: expectNumber(value.level, "heading.level"),
        children: (value.children as unknown[]).map(parseInlineNode),
      };
    case "quote":
      return {
        type: "quote",
        node_id: expectString(value.node_id, "quote.node_id"),
        children: (value.children as unknown[]).map(parseBlockNode),
      };
    case "custom":
      return {
        type: "custom",
        node_id: expectString(value.node_id, "custom.node_id"),
        namespace: expectString(value.namespace, "custom.namespace"),
        node_type: expectString(value.node_type, "custom.node_type"),
        version: expectNumber(value.version, "custom.version"),
        data: value.data as JsonValueV2,
      };
    default:
      throw new TypeError(`未知 block 节点类型: ${String(value.type)}`);
  }
}

export function parseComposerContent(value: unknown): ComposerContentDtoV2 {
  if (!isObject(value)) throw new TypeError("content 应为对象");
  const document = value.document as Record<string, unknown>;
  if (!isObject(document)) throw new TypeError("content.document 应为对象");
  return {
    document: {
      version: expectNumber(document.version, "document.version"),
      blocks: (document.blocks as unknown[]).map(parseBlockNode),
    },
    assets: (value.assets as Record<string, unknown>[]).map((asset) => ({
      id: expectString(asset.id, "asset.id"),
      name: expectString(asset.name, "asset.name"),
      media_type: expectString(asset.media_type, "asset.media_type"),
      size_bytes: expectNumber(asset.size_bytes, "asset.size_bytes"),
      alt: asset.alt === undefined ? undefined : expectString(asset.alt, "asset.alt"),
      send_as_file: expectBoolean(asset.send_as_file, "asset.send_as_file"),
      availability:
        asset.availability === "available" || asset.availability === "missing"
          ? asset.availability
          : (() => {
              throw new TypeError(`未知 asset availability: ${String(asset.availability)}`);
            })(),
    })),
    references: (value.references as Record<string, unknown>[]).map((reference) => ({
      id: expectString(reference.id, "reference.id"),
      kind: expectString(reference.kind, "reference.kind"),
      label: reference.label === undefined ? undefined : expectString(reference.label, "reference.label"),
      value: reference.value as JsonValueV2,
    })),
  };
}

export function parseComposerEvent(value: unknown): ComposerEventDtoV2 {
  if (!isObject(value)) throw new TypeError("事件应为对象");
  switch (expectString(value.type, "event.type")) {
    case "edit":
    case "submit":
      return {
        type: value.type,
        base_draft: {
          generation_id: expectString(
            (value.base_draft as Record<string, unknown>).generation_id,
            "base_draft.generation_id",
          ),
          revision: expectNumber(
            (value.base_draft as Record<string, unknown>).revision,
            "base_draft.revision",
          ),
        },
        content: parseComposerContent(value.content),
      };
    case "set_busy_mode":
      return {
        type: "set_busy_mode",
        mode: expectString(value.mode, "set_busy_mode.mode") as BusyEnterDtoV2,
      };
    case "begin_turn":
    case "end_turn":
      return { type: value.type, turn_id: expectString(value.turn_id, `${value.type}.turn_id`) };
    case "restore":
    case "retry":
    case "remove":
      return { type: value.type, message_id: expectString(value.message_id, `${value.type}.message_id`) };
    case "flush":
      return { type: "flush" };
    case "resume":
      return { type: "resume" };
    case "close":
      return { type: "close" };
    default:
      throw new TypeError(`未知 UI 事件类型: ${String(value.type)}`);
  }
}

export function parseBridgeRequest(value: unknown): BridgeRequestDtoV2 {
  if (!isObject(value)) throw new TypeError("请求信封应为对象");
  assertProtocolVersion(value.protocol_version);
  return {
    protocol_version: expectNumber(value.protocol_version, "protocol_version"),
    request_id: expectString(value.request_id, "request_id"),
    payload: parseComposerEvent(value.payload),
  };
}

export function parseDeliveryResult(value: unknown): DeliveryResultDtoV2 {
  if (!isObject(value)) throw new TypeError("送达结果应为对象");
  switch (expectString(value.status, "result.status")) {
    case "accepted": {
      const receipt = value.receipt as Record<string, unknown>;
      return {
        status: "accepted",
        receipt: {
          message_id: expectString(receipt.message_id, "receipt.message_id"),
          scope_id: expectString(receipt.scope_id, "receipt.scope_id"),
          turn_id: expectString(receipt.turn_id, "receipt.turn_id"),
        },
      };
    }
    case "rejected":
    case "uncertain":
      return { status: value.status, reason: expectString(value.reason, "result.reason") };
    default:
      throw new TypeError(`未知送达结果: ${String(value.status)}`);
  }
}

export function parseEffectOutcome(value: unknown): EffectOutcomeDtoV2 {
  if (!isObject(value)) throw new TypeError("outcome 应为对象");
  switch (expectString(value.type, "outcome.type")) {
    case "persisted":
      return { type: "persisted", ok: expectBoolean(value.ok, "persisted.ok") };
    case "delivered":
      return { type: "delivered", result: parseDeliveryResult(value.result) };
    case "timed_out":
      return { type: "timed_out" };
    case "lookup_returned":
      return { type: "lookup_returned", result: parseDeliveryResult(value.result) };
    default:
      throw new TypeError(`未知 outcome 类型: ${String(value.type)}`);
  }
}

export function parseRuntimeView(value: unknown): RuntimeViewDtoV2 {
  if (!isObject(value)) throw new TypeError("runtime 视图应为对象");
  // 只读视图纪律：pending 只给计数，不给队列（§4.4 禁暴露清单）。
  if ("pending_receipts" in value) {
    throw new TypeError("runtime 视图不得暴露 pending_receipts 队列");
  }
  return {
    admitting: expectBoolean(value.admitting, "runtime.admitting"),
    paused: expectBoolean(value.paused, "runtime.paused"),
    closed: expectBoolean(value.closed, "runtime.closed"),
    busy_mode: expectString(value.busy_mode, "runtime.busy_mode") as BusyEnterDtoV2,
    pending_receipt_count: expectNumber(value.pending_receipt_count, "runtime.pending_receipt_count"),
  };
}

export function parseSnapshotDto(value: unknown): SnapshotDtoV2 {
  if (!isObject(value)) throw new TypeError("快照应为对象");
  assertProtocolVersion(value.protocol_version);
  const scope = value.scope as Record<string, unknown>;
  if (!isObject(scope)) throw new TypeError("快照 scope 应为对象");
  const draft = scope.draft as Record<string, unknown>;
  if (!isObject(draft)) throw new TypeError("快照 draft 应为对象");
  return {
    protocol_version: expectNumber(value.protocol_version, "protocol_version"),
    revision: expectNumber(value.revision, "revision"),
    runtime: parseRuntimeView(value.runtime),
    scope: {
      scope_id: expectString(scope.scope_id, "scope.scope_id"),
      draft: {
        generation_id: expectString(draft.generation_id, "draft.generation_id"),
        revision: expectNumber(draft.revision, "draft.revision"),
        content: parseComposerContent(draft.content),
      },
      submissions: (scope.submissions as Record<string, unknown>[]).map((submission) => ({
        message_id: expectString(submission.message_id, "submission.message_id"),
        content: parseComposerContent(submission.content),
        status: expectString(submission.status, "submission.status") as SubmissionStatusDtoV2,
        delivery: expectString(submission.delivery, "submission.delivery") as DeliveryDtoV2,
        attempt_id: submission.attempt_id === undefined
          ? undefined
          : expectString(submission.attempt_id, "submission.attempt_id"),
        attempts: expectNumber(submission.attempts, "submission.attempts"),
        created_at_ms: expectNumber(submission.created_at_ms, "submission.created_at_ms"),
        reason: submission.reason === undefined ? undefined : expectString(submission.reason, "submission.reason"),
        receipt: submission.receipt === undefined
          ? undefined
          : {
              message_id: expectString((submission.receipt as Record<string, unknown>).message_id, "receipt.message_id"),
              scope_id: expectString((submission.receipt as Record<string, unknown>).scope_id, "receipt.scope_id"),
              turn_id: expectString((submission.receipt as Record<string, unknown>).turn_id, "receipt.turn_id"),
            },
      })),
      active_turn_id: scope.active_turn_id === undefined
        ? undefined
        : expectString(scope.active_turn_id, "scope.active_turn_id"),
      finished_turn_ids: (scope.finished_turn_ids as unknown[]).map((turn) =>
        expectString(turn, "scope.finished_turn_ids[]"),
      ),
    },
  };
}

export function parsePersistedBlock(value: unknown): PersistedBlockV1 {
  if (!isObject(value)) throw new TypeError("persisted block 应为对象");
  switch (expectString(value.type, "persisted.block.type")) {
    case "paragraph":
      return {
        type: "paragraph",
        node_id: expectString(value.node_id, "paragraph.node_id"),
        children: (value.children as unknown[]).map(parsePersistedInline),
      };
    case "heading":
      return {
        type: "heading",
        node_id: expectString(value.node_id, "heading.node_id"),
        level: expectNumber(value.level, "heading.level"),
        children: (value.children as unknown[]).map(parsePersistedInline),
      };
    case "quote":
      return {
        type: "quote",
        node_id: expectString(value.node_id, "quote.node_id"),
        children: (value.children as unknown[]).map(parsePersistedBlock),
      };
    case "custom":
      return {
        type: "custom",
        node_id: expectString(value.node_id, "custom.node_id"),
        namespace: expectString(value.namespace, "custom.namespace"),
        node_type: expectString(value.node_type, "custom.node_type"),
        version: expectNumber(value.version, "custom.version"),
        data: value.data as JsonValueV2,
      };
    default:
      throw new TypeError(`未知 persisted block 类型: ${String(value.type)}`);
  }
}

export function parsePersistedInline(value: unknown): PersistedInlineV1 {
  if (!isObject(value)) throw new TypeError("persisted inline 应为对象");
  switch (expectString(value.type, "persisted.inline.type")) {
    case "text":
      return {
        type: "text",
        node_id: expectString(value.node_id, "text.node_id"),
        text: expectString(value.text, "text.text"),
        marks: (value.marks as unknown[]).map(parseTextMark),
      };
    case "hard_break":
      return { type: "hard_break", node_id: expectString(value.node_id, "hard_break.node_id") };
    case "mention":
      return {
        type: "mention",
        node_id: expectString(value.node_id, "mention.node_id"),
        reference_id: expectString(value.reference_id, "mention.reference_id"),
        label: expectString(value.label, "mention.label"),
      };
    case "attachment":
      return {
        type: "attachment",
        node_id: expectString(value.node_id, "attachment.node_id"),
        asset_id: expectString(value.asset_id, "attachment.asset_id"),
      };
    case "custom":
      return {
        type: "custom",
        node_id: expectString(value.node_id, "custom.node_id"),
        namespace: expectString(value.namespace, "custom.namespace"),
        node_type: expectString(value.node_type, "custom.node_type"),
        version: expectNumber(value.version, "custom.version"),
        data: value.data as JsonValueV2,
      };
    default:
      throw new TypeError(`未知 persisted inline 类型: ${String(value.type)}`);
  }
}

export function parsePersistedContent(value: unknown): PersistedComposerContentV1 {
  if (!isObject(value)) throw new TypeError("persisted content 应为对象");
  const document = value.document as Record<string, unknown>;
  if (!isObject(document)) throw new TypeError("persisted document 应为对象");
  return {
    document: {
      version: expectNumber(document.version, "document.version"),
      blocks: (document.blocks as unknown[]).map(parsePersistedBlock),
    },
    assets: (value.assets as Record<string, unknown>[]).map((asset) => ({
      id: expectString(asset.id, "asset.id"),
      blob_hash: asset.blob_hash === undefined ? undefined : expectString(asset.blob_hash, "asset.blob_hash"),
      name: expectString(asset.name, "asset.name"),
      media_type: expectString(asset.media_type, "asset.media_type"),
      size_bytes: expectNumber(asset.size_bytes, "asset.size_bytes"),
      alt: asset.alt === undefined ? undefined : expectString(asset.alt, "asset.alt"),
      send_as_file: expectBoolean(asset.send_as_file, "asset.send_as_file"),
      availability: asset.availability === "available" || asset.availability === "missing"
        ? asset.availability
        : (() => {
            throw new TypeError(`未知 asset availability: ${String(asset.availability)}`);
          })(),
      version: expectNumber(asset.version, "asset.version"),
    })),
    references: (value.references as Record<string, unknown>[]).map((reference) => ({
      id: expectString(reference.id, "reference.id"),
      kind: expectString(reference.kind, "reference.kind"),
      label: reference.label === undefined ? undefined : expectString(reference.label, "reference.label"),
      value: reference.value as JsonValueV2,
      version: expectNumber(reference.version, "reference.version"),
    })),
  };
}

export function parsePersistedEnvelope(value: unknown): PersistedEnvelopeV1 {
  if (!isObject(value)) throw new TypeError("持久化信封应为对象");
  if (expectString(value.format, "envelope.format") !== "composer-scope") {
    throw new TypeError(`未知持久化格式: ${String(value.format)}`);
  }
  if (expectNumber(value.format_version, "envelope.format_version") !== 1) {
    throw new TypeError(`不支持的持久化格式版本: ${String(value.format_version)}`);
  }
  const payload = value.payload as Record<string, unknown>;
  if (!isObject(payload)) throw new TypeError("信封 payload 应为对象");
  const draft = payload.draft as Record<string, unknown>;
  if (!isObject(draft)) throw new TypeError("信封 draft 应为对象");
  return {
    format: "composer-scope",
    format_version: 1,
    payload: {
      scope_id: expectString(payload.scope_id, "payload.scope_id"),
      store_revision: expectNumber(payload.store_revision, "payload.store_revision"),
      draft: {
        generation_id: expectString(draft.generation_id, "draft.generation_id"),
        draft_revision: expectNumber(draft.draft_revision, "draft.draft_revision"),
        content: parsePersistedContent(draft.content),
      },
      submissions: (payload.submissions as Record<string, unknown>[]).map((submission) => ({
        message_id: expectString(submission.message_id, "submission.message_id"),
        scope_id: expectString(submission.scope_id, "submission.scope_id"),
        generation_id: expectString(submission.generation_id, "submission.generation_id"),
        content: parsePersistedContent(submission.content),
        delivery: expectString(submission.delivery, "submission.delivery") as "start" | "steer",
        status: expectString(submission.status, "submission.status") as SubmissionStatusDtoV2,
        queued_for_turn_id: submission.queued_for_turn_id === undefined
          ? undefined
          : expectString(submission.queued_for_turn_id, "submission.queued_for_turn_id"),
        attempt_id: submission.attempt_id === undefined
          ? undefined
          : expectString(submission.attempt_id, "submission.attempt_id"),
        attempts: expectNumber(submission.attempts, "submission.attempts"),
        created_at_ms: expectNumber(submission.created_at_ms, "submission.created_at_ms"),
        reason: submission.reason === undefined ? undefined : expectString(submission.reason, "submission.reason"),
        receipt: submission.receipt === undefined
          ? undefined
          : {
              message_id: expectString((submission.receipt as Record<string, unknown>).message_id, "receipt.message_id"),
              scope_id: expectString((submission.receipt as Record<string, unknown>).scope_id, "receipt.scope_id"),
              turn_id: expectString((submission.receipt as Record<string, unknown>).turn_id, "receipt.turn_id"),
            },
      })),
      active_turn_id: payload.active_turn_id === undefined
        ? undefined
        : expectString(payload.active_turn_id, "payload.active_turn_id"),
      finished_turn_ids: (payload.finished_turn_ids as unknown[]).map((turn) =>
        expectString(turn, "payload.finished_turn_ids[]"),
      ),
      pending_receipts: (payload.pending_receipts as Record<string, unknown>[]).map((pending) => ({
        message_id: expectString(pending.message_id, "pending.message_id"),
        attempt_id: pending.attempt_id === undefined
          ? undefined
          : expectString(pending.attempt_id, "pending.attempt_id"),
        result: parseDeliveryResult(pending.result),
      })),
      created_at_ms: expectNumber(payload.created_at_ms, "payload.created_at_ms"),
      updated_at_ms: expectNumber(payload.updated_at_ms, "payload.updated_at_ms"),
      extensions: payload.extensions as Record<string, JsonValueV2>,
    },
  };
}

export function parseEffectDto(value: unknown): EffectDtoV2 {
  if (!isObject(value)) throw new TypeError("effect 应为对象");
  switch (expectString(value.type, "effect.type")) {
    case "persist":
      return {
        type: "persist",
        expected_revision: expectNumber(value.expected_revision, "persist.expected_revision"),
        next_revision: expectNumber(value.next_revision, "persist.next_revision"),
        payload_format: expectString(value.payload_format, "persist.payload_format"),
        payload: expectString(value.payload, "persist.payload"),
      };
    case "deliver":
      return {
        type: "deliver",
        message_id: expectString(value.message_id, "deliver.message_id"),
        attempt_id: expectString(value.attempt_id, "deliver.attempt_id"),
        delivery: expectString(value.delivery, "deliver.delivery") as DeliveryDtoV2,
        turn_id: value.turn_id === undefined ? undefined : expectString(value.turn_id, "deliver.turn_id"),
        content: parseComposerContent(value.content),
      };
    case "schedule_timeout":
      return {
        type: "schedule_timeout",
        message_id: expectString(value.message_id, "schedule_timeout.message_id"),
        attempt_id: expectString(value.attempt_id, "schedule_timeout.attempt_id"),
        deadline_ms: expectNumber(value.deadline_ms, "schedule_timeout.deadline_ms"),
      };
    case "cancel_timeout":
      return {
        type: "cancel_timeout",
        message_id: expectString(value.message_id, "cancel_timeout.message_id"),
        attempt_id: expectString(value.attempt_id, "cancel_timeout.attempt_id"),
      };
    case "lookup":
      return { type: "lookup", message_id: expectString(value.message_id, "lookup.message_id") };
    case "cancel_all_lookups":
      return { type: "cancel_all_lookups" };
    default:
      throw new TypeError(`未知 effect 类型: ${String(value.type)}`);
  }
}
