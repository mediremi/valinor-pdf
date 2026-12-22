use super::*;
use crate::geometry::Rect;
use crate::layout::TextSpan;

fn span(text: &str, x: f32, y: f32) -> TextSpan {
    TextSpan {
        text: text.to_string(),
        bbox: Rect::new(x, y, 20.0, 10.0),
        font_size: 10.0,
        ..TextSpan::default()
    }
}

fn texts(ordered: &[OrderedTextSpan]) -> Vec<String> {
    ordered.iter().map(|o| o.span.text.clone()).collect()
}

#[test]
fn spans_outside_all_beads_are_appended_not_dropped() {
    let spans = vec![
        span("in-bead", 10.0, 500.0),
        span("orphan", 400.0, 100.0), // outside every bead
    ];
    let ctx = ReadingOrderContext::new()
        .with_bead_rects(vec![Rect::from_points(0.0, 480.0, 100.0, 520.0)]);

    let ordered = ArticleThreadStrategy::new().apply(spans, &ctx).unwrap();
    let t = texts(&ordered);
    assert_eq!(t.len(), 2, "no span may be dropped");
    assert_eq!(t[0], "in-bead", "bead content comes first");
    assert!(t.contains(&"orphan".to_string()), "orphan must be appended");
}

#[test]
fn no_bead_rects_falls_back_to_geometric() {
    // Empty/absent bead rects → identical to the geometric fallback.
    let spans = vec![span("a", 10.0, 500.0), span("b", 10.0, 400.0)];
    let ctx = ReadingOrderContext::new();
    let ordered = ArticleThreadStrategy::new().apply(spans, &ctx).unwrap();
    assert_eq!(ordered.len(), 2);
}
