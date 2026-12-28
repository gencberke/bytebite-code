//! Linux-only sibling executable. The main application does not link GTK.
#[cfg(target_os = "linux")]
mod display;
#[cfg(target_os = "linux")]
mod page;
#[cfg(target_os = "linux")]
#[path = "../../native/src/preview/linux/protocol.rs"]
mod protocol;

#[cfg(not(target_os = "linux"))]
fn main() {}

#[cfg(target_os = "linux")]
fn main() {
    // Keep the package identity in executable data through LTO and symbol stripping.
    #[cfg(not(debug_assertions))]
    std::hint::black_box(concat!(
        "BYTEBITE_CODE_EXECUTABLE_V1:",
        env!("CARGO_BIN_NAME"),
        ":",
        env!("CARGO_PKG_VERSION"),
        "\0"
    ));
    // A direct launch outside the private PID/network/mount namespaces
    // must not create a display or open WebKit.
    if !confined() {
        std::process::exit(1);
    }
    if let Err(error) = display::run() {
        eprintln!("Cannot prepare private page display: {error}");
        std::process::exit(1);
    }
}

#[cfg(target_os = "linux")]
fn confined() -> bool {
    std::process::id() <= 4
        && std::env::current_exe().is_ok_and(|path| path == std::path::Path::new("/page"))
        && std::fs::read_to_string("/proc/self/status").is_ok_and(|status| {
            status.lines().any(|line| {
                line.strip_prefix("CapEff:")
                    .is_some_and(|caps| caps.trim() == "0000000000000000")
            })
        })
        && std::fs::read_to_string("/proc/net/dev").is_ok_and(|network| {
            network.lines().skip(2).all(|line| {
                line.split_once(':')
                    .is_some_and(|(name, _)| name.trim() == "lo")
            })
        })
}
