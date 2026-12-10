;; Scheme 版 file-completion（迁移自 Rust plugins/file-completion）。
;; 真实读目录经 core:fs-list → poc-fs-core（B 类能力），根由宿主 config 白名单控制。

(define (plugin:file-candidates prefix)
  (let ((root (core:config "fs.allowed_root")))
    (if (string=? root "")
        "[]"
        (let ((files (core:fs-list root 50)))
          (if (string=? files "[]") "[]" files)))))

(core:register-function "file-completion" "plugin:file-candidates" "Project file completion candidates")
(core:register-completion-source "file-completion" "files" "@" "plugin:file-candidates")
