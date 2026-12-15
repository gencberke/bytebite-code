use std::{env, fs, path::PathBuf};
fn main() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../apps/desktop/src/generated/contracts.ts");
    let source = bytebite_code_contracts::typescript();
    if env::args().any(|arg| arg == "--check") {
        assert_eq!(
            fs::read_to_string(&path).expect("generate contracts first"),
            source,
            "generated contracts are stale: run pnpm contracts"
        );
    } else {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, source).unwrap();
    }
}
