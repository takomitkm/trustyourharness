/**
 * C3 Lexical Adapter 往返验证（node --test headless；纯序列化面，无需 DOM）。
 *
 * 核心断言（任务 C3）：Lexical → ComposerContent → Lexical 规范化后
 * **用户可见内容、节点顺序、附件和引用身份一致**。
 */

import { test } from "node:test";
import assert from "node:assert/strict";
import { composerContentToLexicalJson } from "../src/adapter/composer-to-lexical.ts";
import {
  LexicalAdapterError,
  lexicalJsonToComposerContent,
  type LexicalNodeJson,
} from "../src/adapter/lexical-to-composer.ts";
import { validateEditorDocument } from "../src/model/editor-document-v1.ts";
import type { ComposerContentJson } from "../src/adapter/composer-to-lexical.ts";

function canonical(value: unknown): string {
  return JSON.stringify(sortDeep(value));
}

function sortDeep(value: unknown): unknown {
  if (Array.isArray(value)) return value.map(sortDeep);
  if (typeof value === "object" && value !== null) {
    const out: Record<string, unknown> = {};
    for (const key of Object.keys(value as Record<string, unknown>).sort()) {
      out[key] = sortDeep((value as Record<string, unknown>)[key]);
    }
    return out;
  }
  return value;
}

/** 富文本样本（多段+粗体+附件 inline+Mention；镜像 Rust serde 形状）。 */
function richContent(): ComposerContentJson {
  return {
    document: {
      version: 1,
      blocks: [
        {
          type: "paragraph",
          id: "n0",
          children: [
            { type: "text", id: "n0:t0", text: "看这张图", marks: ["bold"] },
            { type: "attachment", id: "n0:a0", asset_id: "asset-001" },
          ],
        },
        {
          type: "paragraph",
          id: "n1",
          children: [
            { type: "text", id: "n1:t0", text: "参照 ", marks: [] },
            {
              type: "mention",
              id: "n1:m0",
              reference_id: "ref-001",
              label: "main.rs:L20",
            },
          ],
        },
        { type: "paragraph", id: "n2", children: [{ type: "text", id: "n2:t0", text: "引用块", marks: ["italic"] }] },
      ],
    },
    assets: [
      {
        id: "asset-001",
        blob_hash: "sha256:abc",
        name: "diagram.png",
        media_type: "image/png",
        size_bytes: 2048,
        alt: "架构图",
        send_as_file: false,
        availability: "available",
        version: 1,
      },
    ],
    references: [
      {
        id: "ref-001",
        kind: "code-comment",
        label: "main.rs:L20",
        value: { path: "src/main.rs", line: 20 },
        version: 1,
      },
    ],
  };
}

const resolver = (assetId: string) =>
  assetId === "asset-001"
    ? {
        name: "diagram.png",
        media_type: "image/png",
        size_bytes: 2048,
        alt: "架构图",
        send_as_file: false,
        blob_hash: "sha256:abc",
      }
    : undefined;

const referenceResolver = (referenceId: string) =>
  referenceId === "ref-001"
    ? { kind: "code-comment", label: "main.rs:L20", value: { path: "src/main.rs", line: 20 } }
    : undefined;

test("往返恒等：内容 → Lexical 树 → 内容（身份/文本/顺序/元数据一致）", () => {
  const original = richContent();
  const lexical = composerContentToLexicalJson(original);
  const back = lexicalJsonToComposerContent(
    lexical.root as unknown as LexicalNodeJson,
    { assetMetaResolver: resolver, referenceResolver },
  );
  assert.equal(
    canonical(back),
    canonical(original),
    `往返不等：\n原 ${canonical(original)}\n回 ${canonical(back)}`,
  );
});

test("两步便捷函数与一步一致（L4 中间形透明）", () => {
  const original = richContent();
  const lexical = composerContentToLexicalJson(original);
  const back = lexicalJsonToComposerContent(lexical.root as unknown as LexicalNodeJson, {
    assetMetaResolver: resolver,
    referenceResolver,
  });
  assert.equal(canonical(back), canonical(original));
});

test("未知节点类型缺省明确拒绝（禁静默删除）", () => {
  const tree: LexicalNodeJson = {
    type: "root",
    children: [
      {
        type: "paragraph",
        node_id: "n0",
        children: [{ type: "vendor-widget", node_id: "n0:w", data: { rows: 2 } }],
      },
    ],
  };
  assert.throws(
    () => lexicalJsonToComposerContent(tree),
    (error: unknown) =>
      error instanceof LexicalAdapterError && error.code === "unknown-node-type",
  );
  // keep 模式：包成 custom 保留原 JSON（身份可追溯）。
  const kept = lexicalJsonToComposerContent(tree, { unknownNodes: "keep" });
  const inline = (kept.document.blocks[0] as { children: Array<{ type: string }> }).children[0];
  assert.equal(inline.type, "custom");
});

test("空 assetId 的附件节点在 L4 校验即失败（validation-failed）", () => {
  const tree: LexicalNodeJson = {
    type: "root",
    children: [
      {
        type: "paragraph",
        node_id: "n0",
        children: [{ type: "composer-attachment", node_id: "n0:a", version: 1, assetId: "  " }],
      },
    ],
  };
  assert.throws(
    () => lexicalJsonToComposerContent(tree),
    (error: unknown) =>
      error instanceof LexicalAdapterError && error.code === "validation-failed",
  );
});

test("重复 nodeId 在 L4 校验即失败", () => {
  const tree: LexicalNodeJson = {
    type: "root",
    children: [
      {
        type: "paragraph",
        node_id: "n0",
        children: [
          { type: "composer-text", node_id: "n0:t0", text: "a", marks: [] },
          { type: "composer-text", node_id: "n0:t0", text: "b", marks: [] },
        ],
      },
    ],
  };
  assert.throws(
    () => lexicalJsonToComposerContent(tree),
    (error: unknown) =>
      error instanceof LexicalAdapterError && error.code === "validation-failed",
  );
});

test("无 resolver 的附件 → Missing + 身份保留（不编造元数据）", () => {
  const original = richContent();
  const lexical = composerContentToLexicalJson(original);
  const back = lexicalJsonToComposerContent(lexical.root as unknown as LexicalNodeJson);
  assert.equal(back.assets[0].id, "asset-001");
  assert.equal(back.assets[0].availability, "missing");
  assert.equal(back.assets[0].name, "", "元数据缺失不得编造");
  // 引用：身份保留 + unresolved（详情丢失不编造）。
  assert.equal(back.references[0].id, "ref-001");
  assert.equal(back.references[0].kind, "unresolved");
  assert.equal(back.references[0].value, null);
  // Mention 的 label 在正文 inline 上保留（可见文本不变）。
  const mentionInline = (back.document.blocks[1] as { children: Array<Record<string, unknown>> })
    .children[1];
  assert.equal(mentionInline.type, "mention");
  assert.equal(mentionInline.label, "main.rs:L20");
});

test("L4 校验器直接对模型报告问题（validateEditorDocument 可独立用）", () => {
  const doc = {
    version: 1 as const,
    blocks: [
      {
        type: "paragraph" as const,
        nodeId: "n0",
        children: [{ type: "text" as const, nodeId: "n0:t0", text: "", marks: [] }],
      },
      {
        type: "paragraph" as const,
        nodeId: "n0",
        children: [],
      },
    ],
  };
  const issues = validateEditorDocument(doc);
  assert.ok(
    issues.some((issue) => issue.code === "duplicate-node-id"),
    `期望 duplicate-node-id，得到 ${JSON.stringify(issues)}`,
  );
});
