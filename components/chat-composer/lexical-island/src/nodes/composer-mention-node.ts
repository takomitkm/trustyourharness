/**
 * ComposerMentionNode：inline Mention 节点（四层规格 §5.3，Phase C3）。
 *
 * 身份=ReferenceId（引用不简化为文本）；可见文本=label。继承 TextNode 使
 * label 天然参与文本流（光标/选区/删除语义与普通文本一致）。
 * exportJSON：`{type, version: 1, referenceId, label}`。
 */

import {
  type EditorConfig,
  type LexicalNode,
  type SerializedTextNode,
  type Spread,
  TextNode,
} from "lexical";

export type SerializedComposerMentionNode = Spread<
  { referenceId: string; nodeVersion: 1 },
  SerializedTextNode
>;

export class ComposerMentionNode extends TextNode {
  __referenceId: string;

  static getType(): string {
    return "composer-mention";
  }

  static clone(node: ComposerMentionNode): ComposerMentionNode {
    return new ComposerMentionNode(node.__text, node.__referenceId, node.__key);
  }

  static importJSON(serialized: SerializedComposerMentionNode): ComposerMentionNode {
    return $createComposerMentionNode(serialized.referenceId, serialized.text);
  }

  exportJSON(): SerializedComposerMentionNode {
    return {
      ...super.exportJSON(),
      type: "composer-mention",
      nodeVersion: 1,
      referenceId: this.__referenceId,
      // label 即 __text（TextNode 的文本字段）；显式落 JSON 便于跨语言对拍。
      label: this.__text,
    } as SerializedComposerMentionNode;
  }

  constructor(label: string, referenceId: string, key?: string) {
    super(label, key);
    this.__referenceId = referenceId;
  }

  getReferenceId(): string {
    return this.__referenceId;
  }

  createDOM(config: EditorConfig): HTMLElement {
    const dom = super.createDOM(config);
    dom.setAttribute("data-composer-mention", this.__referenceId);
    dom.classList.add("composer-mention");
    return dom;
  }
}

export function $createComposerMentionNode(
  referenceId: string,
  label: string,
): ComposerMentionNode {
  return new ComposerMentionNode(label, referenceId);
}

export function $isComposerMentionNode(
  node: LexicalNode | null | undefined,
): node is ComposerMentionNode {
  return node instanceof ComposerMentionNode;
}
