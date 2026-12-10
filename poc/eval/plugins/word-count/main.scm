;; Scheme 版 word-count（迁移自 Rust plugins/word-count）。
;; 13.4 对拍：命令 payload 是 JSON（app-web 传 {"text": ...}），与 Rust 一致取 text 字段，
;; 返回 {chars, words} 两字段（不是 4 字段）。人读格式另给 wordcount.format。

(define (plugin:word-count payload)
  (core:editor-stats-brief (core:json-field payload "text")))

(define (plugin:word-count-format payload)
  (core:format-editor-stats (core:json-field payload "text")))

(core:register-function "word-count" "plugin:word-count" "Word/char stats as JSON")
(core:register-function "word-count" "plugin:word-count-format" "Human-readable stats")
(core:register-command "word-count" "wordcount.current" "Report current draft stats" "plugin:word-count")
(core:register-command "word-count" "wordcount.format" "Human-readable stats" "plugin:word-count-format")
