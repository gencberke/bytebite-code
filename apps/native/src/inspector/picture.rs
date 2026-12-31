//! An opened image is decoded once, before its page replaces the last one.
//! Its pixels and texture live exactly as long as that page.
use super::{Page, worker};
use gpui::{App, Entity, Image, RenderImage, SvgRenderer, prelude::*};
use std::sync::Arc;

pub(super) enum Picture {
    Encoded(Image),
    Decoded {
        pixels: Arc<RenderImage>,
        cleanup: Option<Entity<()>>,
    },
}

impl Picture {
    pub(super) fn encoded(image: Image) -> Self {
        Self::Encoded(image)
    }

    pub(super) fn pixels(&self) -> Option<Arc<RenderImage>> {
        match self {
            Self::Encoded(_) => None,
            Self::Decoded { pixels, .. } => Some(pixels.clone()),
        }
    }

    // Attach only to a page that is about to paint. Dropping the page then
    // also releases the texture.
    pub(super) fn mount(&mut self, cx: &mut App) {
        let Self::Decoded { pixels, cleanup } = self else {
            return;
        };
        if cleanup.is_some() {
            return;
        }
        let image = pixels.clone();
        *cleanup = Some(cx.new(move |cx| {
            cx.on_release(move |_, cx| cx.drop_image(image, None))
                .detach();
        }));
    }
}

pub(super) async fn decode(mut page: Page, renderer: SvgRenderer) -> Result<Page, String> {
    let Some(Picture::Encoded(image)) = page.image.take() else {
        return Ok(page);
    };
    worker(move || {
        match image.to_image_data(renderer) {
            Ok(pixels) => {
                page.image = Some(Picture::Decoded {
                    pixels,
                    cleanup: None,
                });
            }
            Err(_) => page.notice = "Could not decode the image preview.".into(),
        }
        Ok(page)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui::test]
    fn a_replaced_picture_leaves_no_decoded_pixels(cx: &mut gpui::TestAppContext) {
        let pixels = Arc::new(RenderImage::new(vec![image::Frame::new(
            image::RgbaImage::new(8, 8),
        )]));
        let retained = Arc::downgrade(&pixels);
        let mut page = Page {
            image: Some(Picture::Decoded {
                pixels,
                cleanup: None,
            }),
            ..Default::default()
        };
        cx.update(|cx| {
            let picture = page.image.as_mut().unwrap();
            picture.mount(cx);
            picture.mount(cx);
        });
        assert!(retained.upgrade().is_some());
        cx.update(|_| drop(page));
        assert!(retained.upgrade().is_none());
    }
}
