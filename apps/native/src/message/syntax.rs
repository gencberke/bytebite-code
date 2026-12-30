//! Native, bounded lexical coloring. Only UTF-8 ranges are passed to TextView,
//! leaving the original code untouched for selection and copy.
use gpui::{HighlightStyle, Hsla, rgb};
use gpui_base::text::CodeBlock;
use std::{
    ops::Range,
    sync::{Arc, OnceLock},
};

type Runs = Vec<(Range<usize>, HighlightStyle)>;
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

#[derive(PartialEq, Eq)]
enum Language {
    Script,
    CLike,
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
            "typescript" | "ts" | "tsx" | "javascript" | "js" | "jsx" | "rust" | "rs" | "go"
            | "c" | "cpp" | "c++" | "cs" | "csharp" | "c#" | "java" | "kotlin" | "kt" | "swift"
            | "php" => Self::CLike,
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

    // Match the chat syntax tokens and Appearance preview.
    let color = |light, night| Hsla::from(rgb(if dark { night } else { light }));
    let keyword = color(0xc8285b, 0xff6a8f);
    let function = color(0x693acf, 0xad89fb);
    let number = color(0x117490, 0x68cdf2);
    let string = color(0x107b32, 0x5ecc71);
    let constant = color(0x90600f, 0xffab16);
    let ty = color(0xa631be, 0xd776eb);
    let comment = color(0x68717c, 0x9ca3af);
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
                '+' => string,
                '-' => constant,
                '@' => function,
                _ => continue,
            }
        } else if (lang == Language::Script && ch == '#')
            || (lang == Language::CLike && rest.starts_with("//"))
            || (lang == Language::Sql && rest.starts_with("--"))
            || (lang == Language::Markdown && line_start && ch == '#')
        {
            offset = start + rest.find('\n').unwrap_or(rest.len());
            comment
        } else if matches!(lang, Language::CLike | Language::Css | Language::Sql)
            && rest.starts_with("/*")
        {
            offset = rest[2..].find("*/").map_or(code.len(), |i| start + i + 4);
            comment
        } else if matches!(ch, '\'' | '"' | '`') {
            let mut escaped = false;
            for next in code[offset..].chars() {
                offset += next.len_utf8();
                if (!escaped && next == ch) || next == '\n' {
                    break;
                }
                escaped = !escaped && next == '\\';
            }
            if code[offset..].trim_start().starts_with(':') {
                constant
            } else {
                string
            }
        } else if ch.is_ascii_digit() {
            offset += code[offset..]
                .bytes()
                .take_while(|b| b.is_ascii_alphanumeric() || matches!(*b, b'.' | b'_'))
                .count();
            number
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
                "true" | "false" | "null" | "nil" | "none" | "undefined" => number,
                "as" | "async" | "await" | "break" | "case" | "catch" | "class" | "const"
                | "continue" | "def" | "default" | "do" | "else" | "elif" | "end" | "enum"
                | "export" | "extends" | "fn" | "for" | "from" | "fun" | "func" | "function"
                | "if" | "impl" | "import" | "in" | "interface" | "let" | "match" | "mod"
                | "mut" | "new" | "package" | "private" | "pub" | "public" | "return" | "self"
                | "static" | "struct" | "switch" | "throw" | "trait" | "try" | "type" | "use"
                | "val" | "var" | "while" | "with" | "yield" => keyword,
                "bool" | "boolean" | "char" | "double" | "float" | "int" | "number" | "str"
                | "string" | "void" | "usize" | "i32" | "u32" | "u64" => ty,
                "select" | "where" | "join" | "order" | "by" | "insert" | "update" | "delete"
                | "into" | "create" | "table" | "and" | "or"
                    if lang == Language::Sql =>
                {
                    keyword
                }
                "run" | "cmd" | "copy" | "echo" | "print" | "write" | "env" | "workdir"
                    if lang == Language::Script =>
                {
                    function
                }
                _ if after.starts_with('(') => function,
                _ if after.starts_with([':', '=']) || ch == '$' => constant,
                _ if lang == Language::Markup && code[..start].ends_with(['<', '/']) => keyword,
                _ if ch.is_uppercase() => ty,
                _ => continue,
            }
        } else {
            continue;
        };
        if runs.len() == 3_000 {
            return Vec::new();
        }
        runs.push((
            start..offset,
            HighlightStyle {
                color: Some(tint),
                ..Default::default()
            },
        ));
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
