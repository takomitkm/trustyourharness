//! taino Editor Adapter（四层规格 §5.6 的 taino 侧实现，Phase C2）。
//!
//! 放置：独立 crate（四层文档职责表的「composer-editor-adapter（Phase C 新建）」）
//! ——taino 实现原生可测（app-web 是 wasm32-only，无法跑 cargo test）；app-web
//! 经本 crate 接线。契约（[`composer_host::editor_adapter::EditorAdapter`]）的 taino 半区。
//!
//! taino 文档形状（schema：doc > block+ > paragraph > text，Paragraph 扩展）：
//! - **正文**=段落文本；附件是 rail（卡片，不在正文）；引用是 Mention 之外的
//!   菜单/ rail 面（taino 文档无 inline attachment/mention 节点）。
//! - 因此 `get_document()` 返回**文档半区**（assets/references 为空），rail 资产
//!   与引用清单由宿主在捕获时合成（C5：`capture_full_content`）——这正是四层
//!   "同一资产在 L4/L1 形状不同"的 taino 体现。
//! - Heading/Quote/Custom 在 taino schema 下无法渲染 → `set_document` 明确拒绝
//!   （规格 §5.4：未知节点保留或明确拒绝；这里选明确拒绝，绝不静默降级成纯文本）。
//!
//! 节点身份：taino 节点无持久 id（id() 是随版本变化的内部序号）——适配器以
//! **确定性位置 id**（`n{i}` / `n{i}:t0`）桥接 ComposerContent：同一次捕获内
//! 身份一致、可往返（`set_document(get_document())` 恒等）。
//!
//! 临时状态纪律（C1 契约）：Selection/IME/Undo/Redo 都在 `EditorState` 内部
//! （`selection()`/`history()`），适配器只经 `doc()/tr()/apply()` 操作文档——
//! 临时状态从不进入 [`ComposerContent`]。

use composer_core::content::{BlockNode, ComposerContent, ComposerDocument, InlineNode};
use composer_core::ids::DocumentNodeId;
use composer_host::editor_adapter::{EditorAdapter, EditorError};
use taino_edit_core::{EditorState, Fragment, Schema, Slice};

/// 闭包注入的 taino 适配器：解耦 dioxus `Signal`（可原生单测；app 接线时传
/// peek/set 闭包）。
pub struct TainoEditorAdapter<G, S>
where
    G: Fn() -> EditorState,
    S: FnMut(EditorState),
{
    get_state: G,
    set_state: S,
    instance_id: String,
    editor_revision: u64,
    disabled: bool,
    destroyed: bool,
}

impl<G, S> TainoEditorAdapter<G, S>
where
    G: Fn() -> EditorState,
    S: FnMut(EditorState),
{
    pub fn new(instance_id: impl Into<String>, get_state: G, set_state: S) -> Self {
        TainoEditorAdapter {
            get_state,
            set_state,
            instance_id: instance_id.into(),
            editor_revision: 0,
            disabled: false,
            destroyed: false,
        }
    }

    /// 编辑器内部事务发生（app 的 onChange 钩子调用）——editor_revision 前移。
    pub fn note_editor_transaction(&mut self) {
        self.editor_revision += 1;
    }

    /// 一次性替换整本文档（事务）。
    fn replace_document(&mut self, schema: &Schema, text: &str) -> Result<(), EditorError> {
        let state = (self.get_state)();
        let slice = text_slice(schema, text);
        let size = doc_content_size(state.doc());
        let mut tx = state.tr();
        tx.transform().replace(0, size, slice, schema);
        let next = state.apply(tx);
        (self.set_state)(next);
        self.editor_revision += 1;
        Ok(())
    }
}

/// 适配器产出的 Domain 文档版本（taino 无版本线；产出恒为该版本）。
pub const TAINO_DOC_VERSION: u32 = 1;

/// 空文档 = 单空段落（taino schema 纪律：doc content="block+"）。
pub fn empty_paragraph_state(schema: &Schema) -> EditorState {
    let para = schema
        .node("paragraph", Default::default(), vec![], vec![])
        .expect("empty paragraph");
    let doc = schema
        .node("doc", Default::default(), vec![para], vec![])
        .expect("doc");
    EditorState::new(doc, schema.clone())
}

/// taino 文档 → ComposerContent 文档半区（段落文本；位置 id）。
pub fn taino_doc_to_content(doc: &taino_edit_core::Node) -> ComposerContent {
    let mut blocks = Vec::new();
    for i in 0..doc.child_count() {
        let text = doc.child(i).text_content();
        blocks.push(paragraph_block(&format!("n{i}"), &text));
    }
    if blocks.is_empty() {
        blocks.push(paragraph_block("n0", ""));
    }
    ComposerContent {
        document: ComposerDocument {
            version: 1,
            blocks,
        },
        assets: Vec::new(),
        references: Vec::new(),
    }
}

/// ComposerContent 文档半区 → taino 正文文本（仅 Paragraph；其余明确拒绝）。
pub fn content_to_taino_text(content: &ComposerContent) -> Result<String, EditorError> {
    let mut lines = Vec::with_capacity(content.document.blocks.len());
    for block in &content.document.blocks {
        match block {
            BlockNode::Paragraph { children, .. } => {
                let mut line = String::new();
                for inline in children {
                    match inline {
                        InlineNode::Text { text, .. } => line.push_str(text),
                        InlineNode::HardBreak { .. } => {}
                        InlineNode::Mention { label, .. } => line.push_str(label),
                        InlineNode::Attachment { .. } | InlineNode::Custom { .. } => {
                            return Err(EditorError::Transform(
                                "taino 文档不含 inline 附件/扩展节点（rail 承担）".into(),
                            ));
                        }
                    }
                }
                lines.push(line);
            }
            BlockNode::Heading { .. } | BlockNode::Quote { .. } | BlockNode::Custom { .. } => {
                return Err(EditorError::Transform(
                    "taino schema 仅支持 paragraph 文本块（Heading/Quote/Custom 明确拒绝）".into(),
                ));
            }
        }
    }
    Ok(lines.join("\n"))
}

fn paragraph_block(id: &str, text: &str) -> BlockNode {
    BlockNode::Paragraph {
        id: DocumentNodeId::new(id),
        children: vec![InlineNode::Text {
            id: DocumentNodeId::new(format!("{id}:t0")),
            text: text.into(),
            marks: Vec::new(),
        }],
    }
}

/// 用纯文本重建 doc 内容切片（与 main.rs 的 text_slice 同款；空行=空段落）。
fn text_slice(schema: &Schema, text: &str) -> Slice {
    let paras: Vec<_> = text
        .split('\n')
        .map(|line| {
            let children: Vec<_> = if line.is_empty() {
                Vec::new()
            } else {
                vec![schema.text(line, vec![]).expect("text node")]
            };
            schema
                .node("paragraph", Default::default(), children, vec![])
                .expect("paragraph")
        })
        .collect();
    if paras.is_empty() {
        let para = schema
            .node("paragraph", Default::default(), vec![], vec![])
            .expect("paragraph");
        Slice::new(Fragment::from_nodes(vec![para]), 0, 0)
    } else {
        Slice::new(Fragment::from_nodes(paras), 0, 0)
    }
}

fn doc_content_size(doc: &taino_edit_core::Node) -> usize {
    (0..doc.child_count()).map(|i| doc.child(i).node_size()).sum()
}

impl<G, S> EditorAdapter for TainoEditorAdapter<G, S>
where
    G: Fn() -> EditorState,
    S: FnMut(EditorState),
{
    fn instance_id(&self) -> &str {
        &self.instance_id
    }

    fn editor_revision(&self) -> u64 {
        self.editor_revision
    }

    fn document_version(&self) -> u32 {
        // taino 不维护文档版本线；适配器产出的内容恒为 Domain 文档版本 1
        //（§9：L4 文档版本随 L1 内容走）。
        TAINO_DOC_VERSION
    }

    fn get_document(&mut self) -> Result<ComposerContent, EditorError> {
        if self.destroyed {
            return Err(EditorError::Destroyed);
        }
        Ok(taino_doc_to_content((self.get_state)().doc()))
    }

    fn set_document(&mut self, content: &ComposerContent) -> Result<(), EditorError> {
        if self.destroyed {
            return Err(EditorError::Destroyed);
        }
        let text = content_to_taino_text(content)?;
        let state = (self.get_state)();
        self.replace_document(state.schema(), &text)
    }

    fn get_plain_text(&mut self) -> String {
        if self.destroyed {
            return String::new();
        }
        // 段落以换行符连接（与 main.rs doc_plain_text 同语义）。
        taino_doc_to_content((self.get_state)().doc()).plain_text()
    }

    fn clear(&mut self) -> Result<(), EditorError> {
        if self.destroyed {
            return Err(EditorError::Destroyed);
        }
        let state = (self.get_state)();
        self.replace_document(state.schema(), "")
    }

    fn focus(&mut self) {
        // taino 视图挂载后自动聚焦；程序化聚焦经 DOM（app 层）。
    }

    fn set_disabled(&mut self, disabled: bool) {
        self.disabled = disabled;
    }

    fn destroy(mut self) -> Result<(), EditorError>
    where
        Self: Sized,
    {
        self.destroyed = true;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use composer_core::content::InlineNode;
    use std::cell::RefCell;
    use std::rc::Rc;

    fn schema() -> Schema {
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
        let exts: [&'static dyn taino_edit_extensions::Extension; 1] = [&taino_edit_extensions::Paragraph];
        taino_edit_extensions::build_schema_with(base, &exts, "doc").expect("schema")
    }

    /// 共享可变 EditorState 的测试台（模拟 app 的 Signal peek/set）。
    struct Testbed {
        cell: Rc<RefCell<EditorState>>,
    }

    impl Testbed {
        fn new(text: &str) -> (Self, Schema) {
            let schema = schema();
            let state = empty_paragraph_state(&schema);
            let cell = Rc::new(RefCell::new(state));
            let bed = Testbed { cell: cell.clone() };
            if !text.is_empty() {
                bed.replace(&schema, text);
            }
            (bed, schema)
        }

        fn replace(&self, schema: &Schema, text: &str) {
            let state = self.cell.borrow().clone();
            let slice = text_slice(schema, text);
            let size = doc_content_size(state.doc());
            let mut tx = state.tr();
            tx.transform().replace(0, size, slice, schema);
            let next = state.apply(tx);
            *self.cell.borrow_mut() = next;
        }
    }

    fn adapter(
        bed: &Testbed,
        instance: &str,
    ) -> TainoEditorAdapter<impl Fn() -> EditorState, impl FnMut(EditorState)> {
        // get/set 闭包各自持有 cell 克隆——不捕获 bed 的借用（RPIT 生命周期纪律）。
        let cell_get = bed.cell.clone();
        let cell_set = bed.cell.clone();
        TainoEditorAdapter::new(
            instance,
            move || cell_get.borrow().clone(),
            move |next| *cell_set.borrow_mut() = next,
        )
    }

    /// get_document：段落→块、文本→inline、位置 id 稳定。
    #[test]
    fn taino_doc_maps_to_content_with_positional_ids() {
        let (bed, _schema) = Testbed::new("第一段\n第二段");
        let mut adapter = adapter(&bed, "taino-test");
        let content = adapter.get_document().unwrap();
        assert_eq!(content.document.blocks.len(), 2);
        match &content.document.blocks[0] {
            BlockNode::Paragraph { id, children } => {
                assert_eq!(id.as_str(), "n0");
                match &children[0] {
                    InlineNode::Text { id, text, marks } => {
                        assert_eq!(id.as_str(), "n0:t0");
                        assert_eq!(text, "第一段");
                        assert!(marks.is_empty(), "taino schema 无 mark 扩展");
                    }
                    other => panic!("期望 Text，得到 {other:?}"),
                }
            }
            other => panic!("期望 Paragraph，得到 {other:?}"),
        }
        assert!(content.validate().is_ok());
    }

    /// set_document → get_document 恒等（适配器往返 = 节点身份保持）。
    #[test]
    fn set_then_get_roundtrips() {
        let (bed, _schema) = Testbed::new("初始");
        let mut adapter = adapter(&bed, "taino-test");
        let doc = adapter.get_document().unwrap();
        let revision_before = adapter.editor_revision();
        adapter.set_document(&doc).unwrap();
        assert_eq!(adapter.get_document().unwrap(), doc);
        assert_eq!(adapter.editor_revision(), revision_before + 1);
    }

    /// 多段往返：\n → 段落 → \n（文本无损）。
    #[test]
    fn multiline_roundtrip_is_lossless() {
        let (bed, _schema) = Testbed::new("一\n二\n\n四");
        let mut adapter = adapter(&bed, "taino-test");
        let content = adapter.get_document().unwrap();
        // 四行（含一个空行=空段落）。
        assert_eq!(content.document.blocks.len(), 4);
        let back = content_to_taino_text(&content).unwrap();
        assert_eq!(back, "一\n二\n\n四");
    }

    /// clear：空段落文档 + 空投影。
    #[test]
    fn clear_yields_empty_paragraph() {
        let (bed, _schema) = Testbed::new("要清掉");
        let mut adapter = adapter(&bed, "taino-test");
        adapter.clear().unwrap();
        let content = adapter.get_document().unwrap();
        assert_eq!(content.document.blocks.len(), 1);
        assert_eq!(adapter.get_plain_text(), "");
        assert!(content.validate().is_ok());
    }

    /// 非段落块明确拒绝（不静默降级成纯文本）。
    #[test]
    fn heading_content_is_explicitly_rejected() {
        let (bed, _schema) = Testbed::new("");
        let mut adapter = adapter(&bed, "taino-test");
        let content = ComposerContent {
            document: ComposerDocument {
                version: 1,
                blocks: vec![BlockNode::Heading {
                    id: composer_core::ids::DocumentNodeId::new("h0"),
                    level: 2,
                    children: Vec::new(),
                }],
            },
            assets: Vec::new(),
            references: Vec::new(),
        };
        let error = adapter.set_document(&content).unwrap_err();
        assert!(matches!(error, EditorError::Transform(_)), "{error}");
    }

    /// inline 附件节点拒绝（taino rail 承担附件——文档半区不含）。
    #[test]
    fn inline_attachment_is_rejected() {
        let (bed, _schema) = Testbed::new("");
        let mut adapter = adapter(&bed, "taino-test");
        let content = ComposerContent {
            document: ComposerDocument {
                version: 1,
                blocks: vec![BlockNode::Paragraph {
                    id: composer_core::ids::DocumentNodeId::new("n0"),
                    children: vec![InlineNode::Attachment {
                        id: composer_core::ids::DocumentNodeId::new("n0:a"),
                        asset_id: composer_core::ids::AssetId::new("a1"),
                    }],
                }],
            },
            assets: Vec::new(),
            references: Vec::new(),
        };
        assert!(matches!(
            adapter.set_document(&content),
            Err(EditorError::Transform(_))
        ));
    }

    /// 生命周期：destroy 消费实例（契约语义；Destroyed 分支供内部早退用）。
    #[test]
    fn destroy_consumes_instance() {
        let (bed, _schema) = Testbed::new("x");
        let adapter = adapter(&bed, "taino-test");
        adapter.destroy().unwrap();
    }
}
