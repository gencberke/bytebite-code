//! A passive reading layout. Word's explicit breaks win over estimated line
//! counts. Each presentation part stays a single slide in presentation order.
use super::{
    Archive, Budget, Format, INVALID, LIMIT, Page, Position, Result, TEXT_LIMIT, Token, attribute,
    walk,
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(in crate::inspector) struct Content {
    pub(in crate::inspector) pages: BTreeMap<usize, Body>,
    pub(super) pictures: super::word::Pictures,
    pub(super) sheets: Vec<String>,
    pub(super) failed: BTreeSet<usize>,
}

pub(in crate::inspector) enum Body {
    Flow(Vec<Block>),
    Slide(super::slide::Scene),
}

#[cfg(feature = "driver")]
impl Body {
    pub(in crate::inspector) fn is_empty(&self) -> bool {
        matches!(self, Body::Flow(blocks) if blocks.is_empty())
    }
}

pub(in crate::inspector) enum Block {
    Paragraph {
        text: String,
        heading: u8,
        centered: bool,
        indent: usize,
    },
    Picture(usize),
    Row(Vec<Cell>),
}

#[derive(Default)]
pub(in crate::inspector) struct Cell {
    pub(super) text: String,
    // Byte offsets are recorded only at UTF-8 boundaries.
    pub(super) pictures: Vec<(usize, usize)>,
}

impl Cell {
    pub(in crate::inspector) fn words(&self) -> &str {
        &self.text
    }
}

pub(super) fn read(
    archive: &mut Archive,
    budget: &Budget,
    path: &str,
    position: &mut Position,
    page: &mut Page,
) -> Result<()> {
    let slide = position.source.format == Format::Pptx;
    let mut layout = Layout {
        slide,
        index: position.index,
        ..Default::default()
    };
    walk(
        archive,
        budget,
        path,
        if slide { "sld" } else { "document" },
        |token| layout.accept(token),
    )?;
    layout.finish()?;
    if !slide {
        position.count = layout.pages.len();
        page.office.pictures = super::word::Pictures::read(archive, budget, layout.pictures)?;
    }
    page.office.pages = layout
        .pages
        .into_iter()
        .map(|(index, blocks)| (index, Body::Flow(blocks)))
        .collect();
    Ok(())
}

#[derive(Default)]
struct Layout {
    slide: bool,
    index: usize,
    pages: BTreeMap<usize, Vec<Block>>,
    lines: usize,
    bytes: usize,
    blocks: usize,
    hidden: usize,
    inside: bool,
    title: bool,
    heading: u8,
    centered: bool,
    bullet: bool,
    indent: usize,
    text: String,
    cells: Option<Vec<Cell>>,
    cell: Cell,
    pictures: Vec<Option<String>>,
}

impl Layout {
    fn accept(&mut self, token: Token<'_>) -> Result<()> {
        match token {
            Token::Start(node)
                if matches!(node.local_name().into_inner(), "del" | "moveFrom")
                    || (!self.slide && node.local_name().into_inner() == "Fallback") =>
            {
                self.hidden += 1
            }
            Token::End(name)
                if matches!(name, "del" | "moveFrom") || (!self.slide && name == "Fallback") =>
            {
                self.hidden = self.hidden.saturating_sub(1)
            }
            _ if self.hidden != 0 => {}
            Token::Start(node) => {
                let attr = |name: &str| -> Result<String> {
                    Ok(attribute(node, &format!("w:{name}"))?
                        .or(attribute(node, name)?)
                        .unwrap_or_default())
                };
                match node.local_name().into_inner() {
                    "t" => self.inside = true,
                    "blip" | "imagedata" if !self.slide => {
                        let key = if node.local_name().into_inner() == "blip" {
                            "r:embed"
                        } else {
                            "r:id"
                        };
                        let reference = attribute(node, key)?;
                        self.picture(reference)?;
                    }
                    "ph" if self.slide => {
                        self.title = matches!(attr("type")?.as_str(), "title" | "ctrTitle")
                    }
                    "pStyle" => {
                        let style = attr("val")?.to_ascii_lowercase();
                        self.heading = match style.as_str() {
                            "title" | "heading1" | "heading 1" => 1,
                            "subtitle" => 2,
                            _ if style.starts_with("heading") => 2,
                            _ => 0,
                        };
                        self.bullet = style.starts_with("listbullet");
                    }
                    "jc" => self.centered = attr("val")? == "center",
                    "pPr" if self.slide => {
                        self.centered = attr("algn")? == "ctr";
                        self.indent = attr("lvl")?.parse().unwrap_or(0);
                    }
                    "ilvl" => self.indent = attr("val")?.parse().unwrap_or(0),
                    "numId" => self.bullet = attr("val")? != "0",
                    "buChar" | "buAutoNum" => self.bullet = true,
                    "buNone" => self.bullet = false,
                    "tr" => {
                        if self.cells.is_some() {
                            return Err(INVALID.into());
                        }
                        self.cells = Some(Vec::new());
                    }
                    "tab" => self.append("\t")?,
                    "pageBreakBefore"
                        if !self.slide
                            && self.cells.is_none()
                            && !matches!(attr("val")?.as_str(), "0" | "false" | "off")
                            && self.lines > 0 =>
                    {
                        self.advance()?
                    }
                    "br" if !self.slide && self.cells.is_none() && attr("type")? == "page" => {
                        self.paragraph()?;
                        self.advance()?;
                    }
                    "br" | "cr" => self.append("\n")?,
                    _ => {}
                }
            }
            Token::Text(value) if self.inside => self.append(value)?,
            Token::End("t") => self.inside = false,
            Token::End("sp") => self.title = false,
            Token::End("p") => {
                self.paragraph()?;
                self.heading = 0;
                self.centered = false;
                self.indent = 0;
                self.bullet = false;
            }
            Token::End("tc") => {
                self.paragraph()?;
                let cells = self.cells.as_mut().ok_or(INVALID)?;
                if cells.len() >= 128 {
                    return Err(LIMIT.into());
                }
                cells.push(std::mem::take(&mut self.cell));
            }
            Token::End("tr") => {
                let cells = self.cells.take().ok_or(INVALID)?;
                let lines = cells
                    .iter()
                    .map(|cell| cell.text.chars().count().div_ceil(20) + cell.pictures.len() * 6)
                    .max()
                    .unwrap_or(0);
                self.push(Block::Row(cells), lines + 1)?;
            }
            _ => {}
        }
        Ok(())
    }

    fn picture(&mut self, reference: Option<String>) -> Result<()> {
        // Keep inline pictures at the boundary between the runs on either side.
        if !self.text.is_empty() {
            self.paragraph()?;
            self.bullet = false;
        }
        let index = self.pictures.len();
        if index >= super::PART_LIMIT {
            return Err(LIMIT.into());
        }
        self.pictures.push(reference);
        if self.cells.is_some() {
            self.cell.pictures.push((self.cell.text.len(), index));
        } else {
            self.push(Block::Picture(index), 12)?;
        }
        Ok(())
    }

    fn append(&mut self, value: &str) -> Result<()> {
        self.bytes += value.len();
        if self.bytes > TEXT_LIMIT || (self.slide && self.bytes > TEXT_LIMIT / 8) {
            return Err(LIMIT.into());
        }
        self.text.push_str(value);
        Ok(())
    }

    fn advance(&mut self) -> Result<()> {
        if self.index >= super::PART_LIMIT - 1 {
            return Err(LIMIT.into());
        }
        self.pages.entry(self.index).or_default();
        self.index += 1;
        self.lines = 0;
        Ok(())
    }

    fn push(&mut self, block: Block, lines: usize) -> Result<()> {
        self.blocks += match &block {
            Block::Row(cells) => cells.len().max(1),
            _ => 1,
        };
        if self.blocks > if self.slide { 512 } else { 8192 } {
            return Err(LIMIT.into());
        }
        if !self.slide && self.lines != 0 && self.lines + lines > 42 {
            self.advance()?;
        }
        self.lines += lines;
        self.pages.entry(self.index).or_default().push(block);
        Ok(())
    }

    fn paragraph(&mut self) -> Result<()> {
        if self.text.is_empty() {
            return Ok(());
        }
        let text = std::mem::take(&mut self.text);
        if self.cells.is_some() {
            if !self.cell.text.is_empty()
                && self
                    .cell
                    .pictures
                    .last()
                    .is_none_or(|(at, _)| *at != self.cell.text.len())
            {
                self.cell.text.push('\n');
            }
            self.cell.text.push_str(&text);
            if self.cell.text.len() > 4096 {
                return Err(LIMIT.into());
            }
            return Ok(());
        }
        let heading = if self.title { 1 } else { self.heading };
        let mut remaining = text.as_str();
        while !remaining.is_empty() {
            let mut end = remaining.floor_char_boundary(1024);
            if end < remaining.len()
                && let Some(space) = remaining[..end]
                    .rfind(char::is_whitespace)
                    .filter(|i| *i > end / 2)
            {
                end = space;
            }
            let mut part = remaining[..end].to_owned();
            if self.bullet && remaining.len() == text.len() {
                part.insert_str(0, "• ");
            }
            let lines = part
                .lines()
                .map(|line| line.chars().count().div_ceil(60).max(1))
                .sum::<usize>();
            self.push(
                Block::Paragraph {
                    text: part,
                    heading,
                    centered: self.centered,
                    indent: self.indent.min(6),
                },
                lines + 1,
            )?;
            remaining = &remaining[end..];
        }
        Ok(())
    }

    fn finish(&mut self) -> Result<()> {
        self.paragraph()?;
        self.pages.entry(self.index).or_default();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(xml: &str, slide: bool) -> Result<Layout> {
        let (mut archive, budget) = super::super::tests::part(xml);
        let mut layout = Layout {
            slide,
            ..Default::default()
        };
        walk(
            &mut archive,
            &budget,
            "part.xml",
            if slide { "sld" } else { "document" },
            |token| layout.accept(token),
        )?;
        layout.finish()?;
        Ok(layout)
    }

    #[test]
    fn word_keeps_reading_order_and_picture_only_pages() {
        let doc = parse(
            r#"<w:document><w:body><w:p><w:r><w:t>Before</w:t>
            <w:drawing><a:blip r:embed="rId1"/></w:drawing><w:t>After</w:t>
            <w:br w:type="page"/><w:drawing><a:blip r:embed="rId1"/></w:drawing>
            </w:r></w:p><w:del><w:drawing><a:blip r:embed="deleted"/></w:drawing></w:del>
            </w:body></w:document>"#,
            false,
        )
        .unwrap();
        assert!(matches!(
            &doc.pages[&0][..],
            [Block::Paragraph {text: first, ..}, _, Block::Paragraph {text: last, ..}]
                if first == "Before" && last == "After"
        ));
        assert_eq!(doc.pages[&1].len(), 1);
    }

    #[test]
    fn word_breaks_preserve_heading_runs_and_table_cell_boundaries() {
        let doc = parse(
            r#"<w:document><w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr>
        <w:r><w:t>One &amp; </w:t></w:r><w:del><w:t>old</w:t></w:del><w:r><w:t>two</w:t></w:r></w:p>
        <w:p><w:r><w:br w:type="page"/></w:r></w:p>
        <w:tbl><w:tr><w:tc><w:p><w:t>A</w:t></w:p><w:p><w:t>B</w:t></w:p></w:tc>
        <w:tc/><w:tc><w:p><w:t>C</w:t></w:p></w:tc></w:tr></w:tbl></w:document>"#,
            false,
        )
        .unwrap();
        assert_eq!(doc.pages.len(), 2);
        assert!(
            matches!(&doc.pages[&0][..], [Block::Paragraph { heading:1, text, .. }] if text == "One & two")
        );
        assert!(
            matches!(&doc.pages[&1][..], [Block::Row(cells)] if cells.iter().map(|cell| cell.text.as_str()).eq(["A\nB","","C"]))
        );
    }

    #[test]
    fn slide_title_stays_in_its_shape_and_external_content_is_never_resolved() {
        let doc = parse(r#"<p:sld><p:sp><p:ph type="ctrTitle"/><a:p><a:t>Title</a:t></a:p></p:sp>
        <p:sp><a:p><a:pPr lvl="2"><a:buChar char="*"/></a:pPr><a:t>Item</a:t></a:p></p:sp></p:sld>"#,true).unwrap();
        assert!(
            matches!(&doc.pages[&0][..], [Block::Paragraph{heading:1,..},Block::Paragraph{heading:0,text,indent:2,..}] if text == "• Item")
        );
        assert!(parse(r#"<!DOCTYPE sld SYSTEM "file:///missing"><sld/>"#, true).is_err());
    }
}
