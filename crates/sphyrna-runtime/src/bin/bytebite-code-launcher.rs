fn main() {
    if let Err(error) = sphyrna_runtime::launcher() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
