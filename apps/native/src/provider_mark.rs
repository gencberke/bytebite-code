use crate::theme::Palette;
use gpui::{Div, Hsla, Image, ImageFormat, ParentElement, Styled, div, img, px, rgb, svg};
use std::sync::Arc;

// Use the same vector artwork and Claude color as the beta session list.
// Provider names stay part of the accessible row label.
pub fn provider_mark(provider: &str, colors: bool, p: Palette) -> Div {
    let frame = div().size(px(14.)).flex_shrink_0();
    let provider = provider.to_ascii_lowercase();
    let provider = provider.as_str();
    let bytes: &[u8] = match provider {
        "codex" => include_bytes!("../../desktop/src/assets/provider-marks/openai.svg"),
        "claude" | "claude-code" | "claude code" => {
            include_bytes!("../../desktop/src/assets/provider-marks/claude.svg")
        }
        "opencode" => include_bytes!("../../desktop/src/assets/provider-marks/opencode.svg"),
        "antigravity" if colors => {
            static ART: std::sync::OnceLock<Arc<Image>> = std::sync::OnceLock::new();
            let source = ART.get_or_init(|| {
                Arc::new(Image::from_bytes(
                    ImageFormat::Svg,
                    include_bytes!("../../desktop/src/assets/provider-marks/antigravity-color.svg")
                        .to_vec(),
                ))
            });
            return frame.child(img(source.clone()).size_full());
        }
        "antigravity" => {
            include_bytes!("../../desktop/src/assets/provider-marks/antigravity.svg")
        }
        _ => return div(),
    };
    let tint = if colors && matches!(provider, "claude" | "claude-code" | "claude code") {
        Hsla::from(rgb(0xd97757))
    } else {
        p.foreground
    };
    frame.child(svg().data(bytes).size_full().text_color(tint))
}
