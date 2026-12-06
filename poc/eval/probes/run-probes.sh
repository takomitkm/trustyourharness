#!/usr/bin/env bash
# Phase 1：Chez / Racket 的 CLI 级探针 + 嵌入库存在性取证。
# 这些不是 Rust embedding 测试；embedding 证据由 runtime-eval（Steel/Guile）提供。
set -u

echo "== embedded libraries =="
ldconfig -p 2>/dev/null | grep -Ei 'guile|chez|racket' || echo "(none)"

echo "== package files (libs/headers) =="
for p in guile-3.0 libguile-3.0-dev chezscheme racket; do
  echo "-- $p"
  dpkg -L "$p" 2>/dev/null | grep -Ei '/(lib|include)/.*\.(so|a|h)(\.[0-9.]+)?$' | head -12 || true
done

echo "== chez CLI probe =="
cat > /tmp/chez-probe.scm <<'EOF'
(define (add1 x) (+ x 1))
(display (add1 41)) (newline)
(define-syntax twice (syntax-rules () ((_ e) (begin e e))))
(twice (begin (display "macro-ok") (newline)))
(display (guard (e (#t (display "caught-error"))) (error "boom"))) (newline)
EOF
if command -v chez >/dev/null 2>&1; then
  chez --script /tmp/chez-probe.scm
elif command -v scheme >/dev/null 2>&1; then
  scheme --script /tmp/chez-probe.scm
else
  echo "chez CLI missing"
fi

echo "== racket CLI probe =="
cat > /tmp/racket-probe.rkt <<'EOF'
#lang racket
(define (add1 x) (+ x 1))
(displayln (add1 41))
(define-syntax-rule (twice e) (begin e e))
(twice (displayln "macro-ok"))
(with-handlers ([exn:fail? (lambda (e) (displayln "caught-error"))]) (error "boom"))
EOF
if command -v racket >/dev/null 2>&1; then
  racket /tmp/racket-probe.rkt
else
  echo "racket CLI missing"
fi