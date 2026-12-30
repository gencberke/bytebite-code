//! The driver never takes input paths or accesses the system clipboard.
//! Dropping the source directory before Send proves the engine owns its bytes.
use super::*;
use gpui::{ExternalPaths, FileDropEvent, point};
use std::path::Path;

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Gesture {
    EnterAlternate,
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
        self.perform_at(gesture, root, point(px(670.), px(630.)), w, cx)
    }

    pub(super) fn perform_at(
        &mut self,
        gesture: &Gesture,
        root: &Path,
        position: Point<Pixels>,
        w: &mut Window,
        cx: &mut App,
    ) -> Result<()> {
        let event = match gesture {
            Gesture::Enter | Gesture::EnterAlternate => {
                let alternate = matches!(gesture, Gesture::EnterAlternate);
                ensure!(!cx.has_active_drag(), "another drag is active");
                let dir = tempfile::tempdir_in(root)?;
                let txt = dir.path().join("Notes.txt");
                File::create_new(&txt)?.write_all(if alternate {
                    b"Another computer, same file name."
                } else {
                    b"Local notes written before the file was dropped."
                })?;
                let png = dir.path().join("Chart.png");
                image::RgbImage::from_fn(240, 120, |x, y| {
                    if y > 88 - (x / 24) * 8 && x % 24 < 18 {
                        image::Rgb(if alternate {
                            [189, 100, 34]
                        } else {
                            [78, 172, 227]
                        })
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

/// Both handles must still belong to this editor after removing the sources.
pub(super) fn check_drop(d: &Desktop, tab: &super::super::Tab) -> Result<()> {
    let ids = &tab.draft.attachment_ids;
    ensure!(
        ids.len() == 2 && ids[0] != ids[1],
        "expected both dropped files"
    );
    for (id, name) in ids.iter().zip(["Notes.txt", "Chart.png"]) {
        let file = d
            .host
            .workspace
            .read_draft_attachment(tab.session.as_deref(), id)
            .map_err(anyhow::Error::msg)?;
        ensure!(
            file.attachment.id == *id
                && file.attachment.name == name
                && !file.data_base64.is_empty(),
            "missing dropped file {name}"
        );
    }
    Ok(())
}

/// Compare the two small samples after their source directory was removed.
/// The original message must still own its files and the draft must own copies.
pub(super) fn check_recall(d: &Desktop, tab: &super::super::Tab) -> Result<()> {
    let original = tab
        .control()
        .and_then(|c| c.latest_turn.as_ref())
        .and_then(|t| t.user_message.as_ref())
        .context("missing sent message")?;
    let files = original
        .attachments
        .as_deref()
        .context("missing sent files")?;
    let copies = &tab.draft.attachment_ids;
    ensure!(
        files.len() == 2 && copies.len() == files.len() && copies[0] != copies[1],
        "unexpected recalled files"
    );
    let workspace = &d.host.workspace;
    for (file, id) in files.iter().zip(copies) {
        ensure!(file.id != *id, "message file handle reused");
        let saved = workspace
            .read_message_attachment(&original.session_id, &original.id, &file.id)
            .map_err(anyhow::Error::msg)?;
        let draft = workspace
            .read_draft_attachment(Some(&original.session_id), id)
            .map_err(anyhow::Error::msg)?;
        ensure!(
            draft.attachment.id == *id
                && draft.attachment.name == file.name
                && !saved.data_base64.is_empty()
                && saved.data_base64 == draft.data_base64,
            "recalled content changed"
        );
    }
    Ok(())
}

/// Write a single transcript only inside the already initialized private
/// driver home. Refuse a second seed and any preexisting sessions directory.
pub(super) fn history(directory: &Path, settled: bool) -> Result<()> {
    let root = directory.parent().context("missing driver root")?;
    let home = root.join("store/codex-home");
    ensure!(home.canonicalize()? == home, "unexpected provider home");
    let mut dir = home;
    for part in ["sessions", "2026", "12", "11"] {
        dir.push(part);
        fs::create_dir(&dir)?;
    }
    let mut file = File::create_new(dir.join("rollout-local.jsonl"))?;
    let mut record = |kind: &str, payload: Value| {
        writeln!(
            file,
            "{}",
            json!({
                "type":kind,"timestamp":"2026-12-11T08:00:00Z","payload":payload
            })
        )
    };
    record(
        "session_meta",
        json!({
            "cwd":root.join("workspace"),"id":"4f607aed-bc67-4768-86b7-b598d6ed1cd6"
        }),
    )?;
    record("event_msg", json!({"type":"task_started"}))?;
    record(
        "event_msg",
        json!({"type":"user_message","message":"Explain the session lifecycle"}),
    )?;
    record(
        "response_item",
        json!({"type":"message","role":"assistant",
            "content":[{"type":"output_text","text":"The session stays available in this project."}]
        }),
    )?;
    if settled {
        record("event_msg", json!({"type":"task_complete"}))?;
    }
    Ok(())
}
