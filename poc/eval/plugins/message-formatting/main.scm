(define (plugin:format-message message)
  (string-append "[formatted] " (core:render-markdown message)))

(define (plugin:format-hook message)
  (string-append "[hook] " message))

(core:register-function "message-formatting" "plugin:format-message" "Format a message through Rust Markdown renderer")
(core:register-function "message-formatting" "plugin:format-hook" "Hook handler for formatted messages")
(core:register-command "message-formatting" "format-message" "Format a message" "plugin:format-message")
(core:register-hook "message-formatting" "message-formatted" "plugin:format-hook")
