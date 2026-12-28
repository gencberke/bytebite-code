//! The driver never takes input paths or accesses the system clipboard.
//! Dropping the source directory before Send proves the engine owns its bytes.
use super::*;
use gpui::{ExternalPaths, FileDropEvent, point};
use std::path::Path;

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Gesture {
    Enter,
    Drop,
    Cancel,
    RemoveSources,
}

#[derive(Default)]
pub(super) struct Samples(Option<tempfile::TempDir>);

impl Samples {
    pub(super) fn perform(
        &mut self,
        gesture: &Gesture,
        root: &Path,
        w: &mut Window,
        cx: &mut App,
    ) -> Result<()> {
        let position = point(px(670.), px(630.));
        let event = match gesture {
            Gesture::Enter => {
                ensure!(!cx.has_active_drag(), "another drag is active");
                let dir = tempfile::tempdir_in(root)?;
                let txt = dir.path().join("Notes.txt");
                File::create_new(&txt)?
                    .write_all(b"Local notes written before the file was dropped.")?;
                let png = dir.path().join("Chart.png");
                image::RgbImage::from_fn(240, 120, |x, y| {
                    if y > 88 - (x / 24) * 8 && x % 24 < 18 {
                        image::Rgb([78, 172, 227])
                    } else {
                        image::Rgb([17, 43, 63])
                    }
                })
                .write_to(&mut File::create_new(&png)?, image::ImageFormat::Png)?;
                self.0 = Some(dir);
                FileDropEvent::Entered {
                    position,
                    paths: ExternalPaths([txt, png].into_iter().collect()),
                }
            }
            Gesture::Drop => {
                ensure!(self.0.is_some(), "no test files to drop");
                FileDropEvent::Submit { position }
            }
            Gesture::Cancel => FileDropEvent::Exited,
            Gesture::RemoveSources => {
                self.0.take().context("no test files to remove")?.close()?;
                return Ok(());
            }
        };
        w.dispatch_event(PlatformInput::FileDrop(event), cx);
        Ok(())
    }
}
