/**
 * ComposerAttachmentNode：inline 附件节点（四层规格 §5.2，Phase C3）。
 *
 * 身份=AssetId（会话级逻辑身份，非内容哈希）；元数据在 AssetStore（Phase C4），
 * Blob 字节在宿主——节点只携带身份（§3.4：字节永不进文档/协议）。
 * exportJSON 即 Lexical JSON 契约形状：`{type, version: 1, assetId}`。
 */

import {
  type EditorConfig,
  type LexicalEditor,
  type LexicalNode,
  type SerializedDecoratorNode,
  type Spread,
  DecoratorNode,
} from "lexical";

export type SerializedComposerAttachmentNode = Spread<
  { assetId: string },
  SerializedDecoratorNode
>;

export class ComposerAttachmentNode extends DecoratorNode<null> {
  __assetId: string;

  static getType(): string {
    return "composer-attachment";
  }

  static clone(node: ComposerAttachmentNode): ComposerAttachmentNode {
    return new ComposerAttachmentNode(node.__assetId, node.__key);
  }

  static importJSON(serialized: SerializedComposerAttachmentNode): ComposerAttachmentNode {
    return $createComposerAttachmentNode(serialized.assetId);
  }

  exportJSON(): SerializedComposerAttachmentNode {
    return {
      ...super.exportJSON(),
      type: "composer-attachment",
      version: 1,
      assetId: this.__assetId,
    };
  }

  constructor(assetId: string, key?: string) {
    super(key);
    this.__assetId = assetId;
  }

  getAssetId(): string {
    return this.__assetId;
  }

  createDOM(_config: EditorConfig, _editor: LexicalEditor): HTMLElement {
    const dom = document.createElement("span");
    dom.setAttribute("data-composer-attachment", this.__assetId);
    dom.setAttribute("data-testid", `attachment-${this.__assetId}`);
    dom.textContent = `📎 ${this.__assetId}`;
    return dom;
  }

  updateDOM(_prev: SerializedComposerAttachmentNode, _dom: HTMLElement): boolean {
    // assetId 不可变（身份）；元数据展示由 AssetStore 订阅面负责。
    return false;
  }

  decorate(): null {
    return null;
  }
}

export function $createComposerAttachmentNode(assetId: string): ComposerAttachmentNode {
  return new ComposerAttachmentNode(assetId);
}

export function $isComposerAttachmentNode(
  node: LexicalNode | null | undefined,
): node is ComposerAttachmentNode {
  return node instanceof ComposerAttachmentNode;
}
