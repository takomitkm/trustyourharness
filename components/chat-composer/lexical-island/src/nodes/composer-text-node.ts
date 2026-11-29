/**
 * ComposerTextNode：携带语义 marks 的 Lexical 文本节点（Phase C3）。
 *
 * marks 存进节点自身 JSON（exportJSON/importJSON）——**不走 Lexical format 位**：
 * 数据保真优先于渲染，格式位与语义标记的映射由 createDOM 渲染面尽力呈现；
 * 往返（Lexical→ComposerContent→Lexical）以 marks 数组恒等为验收。
 */

import {
  type EditorConfig,
  type LexicalNode,
  type SerializedTextNode,
  type Spread,
  TextNode,
} from "lexical";
import type { EditorMarkV1 } from "../model/editor-document-v1.ts";

export type SerializedComposerTextNode = Spread<
  { marks: EditorMarkV1[]; nodeVersion: 1 },
  SerializedTextNode
>;

const ALL_MARKS: EditorMarkV1[] = ["bold", "italic", "underline", "strikethrough", "code"];

export class ComposerTextNode extends TextNode {
  __marks: EditorMarkV1[] = [];

  static getType(): string {
    return "composer-text";
  }

  static clone(node: ComposerTextNode): ComposerTextNode {
    const clone = new ComposerTextNode(node.__text, node.__key);
    clone.__marks = [...node.__marks];
    return clone;
  }

  static importJSON(serialized: SerializedComposerTextNode): ComposerTextNode {
    const node = $createComposerTextNode(serialized.text, serialized.marks ?? []);
    return node;
  }

  exportJSON(): SerializedComposerTextNode {
    return {
      ...super.exportJSON(),
      type: "composer-text",
      version: 1,
      marks: [...this.__marks],
    } as SerializedComposerTextNode;
  }

  createDOM(config: EditorConfig): HTMLElement {
    const dom = super.createDOM(config);
    // 渲染面尽力呈现语义标记（数据保真在 __marks，不在 format 位）。
    if (this.__marks.includes("bold")) dom.style.fontWeight = "700";
    if (this.__marks.includes("italic")) dom.style.fontStyle = "italic";
    if (this.__marks.includes("underline")) dom.style.textDecoration = "underline";
    if (this.__marks.includes("strikethrough")) dom.style.textDecoration = "line-through";
    if (this.__marks.includes("code")) dom.style.fontFamily = "monospace";
    return dom;
  }

  updateDOM(prev: SerializedComposerTextNode, dom: HTMLElement, config: EditorConfig): boolean {
    // marks 变化时重建 DOM（简单且足够；E2E 不依赖增量 DOM 更新）。
    const marksChanged =
      JSON.stringify(prev.marks ?? []) !== JSON.stringify(this.__marks);
    if (marksChanged) return false;
    return super.updateDOM(prev, dom, config);
  }

  getMarks(): EditorMarkV1[] {
    return [...this.__marks];
  }

  setMarks(marks: EditorMarkV1[]): this {
    const self = this.getWritable();
    self.__marks = marks.filter((mark) => ALL_MARKS.includes(mark));
    return self;
  }
}

export function $createComposerTextNode(
  text: string,
  marks: EditorMarkV1[] = [],
): ComposerTextNode {
  const node = new ComposerTextNode(text);
  node.setMarks(marks);
  return node;
}

/** 运行时类型守卫（adapter 从序列化树重建时用）。 */
export function $isComposerTextNode(node: LexicalNode | null | undefined): node is ComposerTextNode {
  return node instanceof ComposerTextNode;
}
