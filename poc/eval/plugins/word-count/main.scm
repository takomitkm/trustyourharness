;; Scheme 版 word-count（迁移自 Rust plugins/word-count；13.4 对拍对齐输出形状）。
;; Rust 版返回 {chars, words}——Scheme 版经 core:editor-stats-brief 取同样两字段，
;; 保证「相同输入产生相同领域结果」。人读格式仍给 wordcount.format。

(define (plugin:word-count args)
  (core:editor-stats-brief args))

(define (plugin:word-count-format args)
  (core:format-editor-stats args))

(core:register-function "word-count" "plugin:word-count" "Word/char stats as JSON")
(core:register-function "word-count" "plugin:word-count-format" "Human-readable stats")
(core:register-command "word-count" "wordcount.current" "Report current draft stats" "plugin:word-count")
(core:register-command "word-count" "wordcount.format" "Human-readable stats" "plugin:word-count-format")
