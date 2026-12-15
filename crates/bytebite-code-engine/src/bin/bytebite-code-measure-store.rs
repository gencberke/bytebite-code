//! Write a disposable, generated history store of a known size for
//! measurements (GEN-62). Prints a JSON summary on success.

use bytebite_code_engine::measurement::{StoreSpec, generate_store};
use std::{path::PathBuf, process::ExitCode};

const USAGE: &str = "Usage: bytebite-code-measure-store --out <new folder> --workspace <folder> \
[--sessions 20] [--turns 10] [--items 10] [--text-bytes 2048] [--seed 1]";

fn main() -> ExitCode {
    match run(std::env::args().skip(1).collect()) {
        Ok(summary) => {
            println!("{summary}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}\n{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn run(arguments: Vec<String>) -> Result<String, String> {
    let mut out = None;
    let mut spec = StoreSpec {
        sessions: 20,
        turns_per_session: 10,
        items_per_turn: 10,
        text_bytes: 2048,
        seed: 1,
        workspace: PathBuf::new(),
    };
    let mut pairs = arguments.chunks(2);
    for pair in &mut pairs {
        let [name, value] = pair else {
            return Err(format!("Missing value for {}", pair[0]));
        };
        let number = || {
            value
                .parse::<u64>()
                .map_err(|_| format!("{name} needs a whole number, got '{value}'"))
        };
        let small =
            || number().and_then(|n| u32::try_from(n).map_err(|_| format!("{name} is too large")));
        match name.as_str() {
            "--out" => out = Some(PathBuf::from(value)),
            "--workspace" => spec.workspace = PathBuf::from(value),
            "--sessions" => spec.sessions = small()?,
            "--turns" => spec.turns_per_session = small()?,
            "--items" => spec.items_per_turn = small()?,
            "--text-bytes" => spec.text_bytes = number()? as usize,
            "--seed" => spec.seed = number()?,
            _ => return Err(format!("Unknown argument '{name}'")),
        }
    }
    let out = out.ok_or("--out is required")?;
    if spec.workspace.as_os_str().is_empty() {
        return Err("--workspace is required".into());
    }
    let summary = generate_store(&out, &spec)?;
    serde_json::to_string_pretty(&summary).map_err(|error| error.to_string())
}
