#[cfg(unix)]
mod remote_pty;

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
    // Normal launcher argv[1] is a descriptor or an absolute private
    // directory. Never inspect the provider's arguments for this mode.
    #[cfg(unix)]
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--remote-pty")) {
        if let Err(error) = remote_pty::run() {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return;
    }
    if let Err(error) = bytebite_code_runtime::launcher() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
