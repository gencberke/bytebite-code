//! One local drawing, without renderer directives or user-controlled resources.
//! The caller runs layout off the UI thread and checks the SVG before rasterizing.
use super::Ink;
use mermaid_rs_renderer::{
    DiagramKind as Kind, Direction, Graph, LayoutConfig, Theme, compute_layout,
    layout::DiagramData, parse_mermaid_strict, render_svg,
};

const MAX_SOURCE: usize = 12_000;
const MAX_EDGES: usize = 160;
const MAX_SVG: usize = 512_000;

pub(super) fn svg(source: &str, ink: &Ink) -> Option<String> {
    let expected = preflight(source)?;
    std::panic::catch_unwind(|| {
        let mut parsed = parse_mermaid_strict(source).ok()?;
        let graph = &parsed.graph;
        if parsed.init_config.is_some() || graph.kind != expected || !drawable(graph) {
            return None;
        }
        // Thin lines, as the borders around the boxes.
        let style = parsed.graph.edge_style_default.get_or_insert_default();
        style.stroke_width.get_or_insert(1.);
        let graph = &parsed.graph;
        let theme = theme(ink);
        let mut config = LayoutConfig {
            fast_text_metrics: true,
            node_padding_x: 16.,
            node_padding_y: 12.,
            rank_spacing: 55.,
            ..Default::default()
        };
        // Emit concrete geometry instead of CSS max-width and percentage sizes.
        config.mindmap.use_max_width = false;
        config.gitgraph.use_max_width = false;
        config.pie.use_max_width = false;
        let layout = compute_layout(graph, &theme, &config);
        if matches!(layout.diagram, DiagramData::Error(_))
            || layout.edges.len() > MAX_EDGES
            || ![layout.width, layout.height]
                .iter()
                .all(|n| n.is_finite() && *n > 0.0)
            || layout.nodes.values().any(|n| n.link.is_some())
        {
            return None;
        }
        let drawing = render_svg(&layout, &theme, &config);
        // The first rectangle paints the whole page. Let the card show through.
        let page = format!("fill=\"{}\"/>", theme.background);
        let drawing = drawing.replacen(&page, "fill=\"none\"/>", 1);
        (drawing.len() <= MAX_SVG).then_some(drawing)
    })
    .ok()
    .flatten()
}

/// The colors of the reply around the drawing, over the series of the library.
fn theme(ink: &Ink) -> Theme {
    let base = if ink.dark {
        Theme::dark()
    } else {
        Theme::modern()
    };
    Theme {
        font_family: "sans-serif".into(),
        primary_color: ink.surface.clone(),
        primary_text_color: ink.strong.clone(),
        primary_border_color: ink.faint.clone(),
        line_color: ink.text.clone(),
        text_color: ink.strong.clone(),
        secondary_color: ink.raised.clone(),
        tertiary_color: ink.surface.clone(),
        edge_label_background: ink.surface.clone(),
        cluster_background: ink.raised.clone(),
        cluster_border: ink.faint.clone(),
        sequence_actor_fill: ink.surface.clone(),
        sequence_actor_border: ink.faint.clone(),
        sequence_actor_line: ink.faint.clone(),
        sequence_note_fill: ink.raised.clone(),
        sequence_note_border: ink.faint.clone(),
        sequence_activation_fill: ink.raised.clone(),
        sequence_activation_border: ink.faint.clone(),
        pie_title_text_color: ink.strong.clone(),
        pie_legend_text_color: ink.strong.clone(),
        ..base
    }
}

fn header(line: &str) -> Option<Kind> {
    let mut words = line.split_whitespace();
    Some(match words.next()? {
        "graph" | "flowchart" => {
            Direction::from_token(words.next()?)?;
            if words.next().is_some() {
                return None;
            }
            Kind::Flowchart
        }
        "sequenceDiagram" => Kind::Sequence,
        "classDiagram" => Kind::Class,
        "stateDiagram" | "stateDiagram-v2" => Kind::State,
        "erDiagram" => Kind::Er,
        "mindmap" => Kind::Mindmap,
        "pie" => Kind::Pie,
        "journey" => Kind::Journey,
        "timeline" => Kind::Timeline,
        "quadrantChart" => Kind::Quadrant,
        "xychart" | "xychart-beta" => Kind::XYChart,
        "gitGraph" | "gitGraph:" => Kind::GitGraph,
        _ => return None,
    })
}

fn preflight(source: &str) -> Option<Kind> {
    // Match the web client's UTF-16 character count without allocating it.
    if source.len() > 4 * MAX_SOURCE
        || source.encode_utf16().count() > MAX_SOURCE
        || source
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\t' | '\n' | '\r'))
    {
        return None;
    }
    let lower = source.to_ascii_lowercase();
    let compact: String = lower.split_whitespace().collect();
    if [
        "%%{",
        ":::",
        "@",
        "\\",
        "//",
        "/*",
        "url(",
        "image-set(",
        "javascript:",
        "vbscript:",
        "data:",
        "file:",
        "http:",
        "https:",
        "mailto:",
        "href=",
        "src=",
        "font-family",
        "fontfamily",
        "style=",
        "::icon(",
        "&#",
    ]
    .iter()
    .any(|s| compact.contains(*s))
    {
        return None;
    }
    // Keep relationship arrows (<|--, <-->), stereotypes (<<...>>) and
    // simple line breaks. Do not hand embedded HTML to a diagram parser.
    let plain = compact.replace("<br/>", "").replace("<br>", "");
    for (offset, _) in plain.match_indices('<') {
        let next = plain.as_bytes().get(offset + 1)?;
        if !matches!(next, b'-' | b'=' | b'.' | b'|' | b'<')
            && !(offset > 0 && plain.as_bytes()[offset - 1] == b'<' && next.is_ascii_alphabetic())
        {
            return None;
        }
    }
    let mut kind = None;
    let mut statements = 0;
    let mut fanout = 0;
    let mut arrows = 0;
    for line in source.lines() {
        if line.len() > 2048 || line.trim() == "---" {
            return None;
        }
        let code = line.split_once("%%").map_or(line, |(code, _)| code);
        for part in code.split(';').map(str::trim).filter(|s| !s.is_empty()) {
            let Some(family) = kind else {
                kind = Some(header(part)?);
                continue;
            };
            statements += 1;
            if statements > 256 {
                return None;
            }
            let word = part.split_whitespace().next()?.to_ascii_lowercase();
            match word.trim_end_matches(':') {
                "click" | "callback" | "link" | "links" | "href" | "style" | "classdef"
                | "linkstyle" | "cssclass" | "config" | "init" | "stylesheet" => return None,
                "class" if family != Kind::Class => return None,
                "rect" if family == Kind::Sequence => return None,
                _ => {}
            }
            // The chart parser otherwise skips malformed cells and shifts
            // every following value to a different category.
            if family == Kind::XYChart && (word.starts_with("bar") || word.starts_with("line")) {
                let (_, cells) = part.split_once('[')?;
                for cell in cells.strip_suffix(']')?.split(',') {
                    cell.trim().parse::<f32>().ok()?;
                }
            }
            if family == Kind::Pie && !matches!(word.as_str(), "title" | "showdata") {
                let (name, number) = part.split_once(':')?;
                if name.trim().trim_matches('"').is_empty() {
                    return None;
                }
                number.trim().parse::<f32>().ok()?;
            }
            if family == Kind::Flowchart {
                arrows += part.matches("-->").count()
                    + part.matches("==>").count()
                    + part.matches("-.->").count();
                if arrows > MAX_EDGES {
                    return None;
                }
                // A & B --> C & D becomes four edges during parsing. Bound
                // expansion before allocating the graph, then count actual edges.
                let joins = part.matches('&').count();
                if joins > 24 || !balanced_shapes(part) {
                    return None;
                }
                fanout += (joins + 2).pow(2) / 4;
                if fanout > 512 {
                    return None;
                }
            }
            if family == Kind::Mindmap && line.len() - line.trim_start().len() > 48 {
                return None;
            }
        }
    }
    kind.filter(|_| statements > 0)
}

fn balanced_shapes(statement: &str) -> bool {
    let mut closing = Vec::new();
    let mut quoted = false;
    for c in statement.chars() {
        match c {
            '"' => quoted = !quoted,
            _ if quoted => continue,
            '[' => closing.push(']'),
            '(' => closing.push(')'),
            '{' => closing.push('}'),
            ']' | ')' | '}' if closing.pop() != Some(c) => return false,
            _ => {}
        }
        if closing.len() > 12 {
            return false;
        }
    }
    !quoted && closing.is_empty()
}

fn drawable(g: &Graph) -> bool {
    if g.edges.len() > MAX_EDGES
        || g.nodes.len() > 192
        || g.subgraphs.len() > 32
        || !g.node_links.is_empty()
        || !g.class_defs.is_empty()
        || !g.node_classes.is_empty()
        || !g.subgraph_classes.is_empty()
        || !g.node_styles.is_empty()
        || !g.subgraph_styles.is_empty()
        || !g.edge_styles.is_empty()
        || g.edge_style_default.is_some()
        || g.nodes
            .values()
            .any(|n| n.icon.is_some() || n.id.len() > 256 || n.label.len() > 4096)
        || g.subgraphs.iter().any(|s| s.icon.is_some())
    {
        return false;
    }
    match g.kind {
        Kind::Flowchart | Kind::Er | Kind::Class | Kind::State | Kind::Mindmap => {
            !g.nodes.is_empty()
        }
        Kind::Sequence => {
            !g.sequence_participants.is_empty()
                && g.sequence_participants.len() <= 48
                && g.sequence_frames.len() <= 32
                && g.sequence_boxes.iter().all(|b| b.color.is_none())
                && g.sequence_autonumber.is_none_or(|start| start <= 1_000_000)
        }
        Kind::Pie => {
            g.pie_slices.len() <= 64
                && g.pie_slices.iter().any(|s| s.value > 0.0)
                && g.pie_slices
                    .iter()
                    .all(|s| (0.0..=1.0e12).contains(&s.value))
        }
        Kind::Journey => {
            !g.nodes.is_empty()
                && g.nodes
                    .values()
                    .all(|n| n.value.is_some_and(|v| (1.0..=5.0).contains(&v)))
        }
        Kind::Timeline => !g.timeline.events.is_empty() && g.timeline.events.len() <= 96,
        Kind::Quadrant => {
            !g.quadrant.points.is_empty()
                && g.quadrant.points.len() <= 128
                && g.quadrant
                    .points
                    .iter()
                    .all(|p| (0.0..=1.0).contains(&p.x) && (0.0..=1.0).contains(&p.y))
        }
        Kind::XYChart => {
            let xy = &g.xychart;
            !xy.series.is_empty()
                && xy.series.len() <= 12
                && xy.x_axis_categories.len() <= 160
                && xy.series.iter().map(|s| s.values.len()).sum::<usize>() <= MAX_EDGES
                && xy.series.iter().all(|s| !s.values.is_empty())
                && xy
                    .series
                    .iter()
                    .flat_map(|s| s.values.iter().copied())
                    .chain(xy.y_axis_min)
                    .chain(xy.y_axis_max)
                    .all(|v| v.abs() <= 1.0e12)
                && xy.y_axis_min.zip(xy.y_axis_max).is_none_or(|(a, b)| a < b)
        }
        Kind::GitGraph => {
            !g.gitgraph.commits.is_empty()
                && g.gitgraph.branches.len() <= 32
                && g.gitgraph
                    .commits
                    .iter()
                    .map(|c| c.parents.len())
                    .sum::<usize>()
                    <= MAX_EDGES
                && g.gitgraph
                    .branches
                    .iter()
                    .all(|b| b.order.is_none_or(|v| v.abs() <= 10_000.0))
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_relationships_render_with_visible_labels_in_both_themes() {
        for (input, label) in [
            (
                "flowchart TD\nA[Start] --> B{Ready}\nB -->|Yes| C[Save]",
                "Start",
            ),
            (
                "sequenceDiagram\nAlice->>Bob: Ping\nBob-->>Alice: Pong",
                "Ping",
            ),
            ("classDiagram\nAnimal <|-- Dog : inherits", "Animal"),
            ("stateDiagram-v2\n[*] --> Idle\nIdle --> Running", "Idle"),
            ("erDiagram\nCUSTOMER ||--o{ ORDER : places", "CUSTOMER"),
            ("mindmap\n  root((Root))\n    Branch", "Root"),
        ] {
            for dark in [false, true] {
                let drawing = svg(input, &Ink::sample(dark))
                    .unwrap_or_else(|| panic!("failed to draw {input}"));
                assert!(drawing.starts_with("<svg ") && drawing.ends_with("</svg>"));
                assert!(drawing.contains(label), "{input}");
                assert!(!drawing.contains("href="));
                let (_, page) = drawing.split_once("<rect ").unwrap();
                let (page, _) = page.split_once("/>").unwrap();
                assert!(page.ends_with("fill=\"none\""), "{input}: {page}");
            }
        }
    }

    #[test]
    fn bad_syntax_and_active_content_stay_source() {
        for source in [
            "unknown\nA --> B",
            "flowchart TD\nA -->",
            "flowchart LR; A[unfinished --> B",
            "sequenceDiagram\nloop Forever\nA->>B: hi",
            "%%{init: {'theme':'dark'}}%%\ngraph LR; A --> B",
            "---\nconfig: {}\n---\ngraph LR; A --> B",
            "graph LR; A --> B; click A callback",
            "graph LR; A --> B; click A \"relative.html\"",
            "graph LR; A --> B; style A fill:red",
            "graph LR; A --> B; classDef danger stroke:red",
            "graph LR; A --> B; linkStyle 0 stroke:red",
            "graph LR; A@{ img: 'logo.svg' } --> B",
            "flowchart LR; A[<script>alert(1)</script>] --> B",
            "flowchart LR; A[URL (file:///tmp/file)] --> B",
            "sequenceDiagram\nlinks Alice: {}\nAlice->>Bob: ping",
            "pie\n\"Zero\": 0",
            "xychart-beta\nbar [1,Infinity]",
            "xychart-beta\nbar [1,missing,3]",
            "pie\nA: 1\nB: missing",
        ] {
            assert!(svg(source, &Ink::sample(false)).is_none(), "{source}");
        }
    }

    #[test]
    fn bound_expanded_relationships_and_utf16_source() {
        let side = |prefix: char| {
            (0..13)
                .map(|n| format!("{prefix}{n}"))
                .collect::<Vec<_>>()
                .join(" & ")
        };
        let cross = format!("flowchart TD\n{} --> {}", side('a'), side('b'));
        assert!(svg(&cross, &Ink::sample(false)).is_none());
        let repeated = format!("sequenceDiagram\n{}", "Alice->>Bob: ping\n".repeat(161));
        assert!(svg(&repeated, &Ink::sample(false)).is_none());
        let mut input = "graph LR; A-->B\n".to_owned();
        while input.len() + 512 < MAX_SOURCE {
            input.push_str(&format!("%%{}\n", "x".repeat(509)));
        }
        input.push_str(&" ".repeat(MAX_SOURCE - input.len()));
        assert!(svg(&input, &Ink::sample(false)).is_some());
        input.pop();
        input.push('🚀');
        assert!(svg(&input, &Ink::sample(false)).is_none());
    }
}
