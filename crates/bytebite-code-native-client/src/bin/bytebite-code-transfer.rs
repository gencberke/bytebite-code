//! `bytebite-code-transfer <beta data folder> <localstorage.sqlite3> <new native
//! folder> --beside|--replace`. Copies a beta profile and never writes to it.
//! Quit the beta first. An interrupted copy can simply be run again.
use bytebite_code_native_client::host::transfer::{Source, copy};
use std::path::Path;

const USAGE: &str = "Expected the beta data folder, its localstorage.sqlite3, a new folder, \
and --beside (both apps stay in use) or --replace (the beta is not used again).";

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [profile, interface, destination, mode] = args.as_slice() else {
        return Err(USAGE.into());
    };
    let beside = match mode.as_str() {
        "--beside" => true,
        "--replace" => false,
        _ => return Err(USAGE.into()),
    };
    let source = Source {
        profile: Path::new(profile),
        interface: Path::new(interface),
    };
    let copied = copy(&source, Path::new(destination), beside)?;
    println!(
        "Copied {} sessions, {} turns, {} drafts and {} unconfirmed messages.",
        copied.sessions, copied.turns, copied.drafts, copied.pending
    );
    if copied.missing_attachments > 0 {
        println!(
            "{} attachments have no file in the beta either.",
            copied.missing_attachments
        );
    }
    if copied.left_remote > 0 {
        println!(
            "Left out {} records of paired computers, {} of them with unsent text. Pair again.",
            copied.left_remote, copied.left_remote_drafts
        );
    }
    println!("Keep {profile}. Sign-ins, worktrees and Skills are still used from there.");
    if beside {
        println!(
            "Both apps stay in use. In the copy, resuming after a limit, archiving, deleting and \
idle compaction no longer happen by themselves. Continue each session in one app only, or fork \
it first. Later changes in one app do not reach the other."
        );
    } else {
        println!("Do not open the beta again. Both would act on the same sessions.");
    }
    Ok(())
}
