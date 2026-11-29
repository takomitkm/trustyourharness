/**
 * L4 文档校验出口（Phase C3；任务 C3 的 validate-editor-document.ts 位置）。
 *
 * - `validateEditorDocument`：模型层校验（nodeId 唯一/身份非空/版本上限）——
 *   定义在 model/editor-document-v1.ts，此处再出口；
 * - `assertValidEditorDocument`：转换链里的强制闸门（issues 非空即抛）；
 * - `validateLexicalNodeTree`：Lexical 序列化树面校验（未知类型发现）。
 */

import { validateEditorDocument, type EditorDocumentIssue, type EditorDocumentV1 } from "../model/editor-document-v1.ts";
import { LexicalAdapterError, type LexicalNodeJson } from "./lexical-to-composer.ts";

export { validateEditorDocument };
export type { EditorDocumentIssue };

/** 强制闸门：校验不过直接抛（Adapter 链路用）。 */
export function assertValidEditorDocument(doc: EditorDocumentV1): void {
  const issues = validateEditorDocument(doc);
  if (issues.length > 0) {
    throw new LexicalAdapterError(
      "validation-failed",
      `L4 文档校验失败: ${issues
        .map((issue) => `${issue.code}(${issue.nodeId ?? ""})`)
        .join("；")}`,
    );
  }
}

/** Lexical 序列化树面校验：收集未知节点类型（不抛，只报告——保留/拒绝由调用方定）。 */
export function validateLexicalNodeTree(root: LexicalNodeJson): EditorDocumentIssue[] {
  const issues: EditorDocumentIssue[] = [];
  const KNOWN_TYPES = new Set([
    "paragraph",
    "root",
    "linebreak",
    "text",
    "composer-text",
    "composer-attachment",
    "composer-mention",
    "composer-custom",
  ]);
  const walk = (node: LexicalNodeJson): void => {
    if (!KNOWN_TYPES.has(String(node.type))) {
      issues.push({
        code: "unknown-node-type",
        nodeId: typeof node.node_id === "string" ? node.node_id : undefined,
        detail: `未知节点类型 ${String(node.type)}`,
      });
    }
    for (const child of node.children ?? []) {
      walk(child);
    }
  };
  for (const node of root.children ?? []) {
    walk(node);
  }
  return issues;
}
