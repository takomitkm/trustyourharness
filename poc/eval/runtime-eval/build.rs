fn main() {
    // Guile 的 C shim 只在显式开启 `guile` feature 且 Linux 时编译；
    // 当前 ubuntu-latest 无 libguile-3.0-dev，不能把缺头文件误判成 embedding 通过。
    if std::env::var_os("CARGO_FEATURE_GUILE").is_some() && cfg!(target_os = "linux") {
        println!("cargo:rustc-link-lib=guile-3.0");
        cc::Build::new()
            .file("c/guile_shim.c")
            .include("/usr/include/guile/3.0")
            .warnings(false)
            .compile("poc_guile_shim");
    } else {
        println!("cargo:rustc-env=POC_GUILE_SHIM=disabled");
    }
}
