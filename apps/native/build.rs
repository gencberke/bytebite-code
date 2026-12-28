fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // Deep native view trees (conversation plus inspector) exhaust the
    // 1 MiB default PE stack in unoptimized builds. Match the Unix stack
    // reserve. Windows commits pages lazily as the UI thread uses them.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let stack = if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
            "/STACK:8388608"
        } else {
            "-Wl,--stack,8388608"
        };
        println!("cargo:rustc-link-arg-bin=bytebite-code-native={stack}");
    }
}
