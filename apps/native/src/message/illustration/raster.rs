//! Only the renderer-produced vector subset is accepted. No resource paths,
//! system fonts, external images or script-capable document viewer.
use quick_xml::{Reader, events::Event};
use resvg::{tiny_skia, usvg};

pub(super) const MAX_PIXELS: usize = 2_000_000;
pub(super) const MAX_DIMENSION: usize = 4096;
pub(super) struct Picture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

fn local_ref(s: &str) -> bool {
    s.strip_prefix('#').is_some_and(|id| {
        !id.is_empty()
            && id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
    })
}

fn passive(svg: &str) -> Option<()> {
    if svg.len() > 512_000 {
        return None;
    }
    let mut reader = Reader::from_str(svg);
    let mut nodes = 0;
    loop {
        match reader.read_event().ok()? {
            Event::Start(element) | Event::Empty(element) => {
                nodes += 1;
                if nodes > 12_000
                    || !matches!(
                        element.name().into_inner(),
                        "svg"
                            | "g"
                            | "defs"
                            | "path"
                            | "rect"
                            | "text"
                            | "tspan"
                            | "marker"
                            | "line"
                            | "polyline"
                            | "polygon"
                            | "circle"
                            | "ellipse"
                            | "title"
                            | "desc"
                            | "clipPath"
                            | "linearGradient"
                            | "radialGradient"
                            | "stop"
                    )
                {
                    return None;
                }
                for attr in element.attributes() {
                    let attr = attr.ok()?;
                    let key = attr.key.into_inner().to_ascii_lowercase();
                    let value = attr
                        .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                        .ok()?;
                    if key == "xmlns" && value == "http://www.w3.org/2000/svg" {
                        continue;
                    }
                    if key == "xmlns:xlink" && value == "http://www.w3.org/1999/xlink" {
                        continue;
                    }
                    if key.starts_with("on") || key.contains(':') || key == "src" || key == "href" {
                        return None;
                    }
                    let lower = value.to_ascii_lowercase();
                    if lower.contains(['\\', '@', '<', '>'])
                        || lower.contains("/*")
                        || ["javascript:", "data:", "file:", "http:", "https:"]
                            .iter()
                            .any(|x| lower.contains(x))
                    {
                        return None;
                    }
                    if lower.contains("url")
                        && !value
                            .strip_prefix("url(")
                            .and_then(|s| s.strip_suffix(')'))
                            .is_some_and(local_ref)
                    {
                        return None;
                    }
                }
            }
            Event::Eof => return (nodes > 0).then_some(()),
            Event::Text(_)
            | Event::End(_)
            | Event::Decl(_)
            | Event::Comment(_)
            | Event::GeneralRef(_) => {}
            _ => return None,
        }
    }
}

pub(super) fn rasterize(svg: &str) -> Option<Picture> {
    passive(svg)?;
    let font = usvg::FontdbResolver::new(|| {
        let mut db = usvg::fontdb::Database::new();
        for bytes in [
            include_bytes!("../../../assets/fonts/Geist-400.ttf").as_slice(),
            include_bytes!("../../../assets/fonts/Geist-500.ttf").as_slice(),
            include_bytes!("../../../assets/fonts/Geist-600.ttf").as_slice(),
            include_bytes!("../../../assets/fonts/Geist-700.ttf").as_slice(),
        ] {
            db.load_font_data(bytes.to_vec());
        }
        db.set_sans_serif_family("Geist");
        db.set_serif_family("Geist");
        db
    });
    let resolvers = usvg::Resolvers {
        image_href: usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, _, _, _| None),
            resolve_string: Box::new(|_, _, _| None),
        },
        font: &font,
    };
    let options = usvg::Options {
        font_family: "Geist".to_owned(),
        ..Default::default()
    };
    let tree = usvg::Tree::from_str(svg, &options, &resolvers).ok()?;
    let size = tree.size();
    let (w, h) = (size.width(), size.height());
    let scale = 2f32
        .min(MAX_DIMENSION as f32 / w.max(h))
        .min((MAX_PIXELS as f32 / (w * h)).sqrt());
    if !scale.is_finite() || scale < 0.25 {
        return None;
    }
    let width = (w * scale).floor() as u32;
    let height = (h * scale).floor() as u32;
    if !valid_dimensions(width, height) {
        return None;
    }
    let mut canvas = tiny_skia::Pixmap::new(width, height)?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut canvas.as_mut(),
    );
    let mut pixels = canvas.take();
    if !pixels.as_chunks::<4>().0.iter().any(|px| px[3] != 0) {
        return None;
    }
    for pixel in pixels.as_chunks_mut::<4>().0 {
        // GPUI expects BGRA with straight alpha. tiny-skia premultiplies.
        let alpha = u32::from(pixel[3]);
        if (1..255).contains(&alpha) {
            for c in &mut pixel[..3] {
                *c = ((u32::from(*c) * 255 + alpha / 2) / alpha).min(255) as u8;
            }
        }
        pixel.swap(0, 2);
    }
    Some(Picture {
        width,
        height,
        pixels,
    })
}

pub(super) fn valid_dimensions(width: u32, height: u32) -> bool {
    (1..=MAX_DIMENSION).contains(&(width as usize))
        && (1..=MAX_DIMENSION).contains(&(height as usize))
        && width as usize * height as usize <= MAX_PIXELS
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resources_active_elements_and_unbounded_geometry_cannot_be_drawn() {
        for svg in [
            r#"<svg><image href="file:///secret"/></svg>"#,
            r#"<svg><text onload="alert()">x</text></svg>"#,
            r#"<svg><path fill="url(&#x68;ttps://example.org)"/></svg>"#,
            r#"<svg><foreignObject/></svg>"#,
            r#"<svg><style>@import 'file:///secret'</style></svg>"#,
            r#"<!DOCTYPE svg><svg/>"#,
        ] {
            assert!(passive(svg).is_none());
        }
        assert!(rasterize(r#"<svg xmlns="http://www.w3.org/2000/svg" width="900000" height="900000"><rect width="42" height="42"/></svg>"#).is_none());
    }
    #[test]
    fn a_local_marker_and_text_render_without_an_image_resolver() {
        let graph = super::super::diagram::svg(
            "flowchart TD\nA[Request] --> B[Answer]",
            &super::super::Ink::sample(false),
        )
        .unwrap();
        let pixels = rasterize(&graph).unwrap();
        assert!(pixels.width > 30 && pixels.height > 30);
        let formula =
            super::super::formula::svg(r"x^2+y^2=z^2", &super::super::Ink::sample(true)).unwrap();
        assert!(rasterize(&formula).is_some());
    }
}
