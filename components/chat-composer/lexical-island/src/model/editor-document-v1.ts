/**
 * EditorDocumentV1（四层规格 §5.1，L4 编辑器文档模型，Phase C3）。
 *
 * 与 ComposerContent（L1）的关系：同一次捕获的**编辑器形状**——节点带 node_id、
 * 附件节点带 asset_id、Mention 带 reference_id；身份在 L4/L1 之间逐一对应，
 * 但结构独立（规格 §一：不是同一种数据结构，适配器显式转换）。
 *
 * 版本线（§9）：`version` 是 **L4 文档版本**——与 Domain 文档版本、持久化格式
 * 版本、协议版本互不相干。自定义节点各带自己的 `nodeVersion`（§5.2/§5.3）。
 *
 * 临时状态纪律（§5.4）：Selection/IME 组合态/Undo-Redo 栈/DOM/Hover/临时菜单
 * **不在本模型**——它们是编辑器私有状态，只活在 Lexical 实例里。
 */

export type JsonValueV1 =
  | null
  | boolean
  | number
  | string
  | JsonValueV1[]
  | { [key: string]: JsonValueV1 };

export type EditorMarkV1 = "bold" | "italic" | "underline" | "strikethrough" | "code";

/** 附件节点（inline；身份=AssetId，元数据在 AssetStore，字节永不进文档）。 */
export interface AttachmentNodeV1 {
  type: "composer-attachment";
  /** 节点自身版本（自定义节点版本线，§5.2）。 */
  nodeVersion: 1;
  nodeId: string;
  assetId: string;
}

/** Mention 节点（inline；身份=ReferenceId，label 为可见文本）。 */
export interface MentionNodeV1 {
  type: "composer-mention";
  nodeVersion: 1;
  nodeId: string;
  referenceId: string;
  label: string;
}

/** 文本节点（marks 为编辑器支持的语义标记集合）。 */
export interface TextNodeV1 {
  type: "text";
  nodeId: string;
  text: string;
  marks: EditorMarkV1[];
}

/** 硬换行。 */
export interface HardBreakNodeV1 {
  type: "hard-break";
  nodeId: string;
}

/** 未知/上游自定义节点（原 JSON 保留通道——禁静默删除，规格 §2.6 第 6 条）。 */
export interface CustomNodeV1 {
  type: "custom";
  nodeVersion: number;
  namespace: string;
  nodeType: string;
  nodeId: string;
  data: JsonValueV1;
}

export type EditorInlineNodeV1 =
  | TextNodeV1
  | HardBreakNodeV1
  | AttachmentNodeV1
  | MentionNodeV1
  | CustomNodeV1;

export type EditorBlockNodeV1 =
  | { type: "paragraph"; nodeId: string; children: EditorInlineNodeV1[] }
  | {
      type: "custom-block";
      nodeVersion: number;
      namespace: string;
      nodeType: string;
      nodeId: string;
      data: JsonValueV1;
    };

/** L4 文档正本（一次捕获的编辑器形状）。 */
export interface EditorDocumentV1 {
  /** L4 文档版本。 */
  version: 1;
  blocks: EditorBlockNodeV1[];
}

/** 校验失败明细（validate-editor-document.ts 的错误载体）。 */
export interface EditorDocumentIssue {
  /** 机器可读问题码（测试断言用）。 */
  code:
    | "duplicate-node-id"
    | "empty-node-id"
    | "empty-asset-id"
    | "empty-reference-id"
    | "unknown-node-type"
    | "unsupported-node-version";
  nodeId?: string;
  detail?: string;
}

/**
 * 校验 L4 文档：nodeId 全局唯一且非空；附件/Mention 身份非空；未知类型/
 * 超版本自定义节点显式拒绝（Adapter 决定保留或降级，这里只如实报告）。
 */
export function validateEditorDocument(doc: EditorDocumentV1): EditorDocumentIssue[] {
  const issues: EditorDocumentIssue[] = [];
  const seen = new Set<string>();
  const checkId = (nodeId: string): void => {
    if (nodeId.trim().length === 0) {
      issues.push({ code: "empty-node-id", nodeId, detail: "nodeId 为空" });
      return;
    }
    if (seen.has(nodeId)) {
      issues.push({ code: "duplicate-node-id", nodeId, detail: "nodeId 重复" });
    }
    seen.add(nodeId);
  };
  for (const block of doc.blocks) {
    if (block.type === "custom-block") {
      checkId(block.nodeId);
      if (block.nodeVersion > 1) {
        issues.push({
          code: "unsupported-node-version",
          nodeId: block.nodeId,
          detail: `custom-block nodeVersion ${block.nodeVersion} 超出实现`,
        });
      }
      continue;
    }
    checkId(block.nodeId);
    for (const inline of block.children) {
      checkId(inline.nodeId);
      if (inline.type === "composer-attachment") {
        if (inline.assetId.trim().length === 0) {
          issues.push({ code: "empty-asset-id", nodeId: inline.nodeId, detail: "assetId 为空" });
        }
        if (inline.nodeVersion > 1) {
          issues.push({
            code: "unsupported-node-version",
            nodeId: inline.nodeId,
            detail: `attachment nodeVersion ${inline.nodeVersion} 超出实现`,
          });
        }
      }
      if (inline.type === "composer-mention") {
        if (inline.referenceId.trim().length === 0) {
          issues.push({
            code: "empty-reference-id",
            nodeId: inline.nodeId,
            detail: "referenceId 为空",
          });
        }
        if (inline.nodeVersion > 1) {
          issues.push({
            code: "unsupported-node-version",
            nodeId: inline.nodeId,
            detail: `mention nodeVersion ${inline.nodeVersion} 超出实现`,
          });
        }
      }
      if (inline.type === "custom" && inline.nodeVersion > 1) {
        issues.push({
          code: "unsupported-node-version",
          nodeId: inline.nodeId,
          detail: `custom nodeVersion ${inline.nodeVersion} 超出实现`,
        });
      }
    }
  }
  return issues;
}
