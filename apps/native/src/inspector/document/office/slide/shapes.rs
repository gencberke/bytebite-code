//! A positioned preview only accepts flat text and picture boxes. Templates
//! supply placeholder geometry and styling, never words or additional pictures.
use super::super::{Budget, INVALID, LIMIT, Result, Token, attribute, walk};
use quick_xml::events::BytesStart;
use std::io::{Read, Seek};
use zip::ZipArchive;

#[derive(Default)]
pub(super) struct Shape {
    pub placeholder: Option<String>,
    pub rect: Option<[i64; 4]>,
    pub text: String,
    pub image: Option<String>,
    pub points: Option<f32>,
    pub bold: Option<bool>,
    pub centered: Option<bool>,
    pub middle: Option<bool>,
    pub color: Option<u32>,
}

fn coordinate(node: &BytesStart<'_>, key: &str) -> Result<Option<i64>> {
    Ok(attribute(node, key)?
        .and_then(|s| s.parse::<i64>().ok())
        .filter(|n| n.unsigned_abs() <= 100_000_000))
}

fn plain(node: &BytesStart<'_>) -> Result<bool> {
    for key in ["rot", "flipH", "flipV"] {
        if !matches!(attribute(node, key)?.as_deref(), None | Some("0" | "false")) {
            return Ok(false);
        }
    }
    Ok(true)
}

// Only paragraph level one and explicit run properties participate. In
// particular, sample paragraphs in templates must not override the defaults.
fn style(shape: &mut Shape, path: &str, node: &BytesStart<'_>) -> Result<bool> {
    match path {
        "pPr" | "lvl1pPr" => match attribute(node, "algn")?.as_deref() {
            Some("ctr") => shape.centered = Some(true),
            Some("l") => shape.centered = Some(false),
            None => (),
            _ => return Ok(false),
        },
        "rPr" | "pPr/defRPr" | "lvl1pPr/defRPr" => {
            if let Some(size) = attribute(node, "sz")? {
                let Ok(n @ 100..=40000) = size.parse::<u32>() else {
                    return Ok(false);
                };
                shape.points = Some(n as f32 / 100.);
            }
            if let Some(b) = attribute(node, "b")? {
                shape.bold = Some(matches!(b.as_str(), "1" | "true"));
            }
        }
        "rPr/solidFill/srgbClr"
        | "pPr/defRPr/solidFill/srgbClr"
        | "lvl1pPr/defRPr/solidFill/srgbClr" => {
            shape.color = attribute(node, "val")?
                .filter(|v| v.len() == 6)
                .and_then(|v| u32::from_str_radix(&v, 16).ok());
            return Ok(shape.color.is_some());
        }
        _ => (),
    }
    Ok(true)
}

fn property(
    shape: &mut Shape,
    node: &BytesStart<'_>,
    kind: &str,
    p: &str,
    slide: bool,
    paragraphs: &mut usize,
) -> Result<bool> {
    Ok(match p {
        "spPr/xfrm" => plain(node)? && shape.rect.is_none(),
        "spPr/xfrm/off" => {
            if shape.rect.is_some() {
                return Ok(false);
            }
            let (Some(x), Some(y)) = (coordinate(node, "x")?, coordinate(node, "y")?) else {
                return Ok(false);
            };
            shape.rect = Some([x, y, 0, 0]);
            true
        }
        "spPr/xfrm/ext" => {
            let (Some([x, y, 0, 0]), Some(w), Some(h)) =
                (shape.rect, coordinate(node, "cx")?, coordinate(node, "cy")?)
            else {
                return Ok(false);
            };
            shape.rect = Some([x, y, w, h]);
            w > 0 && h > 0
        }
        "spPr/prstGeom" => attribute(node, "prst")?.as_deref() == Some("rect"),
        "txBody/bodyPr" => {
            shape.middle = match attribute(node, "anchor")?.as_deref() {
                Some("ctr") => Some(true),
                Some("t") => Some(false),
                None => None,
                _ => {
                    return Ok(false);
                }
            };
            plain(node)? && matches!(attribute(node, "vert")?.as_deref(), None | Some("horz"))
        }
        "blipFill/blip" if slide && kind == "pic" => {
            if shape.image.is_some() {
                return Ok(false);
            }
            shape.image = attribute(node, "r:embed")?.filter(|id| !id.is_empty());
            shape.image.is_some() && attribute(node, "r:link")?.is_none()
        }
        "blipFill/srcRect" | "blipFill/stretch/fillRect" => {
            for key in ["l", "t", "r", "b"] {
                if !matches!(attribute(node, key)?.as_deref(), None | Some("0")) {
                    return Ok(false);
                }
            }
            true
        }
        "txBody/p" if slide => {
            if *paragraphs > 0 {
                shape.text.push('\n');
            }
            *paragraphs += 1;
            *paragraphs <= 128 && shape.text.len() <= 8192
        }
        "txBody/p/br" if slide => {
            shape.text.push('\n');
            shape.text.len() <= 8192
        }
        "txBody/p/fld"
        | "txBody/p/AlternateContent"
        | "txBody/AlternateContent"
        | "txBody/p/pPr/buBlip"
        | "style"
        | "txBody/p/r/rPr/noFill"
        | "txBody/p/pPr/buChar"
        | "txBody/p/pPr/buAutoNum"
            if slide =>
        {
            false
        }
        "nvSpPr/cNvPr" | "nvPicPr/cNvPr" if slide => {
            !matches!(attribute(node, "hidden")?.as_deref(), Some("1" | "true"))
        }
        "txBody/bodyPr/prstTxWarp" => attribute(node, "prst")?.as_deref() == Some("textNoShape"),
        "spPr"
        | "spPr/noFill"
        | "spPr/prstGeom/avLst"
        | "spPr/ln"
        | "spPr/ln/noFill"
        | "blipFill"
        | "blipFill/stretch" => true,
        _ if p.starts_with("spPr/") || p.starts_with("blipFill/") => false,
        _ => {
            if let Some(spec) = p.strip_prefix("txBody/lstStyle/") {
                return style(shape, spec, node);
            }
            if slide && let Some(spec) = p.strip_prefix("txBody/p/") {
                return style(shape, spec.strip_prefix("r/").unwrap_or(spec), node);
            }
            true
        }
    })
}

pub(super) fn parse<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    budget: &Budget,
    part: &str,
    root: &str,
) -> Result<Option<Vec<Shape>>> {
    if !matches!(root, "sld" | "sldLayout" | "sldMaster") {
        return Err(INVALID.into());
    }
    let slide = root == "sld";
    let mut shapes: Vec<Shape> = Vec::new();
    let mut shape = Shape::default();
    let mut title = Shape::default();
    let mut body = Shape::default();
    let mut path = String::new();
    let mut supported = true;
    let mut paragraphs = 0;
    let mut bytes = 0;
    const TREE: &str = "/cSld/spTree/";
    walk(archive, budget, part, root, |token| {
        if !supported {
            return Ok(());
        }
        if let Token::Start(node) = &token {
            path.push('/');
            path.push_str(node.local_name().into_inner());
            if path.len() > 2048 {
                return Err(LIMIT.into());
            }
        }
        // walk verifies the root before emitting Start. Whitespace may also
        // occur outside the root.
        let here = path.get(root.len() + 1..).unwrap_or("");
        let item = here.strip_prefix(TREE).unwrap_or("");
        match token {
            Token::Start(node) => {
                if root == "sldMaster" {
                    if let Some(p) = here.strip_prefix("/txStyles/titleStyle/") {
                        supported = style(&mut title, p, node)?;
                    } else if let Some(p) = here.strip_prefix("/txStyles/bodyStyle/") {
                        supported = style(&mut body, p, node)?;
                    }
                }
                if slide
                    && matches!(
                        here,
                        "/cSld/bg" | "/cSld/controls" | "/cSld/AlternateContent"
                    )
                {
                    supported = false;
                }
                if item.is_empty() {
                    return Ok(());
                }
                let (kind, p) = item.split_once('/').unwrap_or((item, ""));
                if !matches!(kind, "sp" | "pic") {
                    if slide || kind == "grpSpPr" {
                        supported = match item {
                            "grpSpPr" | "nvGrpSpPr" => true,
                            "grpSpPr/xfrm" => plain(node)?,
                            "grpSpPr/xfrm/off" | "grpSpPr/xfrm/chOff" => {
                                coordinate(node, "x")? == Some(0)
                                    && coordinate(node, "y")? == Some(0)
                            }
                            "grpSpPr/xfrm/ext" | "grpSpPr/xfrm/chExt" => {
                                coordinate(node, "cx")? == Some(0)
                                    && coordinate(node, "cy")? == Some(0)
                            }
                            _ => kind == "nvGrpSpPr",
                        };
                    }
                    return Ok(());
                }
                if p.is_empty() {
                    shape = Shape::default();
                    paragraphs = 0;
                } else if matches!(p, "nvSpPr/nvPr/ph" | "nvPicPr/nvPr/ph") {
                    let ty = attribute(node, "type")?;
                    if !slide && matches!(ty.as_deref(), Some("dt" | "ftr" | "hdr" | "sldNum")) {
                        return Ok(());
                    }
                    // Explicit numeric indices win. Common title/body pairs
                    // also occur without indices in the master.
                    shape.placeholder = match attribute(node, "idx")? {
                        Some(id) => id.parse::<u32>().ok().map(|id| id.to_string()),
                        None => Some(
                            if matches!(ty.as_deref(), Some("subTitle" | "body")) {
                                "1"
                            } else {
                                "0"
                            }
                            .into(),
                        ),
                    };
                    supported = shape.placeholder.is_some();
                } else if slide || shape.placeholder.is_some() {
                    supported = property(&mut shape, node, kind, p, slide, &mut paragraphs)?;
                }
            }
            Token::Text(text) if slide && item == "sp/txBody/p/r/t" => {
                supported = shape.text.len() + text.len() <= 8192;
                if supported {
                    shape.text.push_str(text);
                }
            }
            Token::Text(text) if slide && item.ends_with("/t") && !text.is_empty() => {
                supported = false
            }
            Token::End(_) => {
                if matches!(item, "sp/spPr/xfrm" | "pic/spPr/xfrm")
                    && (slide || shape.placeholder.is_some())
                {
                    supported = shape.rect.is_some_and(|[_, _, w, h]| w > 0 && h > 0);
                }
                if matches!(item, "sp" | "pic") && (slide || shape.placeholder.is_some()) {
                    bytes += shape.text.len();
                    supported = shapes.len() < 128
                        && bytes <= 128 * 1024
                        && (!slide || shape.placeholder.is_some() || shape.rect.is_some())
                        && (!slide || item != "pic" || shape.image.is_some())
                        && (shape.placeholder.is_none()
                            || !shapes
                                .iter()
                                .any(|other| other.placeholder == shape.placeholder));
                    if supported {
                        shapes.push(std::mem::take(&mut shape));
                    }
                }
                path.truncate(path.rfind('/').ok_or(INVALID)?);
            }
            _ => (),
        }
        Ok(())
    })?;
    if root == "sldMaster" {
        for s in &mut shapes {
            let defaults = match s.placeholder.as_deref() {
                Some("0") => &title,
                Some("1") => &body,
                _ => continue,
            };
            s.points = s.points.or(defaults.points);
            s.bold = s.bold.or(defaults.bold);
            s.centered = s.centered.or(defaults.centered);
            s.color = s.color.or(defaults.color);
        }
    }
    Ok((supported && (!slide || !shapes.is_empty())).then_some(shapes))
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::part;
    use super::*;
    #[test]
    fn a_partial_preview_must_not_drop_or_misplace_a_picture() {
        for (extra, supported) in [("", true), ("<grpSp/>", false), ("<graphicFrame/>", false)] {
            let (mut zip, budget) = part(&format!(
                r#"<sld><cSld><spTree><pic>
                <blipFill><blip r:embed="rId2"/><stretch><fillRect/></stretch></blipFill>
                <spPr><xfrm><off x="2" y="3"/><ext cx="7" cy="8"/></xfrm></spPr>
                </pic>{extra}</spTree></cSld></sld>"#
            ));
            let result = parse(&mut zip, &budget, "part.xml", "sld").unwrap();
            assert_eq!(result.is_some(), supported);
            if let Some(list) = result {
                assert_eq!(list[0].image.as_deref(), Some("rId2"));
                assert_eq!(list[0].rect, Some([2, 3, 7, 8]));
            }
        }
    }
}
