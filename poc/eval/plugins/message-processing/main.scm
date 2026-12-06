(define (plugin:process-message message)
  (plugin:format-message message))

(define (plugin:advice-format original message)
  (string-append "[advised] " (original message)))

(define (plugin:mode-on) #t)
(define (plugin:mode-off) #t)

(core:register-function "message-processing" "plugin:process-message" "Process a message through plugin A")
(core:register-function "message-processing" "plugin:advice-format" "Advice for format-message")
(core:register-command "message-processing" "process-message" "Process a message" "plugin:process-message")
(core:register-advice "message-processing" "plugin:format-message" "plugin:advice-format")
(core:define-mode "message-processing" "message-mode" "Message processing mode" "plugin:mode-on" "plugin:mode-off")
