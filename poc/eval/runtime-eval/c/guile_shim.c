/* Phase 1：Guile 3 的 C shim——把 SCM 细节关在 C 里，Rust 只经 c_long/char* 交互。
 * 这是"Rust embedding Guile"的真实测试路径（不做 subprocess 冒充）。 */
#include <libguile.h>
#include <stdlib.h>

static SCM poc_rust_add(SCM a, SCM b) { return scm_sum(a, b); }

void poc_guile_init(void) { scm_init_guile(); }

long poc_guile_eval_long(const char *expr) {
    SCM v = scm_c_eval_string(expr);
    return scm_to_long(v);
}

/* 调用者用 free() 释放。 */
char *poc_guile_eval_string(const char *expr) {
    SCM v = scm_c_eval_string(expr);
    return scm_to_utf8_string(v);
}

long poc_guile_call_add(long a, long b) {
    SCM f = scm_c_eval_string("(lambda (x y) (+ x y))");
    return scm_to_long(scm_call_2(f, scm_from_long(a), scm_from_long(b)));
}

/* Scheme -> Rust：把 Rust 侧的 C 函数注册成 Scheme gsubr。 */
void poc_guile_register_add(void) {
    scm_c_define_gsubr("rust-add", 2, 0, 0, (scm_t_subr)poc_rust_add);
}