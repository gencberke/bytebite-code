use std::{env, fs, path::Path};

// Desktop tags are X.Y.Z or X.Y.Z-beta.N. A stable release follows its betas.
fn version_key(version: &str) -> ([u64; 3], bool, u64) {
    let (base, beta) = version
        .split_once("-beta.")
        .map_or((version, None), |(base, beta)| (base, Some(beta)));
    let numbers: Vec<u64> = base
        .split('.')
        .map(|number| {
            number
                .parse()
                .unwrap_or_else(|_| panic!("invalid desktop version {version:?}"))
        })
        .collect();
    let base = numbers
        .try_into()
        .unwrap_or_else(|_| panic!("invalid desktop version {version:?}"));
    let stable = beta.is_none();
    let beta = beta.map_or(0, |number| {
        number
            .parse()
            .unwrap_or_else(|_| panic!("invalid desktop version {version:?}"))
    });
    (base, stable, beta)
}

fn release_notes() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("apps/native has a parent")
        .join("desktop")
        .join("releases");
    println!("cargo:rerun-if-changed={}", directory.display());
    let installed = env::var("CARGO_PKG_VERSION").expect("CARGO_PKG_VERSION is set");
    let current = version_key(&installed);
    let mut history = Vec::new();
    for entry in fs::read_dir(&directory).expect("read apps/desktop/releases") {
        let path = entry.expect("read apps/desktop/releases").path();
        if path.extension().and_then(|extension| extension.to_str()) != Some("md")
            || !path.is_file()
        {
            continue;
        }
        let version = path
            .file_stem()
            .and_then(|name| name.to_str())
            .unwrap_or_else(|| panic!("release note path is not UTF-8: {}", path.display()));
        let key = version_key(version);
        // A stable build lists stable notes only; a beta lists every earlier note.
        if key <= current && (!current.1 || key.1) {
            let notes = fs::read_to_string(&path)
                .unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
                // Keep the generated source identical with LF or CRLF checkouts.
                .replace("\r\n", "\n")
                .replace('\r', "\n");
            history.push((version.to_owned(), notes));
        }
    }
    history.sort_by(|(left, _), (right, _)| {
        version_key(right)
            .cmp(&version_key(left))
            .then_with(|| left.cmp(right))
    });
    if history
        .first()
        .is_none_or(|(version, _)| version != &installed)
    {
        history.insert(0, (installed, String::new()));
    }
    let out = std::path::PathBuf::from(env::var_os("OUT_DIR").expect("Cargo build directory"))
        .join("release_notes.rs");
    let generated = format!("&{history:?}");
    if fs::read_to_string(&out).ok().as_deref() != Some(generated.as_str()) {
        fs::write(out, generated).expect("write generated release notes");
    }
}

// Source archives can carry the exact revision in the build environment.
// Track both HEAD and its ref in linked worktrees, including detached builds.
fn revision() {
    println!("cargo:rerun-if-env-changed=BYTEBITE_CODE_NATIVE_REVISION");
    let git = |args: &[&str]| {
        let output = std::process::Command::new("git").args(args).output().ok()?;
        output
            .status
            .success()
            .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
    };
    let revision = env::var("BYTEBITE_CODE_NATIVE_REVISION").ok().or_else(|| {
        let head = git(&["rev-parse", "--verify", "HEAD"])?;
        for name in [
            Some("HEAD".to_owned()),
            git(&["symbolic-ref", "-q", "HEAD"]),
        ]
        .into_iter()
        .flatten()
        {
            if let Some(path) = git(&["rev-parse", "--git-path", &name]) {
                println!("cargo:rerun-if-changed={path}");
            }
        }
        Some(head)
    });
    let revision = revision
        .filter(|id| id.len() == 40 && id.bytes().all(|b| b.is_ascii_hexdigit()))
        .unwrap_or_else(|| "unknown".into());
    println!("cargo:rustc-env=BYTEBITE_CODE_NATIVE_REVISION={revision}");
}

fn main() {
    revision();
    release_notes();
    println!("cargo:rerun-if-changed=build.rs");
    // Deep native view trees (conversation plus inspector) exhaust the
    // 1 MiB default PE stack in unoptimized builds. Match the Unix stack
    // reserve. Windows commits pages lazily as the UI thread uses them.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        // GPUI already supplies RT_MANIFEST. The Start shortcut and Installed
        // Apps both use the first icon in the main executable.
        println!("cargo:rerun-if-changed=app-icon.rc");
        println!("cargo:rerun-if-changed=../desktop/src-tauri/icons/icon.ico");
        embed_resource::compile_for(
            "app-icon.rc",
            ["bytebite-code-native"],
            embed_resource::NONE,
        )
        .manifest_required()
        .expect("embed the Windows application icon");

        let stack = if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
            "/STACK:8388608"
        } else {
            "-Wl,--stack,8388608"
        };
        println!("cargo:rustc-link-arg-bin=bytebite-code-native={stack}");
    }
}
