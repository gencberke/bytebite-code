//! Deterministic external peer for the OpenCode adapter; not an OpenCode implementation.
//!
//! It answers the checks the adapter runs: `--version` and `--standalone
//! models`, with output shaped as OpenCode 2.4.2 prints it (OpenCode protocol
//! findings). `opencode acp` is not scripted yet (GEN-302 slice 4).
//!
//! Set `SPHYRNA_OPENCODE_SCENARIO` to `old-version` for a release below the
//! floor, or `no-models` for a listing that fails. Plain `models` without
//! `--standalone` would start OpenCode's background service and is refused.

use std::{env, process::exit};

fn main() {
    let scenario = env::var("SPHYRNA_OPENCODE_SCENARIO").unwrap_or_else(|_| "text".into());
    let args: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["--version"] => {
            let version = if scenario == "old-version" {
                "2.3.0"
            } else {
                "2.4.2"
            };
            println!("opencode v{version}");
        }
        ["--standalone", "models"] | ["models", "--standalone"] => {
            if scenario == "no-models" {
                eprintln!("Error: failed to load the model list");
                exit(1);
            }
            print!(
                "opencode/deepseek-v4.1-flash-free\n\
                 opencode/big-pickle\n\
                 opencode-go/kimi-k3\n"
            );
        }
        ["models", ..] => {
            eprintln!("scripted peer: plain `models` would start the background service");
            exit(3);
        }
        _ => {
            eprintln!("usage: sphyrna-scripted-opencode --version | --standalone models");
            exit(2);
        }
    }
}
