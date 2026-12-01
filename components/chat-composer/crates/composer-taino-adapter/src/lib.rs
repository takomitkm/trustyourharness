//! composer-taino-adapter：taino 编辑器文档 ↔ Domain 结构化内容（Bridge V2 Phase C）。
//!
//! 分层纪律：编辑器文档不是 domain 文档的别名——这里做**显式双向映射**：
//! - `document_from_taino`：taino 文档 → `ComposerDocument`（段落 + 文本 + 标记；
//!   节点 ID 按位置生成，确定性）；
//! - `nodes_from_document`：`ComposerDocument` → taino 块节点（供 `Fragment` 恢复）。
//!
//! 支持面（"已支持的格式"）：段落边界 + 粗体/斜体/下划线/删除线/代码标记。
//! 不支持的节点（taino heading/quote/hardbreak/custom）按纯文本段落降级——
//! 降级是显式的：恢复时不伪造样式。附件/Mention 是 rail/reference 面，不写进文档文本。

use composer_core::content::{BlockNode, ComposerDocument, InlineNode, TextMark};
use composer_core::ids::DocumentNodeId;
use taino_edit_core::{Attrs, Node, Schema};

/// taino 文档里的文本块节点名（当前 app 的 schema：doc → paragraph → text）。
const PARAGRAPH: &str = "paragraph";

/// taino 文档 → Domain 文档。段落内文本节点按顺序保留（标记不同则分段）。
pub fn document_from_taino(doc: &Node) -> ComposerDocument {
    let mut blocks = Vec::with_capacity(doc.child_count());
    for block_index in 0..doc.child_count() {
        let block = doc.child(block_index);
        let node_id = format!("n{block_index}");
        if block.is_text() {
            // 顶层裸文本（非法 schema 的兜底）：当作单段。
            let inline = inline_from_node(block, format!("{node_id}:t0"));
            blocks.push(BlockNode::Paragraph {
                id: DocumentNodeId::new(node_id),
                children: vec![inline],
            });
            continue;
        }
        let mut children = Vec::new();
        for inline_index in 0..block.child_count() {
            let inline = block.child(inline_index);
            if inline.is_text() {
                children.push(inline_from_node(
                    inline,
                    format!("{node_id}:t{inline_index}"),
                ));
            }
        }
        if children.is_empty() {
            // 空段落保留（Enter 产生的空行是用户内容）。
            children.push(InlineNode::Text {
                id: DocumentNodeId::new(format!("{node_id}:t0")),
                text: String::new(),
                marks: Vec::new(),
            });
        }
        // 非 paragraph 的块（heading/quote 等未接入 schema 的类型）按段落降级；
        // 文本已取出，样式不伪造（恢复后是普通段落）。
        blocks.push(BlockNode::Paragraph {
            id: DocumentNodeId::new(node_id),
            children,
        });
    }
    ComposerDocument { version: 1, blocks }
}

fn inline_from_node(node: &Node, id: String) -> InlineNode {
    InlineNode::Text {
        id: DocumentNodeId::new(id),
        text: node.text().unwrap_or_default().to_string(),
        marks: node
            .marks()
            .iter()
            .filter_map(|mark| mark_from_taino(mark.mark_type().name()))
            .collect(),
    }
}

fn mark_from_taino(name: &str) -> Option<TextMark> {
    match name {
        "strong" | "bold" => Some(TextMark::Bold),
        "em" | "italic" => Some(TextMark::Italic),
        "underline" => Some(TextMark::Underline),
        "strikethrough" => Some(TextMark::Strikethrough),
        "code" => Some(TextMark::Code),
        _ => None,
    }
}

fn mark_name_from_domain(mark: TextMark) -> &'static str {
    match mark {
        // taino-edit-extensions 的真实标记名（Bold → strong，Italic → em）。
        TextMark::Bold => "strong",
        TextMark::Italic => "em",
        TextMark::Underline => "underline",
        TextMark::Strikethrough => "strikethrough",
        TextMark::Code => "code",
    }
}

/// Domain 文档 → taino 块节点（交给 `Fragment::from_nodes` 做恢复）。
///
/// - 段落 → `paragraph` 节点；子 `Text` → 带标记的文本节点；
/// - `Heading`/`Quote`/`Custom`/`HardBreak`/`Mention`/`Attachment` → 文本降级
///   （不支持的格式不伪造；文本投影保留）；
/// - schema 里没有对应 mark 类型时该标记丢弃（本 schema 只有已注册标记）。
pub fn nodes_from_document(
    schema: &Schema,
    document: &ComposerDocument,
) -> Result<Vec<Node>, String> {
    let mut nodes = Vec::with_capacity(document.blocks.len());
    for block in &document.blocks {
        collect_block_nodes(schema, block, &mut nodes)?;
    }
    if nodes.is_empty() {
        nodes.push(make_paragraph(schema, Vec::new())?);
    }
    Ok(nodes)
}

fn collect_block_nodes(schema: &Schema, block: &BlockNode, out: &mut Vec<Node>) -> Result<(), String> {
    match block {
        BlockNode::Paragraph { children, .. } => {
            let mut inlines = Vec::with_capacity(children.len());
            for inline in children {
                if let Some(node) = inline_node(schema, inline)? {
                    inlines.push(node);
                }
            }
            out.push(make_paragraph(schema, inlines)?);
        }
        BlockNode::Quote { children, .. } => {
            for inner in children {
                collect_block_nodes(schema, inner, out)?;
            }
        }
        BlockNode::Heading { children, .. } => {
            // 无 heading 扩展：按段落降级（文本保留，层级不伪造）。
            let mut inlines = Vec::with_capacity(children.len());
            for inline in children {
                if let Some(node) = inline_node(schema, inline)? {
                    inlines.push(node);
                }
            }
            out.push(make_paragraph(schema, inlines)?);
        }
        BlockNode::Custom { .. } => {
            // 未知扩展块：不渲染（domain 侧仍保留结构化数据，恢复时不丢底层记录）。
        }
    }
    Ok(())
}

fn inline_node(schema: &Schema, inline: &InlineNode) -> Result<Option<Node>, String> {
    match inline {
        InlineNode::Text { text, marks, .. } => {
            // 空文本节点不进编辑器：零宽 text node 让段落塌成 0 高度（Playwright
            // 视为 hidden；2026-12-01 CI 实录：第二标签页恢复空草稿后编辑器不可见）。
            if text.is_empty() && marks.is_empty() {
                return Ok(None);
            }
            let mut applied = Vec::new();
            for mark in marks {
                let name = mark_name_from_domain(*mark);
                if let Some(mark_type) = schema.mark_type(name) {
                    applied.push(mark_type.create(Attrs::new()));
                }
                // schema 没有该 mark → 丢弃（当前 schema 的标记集合以扩展为准）。
            }
            let node = schema
                .text(text, applied)
                .map_err(|error| format!("taino 文本节点构造失败: {error:?}"))?;
            Ok(Some(node))
        }
        InlineNode::Mention { label, .. } => {
            let node = schema
                .text(&format!("@{label}"), Vec::new())
                .map_err(|error| format!("taino mention 降级失败: {error:?}"))?;
            Ok(Some(node))
        }
        // 附件是 rail 面；HardBreak/Custom 不在纯文本段落里伪造。
        InlineNode::Attachment { .. } | InlineNode::HardBreak { .. } | InlineNode::Custom { .. } => {
            Ok(None)
        }
    }
}

fn make_paragraph(schema: &Schema, children: Vec<Node>) -> Result<Node, String> {
    schema
        .node(PARAGRAPH, Attrs::new(), children, Vec::new())
        .map_err(|error| format!("taino 段落节点构造失败: {error:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use taino_edit_core::Fragment;
    use taino_edit_extensions::{Bold, Extension, Italic, Paragraph};

    fn test_schema() -> Schema {
        let base = taino_edit_core::SchemaBuilder::new()
            .node(
                "doc",
                taino_edit_core::NodeSpec {
                    content: Some("block+".into()),
                    ..Default::default()
                },
            )
            .node(
                "text",
                taino_edit_core::NodeSpec {
                    group: Some("inline".into()),
                    ..Default::default()
                },
            );
        let exts: [&'static dyn Extension; 3] = [&Paragraph, &Bold, &Italic];
        taino_edit_extensions::build_schema_with(base, &exts, "doc").expect("schema")
    }

    fn doc_from_paragraphs(schema: &Schema, paragraphs: Vec<Vec<Node>>) -> Node {
        let blocks = paragraphs
            .into_iter()
            .map(|children| make_paragraph(schema, children).unwrap())
            .collect::<Vec<_>>();
        schema
            .node("doc", Attrs::new(), blocks, Vec::new())
            .expect("doc")
    }

    #[test]
    fn taino_document_maps_paragraphs_and_marks() {
        let schema = test_schema();
        let bold = schema.mark_type("strong").unwrap().create(Attrs::new());
        let italic = schema.mark_type("em").unwrap().create(Attrs::new());
        let p0 = vec![schema.text("第一段", Vec::new()).unwrap()];
        let p1 = vec![
            schema.text("加粗", vec![bold]).unwrap(),
            schema.text("与斜体", vec![italic]).unwrap(),
            schema.text("普通", Vec::new()).unwrap(),
        ];
        let doc = doc_from_paragraphs(&schema, vec![p0, p1]);

        let content = document_from_taino(&doc);
        assert_eq!(content.blocks.len(), 2);
        let BlockNode::Paragraph { children, .. } = &content.blocks[1] else {
            panic!("paragraph");
        };
        assert_eq!(children.len(), 3);
        match &children[0] {
            InlineNode::Text { text, marks, .. } => {
                assert_eq!(text, "加粗");
                assert_eq!(marks, &vec![TextMark::Bold]);
            }
            _ => panic!("text"),
        }
        match &children[1] {
            InlineNode::Text { marks, .. } => assert_eq!(marks, &vec![TextMark::Italic]),
            _ => panic!("text"),
        }
    }

    #[test]
    fn domain_document_roundtrips_through_taino() {
        let schema = test_schema();
        let mut content = ComposerDocument {
            version: 1,
            blocks: vec![BlockNode::Paragraph {
                id: DocumentNodeId::new("n0"),
                children: vec![InlineNode::Text {
                    id: DocumentNodeId::new("n0:t0"),
                    text: "你好".into(),
                    marks: vec![TextMark::Bold, TextMark::Italic],
                }],
            }],
        };
        content.blocks.push(BlockNode::Paragraph {
            id: DocumentNodeId::new("n1"),
            children: vec![InlineNode::Text {
                id: DocumentNodeId::new("n1:t0"),
                text: "第二段".into(),
                marks: Vec::new(),
            }],
        });
        let nodes = nodes_from_document(&schema, &content).unwrap();
        let doc = schema
            .node("doc", Attrs::new(), nodes, Vec::new())
            .unwrap();
        let back = document_from_taino(&doc);
        assert_eq!(back.blocks.len(), 2);
        match &back.blocks[0] {
            BlockNode::Paragraph { children, .. } => match &children[0] {
                InlineNode::Text { text, marks, .. } => {
                    assert_eq!(text, "你好");
                    assert_eq!(marks, &vec![TextMark::Bold, TextMark::Italic]);
                }
                _ => panic!("text"),
            },
            _ => panic!("paragraph"),
        }
    }

    #[test]
    fn empty_document_produces_one_empty_paragraph() {
        let schema = test_schema();
        let nodes = nodes_from_document(
            &schema,
            &ComposerDocument {
                version: 1,
                blocks: Vec::new(),
            },
        )
        .unwrap();
        assert_eq!(nodes.len(), 1);
        assert_eq!(nodes[0].node_type().name(), PARAGRAPH);
        assert_eq!(nodes[0].child_count(), 0);
        let fragment = Fragment::from_nodes(nodes);
        assert_eq!(fragment.child_count(), 1);
    }

    #[test]
    fn empty_text_inlines_are_skipped_not_zero_width_nodes() {
        // 空草稿恢复不能造出零宽 text node（<p></p> 无内容 → 0 高度 → 元素不可见）。
        let schema = test_schema();
        let document = ComposerDocument {
            version: 1,
            blocks: vec![BlockNode::Paragraph {
                id: DocumentNodeId::new("n0"),
                children: vec![InlineNode::Text {
                    id: DocumentNodeId::new("n0:t0"),
                    text: String::new(),
                    marks: Vec::new(),
                }],
            }],
        };
        let nodes = nodes_from_document(&schema, &document).unwrap();
        assert_eq!(nodes.len(), 1);
        assert_eq!(nodes[0].child_count(), 0, "空文本不生成节点");
    }

    #[test]
    fn unsupported_blocks_degrade_without_fabricating_style() {
        let schema = test_schema();
        let content = ComposerDocument {
            version: 1,
            blocks: vec![BlockNode::Heading {
                id: DocumentNodeId::new("h0"),
                level: 2,
                children: vec![InlineNode::Text {
                    id: DocumentNodeId::new("h0:t0"),
                    text: "标题文本".into(),
                    marks: Vec::new(),
                }],
            }],
        };
        let nodes = nodes_from_document(&schema, &content).unwrap();
        assert_eq!(nodes.len(), 1);
        assert_eq!(nodes[0].node_type().name(), PARAGRAPH, "heading 降级为段落，不伪造层级");
        let doc = schema.node("doc", Attrs::new(), nodes, Vec::new()).unwrap();
        let back = document_from_taino(&doc);
        match &back.blocks[0] {
            BlockNode::Paragraph { children, .. } => match &children[0] {
                InlineNode::Text { text, marks, .. } => {
                    assert_eq!(text, "标题文本");
                    assert!(marks.is_empty());
                }
                _ => panic!("text"),
            },
            _ => panic!("paragraph"),
        }
    }
}