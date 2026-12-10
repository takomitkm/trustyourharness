;; Scheme 版 word-count（迁移自 Rust plugins/word-count；Rust 版将在接线验证后删除）。
;; 口径与 Rust CORE 共用：core:format-editor-stats → poc-editor-core::format_stats。

(define (plugin:word-count args)
  (core:format-editor-stats args))

(core:register-function "word-count" "plugin:word-count" "Word/char/line count of the draft")
(core:register-command "word-count" "wordcount.current" "Report current draft stats" "plugin:word-count")
