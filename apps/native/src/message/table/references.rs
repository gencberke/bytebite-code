//! TextView resolves reference links when drawing, after serializing the
//! table. Recover those destinations from the message, never the workspace.
use gpui_base::text::TableData;
use pulldown_cmark::{Event, LinkType, Options, Parser, Tag, TagEnd};

pub(super) fn snapshot(message: &str, table: &TableData) -> TableData {
    let mut snapshot = table.clone();
    if table.markdown.contains("]()")
        && let Some(span) = &table.span
        && let Some(markdown) = resolve(message, span.start, table.rows.len())
    {
        snapshot.markdown = markdown;
    }
    snapshot
}

fn resolve(message: &str, start: usize, row_count: usize) -> Option<String> {
    let mut parser = Parser::new_ext(message, Options::ENABLE_TABLES).into_offset_iter();
    let aligns = parser.find_map(|(event, range)| match event {
        Event::Start(Tag::Table(aligns)) if range.start == start => Some(aligns),
        _ => None,
    })?;
    let mut lines = Vec::new();
    let mut cells = Vec::new();
    let mut cell = String::new();
    let mut cursor = 0;
    for (event, range) in parser {
        match event {
            Event::Start(Tag::TableCell) => cursor = range.start,
            Event::Start(
                Tag::Link {
                    link_type,
                    dest_url,
                    ..
                }
                | Tag::Image {
                    link_type,
                    dest_url,
                    ..
                },
            ) if matches!(
                link_type,
                LinkType::Shortcut | LinkType::Collapsed | LinkType::Reference
            ) =>
            {
                let label = match link_type {
                    LinkType::Shortcut => range.end,
                    _ => range.start + message.get(range.clone())?.rfind("][")? + 1,
                };
                cell.push_str(message.get(cursor..label)?);
                cell.push('(');
                for ch in dest_url.chars() {
                    match ch {
                        '(' | ')' | '\\' => {
                            cell.push('\\');
                            cell.push(ch);
                        }
                        '|' | '<' | '>' => cell.push_str(&format!("%{:02X}", ch as u8)),
                        ch if ch.is_whitespace() => cell.push_str("%20"),
                        ch => cell.push(ch),
                    }
                }
                cell.push(')');
                cursor = range.end;
            }
            Event::End(TagEnd::TableCell) => {
                cell.push_str(message.get(cursor..range.end)?);
                cells.push(cell.trim().to_owned());
                cell.clear();
            }
            Event::End(TagEnd::TableHead | TagEnd::TableRow) => {
                lines.push(format!("| {} |", cells.join(" | ")));
                cells.clear();
            }
            Event::End(TagEnd::Table) => break,
            _ => {}
        }
    }
    if lines.len() != row_count + 1 {
        return None;
    }
    let divider = aligns
        .iter()
        .map(|a| match a {
            pulldown_cmark::Alignment::None => "---",
            pulldown_cmark::Alignment::Left => ":---",
            pulldown_cmark::Alignment::Center => ":---:",
            pulldown_cmark::Alignment::Right => "---:",
        })
        .collect::<Vec<_>>();
    lines.insert(1, format!("| {} |", divider.join(" | ")));
    Some(lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reference_targets_survive_copy_outside_the_document() {
        let message = "Intro\n\n| Link |\n| --- |\n| [Open][a] and [b] |\n\n[a]: https://example.test/a\n[b]: src/lib.rs";
        let table = TableData {
            headers: vec!["Link".into()],
            rows: vec![vec!["Open and b".into()]],
            markdown: "| Link |\n| :-- |\n| [Open]() and [b]() |".into(),
            span: Some(7..message.find("\n\n[a]").unwrap()),
        };
        assert_eq!(
            snapshot(message, &table).markdown,
            "| Link |\n| --- |\n| [Open](https://example.test/a) and [b](src/lib.rs) |"
        );
    }
}
