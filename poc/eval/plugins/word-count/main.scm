;; 命令面返回 JSON {chars,words,lines,...}——与 app-web 现有消费端
;; （handler.invoke → result.get("chars")/get("words")）形状一致；
;; 人读格式另给 wordcount.format 命令（demo 用）。

(define (plugin:word-count args)
  (core:editor-stats args))

(define (plugin:word-count-format args)
  (core:format-editor-stats args))

(core:register-function "word-count" "plugin:word-count" "Word/char/line stats as JSON")
(core:register-function "word-count" "plugin:word-count-format" "Human-readable stats")
(core:register-command "word-count" "wordcount.current" "Report current draft stats" "plugin:word-count")
(core:register-command "word-count" "wordcount.format" "Human-readable stats" "plugin:word-count-format")
