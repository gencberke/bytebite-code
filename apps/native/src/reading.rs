//! Shared keyboard navigation for scrollable text regions.
use gpui::{Pixels, Point, point, px};

pub fn scroll_target(
    key: &str,
    mut offset: Point<Pixels>,
    max: Point<Pixels>,
    height: Pixels,
) -> Point<Pixels> {
    let step = px(32.);
    let page = (height - step).max(px(1.));
    match key {
        "up" => offset.y += step,
        "down" => offset.y -= step,
        "left" => offset.x += step,
        "right" => offset.x -= step,
        "pageup" => offset.y += page,
        "pagedown" => offset.y -= page,
        "home" => return point(px(0.), px(0.)),
        "end" => offset.y = -max.y,
        _ => return offset,
    }
    point(
        offset.x.clamp(-max.x, px(0.)),
        offset.y.clamp(-max.y, px(0.)),
    )
}

#[cfg(test)]
mod tests {
    use super::{point, px, scroll_target};

    #[test]
    fn reading_keeps_page_overlap_and_stops_at_the_last_line() {
        let start = point(px(0.), px(0.));
        let max = point(px(40.), px(300.));
        let navigate = |key, offset| scroll_target(key, offset, max, px(256.));
        let page = navigate("pagedown", start);
        assert!(page.y < px(0.) && page.y > px(-256.));
        assert_eq!(navigate("pageup", page), start);
        let end = navigate("pagedown", page);
        assert_eq!(end.y, -max.y);
        assert_eq!(navigate("end", start), end);
        assert_eq!(navigate("down", end), end);
        assert_eq!(navigate("tab", page), page);
        let right = navigate("right", end);
        assert!(right.x < px(0.));
        assert_eq!(navigate("left", right), end);
        assert_eq!(navigate("home", right), start);
    }
}
