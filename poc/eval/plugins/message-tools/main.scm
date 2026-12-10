;; Plugin C：S1 新面的示范——模型可见工具 / 通用事件 / prompt 上下文 / 能力探测。
;;
;; 形态对齐 DSH：
;;   core:register-tool      ≈ ctx.tools.register(defineTool({name, description, parameters}))
;;   core:on-event          ≈ ctx.on("event", handler)
;;   core:add-prompt-context≈ ctx.systemPrompt.context({...})
;;   core:has-capability?   ≈ ctx.inject([...]) 缺失即降级（不崩）
;;
;; 降级纪律：能力缺失时**跳过对应功能**，不伪造。

(define (plugin:tool-summarize args)
  (string-append "[tool] " args))

(define (plugin:on-compose payload)
  (string-append "[event] " payload))

(define (plugin:capabilities-report)
  (string-append (if (core:has-capability? "core:render-markdown")
                     "markdown:yes"
                     "markdown:no")
                 " "
                 (if (core:has-capability? "fs:write") "fs:yes" "fs:no")))

(core:register-tool "message-tools"
                    "message.summarize"
                    "Summarize a message payload"
                    "{\"type\":\"object\",\"properties\":{\"text\":{\"type\":\"string\"}}}"
                    "plugin:tool-summarize")
(core:on-event "message-tools" "message-compose" "plugin:on-compose")
(core:add-prompt-context "message-tools" "{\"source\":\"message-tools\"}")
