//! Only standard internal parts are eligible. No archive extraction,
//! external fetches, macros, formula execution, DTDs or plugin handlers.
mod flow;
mod layout;
mod slide;
mod word;
pub(in crate::inspector) use flow::Anchor;
pub(in crate::inspector) use layout::{Block, Body, Content};
pub(in crate::inspector) use slide::Scene;

use super::{Budget, Format, INVALID, LIMIT, MIB, Page, Position, Ranges};
use quick_xml::{
    Reader, XmlVersion,
    events::{BytesStart, Event},
};
use std::{
    collections::HashMap,
    io::{BufReader, Read, Seek, SeekFrom},
};
use zip::ZipArchive;

const XML_LIMIT: usize = 4 * MIB;
const PART_LIMIT: usize = 4096;
const TEXT_LIMIT: usize = MIB;
// Match the desktop worksheet limits. Count sparse slots as well as values
// because the native grid keeps its visible columns in coordinate order.
const SHEET_ROWS: usize = 50_000;
const SHEET_CELLS: usize = 200_000;
const SHEET_TEXT: usize = 16 * MIB;

type Archive = ZipArchive<Ranges>;
type Result<T> = std::result::Result<T, String>;

enum Token<'a> {
    Start(&'a BytesStart<'a>),
    End(&'a str),
    Text(&'a str),
}

fn attribute(node: &BytesStart<'_>, name: &str) -> Result<Option<String>> {
    for (i, attr) in node.attributes().enumerate() {
        if i >= 128 {
            return Err(LIMIT.into());
        }
        let attr = attr.map_err(|_| INVALID)?;
        let key = attr.key.into_inner();
        if key == name || (name == "r:id" && key.ends_with(":id")) {
            if attr.value.len() > 2048 {
                return Err(LIMIT.into());
            }
            return attr
                .normalized_value(XmlVersion::Implicit1_0)
                .map(|v| Some(v.into_owned()))
                .map_err(|_| INVALID.into());
        }
    }
    Ok(None)
}

fn walk<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    budget: &Budget,
    name: &str,
    root: &str,
    mut accept: impl FnMut(Token<'_>) -> Result<()>,
) -> Result<()> {
    budget.check()?;
    let file = archive.by_name(name).map_err(|_| INVALID)?;
    if file.encrypted() || !file.is_file() || file.is_symlink() {
        return Err(INVALID.into());
    }
    let size = file.size();
    let sheet = root == "worksheet";
    let size_limit = if sheet { 32 * MIB } else { XML_LIMIT };
    let event_limit = if sheet { 2_000_000 } else { 600_000 };
    if size > size_limit as u64 {
        return Err(LIMIT.into());
    }
    // Bound actual inflation independently of the untrusted central directory.
    let mut reader = Reader::from_reader(BufReader::new(file.take(size + 1)));
    reader.config_mut().expand_empty_elements = true;
    let mut buf = Vec::new();
    let mut depth = 0usize;
    let mut started = false;
    let mut events = 0usize;
    loop {
        budget.check()?;
        buf.clear();
        let event = reader.read_event_into(&mut buf).map_err(|_| INVALID)?;
        events += 1;
        if events > event_limit || reader.buffer_position() > size {
            return Err(LIMIT.into());
        }
        match event {
            Event::Start(node) => {
                if depth == 0 && (started || node.local_name().into_inner() != root) {
                    return Err(INVALID.into());
                }
                started = true;
                depth += 1;
                if depth > 64 || node.as_ref().len() > 64 * 1024 {
                    return Err(LIMIT.into());
                }
                accept(Token::Start(&node))?;
            }
            Event::End(node) => {
                depth = depth.checked_sub(1).ok_or(INVALID)?;
                accept(Token::End(node.local_name().into_inner()))?;
            }
            Event::Text(value) => accept(Token::Text(value.as_ref()))?,
            Event::CData(value) => accept(Token::Text(value.as_ref()))?,
            Event::GeneralRef(reference) => {
                if let Some(ch) = reference.resolve_char_ref().map_err(|_| INVALID)? {
                    accept(Token::Text(ch.encode_utf8(&mut [0; 4])))?;
                } else {
                    let value = quick_xml::escape::resolve_predefined_entity(reference.as_ref())
                        .ok_or(INVALID)?;
                    accept(Token::Text(value))?;
                }
            }
            Event::DocType(_) => return Err(INVALID.into()),
            Event::Eof if depth == 0 && started && reader.get_ref().get_ref().limit() == 1 => {
                return Ok(());
            }
            Event::Eof => return Err(INVALID.into()),
            _ => {}
        }
    }
}

// zip builds its index before exposing len(). Accept a single classic
// Office directory with a bounded entry count before allocating that index.
// ZIP64 and split archives are unnecessary for this 32 MiB preview window.
fn check_directory(input: &mut Ranges) -> Result<usize> {
    let size = input.source.size;
    let tail = (size as usize).min(20 + 22 + u16::MAX as usize);
    let start = size - tail as u64;
    let bytes = input.fetch(start, tail)?;
    let offset = bytes
        .windows(4)
        .rposition(|v| v == b"PK\x05\x06")
        .ok_or(INVALID)?;
    let record = &bytes[offset..];
    if record.len() < 22 || (offset >= 20 && &bytes[offset - 20..offset - 16] == b"PK\x06\x07") {
        return Err(INVALID.into());
    }
    let short = |at: usize| u16::from_le_bytes([record[at], record[at + 1]]) as usize;
    let long = |at: usize| {
        u32::from_le_bytes([record[at], record[at + 1], record[at + 2], record[at + 3]]) as u64
    };
    if short(4) != 0
        || short(6) != 0
        || short(8) != short(10)
        || short(10) == 0
        || short(10) > PART_LIMIT
        || long(12) > 4 * MIB as u64
        || long(12) + long(16) != start + offset as u64
        || 22 + short(20) != record.len()
    {
        return Err(LIMIT.into());
    }
    let count = short(10);
    let mut directory = vec![0; long(12) as usize];
    input.seek(SeekFrom::Start(long(16))).map_err(|_| INVALID)?;
    input.read_exact(&mut directory).map_err(|_| INVALID)?;
    check_entries(&directory, count)?;
    input.rewind().map_err(|_| INVALID)?;
    Ok(count)
}

// ZipArchive::decompressed_size returns None for data descriptors. Their
// central entries still carry sizes. Enforce the same quotas before opening
// the index, including for unused media, and reject ZIP64 size sentinels.
fn check_entries(mut directory: &[u8], count: usize) -> Result<()> {
    let mut total = 0u64;
    for _ in 0..count {
        if directory.len() < 46 || !directory.starts_with(b"PK\x01\x02") {
            return Err(INVALID.into());
        }
        let short = |at: usize| u16::from_le_bytes([directory[at], directory[at + 1]]) as usize;
        let expanded = u32::from_le_bytes(directory[24..28].try_into().unwrap()) as u64;
        total += expanded;
        if expanded > 32 * MIB as u64 || total > 96 * MIB as u64 || short(34) != 0 {
            return Err(LIMIT.into());
        }
        let end = 46 + short(28) + short(30) + short(32);
        directory = directory.get(end..).ok_or(INVALID)?;
    }
    if !directory.is_empty() {
        return Err(INVALID.into());
    }
    Ok(())
}

pub(super) fn read(
    mut input: Ranges,
    budget: &Budget,
    position: &mut Position,
    page: &mut Page,
) -> Result<()> {
    let count = check_directory(&mut input)?;
    let mut archive = Archive::new(input).map_err(|_| INVALID)?;
    if archive.len() != count
        || archive.offset() != 0
        || archive
            .decompressed_size()
            .is_some_and(|n| n > 96 * MIB as u128)
    {
        return Err(LIMIT.into());
    }
    let format = position.source.format;
    if format == Format::Docx {
        page.notice = "Reflowed pages · Picture placement and page breaks may differ.".into();
        layout::read(&mut archive, budget, "word/document.xml", position, page)?;
        return archive.into_inner().verify();
    }
    let sheets = format == Format::Xlsx;
    let Index { parts, canvas } = ordered_parts(&mut archive, budget, sheets)?;
    let (name, title) = parts.get(position.index).ok_or(INVALID)?;
    position.count = parts.len();
    if sheets {
        page.notice = format!("{title} · Stored values only. Formatting and charts are omitted.");
        worksheet(&mut archive, budget, name, page)?;
        page.office.sheets = parts.into_iter().map(|(_, name)| name).collect();
        if let Some(width) = page
            .rows
            .iter()
            .filter_map(|row| row.cells.as_ref().map(Vec::len))
            .max()
        {
            page.table_row("#".into(), (0..width).map(column_name).collect());
            page.rows.rotate_right(1);
        }
    } else {
        page.notice = "Static preview · Styling and master graphics may differ.".into();
        if position.opened {
            if let Some(scene) = slide::read(&mut archive, budget, name, canvas)? {
                page.office
                    .pages
                    .insert(position.index, layout::Body::Slide(scene));
            } else {
                layout::read(&mut archive, budget, name, position, page)?;
            }
        }
    }
    archive.into_inner().verify()
}

struct Index {
    parts: Vec<(String, String)>,
    canvas: Option<[i64; 2]>,
}

// Preserve workbook and slide order, including documents edited after
// creation. Never turn a relationship into a filesystem or network path.
fn ordered_parts(archive: &mut Archive, budget: &Budget, sheets: bool) -> Result<Index> {
    let (base, folder, prefix, source, root, item, kind) = if sheets {
        (
            "xl",
            "worksheets",
            "sheet",
            "workbook",
            "workbook",
            "sheet",
            "/worksheet",
        )
    } else {
        (
            "ppt",
            "slides",
            "slide",
            "presentation",
            "presentation",
            "sldId",
            "/slide",
        )
    };
    let mut paths = HashMap::new();
    let rels = format!("{base}/_rels/{source}.xml.rels");
    walk(archive, budget, &rels, "Relationships", |token| {
        let Token::Start(node) = token else {
            return Ok(());
        };
        if node.local_name().into_inner() != "Relationship"
            || !attribute(node, "Type")?.is_some_and(|s| s.ends_with(kind))
            || attribute(node, "TargetMode")?.is_some_and(|mode| mode != "Internal")
        {
            return Ok(());
        }
        let id = attribute(node, "Id")?.ok_or(INVALID)?;
        let target = attribute(node, "Target")?.ok_or(INVALID)?;
        let relative = target.strip_prefix(&format!("/{base}/")).unwrap_or(&target);
        let Some(number) = relative
            .strip_prefix(&format!("{folder}/{prefix}"))
            .and_then(|s| s.strip_suffix(".xml"))
        else {
            return Ok(());
        };
        if number.is_empty() || number.len() > 10 || !number.bytes().all(|b| b.is_ascii_digit()) {
            return Ok(());
        }
        if paths.len() >= PART_LIMIT || paths.insert(id, format!("{base}/{relative}")).is_some() {
            return Err(INVALID.into());
        }
        Ok(())
    })?;
    let mut ordered = vec![];
    let mut canvas = None;
    walk(
        archive,
        budget,
        &format!("{base}/{source}.xml"),
        root,
        |token| {
            let Token::Start(node) = token else {
                return Ok(());
            };
            if !sheets && node.local_name().into_inner() == "sldSz" {
                let side = |name| -> Result<_> {
                    Ok(attribute(node, name)?
                        .and_then(|s| s.parse::<i64>().ok())
                        .filter(|v| (914_400..=51_206_400).contains(v)))
                };
                canvas = side("cx")?.zip(side("cy")?).map(|(x, y)| [x, y]);
            }
            if node.local_name().into_inner() != item {
                return Ok(());
            }
            if sheets && attribute(node, "state")?.is_some_and(|s| s != "visible") {
                return Ok(());
            }
            let id = attribute(node, "r:id")?.ok_or(INVALID)?;
            let Some(path) = paths.get(&id) else {
                return Ok(());
            };
            let title = attribute(node, "name")?.unwrap_or_default();
            if ordered.len() >= PART_LIMIT {
                return Err(LIMIT.into());
            }
            ordered.push((path.clone(), title));
            Ok(())
        },
    )?;
    Ok(Index {
        parts: ordered,
        canvas,
    })
}

fn shared_strings<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    budget: &Budget,
) -> Result<Vec<String>> {
    let path = "xl/sharedStrings.xml";
    if !archive.file_names().any(|name| name == path) {
        return Ok(vec![]);
    }
    let mut all = Vec::new();
    let mut word = String::new();
    let mut text = false;
    let mut phonetic = false;
    walk(archive, budget, path, "sst", |token| {
        match token {
            Token::Start(node) => match node.local_name().into_inner() {
                "t" => text = true,
                "rPh" => phonetic = true,
                _ => {}
            },
            Token::End("t") => text = false,
            Token::End("rPh") => phonetic = false,
            Token::Text(s) if text && !phonetic => word.push_str(s),
            Token::End("si") => {
                if all.len() >= 100_000 {
                    return Err(LIMIT.into());
                }
                all.push(std::mem::take(&mut word));
            }
            _ => {}
        }
        Ok(())
    })?;
    Ok(all)
}

fn column_name(mut index: usize) -> String {
    let mut name = String::new();
    loop {
        name.insert(0, char::from(b'A' + (index % 26) as u8));
        if index < 26 {
            return name;
        }
        index = index / 26 - 1;
    }
}

fn column(address: &str) -> Option<usize> {
    let mut n = 0usize;
    for letter in address.bytes().take_while(u8::is_ascii_alphabetic) {
        n = n
            .checked_mul(26)?
            .checked_add((letter.to_ascii_uppercase() - b'A' + 1) as usize)?;
    }
    n.checked_sub(1)
}

fn worksheet<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    budget: &Budget,
    name: &str,
    page: &mut Page,
) -> Result<()> {
    let strings = shared_strings(archive, budget)?;
    let mut cells = Vec::new();
    let (mut kind, mut value) = (String::new(), String::new());
    let mut current = None;
    let mut reading = false;
    let mut formula = false;
    let mut skipped = false;
    let mut skip_row = false;
    let mut hidden_columns = [false; 128];
    let mut next_column = 0usize;
    let mut phonetic = false;
    let (mut row, mut count, mut bytes) = (0usize, 0usize, 0usize);
    walk(archive, budget, name, "worksheet", |token| {
        match token {
            Token::Start(node) => match node.local_name().into_inner() {
                "col" if attribute(node, "hidden")?.is_some_and(|s| s == "1" || s == "true") => {
                    let bound = |key| {
                        attribute(node, key)?
                            .and_then(|v| v.parse::<usize>().ok())
                            .ok_or_else(|| INVALID.to_owned())
                    };
                    let start = bound("min")?.checked_sub(1).ok_or(INVALID)?;
                    let end = bound("max")?.min(hidden_columns.len());
                    if start < end {
                        hidden_columns[start..end].fill(true);
                    }
                }
                "rPh" => phonetic = true,
                "row" => {
                    next_column = 0;
                    skip_row = attribute(node, "hidden")?.is_some_and(|s| s == "true" || s == "1");
                    cells.clear();
                    row = attribute(node, "r")?
                        .and_then(|v| v.parse().ok())
                        .filter(|n| *n > 0 && *n <= 1_048_576)
                        .unwrap_or(row + 1);
                }
                "c" => {
                    kind = attribute(node, "t")?.unwrap_or_default();
                    let col = match attribute(node, "r")? {
                        Some(address) => column(&address).ok_or(INVALID)?,
                        None => next_column,
                    };
                    next_column = col.saturating_add(1);
                    current = Some(col);
                    formula = false;
                    value.clear();
                }
                "f" => formula = true,
                "v" | "t" => reading = true,
                _ => {}
            },
            Token::Text(s) if reading && current.is_some() && !phonetic => {
                if value.len() + s.len() > 64 * 1024 {
                    return Err(LIMIT.into());
                }
                value.push_str(s);
            }
            Token::End("rPh") => phonetic = false,
            Token::End("v" | "t") => reading = false,
            Token::End("c") => {
                let col = current.take().ok_or(INVALID)?;
                let added = col.saturating_add(1).saturating_sub(cells.len());
                if skip_row
                    || col >= hidden_columns.len()
                    || hidden_columns[col]
                    || page.rows.len() >= SHEET_ROWS
                    || added > SHEET_CELLS - count
                    || bytes >= SHEET_TEXT
                {
                    skipped = true;
                    return Ok(());
                }
                let shown = match kind.as_str() {
                    "s" if !value.trim().is_empty() => strings
                        .get(value.trim().parse::<usize>().map_err(|_| INVALID)?)
                        .ok_or(INVALID)?
                        .as_str(),
                    "b" if value == "1" => "TRUE",
                    "b" if value == "0" => "FALSE",
                    _ if value.is_empty() && formula => "[Formula without a stored value]",
                    _ => value.as_str(),
                };
                // Cells are also clipboard sources. Keep complete values only.
                // End this row here so a later sparse cell cannot turn the
                // omitted value into an apparently empty, copyable cell.
                if shown.len() > SHEET_TEXT - bytes {
                    skipped = true;
                    skip_row = true;
                    return Ok(());
                }
                bytes += shown.len();
                if col >= cells.len() {
                    count += col + 1 - cells.len();
                    cells.resize(col + 1, String::new());
                }
                cells[col] = shown.to_owned();
            }
            Token::End("row") if !cells.is_empty() => {
                page.table_row(row.to_string(), std::mem::take(&mut cells))
            }
            _ => {}
        }
        Ok(())
    })?;
    if skipped {
        page.notice.push_str(" Some cells or rows are omitted.");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::{
        io::{Cursor, Write},
        sync::{Arc, atomic::AtomicBool},
        time::{Duration, Instant},
    };

    pub(super) fn part(xml: &str) -> (ZipArchive<Cursor<Vec<u8>>>, Budget) {
        parts(&[("part.xml", xml)])
    }

    fn parts(files: &[(&str, &str)]) -> (ZipArchive<Cursor<Vec<u8>>>, Budget) {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for &(name, xml) in files {
            zip.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(xml.as_bytes()).unwrap();
        }
        let archive = ZipArchive::new(zip.finish().unwrap()).unwrap();
        (
            archive,
            Budget {
                cancel: Arc::new(AtomicBool::new(false)),
                deadline: Instant::now() + Duration::from_secs(5),
            },
        )
    }

    #[test]
    fn worksheet_keeps_complete_copy_values_through_the_last_supported_row() {
        let value = format!("{}終END", "ğ".repeat(2047));
        let rows = "<row><c><v>1</v></c></row>".repeat(49_998);
        let (mut zip, budget) = part(&format!(
            "<worksheet><sheetData><row><c t='inlineStr'><is><t>{value}</t></is></c></row>{rows}<row><c><v>42</v></c></row></sheetData></worksheet>"
        ));
        let mut page = Page::default();
        worksheet(&mut zip, &budget, "part.xml", &mut page).unwrap();
        assert!(page.rows[0].cells.as_ref().unwrap()[0] == value);
        let last = page.rows.last().unwrap();
        assert_eq!(last.note, "50000");
        assert_eq!(last.cells.as_ref().unwrap()[0], "42");
    }

    #[test]
    fn worksheet_omits_an_over_budget_cell_instead_of_copying_a_prefix() {
        // Reusing a single stored string can expand a small worksheet well
        // beyond its text budget. Never copy a prefix of the next cell.
        let rows = "<row><c t='s'><v>0</v></c></row>".repeat(256);
        let (mut zip, budget) = parts(&[
            (
                "part.xml",
                &format!(
                    "<worksheet><sheetData>{rows}<row><c><v>1</v></c><c t='inlineStr'><is><t>{}</t></is></c></row></sheetData></worksheet>",
                    "x".repeat(256)
                ),
            ),
            (
                "xl/sharedStrings.xml",
                &format!("<sst><si><t>{}</t></si></sst>", "終".repeat(21845)),
            ),
        ]);
        let mut page = Page::default();
        worksheet(&mut zip, &budget, "part.xml", &mut page).unwrap();
        let last = page.rows.last().unwrap();
        assert_eq!(last.cells.as_ref().unwrap(), &["1"]);
        assert!(page.notice.contains("omitted"));
    }

    #[test]
    fn worksheet_keeps_sparse_coordinates_and_only_stored_visible_values() {
        let (mut zip, budget) = part(
            r#"<worksheet><cols><col min="2" max="2" hidden="1"/></cols>
          <sheetData><row hidden="1"><c><v>hidden</v></c></row>
          <row r="7"><c r="B7"><v>private</v></c><c><f>1+2</f><v>3</v></c>
          <c t="inlineStr"><is><t>name</t><rPh><t>sound</t></rPh></is></c>
          <c r="AA7"><f>99</f></c><c r="XFD7"><v>outside</v></c></row></sheetData></worksheet>"#,
        );
        let mut page = Page::default();
        worksheet(&mut zip, &budget, "part.xml", &mut page).unwrap();
        assert_eq!(page.rows.len(), 1);
        assert_eq!(page.rows[0].note, "7");
        let cells = page.rows[0].cells.as_ref().unwrap();
        assert_eq!(&cells[..4], &["", "", "3", "name"]);
        assert_eq!(column_name(cells.len() - 1), "AA");
        assert_eq!(cells.last().unwrap(), "[Formula without a stored value]");
        assert!(page.notice.contains("omitted"));
    }

    #[test]
    fn descriptor_entries_cannot_hide_expansion_from_preview_limits() {
        let mut entry = [0u8; 47];
        entry[..4].copy_from_slice(b"PK\x01\x02");
        entry[8] = 8;
        entry[28] = 1;
        entry[46] = b'x';
        entry[24..28].copy_from_slice(&(32 * MIB as u32).to_le_bytes());
        assert!(check_entries(&entry.repeat(3), 3).is_ok());
        assert_eq!(check_entries(&entry.repeat(4), 4).unwrap_err(), LIMIT);
        assert!(check_entries(&entry[..46], 1).is_err());
        assert!(check_entries(&entry.repeat(2), 1).is_err());
        entry[24..28].copy_from_slice(&(32 * MIB as u32 + 1).to_le_bytes());
        assert_eq!(check_entries(&entry, 1).unwrap_err(), LIMIT);
    }
}
