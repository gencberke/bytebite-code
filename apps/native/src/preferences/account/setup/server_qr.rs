//! Encode only the public gateway origin. The phone signs in independently.
use super::*;
use qrcode::{Color, QrCode};
use std::rc::Rc;

const SIDE: usize = 136;
const QUIET: usize = 4;
// A version 10 QR with medium correction holds 213 bytes and fits at 2 px/module.
const MAX_BYTES: usize = 213;

struct Matrix {
    width: usize,
    colors: Vec<Color>,
}

fn encode(server: &str) -> Option<Rc<Matrix>> {
    if server.len() > MAX_BYTES || origin(server).ok().as_deref() != Some(server) {
        return None;
    }
    let code = QrCode::new(server.as_bytes()).ok()?;
    let width = code.width();
    if (width + 2 * QUIET) * 2 > SIDE {
        return None;
    }
    Some(Rc::new(Matrix {
        width,
        colors: code.to_colors(),
    }))
}

fn canvas_for(matrix: Rc<Matrix>) -> impl IntoElement {
    let side = px(SIDE as f32);
    div().size(side).flex_shrink_0().bg(rgb(0xffffff)).child(
        canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let scale = window.scale_factor();
                let available = bounds.size.width.as_f32().min(bounds.size.height.as_f32()) * scale;
                let step = (available / (matrix.width + 2 * QUIET) as f32).floor();
                if step < 1. || !step.is_finite() {
                    return;
                }
                let inset = (available - step * matrix.width as f32) / 2.;
                let x0 = (bounds.origin.x.as_f32() * scale + inset).round();
                let y0 = (bounds.origin.y.as_f32() * scale + inset).round();
                // Merge adjacent black modules and align all edges to physical pixels.
                window.paint_layer(|window| {
                    for (y, row) in matrix.colors.chunks_exact(matrix.width).enumerate() {
                        let mut x = 0;
                        while x < row.len() {
                            if row[x] != Color::Dark {
                                x += 1;
                                continue;
                            }
                            let start = x;
                            while x < row.len() && row[x] == Color::Dark {
                                x += 1;
                            }
                            let rect = Bounds::new(
                                point(
                                    px((x0 + start as f32 * step) / scale),
                                    px((y0 + y as f32 * step) / scale),
                                ),
                                size(px((x - start) as f32 * step / scale), px(step / scale)),
                            );
                            window.paint_quad(gpui::fill(rect, rgb(0x000000)));
                        }
                    }
                });
            },
        )
        .size_full(),
    )
}

#[derive(IntoElement)]
pub(super) struct Instructions {
    pub(super) server: String,
    pub(super) desktop: Div,
    pub(super) address: Div,
}

impl RenderOnce for Instructions {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // Do not encode again on every account poll or mouse move.
        let cached =
            window.use_keyed_state(format!("remote-setup-qr/{}", self.server), cx, |_, _| {
                encode(&self.server)
            });
        let matrix = cached.read(cx).clone();
        let phone = if matrix.is_some() {
            "Scan with your phone’s camera and sign in. Then choose this computer there and approve it here."
        } else {
            "Open the server address on your phone and sign in. Then choose this computer there and approve it here."
        };
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_4()
            .when_some(matrix, |el, code| el.child(canvas_for(code)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .min_w_0()
                    .flex_basis(px(192.))
                    .flex_grow(1.)
                    .child(phone)
                    .child(self.desktop)
                    .child(self.address),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn phone_code_contains_only_the_verified_public_origin() {
        let server = "https://gateway.example:8443";
        let matrix = encode(server).unwrap();
        assert_eq!(
            matrix.colors,
            QrCode::new(server.as_bytes()).unwrap().to_colors()
        );
        assert!((matrix.width + 2 * QUIET) * 2 <= SIDE);
        for invalid in [
            "https://user:secret@gateway.example",
            "https://gateway.example/sign-in",
            "https://gateway.example?code=secret",
            "https://gateway.example#secret",
            "not a server",
        ] {
            assert!(encode(invalid).is_none());
        }
        let long = format!("https://{}example", "abcd.".repeat(42));
        assert!(origin(&long).is_ok());
        assert!(encode(&long).is_none());
    }
}
