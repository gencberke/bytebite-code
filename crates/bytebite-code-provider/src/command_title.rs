//! Compact labels for shell work. These never replace executable input or approval text.
use std::collections::HashSet;
use std::path::Path;

/// Longest label, in characters: one display line beside a verb.
const LABEL_CHARS: usize = 96;
/// Steps a label names before it counts the rest.
const NAMED_STEPS: usize = 3;
const ARGUMENT_CHARS: usize = 32;

/// Providers can send an ordinary description instead of a command. Preserve short
/// labels unless they look like shell syntax, long paths or command options.
pub fn short_label(label: &str, cwd: Option<&Path>) -> Option<String> {
    let line = label.trim();
    let command = line.strip_prefix("Running ").unwrap_or(line);
    let first = command.split_whitespace().next()?;
    if !(first.starts_with('/')
        || first.starts_with("./")
        || is_assignment(first)
        || matches!(first, "export" | "source" | "eval" | "env")
        || windows_path(first)
        || command.split_whitespace().any(|word| {
            is_assignment(word)
                || word.strip_prefix('-').is_some_and(|flag| {
                    flag.starts_with(|ch: char| ch.is_ascii_alphanumeric() || ch == '-')
                })
        })
        || may_be_secret(command)
        || command.contains(['|', ';', '&', '\n'])
        || (command.len() > 64 && takes_subcommand(first)))
    {
        return None;
    }
    let target = command_target(command, cwd)
        .filter(|name| !name.is_empty() && name.chars().count() <= LABEL_CHARS)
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

/// What a command line does, step by step: "git status, rg exitCode, sed lib.rs +2 more".
/// Shell syntax is only read for display. When no step names its program, the
/// timeline falls back to "command".
pub fn command_target(command: &str, cwd: Option<&Path>) -> Option<String> {
    let unwrapped = shell_script(command);
    let mut named: Vec<(String, Option<String>)> = Vec::new();
    let mut seen = HashSet::new();
    let mut quiet = None;
    for step in steps(unwrapped.as_deref().unwrap_or(command)) {
        let Some(program) = step_target(step, cwd) else {
            continue;
        };
        // A step that only sets up or prints says nothing about the work, unless it is all there is.
        if is_quiet(&program) {
            quiet.get_or_insert(program);
            continue;
        }
        let argument = step_argument(&program, step, cwd);
        let step = (program, argument);
        if seen.insert(step.clone()) {
            named.push(step);
        }
    }
    if named.is_empty() {
        return quiet;
    }
    let mut label = String::new();
    let mut shown = 0;
    for (index, (program, argument)) in named.iter().enumerate() {
        let repeated = index > 0 && named[index - 1].0 == *program;
        let part = match argument {
            Some(argument) if repeated => argument.clone(),
            Some(argument) => format!("{program} {argument}"),
            None => program.clone(),
        };
        let fits = label.chars().count() + part.chars().count() + 12 <= LABEL_CHARS;
        if index > 0 && (index == NAMED_STEPS || !fits) {
            break;
        }
        if index > 0 {
            label.push_str(", ");
        }
        label.push_str(&part);
        shown += 1;
    }
    if shown < named.len() {
        label.push_str(&format!(" +{} more", named.len() - shown));
    }
    Some(label)
}

/// The script a shell was started for, as in `/bin/zsh -lc '…'`.
fn shell_script(command: &str) -> Option<String> {
    let mut words = shlex::split(command.trim())?.into_iter();
    let program = words.next()?;
    let name = Path::new(&program).file_name()?.to_str()?;
    (matches!(name, "sh" | "bash" | "zsh")
        && matches!(words.next()?.as_str(), "-c" | "-lc" | "-cl"))
    .then(|| words.next())
    .flatten()
}

fn is_quiet(program: &str) -> bool {
    matches!(
        program,
        "[" | "[["
            | "test"
            | "cd"
            | "echo"
            | "printf"
            | "true"
            | "set"
            | "export"
            | "pwd"
            | "mktemp"
            | "date"
            | "sleep"
    )
}

/// The steps of a script in order. A pipeline is its first command: the rest filters
/// it. Here-document bodies, comments and substitutions are not steps.
fn steps(script: &str) -> Vec<&str> {
    let bytes = script.as_bytes();
    let mut found = Vec::new();
    let mut start = 0;
    let mut end = None;
    let mut quote = None;
    let mut depth = 0_usize;
    let mut no_arith_close = false;
    let mut heredocs: Vec<&str> = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let next = bytes.get(at + 1).copied();
        match (bytes[at], quote) {
            (b'\\', None | Some(b'"')) => at += 1,
            (byte, Some(open)) => {
                if byte == open {
                    quote = None;
                }
            }
            (byte @ (b'\'' | b'"' | b'`'), None) => quote = Some(byte),
            // `$((1 << 4))` shifts; it opens no here-document. A missing `))` is recorded
            // once so repeated `((` stay linear.
            (b'$' | b'(', None)
                if !no_arith_close
                    && (script[at..].starts_with("((") || script[at..].starts_with("$((")) =>
            {
                if let Some(close) = script[at..].find("))") {
                    at += close + 1;
                } else {
                    no_arith_close = true;
                }
            }
            (b'$', None) if next == Some(b'(') => {
                depth += 1;
                at += 1;
            }
            (b'(', None) if depth > 0 => depth += 1,
            (b')', None) if depth > 0 => depth -= 1,
            (b'#', None) if at == start || bytes[at - 1].is_ascii_whitespace() => {
                end.get_or_insert(at);
                at = line_end(bytes, at);
                continue;
            }
            (b'<', None) if next == Some(b'<') && bytes.get(at + 2) == Some(&b'<') => at += 2,
            (b'<', None) if next == Some(b'<') => {
                let word = script[at + 2..].trim_start_matches(['-', ' ']);
                let quoted = word.chars().next().filter(|ch| matches!(ch, '\'' | '"'));
                heredocs.push(match quoted {
                    Some(quote) => word[1..].split(quote).next().unwrap_or(""),
                    None => word
                        .split(|ch: char| ch.is_whitespace() || matches!(ch, ';' | '&' | '|' | ')'))
                        .next()
                        .unwrap_or("")
                        .trim_matches('\\'),
                });
                if let Some(quote) = quoted {
                    // Step over the quoted word, which may hold spaces.
                    let open = script.len() - word.len();
                    at = script[open + 1..]
                        .find(quote)
                        .map_or(open, |close| open + 1 + close);
                    at += 1;
                    continue;
                }
                at += 1;
            }
            (b'|', None) if depth == 0 && next != Some(b'|') => {
                let stop = *end.get_or_insert(at);
                if stage_acts(&script[at + 1..]) {
                    found.push(&script[start..stop]);
                    start = at + 1;
                    end = None;
                }
            }
            (byte @ (b'&' | b'|' | b';' | b'\n'), None) if depth == 0 => {
                // `2>&1` and `&>file` redirect.
                if byte == b'&' && (next == Some(b'>') || at > 0 && bytes[at - 1] == b'>') {
                    at += 1;
                    continue;
                }
                found.push(&script[start..end.take().unwrap_or(at)]);
                if matches!(byte, b'&' | b'|') && next == Some(byte) {
                    at += 1;
                }
                if byte == b'\n' {
                    for mark in heredocs.drain(..) {
                        if at >= bytes.len() {
                            break;
                        }
                        at = heredoc_end(script, at, mark);
                    }
                }
                start = (at + 1).min(bytes.len());
            }
            _ => {}
        }
        at += 1;
    }
    found.push(&script[start..end.unwrap_or(bytes.len()).max(start)]);
    found
        .into_iter()
        .map(command_word)
        .filter(|step| !step.is_empty())
        .collect()
}

fn line_end(bytes: &[u8], from: usize) -> usize {
    bytes[from..]
        .iter()
        .position(|byte| *byte == b'\n')
        .map_or(bytes.len(), |line| from + line)
}

/// The newline that ends a here-document, given the one before its body.
fn heredoc_end(script: &str, newline: usize, mark: &str) -> usize {
    let bytes = script.as_bytes();
    let mut line = newline + 1;
    while line < bytes.len() {
        let end = line_end(bytes, line);
        if script[line..end].trim() == mark {
            return end;
        }
        line = end + 1;
    }
    bytes.len()
}

/// A step without the shell words around its command. Loop headers name no command.
fn command_word(step: &str) -> &str {
    let mut step = step.trim().trim_start_matches(['(', '{']).trim_start();
    while let Some(rest) = [
        "do ", "then ", "else ", "elif ", "if ", "while ", "until ", "! ",
    ]
    .iter()
    .find_map(|word| step.strip_prefix(word))
    {
        step = rest.trim_start();
    }
    let first = step.split_whitespace().next().unwrap_or("");
    if matches!(
        first,
        "for" | "case" | "done" | "fi" | "esac" | "}" | ")" | "function" | "do" | "then" | "else"
    ) {
        return "";
    }
    // `NAME=$(command)` does what its command does.
    if let Some((name, value)) = step.split_once("=$(")
        && is_assignment(&format!("{name}="))
        && let Some(inner) = value.strip_suffix(')')
    {
        return inner.split('|').next().unwrap_or(inner).trim();
    }
    step
}

/// How to read a program's words: its options without a value, those with one, and
/// which plain word names what it works on.
struct Words {
    flags: &'static str,
    valued: &'static [&'static str],
    names: Names,
}

#[derive(Clone, Copy, PartialEq)]
enum Names {
    Pattern,
    FirstPath,
    LastFile,
    /// The last file after a script.
    FileAfterScript,
    Command,
}

fn words_of(program: &str) -> Option<Words> {
    let (flags, valued, names): (_, &'static [&'static str], _) = match program {
        "rg" => (
            "nilwvcoFPSNsHILUuzaqp",
            &["-g", "--glob", "-t", "--type", "-T", "-A", "-B", "-C", "-m"],
            Names::Pattern,
        ),
        "grep" | "egrep" => (
            "nrRilwvcoEFPshHaIqLzU",
            &[
                "-A",
                "-B",
                "-C",
                "-m",
                "--include",
                "--exclude",
                "--exclude-dir",
            ],
            Names::Pattern,
        ),
        "cat" => ("nbestuvAET", &[], Names::LastFile),
        "head" | "tail" => ("qvfFr", &["-n", "-c"], Names::LastFile),
        "nl" => ("ba", &["-w", "-s"], Names::LastFile),
        "wc" => ("lwcmL", &[], Names::LastFile),
        "sed" => ("nErsi", &[], Names::FileAfterScript),
        "jq" => ("rcesSMCaj", &[], Names::FileAfterScript),
        "ls" => ("laAhtrR1FGdSps", &[], Names::FirstPath),
        "tree" => ("adfC", &["-L", "-I"], Names::FirstPath),
        "find" => ("LHP", &[], Names::FirstPath),
        "mkdir" => ("pv", &["-m"], Names::FirstPath),
        "rm" => ("rfvdiRI", &[], Names::FirstPath),
        "touch" => ("acm", &["-t", "-d", "-r"], Names::FirstPath),
        "xargs" => ("0rt", &["-n", "-I", "-P", "-L"], Names::Command),
        _ => return None,
    };
    Some(Words {
        flags,
        valued,
        names,
    })
}

/// The word that tells one use of a common program from another: the file it reads or
/// the text it looks for. An option it does not know may take the next word, so the
/// argument is left out rather than guessed.
fn step_argument(program: &str, step: &str, cwd: Option<&Path>) -> Option<String> {
    let known = words_of(program)?;
    let words = shlex::split(step)?;
    let position = words.iter().position(|word| {
        Path::new(word).file_name().and_then(|name| name.to_str()) == Some(program)
    })?;
    let mut plain: Vec<&str> = Vec::new();
    let mut words = words[position + 1..].iter().map(String::as_str);
    while let Some(word) = words.next() {
        if word
            .trim_start_matches(|ch: char| ch.is_ascii_digit())
            .starts_with(['>', '<'])
        {
            break;
        }
        let option = word.strip_prefix('-').filter(|rest| !rest.is_empty());
        match option {
            None if word.is_empty() => {}
            None => {
                plain.push(word);
                if matches!(
                    known.names,
                    Names::Pattern | Names::FirstPath | Names::Command
                ) {
                    break;
                }
            }
            Some(_) if known.names == Names::Pattern && word == "-e" => {
                plain.extend(words.next());
                break;
            }
            Some(_) if known.valued.contains(&word) => {
                words.next();
            }
            Some(rest) => {
                let understood = rest.chars().all(|ch| known.flags.contains(ch))
                    || rest.starts_with('-') && rest.contains('=')
                    || rest.chars().all(|ch| ch.is_ascii_digit())
                    || known
                        .valued
                        .iter()
                        .any(|name| name.len() == 2 && word.starts_with(name));
                if !understood {
                    return None;
                }
            }
        }
    }
    let file = |path: &&str| {
        Path::new(path)
            .file_name()
            .and_then(|name| name.to_str())
            .map(str::to_owned)
    };
    let argument = match known.names {
        Names::Pattern | Names::Command => plain.first().map(|text| (*text).to_owned()),
        Names::FirstPath => plain.first().map(|path| relative(path, cwd)),
        Names::LastFile => plain.last().and_then(file),
        Names::FileAfterScript => plain.get(1..)?.last().and_then(file),
    }?;
    let argument = argument.trim();
    if argument.is_empty()
        || argument == "."
        || argument.contains(['$', '`', '\n'])
        || may_be_secret(argument)
    {
        return None;
    }
    Some(match argument.char_indices().nth(ARGUMENT_CHARS) {
        Some((end, _)) => format!("{}…", &argument[..end]),
        None => argument.to_owned(),
    })
}

/// Labels show in folded rows and lists, so a searched password or token stays in the
/// full command only.
fn may_be_secret(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    text.contains('=')
        || (text.contains("://") && (text.contains('@') || text.contains('?')))
        || lower.contains("bearer ")
        || [
            "ghp_",
            "gho_",
            "github_pat_",
            "glpat-",
            "sk-",
            "xox",
            "akia",
            "eyj",
        ]
        .iter()
        .any(|mark| lower.contains(mark))
        || text
            .split(|ch: char| !ch.is_ascii_alphanumeric())
            .any(|run| {
                run.len() >= 20
                    && run.contains(|ch: char| ch.is_ascii_digit())
                    && run.contains(|ch: char| ch.is_ascii_alphabetic())
            })
}

/// A later stage of a pipeline that acts on something rather than filtering text.
fn stage_acts(rest: &str) -> bool {
    matches!(
        rest.split_whitespace().next().unwrap_or(""),
        "xargs"
            | "kubectl"
            | "ssh"
            | "sh"
            | "bash"
            | "zsh"
            | "tee"
            | "sudo"
            | "psql"
            | "sqlite3"
            | "docker"
            | "patch"
            | "git"
            | "gh"
            | "pbcopy"
    )
}

/// The program one step runs, with its subcommand or script.
fn step_target(command: &str, cwd: Option<&Path>) -> Option<String> {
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
        let mut subcommand = args.next();
        while name == "git" && subcommand.is_some_and(|word| word.starts_with('-')) {
            if matches!(subcommand, Some("-C" | "-c")) {
                args.next();
            }
            subcommand = args.next();
        }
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
    !may_be_secret(word)
        && word.starts_with(|ch: char| ch.is_ascii_alphabetic())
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

    #[test]
    fn a_chain_names_its_steps_instead_of_only_the_first() {
        let cwd = Path::new("/work/app");
        for (line, target) in [
            (
                "git status --short && rg -n \"exitCode\" crates | head -20; sed -n '1,80p' src/lib.rs",
                "git status, rg exitCode, sed lib.rs",
            ),
            // Repeats of one program share its name, and the rest is counted.
            (
                "sed -n 1,5p a.rs; sed -n 1,5p b.rs; cargo test -p engine 2>&1 | tail -3; git diff; ls /work/app/docs",
                "sed a.rs, b.rs, cargo test +2 more",
            ),
            // Setup and printing are not the work.
            (
                "cd /work/app && set -e\necho '== build'\npnpm build",
                "pnpm build",
            ),
            ("echo start; echo done", "echo"),
            ("git -C /elsewhere --no-pager log -3", "git log"),
            // A here-document's body, a comment and a loop's header are not steps.
            (
                "python3 - <<'EOF'\nimport os; rm = 1\ncargo test\nEOF\ngit diff",
                "python3, git diff",
            ),
            ("# first; look\nfor f in *.rs; do wc -l \"$f\"; done", "wc"),
            (
                "D=$(mktemp -d); N=$(git rev-parse HEAD | cut -c1-8); cargo build",
                "git rev-parse, cargo build",
            ),
            (
                "/bin/zsh -lc \"rg -g '*.rs' 'a | b' src && cat docs/a.md\"",
                "rg a | b, cat a.md",
            ),
        ] {
            assert_eq!(
                command_target(line, Some(cwd)).as_deref(),
                Some(target),
                "{line}"
            );
        }
    }

    #[test]
    fn a_label_never_guesses_an_argument_or_shows_a_secret() {
        for (line, target) in [
            ("rg -n --type rust foo src", "rg foo"),
            ("grep -rn --include '*.rs' foo src", "grep foo"),
            ("rg --colors x foo", "rg"),
            ("grep -f patterns.txt file.txt", "grep"),
            ("mkdir -m 755 build", "mkdir build"),
            ("ls -I node_modules src", "ls"),
            ("grep password=hunter2 .env", "grep"),
            ("rg -e ghp_abcdef src", "rg"),
            ("npm run ghp_abcdef", "npm run"),
            ("git ghp_abcdef", "git"),
            ("rg 9f8e7d6c5b4a39281706abcd logs", "rg"),
            ("jq -n --arg token hunter2", "jq"),
        ] {
            assert_eq!(
                command_target(line, None).as_deref(),
                Some(target),
                "{line}"
            );
        }
    }

    #[test]
    fn steps_that_do_the_work_are_not_hidden() {
        for (line, target) in [
            (
                "echo $((1 << 4))\ncargo test\ngit push",
                "cargo test, git push",
            ),
            ("cat <<\"E O\"\nrm x\nE O\ngit push", "cat, git push"),
            (
                "cat list.txt | sort | xargs -0 rm -rf",
                "cat list.txt, xargs rm",
            ),
            ("[ -f x ] && rm x", "rm x"),
        ] {
            assert_eq!(
                command_target(line, None).as_deref(),
                Some(target),
                "{line}"
            );
        }
    }

    #[test]
    fn odd_shell_text_never_panics_and_stays_one_line() {
        for line in [
            "",
            "\\",
            "'",
            "a <<",
            "a <<EOF",
            "$(",
            "\u{e7}\u{1f642} && \u{131}",
            "& | ;",
            "x=$(",
            "# only",
        ] {
            let label = command_target(line, None);
            assert!(label.is_none_or(|label| !label.contains('\n')), "{line}");
        }
    }

    #[test]
    fn repeated_unclosed_arithmetic_and_credential_urls_stay_fast_and_redacted() {
        let unclosed = "$((".repeat(20_000);
        let started = std::time::Instant::now();
        let _ = command_target(&unclosed, None);
        assert!(
            started.elapsed() < std::time::Duration::from_secs(1),
            "unclosed arithmetic stayed linear"
        );
        assert_eq!(
            command_target("rg https://admin:hunter2@host.com src", None).as_deref(),
            Some("rg")
        );
        assert_eq!(
            short_label("export GITHUB_TOKEN=ghp_1234567890abcdef", None).as_deref(),
            Some("export")
        );
    }
}
