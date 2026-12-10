;; Scheme 版 attachment-tools（迁移自 Rust plugins/attachment-tools）。
;; 命令语义 = 本文件（行为）；补丁/移动跨度 = Rust CORE（core:attachment-*）。
;; 视图贡献 = core:register-view（DSH ui slot 对等面）。

(define (plugin:attachment-alt payload)
  (core:attachment-alt payload))

(define (plugin:attachment-toggle payload)
  (core:attachment-toggle payload))

(define (plugin:attachment-forward payload)
  (core:attachment-move payload 1))

(define (plugin:attachment-backward payload)
  (core:attachment-move payload -1))

(core:register-function "attachment-tools" "plugin:attachment-alt" "Set alt text")
(core:register-function "attachment-tools" "plugin:attachment-toggle" "Toggle send-as-file")
(core:register-function "attachment-tools" "plugin:attachment-forward" "Move forward")
(core:register-function "attachment-tools" "plugin:attachment-backward" "Move backward")

(core:register-command "attachment-tools" "attachment.alt.set" "Set alt text" "plugin:attachment-alt")
(core:register-command "attachment-tools" "attachment.send-as-file.toggle" "Toggle compression" "plugin:attachment-toggle")
(core:register-command "attachment-tools" "attachment.move.forward" "Move forward" "plugin:attachment-forward")
(core:register-command "attachment-tools" "attachment.move.backward" "Move backward" "plugin:attachment-backward")

(core:register-view "attachment-tools" "attachment.card.tools" "toggle-button" "压缩/原图" "attachment.send-as-file.toggle" 10)
(core:register-view "attachment-tools" "attachment.card.tools" "button" "前移" "attachment.move.backward" 20)
(core:register-view "attachment-tools" "attachment.card.tools" "button" "后移" "attachment.move.forward" 30)
(core:register-view "attachment-tools" "attachment.card.body" "text-input" "替代文本" "attachment.alt.set" 10)
