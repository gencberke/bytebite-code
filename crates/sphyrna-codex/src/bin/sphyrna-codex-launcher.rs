fn main() {
    if let Err(error) = sphyrna_codex::launch_runtime_job() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
