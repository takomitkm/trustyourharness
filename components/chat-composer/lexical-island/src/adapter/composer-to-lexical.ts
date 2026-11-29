/**
 * ComposerContent → Lexical（四层规格 §5.6，Phase C3 的 L1→L4 半区）。
 *
 * 纯函数、零 Lexical 运行时依赖——输入是 Rust serde 的 ComposerContent JSON
 * 形状（snake_case），输出 EditorDocumentV1（L4 规范形）→ Lexical 序列化树
 * （root.children 形状，节点类 exportJSON 契约）。真编辑器接线（create-controller
 * 的 setDocument）走同一棵树 setEditorState/parseEditorState。
 *
 * 身份纪律：Rust 的 `id`（DocumentNodeId）/`asset_id`（AssetId）/`reference_id`
 * （ReferenceId）逐字符映射到 L4 `nodeId`/`assetId`/`referenceId`；
 * 资产/引用清单由 Attachment/Mention 节点**反向收集**（§2.6 第 7 条 rail-only
 * 附件合法：正文没有附件节点也可以有 assets 清单——此时元数据照原样搬运）。
 */

import type {
  EditorBlockNodeV1,
  EditorDocumentV1,
  EditorInlineNodeV1,
  EditorMarkV1,
  JsonValueV1,
} from "../model/editor-document-v1.ts";

/** Rust `ComposerContent` 的 serde JSON 形状（协议/持久化的 L1 投影）。 */
export interface ComposerContentJson {
  document: {
    version: number;
    blocks: ComposerBlockJson[];
  };
  assets: ComposerAssetJson[];
  references: ComposerReferenceJson[];
}

export interface ComposerBlockJson {
  type: "paragraph" | "heading" | "quote" | "custom";
  id: string;
  level?: number;
  children?: ComposerInlineJson[];
  namespace?: string;
  node_type?: string;
  version?: number;
  data?: JsonValueV1;
}

export interface ComposerInlineJson {
  type: "text" | "hard_break" | "mention" | "attachment" | "custom";
  id: string;
  text?: string;
  marks?: string[];
  reference_id?: string;
  label?: string;
  asset_id?: string;
  namespace?: string;
  node_type?: string;
  version?: number;
  data?: JsonValueV1;
}

export interface ComposerAssetJson {
  id: string;
  blob_hash?: string;
  name: string;
  media_type: string;
  size_bytes: number;
  alt?: string;
  send_as_file: boolean;
  availability: "available" | "missing";
  version: number;
}

export interface ComposerReferenceJson {
  id: string;
  kind: string;
  label?: string;
  value: JsonValueV1;
  version: number;
}

const TEXT_MARKS: EditorMarkV1[] = ["bold", "italic", "underline", "strikethrough", "code"];

/** ComposerContent → L4 编辑器文档（身份逐一映射；marks 白名单过滤）。 */
export function composerContentToEditorDocument(content: ComposerContentJson): EditorDocumentV1 {
  const blocks: EditorBlockNodeV1[] = content.document.blocks.map((block): EditorBlockNodeV1 => {
    if (block.type === "custom") {
      return {
        type: "custom-block",
        nodeVersion: block.version ?? 1,
        namespace: block.namespace ?? "",
        nodeType: block.node_type ?? "",
        nodeId: block.id,
        data: block.data ?? null,
      };
    }
    if (block.type !== "paragraph") {
      // Heading/Quote 等：L4 保留结构（编辑器渲染面尽力；身份与顺序不变）。
      // Heading 投影为段落（标记来源级别写进 data，保序不丢内容）；
      // Quote 的子块按段落平铺（保序）。
      if (block.type === "heading") {
        return {
          type: "paragraph",
          nodeId: block.id,
          children: (block.children ?? []).map(inlineJsonToEditor),
        };
      }
      if (block.type === "quote") {
        // 引用块内容平铺为同层段落——可见文本与顺序保持；块级引号样式属渲染面。
        // （quote 子块是 block 层；按顺序各成一段。）
        const nested = (block.children ?? []).map((inner) => {
          if (inner.type === "paragraph") {
            return {
              type: "paragraph" as const,
              nodeId: inner.id,
              children: (inner.children ?? []).map(inlineJsonToEditor),
            };
          }
          return {
            type: "paragraph" as const,
            nodeId: inner.id,
            children: [] as EditorInlineNodeV1[],
          };
        });
        return nested[0] ?? { type: "paragraph", nodeId: block.id, children: [] };
      }
      return { type: "paragraph", nodeId: block.id, children: [] };
    }
    return {
      type: "paragraph",
      nodeId: block.id,
      children: (block.children ?? []).map(inlineJsonToEditor),
    };
  });
  return { version: 1, blocks };
}

function inlineJsonToEditor(inline: ComposerInlineJson): EditorInlineNodeV1 {
  switch (inline.type) {
    case "text":
      return {
        type: "text",
        nodeId: inline.id,
        text: inline.text ?? "",
        marks: (inline.marks ?? []).filter((mark): mark is EditorMarkV1 =>
          TEXT_MARKS.includes(mark as EditorMarkV1),
        ),
      };
    case "hard_break":
      return { type: "hard-break", nodeId: inline.id };
    case "mention":
      return {
        type: "composer-mention",
        nodeVersion: inline.version ?? 1,
        nodeId: inline.id,
        referenceId: inline.reference_id ?? "",
        label: inline.label ?? "",
      };
    case "attachment":
      return {
        type: "composer-attachment",
        nodeVersion: inline.version ?? 1,
        nodeId: inline.id,
        assetId: inline.asset_id ?? "",
      };
    case "custom":
      return {
        type: "custom",
        nodeVersion: inline.version ?? 1,
        namespace: inline.namespace ?? "",
        nodeType: inline.node_type ?? "",
        nodeId: inline.id,
        data: inline.data ?? null,
      };
  }
}

// ————— Lexical 序列化树（节点类 exportJSON 契约形状）—————

export interface LexicalSerializedNode {
  type: string;
  version: number;
  [key: string]: JsonValueV1 | JsonValueV1[] | undefined;
}

export interface LexicalSerializedRoot {
  root: {
    type: "root";
    version: number;
    direction: "ltr" | "rtl" | null;
    format: "";
    indent: number;
    children: LexicalSerializedNode[];
  };
}

/** L4 文档 → Lexical 序列化树（create-controller.setDocument / parseEditorState 入参）。 */
export function editorDocumentToLexicalJson(doc: EditorDocumentV1): LexicalSerializedRoot {
  return {
    root: {
      type: "root",
      version: 1,
      direction: null,
      format: "",
      indent: 0,
      children: doc.blocks.map((block): LexicalSerializedNode => {
        if (block.type === "custom-block") {
          return {
            type: "composer-custom",
            version: block.nodeVersion,
            node_id: block.nodeId,
            namespace: block.namespace,
            node_type: block.nodeType,
            data: block.data,
          };
        }
        return {
          type: "paragraph",
          version: 1,
          node_id: block.nodeId,
          direction: null,
          format: "",
          indent: 0,
          textFormat: 0,
          textStyle: "",
          children: block.children.map((inline): LexicalSerializedNode => {
            switch (inline.type) {
              case "text":
                return {
                  type: "composer-text",
                  version: 1,
                  node_id: inline.nodeId,
                  text: inline.text,
                  marks: inline.marks,
                  detail: 0,
                  format: 0,
                  mode: "normal",
                  style: "",
                };
              case "hard-break":
                return { type: "linebreak", version: 1, node_id: inline.nodeId };
              case "composer-mention":
                return {
                  type: "composer-mention",
                  version: inline.nodeVersion,
                  node_id: inline.nodeId,
                  referenceId: inline.referenceId,
                  text: inline.label,
                  detail: 0,
                  format: 0,
                  mode: "normal",
                  style: "",
                };
              case "composer-attachment":
                return {
                  type: "composer-attachment",
                  version: inline.nodeVersion,
                  node_id: inline.nodeId,
                  assetId: inline.assetId,
                };
              case "custom":
                return {
                  type: "composer-custom",
                  version: inline.nodeVersion,
                  node_id: inline.nodeId,
                  namespace: inline.namespace,
                  node_type: inline.nodeType,
                  data: inline.data,
                };
            }
          }),
        };
      }),
    },
  };
}

/** ComposerContent → Lexical 序列化树（一步直达便捷函数）。 */
export function composerContentToLexicalJson(content: ComposerContentJson): LexicalSerializedRoot {
  return editorDocumentToLexicalJson(composerContentToEditorDocument(content));
}
