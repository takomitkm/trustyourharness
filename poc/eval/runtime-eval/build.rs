fn main() {
    // Guile 的 C shim 只在 Linux/CI 编译（需要 libguile-3.0-dev）。
    // 本机 Windows 上跳过，避免把系统级依赖带进日常 cargo check。
    #[cfg(target_os = "linux")]
    {
        println!("cargo:rustc-link-lib=guile-3.0");
        cc::Build::new()
            .file("c/guile_shim.c")
            .include("/usr/include")
            .warnings(false)
            .compile("poc_guile_shim");
    }
}