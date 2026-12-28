//! The loader runs inside the game, on computers that may not have Microsoft's C++ runtime. So it brings that along.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }
    for (shared, own) in [("msvcrt", "libcmt"), ("vcruntime", "libvcruntime"), ("ucrt", "libucrt")] {
        println!("cargo:rustc-cdylib-link-arg=/NODEFAULTLIB:{shared}");
        println!("cargo:rustc-cdylib-link-arg=/DEFAULTLIB:{own}");
    }
}
