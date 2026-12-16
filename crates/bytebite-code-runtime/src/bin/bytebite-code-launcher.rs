fn main() {
    if let Err(error) = bytebite_code_runtime::launcher() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
