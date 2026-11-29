/**
 * Lexical → ComposerContent（四层规格 §5.6，Phase C3 的 L4→L1 半区）。
 *
 * 纯函数、零 Lexical 运行时依赖：输入 Lexical 序列化树（editor.getEditorState()
 * .toJSON() 的 root.children，节点类 exportJSON 契约），输出
 * `ComposerContentJson`（Rust serde 形状）。
 *
 * 纪律（任务 C3）：
 * - 未知节点**明确拒绝**（`LexicalAdapterError::UnknownNode`）——禁静默删除
 *   （规格 §2.6 第 6 条；Adapter 层在 `unknownNodes:"keep"` 选项下以 custom
 *   保留，缺省严格）；
 * - 资产/引用清单由节点**反向收集**：attachment 节点→AssetDescriptor（元数据经
 *   `assetMetaResolver` 恢复，恢复不到 → Missing + 空元数据，**不编造**）；
 *   mention 节点→ReferenceDescriptor（kind="unresolved"、value=null，身份保留）；
 * - 校验（nodeId 唯一/身份非空）走 validate-editor-document，issues 非空即抛。
 */

import type {
  EditorBlockNodeV1,
  EditorDocumentV1,
  EditorInlineNodeV1,
  EditorMarkV1,
  JsonValueV1,
} from "../model/editor-document-v1.ts";
import { validateEditorDocument } from "../model/editor-document-v1.ts";
import type {
  ComposerAssetJson,
  ComposerBlockJson,
  ComposerContentJson,
  ComposerInlineJson,
  ComposerReferenceJson,
} from "./composer-to-lexical.ts";

export class LexicalAdapterError extends TypeError {
  readonly code:
    | "unknown-node-type"
    | "unsupported-node-version"
    | "invalid-shape"
    | "validation-failed";

  constructor(
    code: "unknown-node-type" | "unsupported-node-version" | "invalid-shape" | "validation-failed",
    message: string,
  ) {
    super(message);
    this.code = code;
  }
}

export interface LexicalAdapterOptions {
  /** "reject"（缺省）：未知类型抛错；"keep"：包成 custom 保留原 JSON。 */
  unknownNodes?: "reject" | "keep";
  /** AssetStore 元数据恢复钩子：AssetId → 已知元数据（None=Missing，不编造）。 */
  assetMetaResolver?: (assetId: string) => AssetMetaInput | undefined;
  /** 引用结构化恢复钩子：ReferenceId → 已知详情（None=unresolved，身份保留）。 */
  referenceResolver?: (referenceId: string) => ReferenceDetailInput | undefined;
}

export interface AssetMetaInput {
  name: string;
  media_type: string;
  size_bytes: number;
  alt?: string;
  send_as_file?: boolean;
  blob_hash?: string;
}

export interface ReferenceDetailInput {
  kind: string;
  label?: string;
  value: JsonValueV1;
}

interface LexicalNodeJson {
  type: string;
  version?: number;
  children?: LexicalNodeJson[];
  [key: string]: JsonValueV1 | JsonValueV1[] | undefined;
}

/** Lexical 序列化树 → L4 文档（含逐节点问题收集）。 */
export function lexicalJsonToEditorDocument(
  root: LexicalNodeJson,
  options: LexicalAdapterOptions = {},
): EditorDocumentV1 {
  const unknown = options.unknownNodes ?? "reject";
  const blocks: EditorBlockNodeV1[] = [];
  for (const node of root.children ?? []) {
    switch (node.type) {
      case "paragraph": {
        blocks.push({
          type: "paragraph",
          nodeId: expectNodeId(node),
          children: (node.children ?? []).map((inline) =>
            lexicalInlineToEditor(inline, options),
          ),
        });
        break;
      }
      case "composer-custom": {
        blocks.push({
          type: "custom-block",
          nodeVersion: expectVersion(node),
          namespace: typeof node.namespace === "string" ? node.namespace : "",
          nodeType: typeof node.node_type === "string" ? node.node_type : "",
          nodeId: expectNodeId(node),
          data: (node.data ?? null) as JsonValueV1,
        });
        break;
      }
      default:
        if (unknown === "keep") {
          blocks.push({
            type: "custom-block",
            nodeVersion: 1,
            namespace: "lexical",
            nodeType: String(node.type),
            nodeId: expectNodeId(node),
            data: node as unknown as JsonValueV1,
          });
        } else {
          throw new LexicalAdapterError(
            "unknown-node-type",
            `未知块级节点类型: ${String(node.type)}（未知节点保留或明确拒绝；缺省拒绝）`,
          );
        }
    }
  }
  const doc: EditorDocumentV1 = { version: 1, blocks };
  const issues = validateEditorDocument(doc);
  if (issues.length > 0) {
    throw new LexicalAdapterError(
      "validation-failed",
      `L4 文档校验失败: ${issues
        .map((issue) => `${issue.code}(${issue.nodeId ?? ""})`)
        .join("；")}`,
    );
  }
  return doc;
}

function lexicalInlineToEditor(
  node: LexicalNodeJson,
  options: LexicalAdapterOptions,
): EditorInlineNodeV1 {
  const unknown = options.unknownNodes ?? "reject";
  switch (node.type) {
    case "composer-text":
      return {
        type: "text",
        nodeId: expectNodeId(node),
        text: typeof node.text === "string" ? node.text : "",
        marks: Array.isArray(node.marks) ? (node.marks as EditorMarkV1[]) : [],
      };
    case "linebreak":
      return { type: "hard-break", nodeId: expectNodeId(node) };
    case "composer-mention": {
      const version = expectVersion(node);
      return {
        type: "composer-mention",
        nodeVersion: version,
        nodeId: expectNodeId(node),
        referenceId: typeof node.referenceId === "string" ? node.referenceId : "",
        label: typeof node.text === "string" ? node.text : "",
      };
    }
    case "composer-attachment":
      return {
        type: "composer-attachment",
        nodeVersion: expectVersion(node),
        nodeId: expectNodeId(node),
        assetId: typeof node.assetId === "string" ? node.assetId : "",
      };
    case "composer-custom":
      return {
        type: "custom",
        nodeVersion: expectVersion(node),
        namespace: typeof node.namespace === "string" ? node.namespace : "",
        nodeType: typeof node.node_type === "string" ? node.node_type : "",
        nodeId: expectNodeId(node),
        data: (node.data ?? null) as JsonValueV1,
      };
    default:
      if (unknown === "keep") {
        return {
          type: "custom",
          nodeVersion: 1,
          namespace: "lexical",
          nodeType: String(node.type),
          nodeId: expectNodeId(node),
          data: node as unknown as JsonValueV1,
        };
      }
      throw new LexicalAdapterError(
        "unknown-node-type",
        `未知 inline 节点类型: ${String(node.type)}（缺省明确拒绝）`,
      );
  }
}

function expectNodeId(node: LexicalNodeJson): string {
  if (typeof node.node_id !== "string" || node.node_id.trim().length === 0) {
    throw new LexicalAdapterError(
      "invalid-shape",
      `节点缺少非空 node_id（type=${String(node.type)}）`,
    );
  }
  return node.node_id;
}

function expectVersion(node: LexicalNodeJson): number {
  if (typeof node.version !== "number") {
    throw new LexicalAdapterError(
      "unsupported-node-version",
      `自定义节点缺 version（type=${String(node.type)}）`,
    );
  }
  return node.version;
}

// ————— L4 → ComposerContent（Rust serde 形状）—————

/** EditorDocumentV1 → ComposerContent（资产/引用清单反向收集 + resolver 恢复）。 */
export function editorDocumentToComposerContent(
  doc: EditorDocumentV1,
  options: LexicalAdapterOptions = {},
): ComposerContentJson {
  const assets: ComposerAssetJson[] = [];
  const references: ComposerReferenceJson[] = [];
  const seenAssets = new Set<string>();
  const seenReferences = new Set<string>();
  const collect = (inline: EditorInlineNodeV1): void => {
    if (inline.type === "composer-attachment" && !seenAssets.has(inline.assetId)) {
      seenAssets.add(inline.assetId);
      const meta = options.assetMetaResolver?.(inline.assetId);
      assets.push({
        id: inline.assetId,
        blob_hash: meta?.blob_hash,
        name: meta?.name ?? "",
        media_type: meta?.media_type ?? "",
        size_bytes: meta?.size_bytes ?? 0,
        alt: meta?.alt,
        send_as_file: meta?.send_as_file ?? false,
        availability: meta ? "available" : "missing",
        version: 1,
      });
    }
    if (inline.type === "composer-mention" && !seenReferences.has(inline.referenceId)) {
      seenReferences.add(inline.referenceId);
      const detail = options.referenceResolver?.(inline.referenceId);
      references.push({
        id: inline.referenceId,
        kind: detail?.kind ?? "unresolved",
        label: inline.label.length > 0 ? inline.label : detail?.label,
        value: detail?.value ?? null,
        version: 1,
      });
    }
  };
  const collectBlock = (block: EditorBlockNodeV1): ComposerBlockJson => {
    if (block.type === "custom-block") {
      return {
        type: "custom",
        id: block.nodeId,
        namespace: block.namespace,
        node_type: block.nodeType,
        version: block.nodeVersion,
        data: block.data,
      };
    }
    for (const inline of block.children) {
      collect(inline);
    }
    return {
      type: "paragraph",
      id: block.nodeId,
      children: block.children.map((inline): ComposerInlineJson => {
        switch (inline.type) {
          case "text":
            return {
              type: "text",
              id: inline.nodeId,
              text: inline.text,
              marks: inline.marks,
            };
          case "hard-break":
            return { type: "hard_break", id: inline.nodeId };
          case "composer-mention":
            return {
              type: "mention",
              id: inline.nodeId,
              reference_id: inline.referenceId,
              label: inline.label,
            };
          case "composer-attachment":
            return { type: "attachment", id: inline.nodeId, asset_id: inline.assetId };
          case "custom":
            return {
              type: "custom",
              id: inline.nodeId,
              namespace: inline.namespace,
              node_type: inline.nodeType,
              version: inline.nodeVersion,
              data: inline.data,
            };
        }
      }),
    };
  };
  return {
    document: {
      version: 1,
      blocks: doc.blocks.map(collectBlock),
    },
    assets,
    references,
  };
}

/** Lexical 序列化树 → ComposerContent（两步便捷函数；校验在 L4 层强制）。 */
export function lexicalJsonToComposerContent(
  root: LexicalNodeJson,
  options: LexicalAdapterOptions = {},
): ComposerContentJson {
  return editorDocumentToComposerContent(
    lexicalJsonToEditorDocument(root, options),
    options,
  );
}
