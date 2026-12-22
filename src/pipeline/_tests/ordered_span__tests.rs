use super::*;
use crate::geometry::Rect;
use crate::layout::{Color, FontWeight};

fn make_span(text: &str, x: f32, y: f32, w: f32, h: f32) -> TextSpan {
    TextSpan {
        provenance: None,
        snap_shift: 0.0,
        drawn_parts: Vec::new(),
        text_rise: 0.0,
        artifact_type: None,
        text: text.to_string(),
        bbox: Rect::new(x, y, w, h),
        font_name: "Helvetica".to_string(),
        font_size: 12.0,
        font_weight: FontWeight::Normal,
        is_italic: false,
        is_monospace: false,
        color: Color::new(0.0, 0.0, 0.0),
        mcid: None,
        mcid_scope: None,
        sequence: 0,
        bdc_seq: 0,
        split_boundary_before: false,
        offset_semantic: false,
        char_spacing: 0.0,
        word_spacing: 0.0,
        horizontal_scaling: 100.0,
        primary_detected: false,
        char_widths: vec![],
        char_x_offsets: Vec::new(),
        heading_level: None,
        rotation_degrees: 0.0,
        bidi_settled: false,
        wmode: 0,
        rtl_draw_logical: false,
        visual_order: false,
        mirrored: false,
        page_rotation_applied: 0,
        render_mode: 0,
        replacement_text: false,
        caps: Default::default(),
        clipped: false,
        font_key: 0,
    }
}

// ReadingOrderSource tests

#[test]
fn test_reading_order_source_default() {
    let source = ReadingOrderSource::default();
    assert_eq!(source, ReadingOrderSource::Simple);
}

#[test]
fn test_reading_order_source_debug() {
    let debug = format!("{:?}", ReadingOrderSource::XYCut);
    assert!(debug.contains("XYCut"));
}

#[test]
fn test_reading_order_source_clone_copy_eq() {
    let source = ReadingOrderSource::Geometric;
    let copied = source;
    let cloned = source;
    assert_eq!(source, copied);
    assert_eq!(source, cloned);
    assert_ne!(source, ReadingOrderSource::Fallback);
}

// ReadingOrderInfo tests

// OrderedTextSpan tests

#[test]
fn test_ordered_text_span_with_group() {
    let span = make_span("Test", 10.0, 20.0, 50.0, 12.0);
    let ordered = OrderedTextSpan::new(span, 0).with_group(3);
    assert_eq!(ordered.group_id, Some(3));
}

// OrderedSpans tests
