//! Word uses a reflowed text index for all pages. Decode a bounded set of
//! local images once per document, including at most one attempt per part.
use super::{Budget, INVALID, LIMIT, MIB, Result, slide};
use gpui::{AnyElement, App, Entity, ObjectFit, RenderImage, div, img, prelude::*, px};
use std::{
    collections::HashMap,
    io::{Read, Seek},
    sync::Arc,
};
use zip::ZipArchive;

#[derive(Default)]
pub(super) struct Pictures {
    slots: Vec<Option<usize>>,
    images: Vec<Arc<RenderImage>>,
    cleanup: Option<Entity<()>>,
}

impl Pictures {
    pub(super) fn read<R: Read + Seek>(
        archive: &mut ZipArchive<R>,
        budget: &Budget,
        references: Vec<Option<String>>,
    ) -> Result<Self> {
        let mut pictures = Self::default();
        if references.is_empty() {
            return Ok(pictures);
        }
        let links = match slide::word_images(archive, budget) {
            Ok(links) => links,
            Err(error) if error == INVALID || error == LIMIT => {
                budget.check()?;
                return Ok(pictures);
            }
            Err(error) => return Err(error),
        };
        let mut loaded = HashMap::new();
        let mut remaining = 8 * MIB;
        for reference in references {
            budget.check()?;
            let part = reference.as_ref().and_then(|id| links.get(id));
            let slot = match part {
                None => None,
                Some(name) if loaded.contains_key(name) => loaded[name],
                Some(_) if loaded.len() >= 32 || remaining < 4 => None,
                Some(name) => {
                    let index = match slide::read_picture(archive, budget, name, &mut remaining) {
                        Ok(image) => {
                            pictures.images.push(image);
                            Some(pictures.images.len() - 1)
                        }
                        Err(error) if error == INVALID || error == LIMIT => {
                            budget.check()?;
                            None
                        }
                        Err(error) => return Err(error),
                    };
                    loaded.insert(name.clone(), index);
                    index
                }
            };
            pictures.slots.push(slot);
        }
        Ok(pictures)
    }

    pub(super) fn mount(&mut self, cx: &mut App) {
        if self.images.is_empty() || self.cleanup.is_some() {
            return;
        }
        let images = self.images.clone();
        self.cleanup = Some(cx.new(move |cx| {
            cx.on_release(move |_, cx| {
                for image in images {
                    cx.drop_image(image, None);
                }
            })
            .detach();
        }));
    }

    pub(super) fn render(&self, index: usize, zoom: f32) -> AnyElement {
        let Some(Some(slot)) = self.slots.get(index) else {
            return div()
                .child("Image unavailable in preview.")
                .into_any_element();
        };
        let image = &self.images[*slot];
        let size = image.size(0);
        let height = (u32::from(size.height) as f32).min(420.) * zoom;
        div()
            .w_full()
            .flex()
            .justify_center()
            .child(
                img(image.clone())
                    .w(px(u32::from(size.width) as f32 * zoom))
                    .max_w_full()
                    .h(px(height))
                    .object_fit(ObjectFit::Contain),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};

    #[test]
    fn word_reuses_local_pixels_without_following_external_or_missing_links() {
        let (_, budget) = super::super::tests::part("<unused/>");
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file("word/_rels/document.xml.rels", options)
            .unwrap();
        let kind = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";
        write!(
            zip,
            r#"<Relationships>
          <Relationship Id="local" Type="{kind}" Target="media/p.png"/>
          <Relationship Id="external" Type="{kind}" TargetMode="External" Target="media/p.png"/>
          <Relationship Id="abs" Type="{kind}" Target="/word/media/p.png"/>
          <Relationship Id="escape" Type="{kind}" Target="../word/media/p.png"/>
          <Relationship Id="gone" Type="{kind}" Target="media/gone.png"/>
          </Relationships>"#
        )
        .unwrap();
        zip.start_file("word/media/p.png", options).unwrap();
        let mut png = Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(1, 1, image::Rgba([12, 34, 56, 255]))
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        zip.write_all(png.get_ref()).unwrap();
        let mut archive = ZipArchive::new(zip.finish().unwrap()).unwrap();
        let ids = ["local", "external", "abs", "escape", "gone", "unknown"]
            .into_iter()
            .map(|id| Some(id.to_owned()))
            .collect();
        let pictures = Pictures::read(&mut archive, &budget, ids).unwrap();
        assert_eq!(pictures.slots, [Some(0), None, Some(0), None, None, None]);
        assert_eq!(pictures.images.len(), 1);
        assert_eq!(pictures.images[0].as_bytes(0).unwrap(), &[56, 34, 12, 255]);
    }
}
