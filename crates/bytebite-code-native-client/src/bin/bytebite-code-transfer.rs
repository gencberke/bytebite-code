//! `bytebite-code-transfer <beta data folder> <localstorage.sqlite3> <new native
//! folder> [--beside]`. Copies a beta profile and never writes to it. Quit the
//! beta first. An interrupted copy can simply be run again.
use bytebite_code_native_client::host::transfer::{Source, copy};
use std::path::Path;

fn main() -> Result<(), String> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let beside = args.iter().any(|arg| arg == "--beside");
    args.retain(|arg| arg != "--beside");
    let [profile, interface, destination] = args.as_slice() else {
        return Err(
            "Expected the beta data folder, its localstorage.sqlite3 and a new folder.".into(),
        );
    };
    let source = Source {
        profile: Path::new(profile),
        interface: Path::new(interface),
    };
    let copied = copy(&source, Path::new(destination), beside)?;
    println!(
        "Copied {} sessions and {} turns. {} records of paired computers were left out.",
        copied.sessions, copied.turns, copied.left_remote
    );
    Ok(())
}
