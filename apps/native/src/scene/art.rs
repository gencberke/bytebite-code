//! ByteBite ASCII art from the desktop app's actual brand sources:
//! `hammerhead-sketches.ts`, `bytebite-ascii.ts` and `crew-sketches.ts`.
//!
//! The greeting, composer and this art are composed separately from the backdrop [`super::Scene`];
//! the backdrop never bakes text or logos into itself. These helpers let the new-session screen
//! place the Hammerhead Turn above the greeting (the fallback the desktop app uses when a scene
//! cannot draw) or any ByteBite pose, face, crew drawing or crew sketch on quiet surfaces.

use gpui::{App, Div, Hsla, ParentElement, Render, SharedString, Styled, Window, div};

use super::art_data::{
    BYTEBITE_CREW, BYTEBITE_FACES, BYTEBITE_POSES, BYTEBITE_SWIMMING, CREW_SKETCHES,
    HAMMERHEAD_TURN,
};

/// The ASCII art sizes from `@utility ascii-art`: hero is .375rem (6px), mark is .3125rem (5px).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AsciiSize {
    Hero,
    Mark,
}

impl AsciiSize {
    pub const fn font_px(self) -> f32 {
        match self {
            AsciiSize::Hero => 6.0,
            AsciiSize::Mark => 5.0,
        }
    }

    pub const fn line_height(self) -> f32 {
        self.font_px() * 1.22
    }
}

/// The share of the text color the ASCII art is inked with (`ascii-art` in `main.css`).
/// Hammerhead and ByteBite drawings at hero size take 30%; mark drawings take 72% in light and 78%
/// in dark; hero drawings that are not hammerhead/sketch take the hero mix (10% light, 14% dark).
pub fn ink_alpha(size: AsciiSize, dark: bool, slot: AsciiSlot) -> f32 {
    match (size, slot) {
        (AsciiSize::Hero, AsciiSlot::Hammerhead | AsciiSlot::Drawing) => 0.30,
        (AsciiSize::Hero, AsciiSlot::Painted) => {
            if dark {
                0.14
            } else {
                0.10
            }
        }
        (AsciiSize::Mark, _) => {
            if dark {
                0.78
            } else {
                0.72
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AsciiSlot {
    /// `data-slot="hammerhead-art"`.
    Hammerhead,
    /// `data-slot="ascii-drawing"`.
    Drawing,
    /// `bytebite-art` mask drawings.
    Painted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ByteBitePose {
    Turn,
    Glide,
    Rest,
    Circle,
    Dive,
    Rise,
}

impl ByteBitePose {
    pub const ALL: [ByteBitePose; 6] = [
        ByteBitePose::Turn,
        ByteBitePose::Glide,
        ByteBitePose::Rest,
        ByteBitePose::Circle,
        ByteBitePose::Dive,
        ByteBitePose::Rise,
    ];

    const fn key(self) -> &'static str {
        match self {
            ByteBitePose::Turn => "turn",
            ByteBitePose::Glide => "glide",
            ByteBitePose::Rest => "rest",
            ByteBitePose::Circle => "circle",
            ByteBitePose::Dive => "dive",
            ByteBitePose::Rise => "rise",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ByteBiteFace {
    Neutral,
    Happy,
    Focused,
    Thinking,
    NeedsYou,
    Surprised,
    Oops,
    Tired,
    Asleep,
}

impl ByteBiteFace {
    pub const ALL: [ByteBiteFace; 9] = [
        ByteBiteFace::Neutral,
        ByteBiteFace::Happy,
        ByteBiteFace::Focused,
        ByteBiteFace::Thinking,
        ByteBiteFace::NeedsYou,
        ByteBiteFace::Surprised,
        ByteBiteFace::Oops,
        ByteBiteFace::Tired,
        ByteBiteFace::Asleep,
    ];

    const fn key(self) -> &'static str {
        match self {
            ByteBiteFace::Neutral => "neutral",
            ByteBiteFace::Happy => "happy",
            ByteBiteFace::Focused => "focused",
            ByteBiteFace::Thinking => "thinking",
            ByteBiteFace::NeedsYou => "needsYou",
            ByteBiteFace::Surprised => "surprised",
            ByteBiteFace::Oops => "oops",
            ByteBiteFace::Tired => "tired",
            ByteBiteFace::Asleep => "asleep",
        }
    }
}

/// The nine crew members drawn in `bytebite-ascii.ts`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrewMember {
    Bala,
    Thres,
    Reef,
    Puff,
    Manta,
    Lumo,
    Kali,
    Tide,
    Nori,
}

impl CrewMember {
    pub const ALL: [CrewMember; 9] = [
        CrewMember::Manta,
        CrewMember::Tide,
        CrewMember::Kali,
        CrewMember::Puff,
        CrewMember::Bala,
        CrewMember::Thres,
        CrewMember::Reef,
        CrewMember::Lumo,
        CrewMember::Nori,
    ];

    const fn key(self) -> &'static str {
        match self {
            CrewMember::Bala => "bala",
            CrewMember::Thres => "thres",
            CrewMember::Reef => "reef",
            CrewMember::Puff => "puff",
            CrewMember::Manta => "manta",
            CrewMember::Lumo => "lumo",
            CrewMember::Kali => "kali",
            CrewMember::Tide => "tide",
            CrewMember::Nori => "nori",
        }
    }
}

/// The eight crew sketches in `crew-sketches.ts` (all crew except Nori).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrewSketch {
    Manta,
    Tide,
    Kali,
    Puff,
    Bala,
    Thres,
    Reef,
    Lumo,
}

impl CrewSketch {
    pub const ALL: [CrewSketch; 8] = [
        CrewSketch::Manta,
        CrewSketch::Tide,
        CrewSketch::Kali,
        CrewSketch::Puff,
        CrewSketch::Bala,
        CrewSketch::Thres,
        CrewSketch::Reef,
        CrewSketch::Lumo,
    ];

    const fn key(self) -> &'static str {
        match self {
            CrewSketch::Manta => "manta",
            CrewSketch::Tide => "tide",
            CrewSketch::Kali => "kali",
            CrewSketch::Puff => "puff",
            CrewSketch::Bala => "bala",
            CrewSketch::Thres => "thres",
            CrewSketch::Reef => "reef",
            CrewSketch::Lumo => "lumo",
        }
    }
}

/// The approved Turn sketch, drawn at hero size above New session when the scene cannot draw.
pub fn hammerhead_turn() -> &'static str {
    HAMMERHEAD_TURN
}

/// ByteBite swimming, from `bytebiteAscii.swimming`.
pub fn bytebite_swimming() -> &'static str {
    BYTEBITE_SWIMMING
}

/// ByteBite's other poses, each with a hero and mark build; `Turn` returns the same text for both.
pub fn bytebite_pose(pose: ByteBitePose, size: AsciiSize) -> &'static str {
    if pose == ByteBitePose::Turn {
        return HAMMERHEAD_TURN;
    }
    BYTEBITE_POSES
        .iter()
        .find(|(key, _)| *key == pose.key())
        .map(|(_, art)| match size {
            AsciiSize::Hero => art.hero,
            AsciiSize::Mark => art.mark,
        })
        .unwrap_or(HAMMERHEAD_TURN)
}

pub fn bytebite_face(face: ByteBiteFace) -> &'static str {
    BYTEBITE_FACES
        .iter()
        .find(|(key, _)| *key == face.key())
        .map(|(_, text)| *text)
        .unwrap_or("")
}

pub fn bytebite_crew(member: CrewMember) -> &'static str {
    BYTEBITE_CREW
        .iter()
        .find(|(key, _)| *key == member.key())
        .map(|(_, text)| *text)
        .unwrap_or("")
}

pub fn crew_sketch(member: CrewSketch, size: AsciiSize) -> &'static str {
    CREW_SKETCHES
        .iter()
        .find(|(key, _)| *key == member.key())
        .map(|(_, sketch)| match size {
            AsciiSize::Hero => sketch.hero,
            AsciiSize::Mark => sketch.mark,
        })
        .unwrap_or("")
}

/// The monospace family the app's theme resolved to an installed font, with Menlo as the fallback
/// when the gpui-component theme global has not been initialised (for example in a unit test).
pub fn mono_font_family(cx: &App) -> SharedString {
    cx.try_global::<gpui_component::Theme>()
        .map(|theme| theme.mono_font_family.clone())
        .unwrap_or_else(|| SharedString::from("Menlo"))
}

fn ink_of(text_color: Hsla, size: AsciiSize, dark: bool, slot: AsciiSlot) -> Hsla {
    let mut ink = text_color;
    ink.a *= ink_alpha(size, dark, slot);
    ink
}

/// An ASCII drawing as a styled GPUI element: the mono face, weight 500, line-height 1.22, no
/// wrapping, inked with the text color at the `ascii-art` share. Compose it separately from the
/// backdrop, inside the greeting column.
pub fn ascii_art_element(
    text: &'static str,
    size: AsciiSize,
    slot: AsciiSlot,
    dark: bool,
    text_color: Hsla,
    mono_family: impl Into<SharedString>,
) -> Div {
    div()
        .whitespace_nowrap()
        .font_family(mono_family)
        .font_weight(gpui::FontWeight(500.0))
        .text_size(gpui::px(size.font_px()))
        .line_height(gpui::px(size.line_height()))
        .text_color(ink_of(text_color, size, dark, slot))
        .child(text)
}

/// A small GPUI view for a static ByteBite drawing (the Hammerhead Turn by default). It draws once
/// as ordinary text: no canvas, no animation frames.
pub struct AsciiArt {
    text: &'static str,
    size: AsciiSize,
    slot: AsciiSlot,
    dark: bool,
    text_color: Hsla,
    mono_family: SharedString,
}

impl AsciiArt {
    /// The approved Hammerhead Turn at hero size, the desktop app's new-session fallback art.
    pub fn hammerhead_turn(dark: bool, text_color: Hsla, cx: &App) -> Self {
        Self::new(
            HAMMERHEAD_TURN,
            AsciiSize::Hero,
            AsciiSlot::Hammerhead,
            dark,
            text_color,
            cx,
        )
    }

    pub fn new(
        text: &'static str,
        size: AsciiSize,
        slot: AsciiSlot,
        dark: bool,
        text_color: Hsla,
        cx: &App,
    ) -> Self {
        Self {
            text,
            size,
            slot,
            dark,
            text_color,
            mono_family: mono_font_family(cx),
        }
    }

    pub fn text(&self) -> &'static str {
        self.text
    }
}

impl Render for AsciiArt {
    fn render(
        &mut self,
        _window: &mut Window,
        _cx: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        ascii_art_element(
            self.text,
            self.size,
            self.slot,
            self.dark,
            self.text_color,
            self.mono_family.clone(),
        )
    }
}
