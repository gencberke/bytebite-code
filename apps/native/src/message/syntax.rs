//! Native, bounded lexical coloring. Only UTF-8 ranges are passed to TextView,
//! leaving the original code untouched for selection and copy.
use gpui::{HighlightStyle, Hsla, rgb};
use gpui_base::text::CodeBlock;
use std::{
    ops::Range,
    sync::{Arc, OnceLock},
};

type Runs = Vec<(Range<usize>, HighlightStyle)>;

/// The code colors of the beta's `--syntax-*` tokens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Token {
    Keyword,
    Function,
    Number,
    String,
    Constant,
    Type,
    Comment,
}

impl Token {
    pub(crate) fn color(self, dark: bool) -> Hsla {
        let (light, night) = match self {
            Self::Keyword => (0xc8285b, 0xff6a8f),
            Self::Function => (0x693acf, 0xad89fb),
            Self::Number => (0x117490, 0x68cdf2),
            Self::String => (0x107b32, 0x5ecc71),
            Self::Constant => (0x90600f, 0xffab16),
            Self::Type => (0xa631be, 0xd776eb),
            Self::Comment => (0x68717c, 0x9ca3af),
        };
        rgb(if dark { night } else { light }).into()
    }
}
type Highlighter = Arc<dyn Fn(&CodeBlock) -> Runs + Send + Sync>;

pub(super) fn highlighter(dark: bool) -> Highlighter {
    // TextView caches per-block ranges by callback identity.
    static LIGHT: OnceLock<Highlighter> = OnceLock::new();
    static DARK: OnceLock<Highlighter> = OnceLock::new();
    let slot = if dark { &DARK } else { &LIGHT };
    slot.get_or_init(|| {
        Arc::new(move |block| {
            let Some(lang) = block.lang() else {
                return Vec::new();
            };
            highlight(&block.code(), &lang, dark)
        })
    })
    .clone()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Language {
    Script,
    CLike,
    Rust,
    Sql,
    Markup,
    Json,
    Diff,
    Css,
    Markdown,
}

impl Language {
    fn identify(name: &str) -> Option<Self> {
        if name.len() > 10 {
            return None;
        }
        Some(match name.to_ascii_lowercase().as_str() {
            "python" | "py" | "bash" | "sh" | "shell" | "zsh" | "powershell" | "ps1" | "yaml"
            | "yml" | "ini" | "toml" | "ruby" | "rb" | "dockerfile" | "docker" => Self::Script,
            "typescript" | "ts" | "tsx" | "javascript" | "js" | "jsx" | "go" | "c" | "cpp"
            | "c++" | "cs" | "csharp" | "c#" | "java" | "kotlin" | "kt" | "swift" | "php" => {
                Self::CLike
            }
            "rust" | "rs" => Self::Rust,
            "xml" | "html" | "svg" => Self::Markup,
            "css" => Self::Css,
            "json" => Self::Json,
            "sql" => Self::Sql,
            "diff" => Self::Diff,
            "markdown" | "md" => Self::Markdown,
            _ => return None,
        })
    }
}

fn highlight(code: &str, language: &str, dark: bool) -> Runs {
    let Some(lang) = Language::identify(language) else {
        return Vec::new();
    };
    if code.len() > 3 * 32_000
        || code.encode_utf16().count() > 32_000
        || code.lines().any(|line| line.encode_utf16().count() > 2_000)
    {
        return Vec::new();
    }

    tokens(code, lang, Some(3_000))
        .into_iter()
        .map(|(span, token)| {
            let color = Some(token.color(dark));
            (
                span,
                HighlightStyle {
                    color,
                    ..Default::default()
                },
            )
        })
        .collect()
}

/// The language of a file, from its extension.
fn of_file(path: &str) -> Option<Language> {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let extension = name.rsplit('.').next().unwrap_or(name).to_ascii_lowercase();
    Language::identify(match extension.as_str() {
        "h" | "hpp" | "cc" | "cxx" | "m" | "mm" | "mjs" | "cjs" | "mts" | "cts" | "kts"
        | "gradle" | "dart" | "scala" | "zig" => "c",
        "scss" | "less" => "css",
        "jsonc" | "json5" | "jsonl" => "json",
        "htm" | "xhtml" | "plist" | "vue" | "svelte" => "html",
        "fish" | "conf" | "cfg" | "env" | "makefile" | "lock" => "sh",
        "mdx" => "md",
        "patch" => "diff",
        other => other,
    })
}

/// Colors a whole file for a list that shapes only the rows in sight. The
/// ranges are ordered and can span lines. Run it off the main thread.
pub(crate) fn file_tokens(path: &str, code: &str) -> Vec<(Range<usize>, Token)> {
    match of_file(path) {
        None => Vec::new(),
        Some(Language::Markdown) => markdown(code),
        Some(Language::Markup) => markup(code),
        Some(lang) => tokens(code, lang, None),
    }
}

/// Only headings and code stand out in prose.
fn markdown(code: &str) -> Vec<(Range<usize>, Token)> {
    let mut runs = Vec::new();
    let (mut at, mut fenced) = (0, false);
    for line in code.split_inclusive('\n') {
        let text = line.trim_start();
        if text.starts_with("```") || text.starts_with("~~~") {
            fenced = !fenced;
        } else if fenced {
            runs.push((at..at + line.len(), Token::String));
        } else if text.starts_with('#') {
            runs.push((at..at + line.len(), Token::Keyword));
        } else {
            let mut from = 0;
            while let Some(open) = line[from..].find('`').map(|i| from + i) {
                let Some(close) = line[open + 1..].find('`').map(|i| open + 2 + i) else {
                    break;
                };
                runs.push((at + open..at + close, Token::String));
                from = close;
            }
        }
        at += line.len();
    }
    runs
}

/// Colors tags and comments. The text between them stays plain.
fn markup(code: &str) -> Vec<(Range<usize>, Token)> {
    let mut runs = Vec::new();
    let mut at = 0;
    while let Some(open) = code[at..].find('<').map(|i| at + i) {
        if code[open..].starts_with("<!--") {
            at = code[open..]
                .find("-->")
                .map_or(code.len(), |i| open + i + 3);
            runs.push((open..at, Token::Comment));
            continue;
        }
        at = open + 1;
        if !code[at..].starts_with(|c: char| c.is_alphabetic() || matches!(c, '/' | '!' | '?')) {
            continue;
        }
        let mut named = false;
        while let Some(ch) = code[at..].chars().next().filter(|ch| *ch != '>') {
            let start = at;
            at += ch.len_utf8();
            if matches!(ch, '"' | '\'') {
                at = code[at..].find(ch).map_or(code.len(), |i| at + i + 1);
                runs.push((start..at, Token::String));
            } else if ch.is_alphabetic() || ch == '_' {
                let name = |c: char| c.is_alphanumeric() || matches!(c, '-' | '_' | ':' | '.');
                at = code[at..].find(|c| !name(c)).map_or(code.len(), |i| at + i);
                let token = if named {
                    Token::Constant
                } else {
                    Token::Keyword
                };
                runs.push((start..at, token));
                named = true;
            }
        }
    }
    runs
}

/// `'a`, which opens no character literal.
fn lifetime(rest: &str) -> bool {
    let mut chars = rest.chars();
    chars.next() == Some('\'')
        && chars.next().is_some_and(|c| c.is_alphabetic() || c == '_')
        && chars.next() != Some('\'')
}

/// A chat block has a `limit` and can be cut anywhere, so its strings end with
/// their line. In a whole file they can go on.
fn tokens(code: &str, lang: Language, limit: Option<usize>) -> Vec<(Range<usize>, Token)> {
    let c_like = matches!(lang, Language::CLike | Language::Rust);
    use Token::{Comment, Constant, Function, Keyword, Number, Type};
    let mut runs = Vec::new();
    let mut offset = 0;
    while offset < code.len() {
        let start = offset;
        let rest = &code[start..];
        let ch = rest.chars().next().unwrap();
        offset += ch.len_utf8();
        let line_start = start == 0 || code.as_bytes()[start - 1] == b'\n';
        let tint = if lang == Language::Diff {
            offset = start + rest.find('\n').unwrap_or(rest.len()) + 1;
            offset = offset.min(code.len());
            match ch {
                '+' => Token::String,
                '-' => Constant,
                '@' => Function,
                _ => continue,
            }
        } else if (lang == Language::Script && ch == '#')
            || (c_like && rest.starts_with("//"))
            || (lang == Language::Sql && rest.starts_with("--"))
            || (lang == Language::Markdown && line_start && ch == '#')
        {
            offset = start + rest.find('\n').unwrap_or(rest.len());
            Comment
        } else if (c_like || matches!(lang, Language::Css | Language::Sql))
            && rest.starts_with("/*")
        {
            offset = rest[2..].find("*/").map_or(code.len(), |i| start + i + 4);
            Comment
        } else if lang == Language::Rust && lifetime(rest) {
            offset += code[offset..]
                .find(|c: char| !c.is_alphanumeric() && c != '_')
                .unwrap_or(code.len() - offset);
            Type
        } else if limit.is_none() && lang == Language::Script && rest.starts_with("\"\"\"") {
            offset = rest[3..]
                .find("\"\"\"")
                .map_or(code.len(), |i| start + i + 6);
            Token::String
        } else if matches!(ch, '\'' | '"' | '`') {
            let lines = limit.is_none() && (ch == '`' || lang == Language::Rust);
            let mut escaped = false;
            for next in code[offset..].chars() {
                offset += next.len_utf8();
                if (!escaped && next == ch) || (next == '\n' && !lines) {
                    break;
                }
                escaped = !escaped && next == '\\';
            }
            if code[offset..].trim_start().starts_with(':') {
                Constant
            } else {
                Token::String
            }
        } else if ch.is_ascii_digit() {
            offset += code[offset..]
                .bytes()
                .take_while(|b| b.is_ascii_alphanumeric() || matches!(*b, b'.' | b'_'))
                .count();
            Number
        } else if ch.is_alphabetic() || ch == '_' || ch == '$' {
            for next in code[offset..].chars() {
                if !next.is_alphanumeric() && next != '_' {
                    break;
                }
                offset += next.len_utf8();
            }
            let word = &code[start..offset];
            let after = code[offset..].trim_start();
            match word.to_ascii_lowercase().as_str() {
                "true" | "false" | "null" | "nil" | "none" | "undefined" => Number,
                "as" | "async" | "await" | "break" | "case" | "catch" | "class" | "const"
                | "continue" | "def" | "default" | "do" | "else" | "elif" | "end" | "enum"
                | "export" | "extends" | "fn" | "for" | "from" | "fun" | "func" | "function"
                | "if" | "impl" | "import" | "in" | "interface" | "let" | "match" | "mod"
                | "mut" | "new" | "package" | "private" | "pub" | "public" | "return" | "self"
                | "static" | "struct" | "switch" | "throw" | "trait" | "try" | "type" | "use"
                | "val" | "var" | "while" | "with" | "yield" => Keyword,
                "bool" | "boolean" | "char" | "double" | "float" | "int" | "number" | "str"
                | "string" | "void" | "usize" | "i32" | "u32" | "u64" => Type,
                "select" | "where" | "join" | "order" | "by" | "insert" | "update" | "delete"
                | "into" | "create" | "table" | "and" | "or"
                    if lang == Language::Sql =>
                {
                    Keyword
                }
                "run" | "cmd" | "copy" | "echo" | "print" | "write" | "env" | "workdir"
                    if lang == Language::Script =>
                {
                    Function
                }
                _ if after.starts_with('(') => Function,
                _ if after.starts_with([':', '=']) || ch == '$' => Constant,
                _ if lang == Language::Markup && code[..start].ends_with(['<', '/']) => Keyword,
                _ if ch.is_uppercase() => Type,
                _ => continue,
            }
        } else {
            continue;
        };
        if limit == Some(runs.len()) {
            return Vec::new();
        }
        runs.push((start..offset, tint));
    }
    runs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_colors_use_original_byte_ranges_and_keep_copy_literal() {
        let source = "const title = \"\u{1f30d}\"; // hello";
        let block = CodeBlock::from_code(source.to_owned(), Some("TS"));
        let runs = highlighter(true)(&block);
        let parts: Vec<_> = runs.iter().map(|(span, _)| &source[span.clone()]).collect();
        assert!(parts.contains(&"const"));
        assert!(parts.contains(&"\"\u{1f30d}\""));
        assert!(parts.contains(&"// hello"));
        assert_ne!(runs.first().unwrap().1.color, runs.last().unwrap().1.color);
        assert_eq!(block.code().as_str(), source);
        assert!(highlight(source, "unrecognized", false).is_empty());
    }

    #[test]
    fn a_whole_file_keeps_its_colors_past_the_limits_of_a_chat_block() {
        let source = "/* one\ntwo */\n".to_owned() + &"let x = 1;\n".repeat(4_000);
        let tokens = file_tokens("src/app.mts", &source);
        assert_eq!(tokens[0], (0..13, Token::Comment));
        assert!(tokens.len() > 3_000);
        assert!(file_tokens("notes.unknown", &source).is_empty());
        // Prose is not code, and a lifetime opens no string.
        let plain = "It isn't for you, `x`\n";
        assert_eq!(file_tokens("a.md", plain), [(18..21, Token::String)]);
        let rust = "fn f(s: &'a str) {}";
        assert_eq!(file_tokens("a.rs", rust).last().unwrap().1, Token::Type);
    }

    #[test]
    fn over_budget_code_stays_plain() {
        for source in [
            "1".repeat(2_001),
            "1\n".repeat(3_001),
            "let x = 1;           \n".repeat(1_500),
        ] {
            assert!(highlight(&source, "rs", false).is_empty());
        }
    }
}
