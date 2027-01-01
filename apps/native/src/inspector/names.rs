//! How a file name reads wherever the panel lists one: its glyph by kind, and
//! an ending that stays in sight when a long name is cut.
use gpui::{Div, div, prelude::*};

pub(super) fn file_glyph(name: &str) -> &'static str {
    let extension = name.rsplit('.').next().unwrap_or(name).to_ascii_lowercase();
    match extension.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "apng" => "image-square",
        "mp4" | "mov" | "m4v" | "webm" | "ogv" => "play-sm",
        "wav" | "mp3" | "m4a" | "ogg" | "opus" | "flac" | "aac" => "sound-on",
        "xlsx" | "csv" | "tsv" => "grid",
        "zip" | "jar" | "epub" => "archive",
        "js" | "jsx" | "ts" | "tsx" | "py" | "rs" | "go" | "json" | "css" | "html" | "java"
        | "cpp" | "sh" => "code-square-slash",
        _ => "file-document",
    }
}

/// The name and its extension with the dot. A dotfile is all name.
pub(super) fn split_suffix(name: &str) -> (&str, &str) {
    name.rfind('.')
        .filter(|&dot| {
            let extension = &name[dot + 1..];
            dot > 0
                && (1..=10).contains(&extension.len())
                && extension.bytes().all(|b| b.is_ascii_alphanumeric())
        })
        .map_or((name, ""), |dot| name.split_at(dot))
}

pub(super) fn split_path(path: &str) -> (&str, &str) {
    path.rfind(['/', '\\'])
        .map_or(("", path), |at| path.split_at(at + 1))
}

pub(super) fn file_name(name: &str) -> Div {
    let (stem, suffix) = split_suffix(name);
    div()
        .flex()
        .min_w_0()
        .child(div().min_w_0().truncate().child(stem.to_owned()))
        .when(!suffix.is_empty(), |name| {
            name.child(div().flex_none().child(suffix.to_owned()))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cut_name_keeps_only_a_real_extension() {
        assert_eq!(split_suffix("panel.test.tsx"), ("panel.test", ".tsx"));
        for whole in [".gitignore", "Makefile", "notes.", "v1.release-2"] {
            assert_eq!(split_suffix(whole), (whole, ""));
        }
    }
}
