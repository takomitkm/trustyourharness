#[cfg(test)]
mod tests {
    use crate::{SchemeComposerAdapter, HOST};
    use composer_plugin_api::{Commands, CompletionSources, PromptContext, Slots, TriggerKind};
    use scheme_host::SchemeHost;
    use serde_json::Value;

    fn host_with_plugins() -> SchemeHost {
        let mut host = SchemeHost::new();
        host.load_plugin(
            include_str!("../../plugins/word-count/manifest.toml"),
            include_str!("../../plugins/word-count/main.scm"),
        )
        .unwrap();
        host.load_plugin(
            include_str!("../../plugins/slash-commands/manifest.toml"),
            include_str!("../../plugins/slash-commands/main.scm"),
        )
        .unwrap();
        host.load_plugin(
            include_str!("../../plugins/attachment-tools/manifest.toml"),
            include_str!("../../plugins/attachment-tools/main.scm"),
        )
        .unwrap();
        host
    }

    #[test]
    fn mirrors_commands_views_sources_and_prompts() {
        // TLS 必须干净（上一个测试若 panic 留了 host，先取走）。
        let _ = HOST.with(|c| c.borrow_mut().take());
        let host = host_with_plugins();
        let adapter = SchemeComposerAdapter::new();
        let ctx = adapter.sync(host).unwrap();

        let commands = ctx.get::<Commands>().unwrap();
        let ids = commands.ids();
        assert!(ids.contains(&"wordcount.current".to_string()));
        assert!(ids.contains(&"slash.clear".to_string()));
        assert!(ids.contains(&"attachment.alt.set".to_string()));

        let result = commands
            .handler("wordcount.current")
            .unwrap()
            .invoke(&serde_json::json!({ "text": "one two" }))
            .unwrap();
        assert_eq!(result["words"], 2);
        assert_eq!(result["chars"], 7);

        let slots = ctx.get::<Slots>().unwrap();
        let views = slots.slot_views("attachment.card.tools");
        assert_eq!(views.len(), 3);
        assert_eq!(views[0].label, "压缩/原图");

        let sources = ctx.get::<CompletionSources>().unwrap();
        let slash = sources.for_trigger(TriggerKind::Slash);
        assert_eq!(slash.len(), 1);
        let candidates = (slash[0].fetch)("/");
        assert_eq!(candidates.len(), 2);
        assert_eq!(candidates[0].label, "/help 帮助");
        assert_eq!(candidates[1].label, "/clear 清理上下文");

        let prompt = ctx.get::<PromptContext>().unwrap();
        assert!(prompt.contexts().is_empty());

        let host = adapter.take_host().unwrap();
        assert!(host.list_plugins().contains(&"word-count".to_string()));
    }
}
