;; Scheme 版 file-completion（迁移自 Rust plugins/file-completion）。
;; 13.4 对拍：候选与过滤语义逐字对齐 Rust——
;;   5 个 demo 文件；insert_text 带 @ 前缀（write-back 保留 @）；
;;   过滤 = to_lowercase().contains()（经 core:string-contains-ci）。
;;
;; 真实宿主可改走 core:fs-list；POC 保持与 Rust demo 同一清单，保证行为对拍。

(define (plugin:file-candidates prefix)
  (let ((known (list "project-docs.md"
                     "design-notes.txt"
                     "meeting-2026-11-14.md"
                     "架构总览.md"
                     "用户手册.pdf")))
    (define (emit items acc)
      (if (null? items)
          acc
          (emit (cdr items)
                (if (core:string-contains-ci (car items) prefix)
                    (string-append acc
                                   (if (string=? acc "") "" ",")
                                   "{\"label\":\"" (car items)
                                   "\",\"insert_text\":\"@" (car items) "\"}")
                    acc))))
    (string-append "[" (emit known "") "]")))

(core:register-function "file-completion" "plugin:file-candidates" "Project file completion candidates")
(core:register-completion-source "file-completion" "files" "@" "plugin:file-candidates")