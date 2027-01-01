//! Display math only. Macro definitions and trusted TeX have no place in a
//! saved reply. Reject them before the parser can expand or discard anything.
use super::Ink;
use ratex_layout::{LayoutOptions, layout, to_display_list, validate_layout};
use ratex_svg::{SvgColorSyntax, SvgOptions, render_to_svg_with_color_syntax};
use ratex_types::{color::Color, math_style::MathStyle};

pub(super) fn svg(source: &str, ink: &Ink) -> Option<String> {
    let source = source.trim();
    if !permitted(source) {
        return None;
    }
    let ast = ratex_parser::parse(source).ok()?;
    if ast.is_empty() {
        return None;
    }
    let color = Color::from_hex(&ink.text)?;
    let options = LayoutOptions::default()
        .with_style(MathStyle::Display)
        .with_color(color);
    let layout = layout(&ast, &options);
    validate_layout(&layout).ok()?;
    let display = to_display_list(&layout);
    // RaTeX uses points; 15pt gives 20 logical pixels in the SVG renderer.
    let options = SvgOptions {
        font_size: 15.,
        padding: 3.,
        embed_glyphs: true,
        ..Default::default()
    };
    let svg = render_to_svg_with_color_syntax(&display, &options, SvgColorSyntax::Rgb);
    (svg.len() <= 512_000).then_some(svg)
}

fn permitted(source: &str) -> bool {
    if source.is_empty()
        || source.encode_utf16().count() > 4096
        || source
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
    {
        return false;
    }
    let mut depth = 0u32;
    for c in source.chars() {
        match c {
            '{' if depth >= 64 => return false,
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    !source.split('\\').skip(1).any(|part| {
        let end = part
            .find(|c: char| !c.is_ascii_alphabetic())
            .unwrap_or(part.len());
        part.starts_with('@')
            || matches!(
                &part[..end],
                "def"
                    | "gdef"
                    | "edef"
                    | "xdef"
                    | "newcommand"
                    | "renewcommand"
                    | "providecommand"
                    | "let"
                    | "futurelet"
                    | "expandafter"
                    | "csname"
                    | "endcsname"
                    | "global"
                    | "catcode"
                    | "href"
                    | "url"
                    | "htmlId"
                    | "htmlData"
                    | "htmlStyle"
                    | "htmlClass"
                    | "includegraphics"
                    | "require"
                    | "input"
                    | "include"
                    | "write"
                    | "read"
                    | "openout"
                    | "newenvironment"
                    | "renewenvironment"
                    | "DeclareMathOperator"
                    | "unicode"
                    | "char"
                    | "verb"
                    | "special"
                    | "class"
                    | "style"
                    | "cssId"
            )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn display_equation_is_static_and_theme_aware() {
        let expression = r"\int_0^1 x^2\,dx=\frac{1}{3}";
        let light = svg(expression, &Ink::sample(false)).unwrap();
        assert!(light.contains("<path"));
        assert_ne!(light, svg(expression, &Ink::sample(true)).unwrap());
    }
    #[test]
    fn rejects_definitions_links_broken_and_oversized_formulae() {
        for text in [
            r"\let\a=b",
            r"\providecommand{\a}{a}",
            r"\href{file:///a}{x}",
            r"\htmlStyle{color:red}{x}",
            r"\includegraphics{x}",
            r"\frac{a}",
            r"\def\a{x}",
            r"\csname foo\endcsname",
        ] {
            assert!(svg(text, &Ink::sample(false)).is_none(), "{text}");
        }
        assert!(!permitted(&"🦀".repeat(2049)));
    }
}
