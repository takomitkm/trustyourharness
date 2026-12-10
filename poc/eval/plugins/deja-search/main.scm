;; Scheme 版 deja-search（迁移自 Rust plugins/deja-search）。
;; 降级纪律（dsh-deja 同款）：
;;   core:deja-resolve 返回空串 → **不注册任何命令**（诚实缺席，不伪造功能）；
;;   有二进制才注册 version/search。
;;
;; 差异说明（承接 Rust 版头部注释）：这里用 core:register-tool 补齐了 dsh-deja
;; 原版的 **model-facing tool** 面（Rust 版只注册了用户命令面）。

(define (plugin:deja-version args)
  (core:deja-run "[\"version\"]"))

(define (plugin:deja-search query)
  (core:deja-run (string-append "[\"search\",\"" query "\"]")))

(define (plugin:deja-init)
  (if (string=? (core:deja-resolve) "")
      "skip"
      (begin
        (core:register-command "deja-search" "deja.version" "deja version" "plugin:deja-version")
        (core:register-command "deja-search" "deja.search" "search sessions" "plugin:deja-search")
        (core:register-tool "deja-search"
                            "deja.session_search"
                            "Search the session history of other coding agents"
                            "{\"type\":\"object\",\"properties\":{\"query\":{\"type\":\"string\"}}}"
                            "plugin:deja-search")
        "registered")))

(core:register-function "deja-search" "plugin:deja-init" "Initialize deja commands if binary available")
(core:register-function "deja-search" "plugin:deja-version" "deja --version")
(core:register-function "deja-search" "plugin:deja-search" "deja search")
