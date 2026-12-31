//! Only explicit paste action payloads enter the composer. Text which happens
//! to look like a path or URL is never interpreted as an attachment source.
use super::*;

const LARGE_TEXT: usize = 100 * 1024;
const MAX_BYTES: usize = 50 * 1024 * 1024;

fn unique_name(names: &mut HashSet<String>, base: &str, extension: &str) -> String {
    let mut name = format!("{base}.{extension}");
    let mut number = 2;
    while !names.insert(name.to_ascii_lowercase()) {
        name = format!("{base}-{number}.{extension}");
        number += 1;
    }
    name
}

fn pasted_text(item: &ClipboardItem, inline: bool) -> Option<String> {
    if inline
        || item
            .entries()
            .iter()
            .any(|entry| !matches!(entry, ClipboardEntry::String(_)))
    {
        return None;
    }
    if let [ClipboardEntry::String(s)] = item.entries()
        && s.text().len() < LARGE_TEXT
    {
        return None;
    }
    item.text().filter(|text| text.len() >= LARGE_TEXT)
}

impl Desktop {
    pub(in crate::desktop) fn paste_attachments(
        &mut self,
        key: TabId,
        item: &ClipboardItem,
        window: &mut Window,
        cx: &mut Cx,
    ) -> bool {
        let text = pasted_text(item, window.modifiers().shift);
        if text.is_none()
            && item
                .entries()
                .iter()
                .all(|e| matches!(e, ClipboardEntry::String(_)))
        {
            return false;
        }
        let Some(target) = self.intake_target(key, window, cx) else {
            if let Some(_) = self
                .tab(key, cx)
                .filter(|t| t.sending.is_some() || t.intake.busy() || t.uncertain)
            {
                self.tabs[&key].as_mut(cx).fault =
                    Some("Wait for this message to finish before attaching files.".into());
                cx.notify();
            }
            return true;
        };
        let Some(tab) = self.tab(key, cx) else {
            return true;
        };
        let mut names = tab
            .draft_files
            .values()
            .map(|file| file.name.to_ascii_lowercase())
            .collect();
        let mut sources = vec![];
        if let Some(text) = text {
            sources.push(Source::Clipboard(
                unique_name(&mut names, "pasted-text", "txt"),
                text.into_bytes(),
            ));
        } else {
            for entry in item.entries() {
                match entry {
                    ClipboardEntry::Image(image) => {
                        if image.bytes.len() > MAX_BYTES || sources.len() >= 100 {
                            self.tabs[&key].update(cx, |tab, _| {
                                tab.fault = Some(
                                    "Paste up to 100 files, each no larger than 50 MiB.".into(),
                                );
                            });

                            cx.notify();
                            return true;
                        }
                        let name =
                            unique_name(&mut names, "pasted-image", image.format.extension());
                        sources.push(Source::Clipboard(name, image.bytes.clone()));
                    }
                    ClipboardEntry::ExternalPaths(paths) => {
                        // A typed OS clipboard path contains no file data. Unlike
                        // a drop, it may be written by an unrelated application.
                        // Obtain a one-time selection before opening those files.
                        if !paths.paths().is_empty() {
                            self.pick_attachments(key, window, cx);
                            return true;
                        }
                    }
                    ClipboardEntry::String(_) => {}
                }
            }
        }
        self.prepare_files(target, sources, window, cx);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{ClipboardItem, HashSet, LARGE_TEXT, pasted_text, unique_name};

    #[test]
    fn ordinary_text_and_shift_paste_stay_inline_even_when_text_looks_like_a_file() {
        let sample = ClipboardItem::new_string("file:///private/draft.txt".into());
        assert!(pasted_text(&sample, false).is_none());
        let less = ClipboardItem::new_string("a".repeat(LARGE_TEXT - 1));
        assert!(pasted_text(&less, false).is_none());
        let large = ClipboardItem::new_string("ş".repeat(LARGE_TEXT / 2));
        assert_eq!(pasted_text(&large, false).unwrap().len(), LARGE_TEXT);
        assert!(pasted_text(&large, true).is_none());
    }
    #[test]
    fn pasted_files_preserve_existing_names_and_their_order() {
        let mut taken = HashSet::from(["pasted-text.txt".into(), "pasted-text-3.txt".into()]);
        assert_eq!(
            unique_name(&mut taken, "pasted-text", "txt"),
            "pasted-text-2.txt"
        );
        assert_eq!(
            unique_name(&mut taken, "pasted-text", "txt"),
            "pasted-text-4.txt"
        );
    }
}
