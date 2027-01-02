//! One line of a reply without its Markdown marks.
use pulldown_cmark::{Event, Options, Parser, Tag};

/// The engine cuts the line from the reply's start and joins its lines, so later blocks are
/// plain text here and a mark may have lost its closing half.
pub(super) fn plain(line: &str) -> String {
    // Rows are painted again while scrolling. Plain sentences need no Markdown parser.
    if !line
        .trim_end_matches(['.', '!', '?'])
        .bytes()
        .any(|b| b.is_ascii_punctuation() || b.is_ascii_control())
    {
        return line.trim().to_owned();
    }
    let mut shown = String::with_capacity(line.len());
    // Code keeps its own characters: `__init__` and `*.ts` are names, not emphasis.
    let mut text = String::new();
    for event in Parser::new_ext(
        line,
        Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS,
    ) {
        match event {
            Event::Text(part) | Event::InlineHtml(part) | Event::Html(part) => text.push_str(&part),
            Event::Code(code) => {
                shown.push_str(&without_open_marks(&text));
                text.clear();
                shown.push_str(&code);
            }
            Event::Start(Tag::List(Some(first))) => text.push_str(&format!("{first}. ")),
            Event::SoftBreak | Event::HardBreak => text.push(' '),
            _ => {}
        }
    }
    shown.push_str(&without_open_marks(&text));
    shown.trim().to_owned()
}

/// Drops what the parser left as text: a mark the cut kept from closing, and a later heading's.
fn without_open_marks(text: &str) -> String {
    let mut text = text.replace('`', "");
    // `[label](addr`, cut inside the address.
    if let Some(end) = text.rfind("](").filter(|end| !text[*end..].contains(')'))
        && let Some(start) = text[..end].rfind('[')
    {
        text = format!("{}{}", &text[..start], &text[start + 1..end]);
    }
    let mut shown = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some(next) = rest.chars().next() {
        let opens = shown
            .chars()
            .next_back()
            .is_none_or(|before| before.is_whitespace() || "(\"'“‘".contains(before));
        if opens {
            let heading = rest.trim_start_matches('#');
            if (2..=6).contains(&(rest.len() - heading.len())) && heading.starts_with(' ') {
                rest = heading.trim_start();
                continue;
            }
            if let Some(after) = ["**", "__", "~~"].iter().find_map(|m| rest.strip_prefix(m))
                && !after.starts_with(|c: char| c.is_whitespace() || "*_/".contains(c))
            {
                rest = after;
                continue;
            }
        }
        shown.push(next);
        rest = &rest[next.len_utf8()..];
    }
    shown
}

#[cfg(test)]
mod tests {
    use super::plain;

    #[test]
    fn a_reply_drops_markdown_marks_and_keeps_code_as_written() {
        for (line, shown) in [
            ("  Değişiklikler kaydedildi.", "Değişiklikler kaydedildi."),
            ("  İlk satır\nSon satır", "İlk satır Son satır"),
            (
                "**ByteBite Code Native 0.5.0 kuruldu.** Uygulama açık.",
                "ByteBite Code Native 0.5.0 kuruldu. Uygulama açık.",
            ),
            // The engine's cut can take the closing half.
            (
                "**Her versiyon yükseltmede 84 dakika",
                "Her versiyon yükseltmede 84 dakika",
            ),
            (
                "Archived bölümünü düzelttim ve `gen-41",
                "Archived bölümünü düzelttim ve gen-41",
            ),
            (
                "See [the plan](docs/plan.md) and [status](docs/sta",
                "See the plan and status",
            ),
            (
                "Ready. ## Result **Fixed `a_b` in *two* places**",
                "Ready. Result Fixed a_b in two places",
            ),
            (
                "- [x] Run `__init__` over `src/**/*.ts`",
                "Run __init__ over src/**/*.ts",
            ),
            ("1. First step", "1. First step"),
            (
                "snake_case_name, 2 * 3 * 4 and src/**/*.ts stay",
                "snake_case_name, 2 * 3 * 4 and src/**/*.ts stay",
            ),
            ("```", ""),
        ] {
            assert_eq!(plain(line), shown);
        }
    }
}
