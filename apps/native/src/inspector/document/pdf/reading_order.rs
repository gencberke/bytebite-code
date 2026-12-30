//! Recover simple reading order in the worker. Keep complex scripts and
//! oblique baselines in author order instead of imposing a left-to-right sort.
use super::super::selection::{Direction, Glyph};
use hayro::kurbo::Affine;
use std::collections::HashSet;

pub(super) struct Positioned {
    pub glyph: Glyph,
    baseline: f32,
    em: f32,
    sortable: bool,
}

impl Positioned {
    pub fn new(text: String, bounds: [f32; 4], transform: Affine, vertical: bool) -> Self {
        let [a, b, c, d, x, y] = transform.as_coeffs();
        let (dx, dy) = if vertical { (-c, -d) } else { (a, b) };
        let direction = if dx.abs() > dy.abs() {
            if dx > 0. {
                Direction::Right
            } else {
                Direction::Left
            }
        } else if dy > 0. {
            Direction::Down
        } else {
            Direction::Up
        };
        let baseline = direction.project(x as f32, y as f32).1;
        let em = (c.hypot(d) * 1000.) as f32;
        let sortable = !vertical
            && baseline.is_finite()
            && em.is_finite()
            && dx.abs().min(dy.abs()) <= 0.01 * dx.abs().max(dy.abs())
            && !text.contains(['\u{200f}', '\u{202b}', '\u{202e}'])
            && !text
                .chars()
                .any(|c| matches!(c, '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{feff}'));
        Self {
            glyph: Glyph {
                text,
                bounds,
                direction,
                line_start: false,
            },
            baseline,
            em,
            sortable,
        }
    }
}

pub(super) fn arrange(mut items: Vec<Positioned>) -> Vec<Glyph> {
    // An exact second painting can be separated from the first by other runs.
    // Charge all input to the page budget before dropping duplicate ink.
    let mut seen = HashSet::new();
    items.retain(|item| {
        let g = &item.glyph;
        seen.insert((g.bounds.map(f32::to_bits), g.direction, g.text.clone()))
    });
    for group in items.chunk_by_mut(|a, b| a.glyph.direction == b.glyph.direction) {
        if group.len() > 1 && group.iter().all(|item| item.sortable) {
            columns(group, 2);
        }
    }
    items.into_iter().map(|item| item.glyph).collect()
}

/// Split only on a continuous gutter with multiple baselines on both sides.
/// Limit the passes even on a page full of widely separated tiny labels.
fn columns(items: &mut [Positioned], depth: usize) {
    if depth > 0 && items.len() >= 4 {
        items.sort_by(|a, b| a.glyph.logical_bounds()[0].total_cmp(&b.glyph.logical_bounds()[0]));
        let mut right = items[0].glyph.logical_bounds()[2];
        let mut widest = 0.;
        let mut split = 0;
        for (i, item) in items.iter().enumerate().skip(1) {
            let [left, _, end, _] = item.glyph.logical_bounds();
            let gap = left - right;
            if gap > widest && gap > 1.5 * item.em.max(items[i - 1].em) {
                widest = gap;
                split = i;
            }
            right = right.max(end);
        }
        let multi_line = |side: &[Positioned]| {
            side.iter()
                .any(|g| (g.baseline - side[0].baseline).abs() > g.em * 0.6)
        };
        if split > 0 && multi_line(&items[..split]) && multi_line(&items[split..]) {
            let (left, right) = items.split_at_mut(split);
            columns(left, depth - 1);
            columns(right, depth - 1);
            right[0].glyph.line_start = true;
            return;
        }
    }
    items.sort_by(|a, b| a.baseline.total_cmp(&b.baseline));
    let mut from = 0;
    while from < items.len() {
        let first = &items[from];
        let mut end = from + 1;
        while end < items.len()
            && items[end].baseline - first.baseline <= 0.3 * first.em.min(items[end].em)
        {
            end += 1;
        }
        items[from..end]
            .sort_by(|a, b| a.glyph.logical_bounds()[0].total_cmp(&b.glyph.logical_bounds()[0]));
        items[from].glyph.line_start = from > 0;
        from = end;
    }
}
