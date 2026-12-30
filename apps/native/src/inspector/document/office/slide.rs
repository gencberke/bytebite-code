//! A static page is all or nothing. Unrepresentable slides use the same
//! reading layout as before, with a disclosure on the affected page.
mod picture;
pub(super) use picture::read as read_picture;
mod shapes;
mod view;

use super::{Budget, INVALID, LIMIT, MIB, PART_LIMIT, Result, Token, attribute, walk};
use gpui::{Entity, RenderImage};
use shapes::Shape;
use std::{
    collections::HashMap,
    io::{Read, Seek},
    sync::Arc,
};
use zip::ZipArchive;

pub(in crate::inspector) struct Scene {
    canvas: [i64; 2],
    layers: Vec<Layer>,
    images: Vec<Arc<RenderImage>>,
    cleanup: Option<Entity<()>>,
}

struct Layer {
    rect: [i64; 4],
    shape: Shape,
    picture: Option<usize>,
}

#[derive(Default)]
struct Links {
    template: Option<String>,
    images: HashMap<String, String>,
}

// Accept only a direct sibling within this package. Never resolve a URI,
// traverse a path or use a name supplied by a relationship as a disk path.
fn target(path: &str, kind: &str, word: bool) -> Option<String> {
    if word && kind != "image" {
        return None;
    }
    let relative = if word {
        path.strip_prefix("/word/").unwrap_or(path)
    } else {
        path.strip_prefix("../")
            .or_else(|| path.strip_prefix("/ppt/"))?
    };
    let (folder, name) = relative.split_once('/')?;
    if kind == "image" {
        if folder != "media"
            || name.len() > 255
            || !name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
        {
            return None;
        }
    } else {
        let number = name.strip_prefix(kind)?.strip_suffix(".xml")?;
        if folder.strip_suffix('s')? != kind
            || number.is_empty()
            || number.len() > 10
            || !number.bytes().all(|c| c.is_ascii_digit())
        {
            return None;
        }
    }
    let base = if word { "word" } else { "ppt" };
    Some(format!("{base}/{relative}"))
}

fn links<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    budget: &Budget,
    part: &str,
    template: &str,
) -> Result<Links> {
    let (dir, name) = part.rsplit_once('/').ok_or(INVALID)?;
    let rels = format!("{dir}/_rels/{name}.rels");
    let mut links = Links::default();
    if archive.index_for_name(&rels).is_none() {
        return Ok(links);
    }
    let mut seen = std::collections::HashSet::new();
    walk(archive, budget, &rels, "Relationships", |token| {
        let Token::Start(node) = token else {
            return Ok(());
        };
        if node.local_name().into_inner() != "Relationship" {
            return Ok(());
        }
        let id = attribute(node, "Id")?.ok_or(INVALID)?;
        if seen.len() >= PART_LIMIT || id.is_empty() || !seen.insert(id.clone()) {
            return Err(INVALID.into());
        }
        if attribute(node, "TargetMode")?.is_some_and(|v| v != "Internal") {
            return Ok(());
        }
        let ty = attribute(node, "Type")?.ok_or(INVALID)?;
        let Some(kind) = ty
            .strip_prefix("http://schemas.openxmlformats.org/officeDocument/2006/relationships/")
            .or_else(|| {
                ty.strip_prefix("http://purl.oclc.org/ooxml/officeDocument/relationships/")
            })
        else {
            return Ok(());
        };
        if kind != template && kind != "image" {
            return Ok(());
        }
        let Some(part) =
            attribute(node, "Target")?.and_then(|s| target(&s, kind, part == "word/document.xml"))
        else {
            return Ok(());
        };
        if kind == "image" {
            links.images.insert(id, part);
        } else if links.template.replace(part).is_some() {
            return Err(INVALID.into());
        }
        Ok(())
    })?;
    Ok(links)
}

pub(super) fn word_images<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    budget: &Budget,
) -> Result<HashMap<String, String>> {
    Ok(links(archive, budget, "word/document.xml", "image")?.images)
}

impl Shape {
    fn inherit(&mut self, template: &[Self]) {
        let Some(key) = &self.placeholder else { return };
        let Some(base) = template
            .iter()
            .find(|s| s.placeholder.as_ref() == Some(key))
        else {
            return;
        };
        self.rect = self.rect.or(base.rect);
        self.points = self.points.or(base.points);
        self.bold = self.bold.or(base.bold);
        self.centered = self.centered.or(base.centered);
        self.middle = self.middle.or(base.middle);
        self.color = self.color.or(base.color);
    }
}

pub(super) fn read<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    budget: &Budget,
    part: &str,
    canvas: Option<[i64; 2]>,
) -> Result<Option<Scene>> {
    // The slide text is independently validated by the reading layout.
    // A missing template or bad picture must not hide otherwise readable
    // content. Cancellation and revision failures are never downgraded.
    match positioned(archive, budget, part, canvas) {
        Err(reason) if reason == INVALID || reason == LIMIT => {
            budget.check()?;
            Ok(None)
        }
        result => result,
    }
}

fn positioned<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    budget: &Budget,
    part: &str,
    canvas: Option<[i64; 2]>,
) -> Result<Option<Scene>> {
    let Some([w, h]) = canvas else {
        return Ok(None);
    };
    let Some(mut shapes) = shapes::parse(archive, budget, part, "sld")? else {
        return Ok(None);
    };
    let rels = links(archive, budget, part, "slideLayout")?;
    if shapes.iter().any(|s| s.placeholder.is_some())
        && let Some(layout) = &rels.template
    {
        let Some(defaults) = shapes::parse(archive, budget, layout, "sldLayout")? else {
            return Ok(None);
        };
        for shape in &mut shapes {
            shape.inherit(&defaults);
        }
        if let Some(master) = links(archive, budget, layout, "slideMaster")?.template {
            let Some(defaults) = shapes::parse(archive, budget, &master, "sldMaster")? else {
                return Ok(None);
            };
            for shape in &mut shapes {
                shape.inherit(&defaults);
            }
        }
    }
    let mut layers = Vec::new();
    let mut images = Vec::new();
    let mut loaded = HashMap::new();
    let mut remaining = 8 * MIB;
    for mut shape in shapes {
        if shape.image.is_none() && shape.text.trim().is_empty() {
            continue;
        }
        let Some(rect @ [x, y, cx, cy]) = shape.rect else {
            return Ok(None);
        };
        if x < 0 || y < 0 || cx <= 0 || cy <= 0 || x > w - cx || y > h - cy {
            return Ok(None);
        }
        let picture = if let Some(id) = &shape.image {
            let Some(name) = rels.images.get(id) else {
                return Ok(None);
            };
            if let Some(&index) = loaded.get(name) {
                Some(index)
            } else {
                if images.len() >= 16 {
                    return Ok(None);
                }
                let image = picture::read(archive, budget, name, &mut remaining)?;
                let index = images.len();
                images.push(image);
                loaded.insert(name, index);
                Some(index)
            }
        } else {
            None
        };
        // A light master title can disappear on our white paper. Use
        // default ink there, but preserve intentional text over a photo.
        if picture.is_none()
            && shape
                .color
                .is_some_and(|ink| crate::theme::srgb_contrast(ink, 0xffffff) < 3.)
            && !layers.iter().any(|layer: &Layer| {
                let [left, top, width, height] = layer.rect;
                layer.picture.is_some()
                    && x < left + width
                    && left < x + cx
                    && y < top + height
                    && top < y + cy
            })
        {
            shape.color = None;
        }
        layers.push(Layer {
            rect,
            shape,
            picture,
        });
    }
    Ok((!layers.is_empty()).then_some(Scene {
        canvas: [w, h],
        layers,
        images,
        cleanup: None,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};

    #[test]
    fn inherited_boxes_keep_the_slide_words_and_template_geometry() {
        let (_, budget) = super::super::tests::part("<sld/>");
        let mut zip = ZipArchive::new(Cursor::new(
            &include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../tests/native/fixtures/file-previews/Slides.pptx"
            ))[..],
        ))
        .unwrap();
        let scene = read(
            &mut zip,
            &budget,
            "ppt/slides/slide1.xml",
            Some([9144000, 6858000]),
        )
        .unwrap()
        .unwrap();
        let [title, subtitle] = scene.layers.as_slice() else {
            panic!("unexpected template words")
        };
        assert_eq!(title.shape.text, "Interface review");
        assert_eq!(title.rect, [685800, 2130425, 7772400, 1470025]);
        assert_eq!(title.shape.points, Some(44.));
        assert_eq!(subtitle.shape.text, "Workspace files");
        assert_eq!(subtitle.rect, [1371600, 3886200, 6400800, 1752600]);
        assert_eq!(subtitle.shape.points, Some(32.));
    }

    #[test]
    fn linked_photos_never_use_a_matching_member_of_the_archive() {
        let (_, budget) = super::super::tests::part("<sld/>");
        let mut data = Cursor::new(Vec::new());
        image::RgbImage::from_pixel(2, 2, image::Rgb([88, 126, 237]))
            .write_to(&mut data, image::ImageFormat::Jpeg)
            .unwrap();
        let name = "ppt/slides/slide1.xml";
        let picture = r#"<pic><blipFill><blip r:embed="img"/><stretch/></blipFill>
            <spPr><xfrm><off x="1" y="1"/><ext cx="5" cy="5"/></xfrm></spPr></pic>"#;
        let slide = format!("<sld><cSld><spTree>{picture}{picture}</spTree></cSld></sld>");
        for mode in ["Internal", "External"] {
            let rels = format!(
                r#"<Relationships><Relationship Id="img" TargetMode="{mode}"
                Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image"
                Target="../media/photo.jpg"/></Relationships>"#
            );
            let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
            for (part, bytes) in [
                (name, slide.as_bytes()),
                ("ppt/slides/_rels/slide1.xml.rels", rels.as_bytes()),
                ("ppt/media/photo.jpg", data.get_ref().as_slice()),
            ] {
                zip.start_file(part, zip::write::SimpleFileOptions::default())
                    .unwrap();
                zip.write_all(bytes).unwrap();
            }
            let mut archive = ZipArchive::new(zip.finish().unwrap()).unwrap();
            let page = read(&mut archive, &budget, name, Some([10, 10])).unwrap();
            if mode == "External" {
                assert!(page.is_none());
            } else {
                let scene = page.expect("internal photos must be visible");
                assert_eq!(scene.layers.len(), 2);
                assert_eq!(scene.images.len(), 1);
            }
        }
    }
}
