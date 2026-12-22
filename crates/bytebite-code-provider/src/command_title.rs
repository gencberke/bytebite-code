//! Compact labels for shell work. These never replace executable input or approval text.
use std::path::Path;

/// Providers can send an ordinary description instead of a command. Preserve short
/// labels unless they look like shell syntax, long paths or command options.
pub fn short_label(label: &str, cwd: Option<&Path>) -> Option<String> {
    let line = label.trim();
    let command = line.strip_prefix("Running ").unwrap_or(line);
    let first = command.split_whitespace().next()?;
    if !(first.starts_with('/')
        || first.starts_with("./")
        || is_assignment(first)
        || windows_path(first)
        || command.split_whitespace().any(|word| {
            word.strip_prefix('-').is_some_and(|flag| {
                flag.starts_with(|ch: char| ch.is_ascii_alphanumeric() || ch == '-')
            })
        })
        || command.contains(['|', ';', '&', '\n'])
        || (command.len() > 64 && takes_subcommand(first)))
    {
        return None;
    }
    let target = command_target(command, cwd)
        .filter(|name| !name.is_empty() && name.chars().count() <= 64)
        .unwrap_or_else(|| "command".to_owned());
    (target != label).then_some(target)
}

fn windows_path(word: &str) -> bool {
    let word = word.trim_start_matches(['\'', '"']);
    [".\\", "..\\", "\\\\"]
        .iter()
        .any(|prefix| word.starts_with(*prefix))
        || (word.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
            && word.as_bytes().get(1..3) == Some(b":\\"))
}

// Shell syntax is only read for display. When the executable is computed or missing,
// the timeline falls back to "command".
pub fn command_target(command: &str, cwd: Option<&Path>) -> Option<String> {
    let mut line = command.trim();
    let mut unwrapped;
    loop {
        let (step, rest) = first_step(line);
        // POSIX shlex consumes unquoted Windows separators as escapes.
        let normalized;
        let step = if step.split_whitespace().any(windows_path) {
            normalized = step.replace('\\', "/");
            normalized.as_str()
        } else {
            step
        };
        let words = shlex::split(step)?;
        if words.is_empty() && !rest.is_empty() {
            line = rest;
            continue;
        }
        let mut args = words.iter().map(String::as_str).peekable();
        let program = loop {
            let word = args.next()?;
            if is_assignment(word) {
                continue;
            }
            if !literal_program(word) {
                return None;
            }
            let name = Path::new(word).file_name()?.to_str()?;
            let next = args.peek().copied();
            if matches!(name, "env" | "time" | "sudo" | "npx" | "bunx")
                && next.is_some_and(|arg| !arg.starts_with('-'))
            {
                continue;
            }
            if matches!(
                (name, next),
                ("pnpm" | "npm" | "yarn" | "bun", Some("exec" | "dlx" | "x"))
                    | ("uv" | "poetry", Some("run"))
            ) {
                args.next();
                continue;
            }
            break word;
        };
        let name = Path::new(program).file_name()?.to_str()?;
        if name == "cd" && !rest.trim().is_empty() {
            line = rest;
            continue;
        }
        let subcommand = args.next();
        let shell = matches!(name, "sh" | "bash" | "zsh");
        if shell && matches!(subcommand, Some("-c" | "-lc" | "-cl")) {
            unwrapped = args.next()?.to_owned();
            line = &unwrapped;
            continue;
        }
        if name == "deno" && subcommand == Some("run") {
            return args.next().and_then(|script| script_target(script, cwd));
        }
        if shell || matches!(name, "node" | "python" | "python3" | "ruby" | "tsx") {
            let script = if subcommand == Some("--") {
                args.next()
            } else {
                subcommand
            };
            return Some(
                script
                    .and_then(|script| script_target(script, cwd))
                    .unwrap_or_else(|| name.to_owned()),
            );
        }
        let path = program.strip_prefix("./").unwrap_or(program);
        let relative_path = relative(path, cwd);
        let mut target = if Path::new(&relative_path).is_relative() && !relative_path.contains(":/")
        {
            relative_path
        } else {
            name.to_owned()
        };
        if takes_subcommand(name)
            && let Some(word) = subcommand.filter(|word| subcommand_name(word))
        {
            target.push(' ');
            target.push_str(word);
            if word == "run"
                && matches!(name, "npm" | "pnpm" | "yarn" | "bun")
                && let Some(script) = args.next().filter(|arg| subcommand_name(arg))
            {
                target.push(' ');
                target.push_str(script);
            }
        }
        return Some(target);
    }
}

// Positional words for other programs are arguments, such as the text passed to echo.
fn takes_subcommand(name: &str) -> bool {
    matches!(
        name,
        "cargo"
            | "git"
            | "pnpm"
            | "npm"
            | "yarn"
            | "bun"
            | "vite"
            | "vitest"
            | "go"
            | "gh"
            | "docker"
            | "kubectl"
            | "uv"
    )
}

fn subcommand_name(word: &str) -> bool {
    word.starts_with(|ch: char| ch.is_ascii_alphabetic())
        && word
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || "-_:".contains(ch))
}

fn is_assignment(word: &str) -> bool {
    word.split_once('=').is_some_and(|(key, _)| {
        key.starts_with(|ch: char| ch.is_ascii_alphabetic() || ch == '_')
            && key
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
    })
}

fn literal_program(word: &str) -> bool {
    !word.is_empty()
        && !word.starts_with('-')
        && !word.contains(['$', '`', '*', '?', '(', ')', '<', '>', '\n'])
}

fn script_target(script: &str, cwd: Option<&Path>) -> Option<String> {
    literal_program(script).then(|| {
        let path = relative(script.strip_prefix("./").unwrap_or(script), cwd);
        if path.as_bytes().get(1..3) == Some(b":/") || path.starts_with("//") {
            path.rsplit('/').next().unwrap_or(&path).to_owned()
        } else {
            path
        }
    })
}

// Shlex handles the words; shell operators also delimit steps when no spaces surround them.
fn first_step(line: &str) -> (&str, &str) {
    let mut quote = None;
    let mut escaped = false;
    for (index, ch) in line.char_indices() {
        if escaped {
            escaped = false;
        } else if ch == '\\' && quote != Some('\'') {
            escaped = true;
        } else if let Some(end) = quote {
            if ch == end {
                quote = None;
            }
        } else if matches!(ch, '\'' | '"') {
            quote = Some(ch);
        } else if matches!(ch, '&' | '|' | ';' | '\n') {
            return (
                &line[..index],
                line[index..].trim_start_matches(['&', '|', ';', '\n', ' ', '\t']),
            );
        }
    }
    (line, "")
}

/// `path` as shown beside the command's folder (`path_spelling::shown`), or
/// whole when the folder is unknown.
pub fn relative(path: &str, cwd: Option<&Path>) -> String {
    match cwd {
        Some(cwd) => bytebite_code_contracts::path_spelling::shown(path, cwd),
        None => path.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_labels_preserve_prose_and_hide_shell_wrappers() {
        assert_eq!(short_label("Run the desktop checks", None), None);
        assert_eq!(short_label("Run tests - watch mode", None), None);
        for (line, target) in [
            (r"C:\Tools\cargo.exe --version", "cargo.exe"),
            (r"python C:\Tools\check.py -q", "check.py"),
            (r#""C:\Program Files\tool.exe" -q"#, "tool.exe"),
            (
                "Running /bin/zsh -lc 'cd apps/desktop && pnpm exec vite build --port 8321'",
                "vite build",
            ),
            ("/bin/bash -c 'cargo test -p engine'", "cargo test"),
            ("npm run dev -- --port 5179", "npm run dev"),
            ("NODE_ENV=test npx vitest run src/engine", "vitest run"),
            ("/bin/zsh -lc 'unterminated", "command"),
        ] {
            assert_eq!(short_label(line, None).as_deref(), Some(target));
        }
    }
}
