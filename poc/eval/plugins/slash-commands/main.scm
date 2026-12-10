;; Scheme 版 slash-commands（迁移自 Rust plugins/slash-commands）。
;; 行为保真（13.4 对拍）：输出形状与 Rust 版逐字一致——
;;   /clear → {"action":"clear-draft"}
;;   /help  → {"action":"show-help","commands":[<宿主命令表>]}
;;   候选   → "/help 帮助" / "/clear 清理上下文"（label 与 insert_text 同 Rust）
;;
;; 只用 Steel 确定可用的原语：string-append / string-length / substring /
;; string=? / = / > / + / #t / #f，不用 let/define-in-body/set!（Steel 解析不过）。

;; needle 是否出现在 haystack 里（纯递归，pos 作参数）。
(define (scan-contains needle haystack pos)
  (if (> pos (- (string-length haystack) (string-length needle)))
      #f
      (if (string=? (substring haystack pos (+ pos (string-length needle))) needle)
          #t
          (scan-contains needle haystack (+ pos 1)))))

(define (contains needle haystack)
  (if (= (string-length needle) 0)
      #t
      (scan-contains needle haystack 0)))

(define (plugin:slash-clear args)
  "{\"action\":\"clear-draft\"}")

(define (plugin:slash-help args)
  (string-append "{\"action\":\"show-help\",\"commands\":" (core:list-command-ids) "}"))

(define (plugin:slash-candidates prefix)
  (if (or (contains prefix "/help 帮助")
          (contains prefix "/help")
          (contains prefix "/clear 清理上下文")
          (contains prefix "/clear"))
      "[\"/help 帮助\",\"/clear 清理上下文\"]"
      "[]"))

(core:register-function "slash-commands" "plugin:slash-clear" "Clear draft action")
(core:register-function "slash-commands" "plugin:slash-help" "Show help action")
(core:register-function "slash-commands" "plugin:slash-candidates" "Slash candidates")
(core:register-command "slash-commands" "slash.clear" "Clear the draft" "plugin:slash-clear")
(core:register-command "slash-commands" "slash.help" "List commands" "plugin:slash-help")
(core:register-completion-source "slash-commands" "slash-commands" "/" "plugin:slash-candidates")
