;; Scheme 版 slash-commands（迁移自 Rust plugins/slash-commands）。
;; 命令 + 斜杠候选源；清草稿经 core:clear-draft（B 类能力）。

(define (plugin:slash-candidates prefix)
  (if (string-prefix?? prefix "/")
      "[\"/clear\", \"/help\", \"/wordcount\"]"
      "[]"))

;; Steel 0.8.3 无 string-prefix?；用 substring 安全判断（空串返回 false）。
(define (string-prefix?? prefix expected)
  (and (> (string-length prefix) 0)
       (string=? (substring prefix 0 (min (string-length expected) (string-length prefix)))
                 expected)))

(define (plugin:slash-clear args)
  (core:clear-draft "slash-commands"))

(core:register-function "slash-commands" "plugin:slash-candidates" "Slash completion candidates")
(core:register-function "slash-commands" "plugin:slash-clear" "Clear current draft")
(core:register-command "slash-commands" "slash.clear" "Clear the draft" "plugin:slash-clear")
(core:register-completion-source "slash-commands" "slash" "/" "plugin:slash-candidates")
