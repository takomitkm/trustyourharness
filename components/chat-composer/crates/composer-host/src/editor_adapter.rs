//! 编辑器无关契约（四层规格 §5.5/§7.1，Phase C 的 L4 接口层）。
//!
//! 契约面（宿主按钮/恢复链路只调这些；编辑器实现各自接入）：
//! [`get_document`](EditorAdapter::get_document) / `set_document` / `get_plain_text` /
//! `clear` / `focus` / `set_disabled` / `destroy`。
//!
//! **身份与版本线（规格 §9，四条版本线独立）**：
//! - `instance_id`：适配器实例身份（编辑器热替换/诊断用）；
//! - `editor_revision`：编辑器**内部**变更计数——只表示"编辑器状态动过没"，
//!   与 Domain Draft revision / 持久化 store revision 无关；
//! - `document_version`：L4 文档版本（随 `get_document` 返回的内容走 Domain 文档版本线）。
//!
//! **临时状态纪律（规格 §5.4）**：Selection、IME 组合态、Undo/Redo 栈、DOM 状态、
//! Hover、临时菜单状态都是**编辑器私有**——只存在于实现内部，绝不进入
//! [`ComposerContent`]（内容是提交正本，不是编辑器快照）。适配器实现必须把
//! 这些状态挡在自己的层里。
//!
//! 接线语义（规格 §7.1/§7.2）：
//! - `document-changed` 是**通知**：宿主收到后调 `get_document()` 拉**完整**文档
//!   （不传增量、不传纯文本）；
//! - `submit-request` 到达时宿主**同步**调 `get_document()` 捕获当下文档——
//!   不依赖此前任何 document-changed 已被处理；
//! - 只有交接成功（Runtime handoff + Persist ACK）才允许 `clear()`；
//!   交接失败必须保留用户输入（重试由宿主驱动）。

use composer_core::content::ComposerContent;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditorError {
    /// 编辑器内部转换失败（schema 不接受该内容等）。
    Transform(String),
    /// 编辑器已销毁后仍被使用。
    Destroyed,
    /// 编辑器忙于组合态等内部事务，暂不能执行（宿主重试，不得丢弃用户输入）。
    Busy(String),
}

impl std::fmt::Display for EditorError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EditorError::Transform(detail) => write!(f, "编辑器转换失败: {detail}"),
            EditorError::Destroyed => write!(f, "编辑器已销毁"),
            EditorError::Busy(detail) => write!(f, "编辑器暂不可用: {detail}"),
        }
    }
}

/// 编辑器无关适配器契约（taino adapter 优先、Lexical island adapter 次之）。
///
/// 实现纪律：所有方法**同步**（编辑器在 UI 线程；组合态等异步事务由实现内部
/// 排队/拒绝，不许把异步泄漏进契约——Submit 同步捕获语义依赖这一点）。
pub trait EditorAdapter {
    fn instance_id(&self) -> &str;
    /// 编辑器内部变更计数（每次用户输入/程序化替换 +1；宿主过期事件判定用）。
    fn editor_revision(&self) -> u64;
    /// 当前文档的 Domain 文档版本线（L1 `ComposerDocument.version` 同源）。
    fn document_version(&self) -> u32;
    /// 拉取完整文档（document-changed 通知与 submit-request 捕获共用此入口）。
    fn get_document(&mut self) -> Result<ComposerContent, EditorError>;
    /// 整体替换文档（恢复链路：IDB→codec→Domain→本入口；节点身份保持）。
    fn set_document(&mut self, content: &ComposerContent) -> Result<(), EditorError>;
    /// 纯文本投影（旧形状对拍/诊断用；不是提交正本）。
    fn get_plain_text(&mut self) -> String;
    /// 清空到合法空文档（交接成功后调用；等价 set_document(空) 但实现可走快捷路径）。
    fn clear(&mut self) -> Result<(), EditorError>;
    fn focus(&mut self);
    /// 禁用输入（admitting 窗口只读——FM07 的编辑器面）。
    fn set_disabled(&mut self, disabled: bool);
    /// 销毁（实例不可再用；宿主 dispose 时调用）。
    fn destroy(self) -> Result<(), EditorError>
    where
        Self: Sized;
}

/// 过期事件判定（规格 §7.1：迟到的编辑器事件不得覆盖新一代 Draft）。
///
/// 宿主把事件发生时的 `(editor_revision, document_version, draft_generation,
/// draft_revision)` 与台账当前值对照：任一代次不匹配即过期——丢弃（不打日志
/// 刷屏，不覆盖新输入）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditorEventContext {
    pub editor_revision: u64,
    pub document_version: u32,
    pub draft_generation: String,
    pub draft_revision: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StaleEditorEvent {
    /// 编辑器修订落后于宿主已见的最新修订（迟到的异步通知）。
    StaleEditorRevision,
    /// 文档版本不匹配（编辑器回滚/热替换）。
    StaleDocumentVersion,
    /// 草稿代次已推进（旧异步恢复不得覆盖新输入——FM22 家族）。
    StaleDraftGeneration,
    /// 草稿修订已推进（宿主已处理过更新编辑）。
    StaleDraftRevision,
}

/// 过期判定：`observed`（事件发生时的上下文）对台账当前代次。
pub fn is_stale_editor_event(
    observed: &EditorEventContext,
    current_generation: &str,
    current_draft_revision: u64,
    latest_editor_revision: u64,
    latest_document_version: u32,
) -> Option<StaleEditorEvent> {
    if observed.editor_revision < latest_editor_revision {
        return Some(StaleEditorEvent::StaleEditorRevision);
    }
    if observed.document_version != latest_document_version {
        return Some(StaleEditorEvent::StaleDocumentVersion);
    }
    if observed.draft_generation != current_generation {
        return Some(StaleEditorEvent::StaleDraftGeneration);
    }
    if observed.draft_revision < current_draft_revision {
        return Some(StaleEditorEvent::StaleDraftRevision);
    }
    None
}

/// 契约参考实现（测试/演示用；真实现见 taino adapter（app-web）与 Lexical adapter
///（lexical-island）。手工维护文档，不走真编辑器。
#[derive(Clone, Debug)]
pub struct MockEditorAdapter {
    instance_id: String,
    editor_revision: u64,
    document_version: u32,
    content: ComposerContent,
    disabled: bool,
    destroyed: bool,
    /// 纪律演示：模拟编辑器的"私有"临时状态（选区/撤销栈）——只活在本实现里。
    temp_selection: Option<(usize, usize)>,
}

impl MockEditorAdapter {
    pub fn new(instance_id: impl Into<String>, content: ComposerContent) -> Self {
        MockEditorAdapter {
            instance_id: instance_id.into(),
            editor_revision: 0,
            document_version: content.document.version,
            content,
            disabled: false,
            destroyed: false,
            temp_selection: None,
        }
    }

    /// 模拟用户输入（编辑器内部事务：内容替换 + 私有选区变化 + revision 前移）。
    pub fn simulate_user_input(&mut self, content: ComposerContent, selection: (usize, usize)) {
        self.content = content;
        self.document_version = self.content.document.version;
        self.temp_selection = Some(selection);
        self.editor_revision += 1;
    }

    /// 读取私有临时状态（证明它从未进入 ComposerContent——契约纪律的测试面）。
    pub fn temp_selection(&self) -> Option<(usize, usize)> {
        self.temp_selection
    }
}

impl EditorAdapter for MockEditorAdapter {
    fn instance_id(&self) -> &str {
        &self.instance_id
    }

    fn editor_revision(&self) -> u64 {
        self.editor_revision
    }

    fn document_version(&self) -> u32 {
        self.document_version
    }

    fn get_document(&mut self) -> Result<ComposerContent, EditorError> {
        if self.destroyed {
            return Err(EditorError::Destroyed);
        }
        Ok(self.content.clone())
    }

    fn set_document(&mut self, content: &ComposerContent) -> Result<(), EditorError> {
        if self.destroyed {
            return Err(EditorError::Destroyed);
        }
        if self.disabled {
            return Err(EditorError::Busy("禁用态不可替换文档".into()));
        }
        self.content = content.clone();
        self.document_version = content.document.version;
        self.editor_revision += 1;
        self.temp_selection = None;
        Ok(())
    }

    fn get_plain_text(&mut self) -> String {
        if self.destroyed {
            return String::new();
        }
        self.content.plain_text()
    }

    fn clear(&mut self) -> Result<(), EditorError> {
        self.set_document(&ComposerContent::from_plain_text(""))
    }

    fn focus(&mut self) {}

    fn set_disabled(&mut self, disabled: bool) {
        self.disabled = disabled;
    }

    fn destroy(mut self) -> Result<(), EditorError>
    where
        Self: Sized,
    {
        self.destroyed = true;
        self.temp_selection = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use composer_core::content::{BlockNode, InlineNode};

    fn paragraph(id: &str, text: &str) -> BlockNode {
        BlockNode::Paragraph {
            id: composer_core::ids::DocumentNodeId::new(id),
            children: vec![InlineNode::Text {
                id: composer_core::ids::DocumentNodeId::new(format!("{id}:t")),
                text: text.into(),
                marks: Vec::new(),
            }],
        }
    }

    fn sample() -> ComposerContent {
        ComposerContent {
            document: composer_core::content::ComposerDocument {
                version: 1,
                blocks: vec![paragraph("n0", "你好")],
            },
            assets: Vec::new(),
            references: Vec::new(),
        }
    }

    /// 契约往返：set_document → get_document 内容恒等（节点身份保持）。
    #[test]
    fn set_then_get_roundtrips_content() {
        let mut adapter = MockEditorAdapter::new("taino-1", sample());
        let doc = adapter.get_document().unwrap();
        adapter.set_document(&doc).unwrap();
        assert_eq!(adapter.get_document().unwrap(), sample());
        assert_eq!(adapter.get_plain_text(), "你好");
    }

    /// 版本线纪律：editor_revision 随编辑器事务前移；document_version 随内容走；
    /// 两者互不混淆。
    #[test]
    fn revision_lines_are_independent() {
        let mut adapter = MockEditorAdapter::new("taino-1", sample());
        let before = (adapter.editor_revision(), adapter.document_version());
        let mut next = sample();
        next.document.version = 2;
        adapter.simulate_user_input(next, (0, 1));
        assert_eq!(adapter.editor_revision(), before.0 + 1, "编辑器事务计数前移");
        assert_eq!(adapter.document_version(), 2, "文档版本随内容");
    }

    /// 临时状态纪律：选区留在实现内部，ComposerContent 永不携带。
    #[test]
    fn temp_state_never_enters_content() {
        let mut adapter = MockEditorAdapter::new("taino-1", sample());
        adapter.simulate_user_input(sample(), (3, 7));
        assert_eq!(adapter.temp_selection(), Some((3, 7)));
        let doc = adapter.get_document().unwrap();
        assert!(doc.document.blocks.iter().all(|block| match block {
            BlockNode::Paragraph { children, .. } => {
                children.iter().all(|inline| matches!(inline, InlineNode::Text { .. }))
            }
            _ => true,
        }));
    }

    /// 生命周期：destroy 后一切访问报 Destroyed；clear 复用 set_document 快捷路径。
    #[test]
    fn lifecycle_and_clear() {
        let mut adapter = MockEditorAdapter::new("taino-1", sample());
        adapter.set_disabled(true);
        assert!(matches!(
            adapter.set_document(&sample()),
            Err(EditorError::Busy(_))
        ));
        adapter.set_disabled(false);
        adapter.clear().unwrap();
        assert_eq!(adapter.get_plain_text(), "");
        adapter.destroy().unwrap();
    }

    /// 过期事件判定：四种过期各归各类；新鲜事件放行。
    #[test]
    fn stale_editor_event_classification() {
        let observed = EditorEventContext {
            editor_revision: 5,
            document_version: 1,
            draft_generation: "gen-1".into(),
            draft_revision: 2,
        };
        assert_eq!(
            is_stale_editor_event(&observed, "gen-1", 2, 5, 1),
            None,
            "完全新鲜 → 放行"
        );
        assert_eq!(
            is_stale_editor_event(&observed, "gen-1", 2, 6, 1),
            Some(StaleEditorEvent::StaleEditorRevision),
            "迟到的编辑器通知"
        );
        assert_eq!(
            is_stale_editor_event(&observed, "gen-1", 2, 5, 2),
            Some(StaleEditorEvent::StaleDocumentVersion)
        );
        assert_eq!(
            is_stale_editor_event(&observed, "gen-2", 0, 5, 1),
            Some(StaleEditorEvent::StaleDraftGeneration)
        );
        assert_eq!(
            is_stale_editor_event(&observed, "gen-1", 3, 5, 1),
            Some(StaleEditorEvent::StaleDraftRevision)
        );
    }
}
