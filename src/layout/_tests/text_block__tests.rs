#[test]
fn test_font_caps_come_from_the_descriptor_flags() {
    assert_eq!(FontCaps::from_flags(32), FontCaps::None);
    assert_eq!(FontCaps::from_flags(32 | (1 << 17)), FontCaps::SmallCap);
    assert_eq!(FontCaps::from_flags(1 << 16), FontCaps::AllCap);
    assert_eq!(FontCaps::from_flags((1 << 16) | (1 << 17)), FontCaps::SmallCap);
}

/// The run's box reaches past its last glyph by the advance of the spaces
/// it ends on when word spacing has stretched the last one.
#[test]
fn test_trailing_space_advance_is_the_width_of_the_stretched_spaces_a_run_ends_on() {
    let run = TextSpan {
        text: "ab  ".to_string(),
        char_widths: vec![5.0, 5.0, 2.5, 9.0],
        font_size: 10.0,
        ..Default::default()
    };
    assert_eq!(run.trailing_space_advance(), 11.5);
    // Plain spaces, a font's own width: drawn as meant.
    let plain = TextSpan {
        char_widths: vec![5.0, 5.0, 2.5, 2.5],
        ..run.clone()
    };
    assert_eq!(plain.trailing_space_advance(), 0.0);
    let no_space = TextSpan {
        text: "ab".to_string(),
        char_widths: vec![5.0, 9.0],
        font_size: 10.0,
        ..Default::default()
    };
    assert_eq!(no_space.trailing_space_advance(), 0.0);
    // Advances not known glyph by glyph: nothing to measure.
    let unknown = TextSpan {
        text: "ab ".to_string(),
        font_size: 10.0,
        ..Default::default()
    };
    assert_eq!(unknown.trailing_space_advance(), 0.0);
    // Turned text, vertical writing and right-to-left text do not end on
    // the right of their box with their last space.
    let turned = TextSpan {
        rotation_degrees: 90.0,
        ..run.clone()
    };
    assert_eq!(turned.trailing_space_advance(), 0.0);
    let vertical = TextSpan {
        wmode: 1,
        ..run.clone()
    };
    assert_eq!(vertical.trailing_space_advance(), 0.0);
    let rtl = TextSpan {
        text: "\u{5d0}\u{5d1} ".to_string(),
        char_widths: vec![5.0, 5.0, 9.0],
        font_size: 10.0,
        ..Default::default()
    };
    assert_eq!(rtl.trailing_space_advance(), 0.0);
}

use super::*;

#[test]
fn test_text_span_is_monospace_default() {
    let span = TextSpan::default();
    assert!(!span.is_monospace, "Default spans should not be monospace");
}

#[test]
fn test_to_chars_carry_their_spans_sequence() {
    for (text, offsets) in [("AB", vec![]), ("AB", vec![10.0, 20.0])] {
        let span = TextSpan {
            text: text.to_string(),
            bbox: Rect::new(10.0, 20.0, 30.0, 12.0),
            char_x_offsets: offsets,
            sequence: 7,
            ..TextSpan::default()
        };
        let chars = span.to_chars();
        assert_eq!(chars.len(), 2);
        assert!(chars.iter().all(|c| c.sequence == 7));
    }
}

#[test]
fn test_to_chars_uses_char_widths_when_available() {
    let span = TextSpan {
        text: "AB".to_string(),
        bbox: Rect::new(10.0, 20.0, 30.0, 12.0),
        char_widths: vec![10.0, 20.0],
        char_x_offsets: Vec::new(),
        ..TextSpan::default()
    };
    let chars = span.to_chars();
    assert_eq!(chars.len(), 2);
    // First char: x=10, width=10
    assert!((chars[0].bbox.x - 10.0).abs() < 0.001);
    assert!((chars[0].bbox.width - 10.0).abs() < 0.001);
    assert!((chars[0].advance_width - 10.0).abs() < 0.001);
    // Second char: x=20, width=20
    assert!((chars[1].bbox.x - 20.0).abs() < 0.001);
    assert!((chars[1].bbox.width - 20.0).abs() < 0.001);
    assert!((chars[1].advance_width - 20.0).abs() < 0.001);
}

#[test]
fn test_to_chars_falls_back_to_uniform_when_no_widths() {
    let span = TextSpan {
        text: "AB".to_string(),
        bbox: Rect::new(10.0, 20.0, 30.0, 12.0),
        // char_widths left empty (default)
        ..TextSpan::default()
    };
    let chars = span.to_chars();
    assert_eq!(chars.len(), 2);
    // Uniform division: 30.0 / 2 = 15.0 each
    assert!((chars[0].bbox.width - 15.0).abs() < 0.001);
    assert!((chars[1].bbox.width - 15.0).abs() < 0.001);
    assert!((chars[0].bbox.x - 10.0).abs() < 0.001);
    assert!((chars[1].bbox.x - 25.0).abs() < 0.001);
}

#[test]
fn test_to_chars_handles_mismatched_widths_gracefully() {
    let span = TextSpan {
        text: "ABC".to_string(),
        bbox: Rect::new(0.0, 0.0, 30.0, 12.0),
        char_widths: vec![5.0, 10.0], // only 2 widths for 3 chars
        ..TextSpan::default()
    };
    let chars = span.to_chars();
    assert_eq!(chars.len(), 3);
    // Should fall back to uniform: 30.0 / 3 = 10.0 each
    assert!((chars[0].bbox.width - 10.0).abs() < 0.001);
    assert!((chars[1].bbox.width - 10.0).abs() < 0.001);
    assert!((chars[2].bbox.width - 10.0).abs() < 0.001);
}

#[test]
fn test_to_chars_offset_count_mismatch_falls_back() {
    // Offsets that do not cover every glyph must be ignored (legacy path).
    let span = TextSpan {
        text: "ABC".to_string(),
        bbox: Rect::new(0.0, 0.0, 30.0, 12.0),
        char_widths: vec![10.0, 10.0, 10.0],
        char_x_offsets: vec![0.0, 15.0], // 2 offsets for 3 chars
        ..TextSpan::default()
    };
    let chars = span.to_chars();
    assert_eq!(chars.len(), 3);
    // Falls through to char_widths prefix-sum: 0, 10, 20.
    assert!((chars[0].bbox.x - 0.0).abs() < 0.001);
    assert!((chars[1].bbox.x - 10.0).abs() < 0.001);
    assert!((chars[2].bbox.x - 20.0).abs() < 0.001);
}

/// A glyph's width comes from the distance to the next measured origin,
/// not from `char_widths` — because the two can drift apart and the
/// offsets are the measurement.
///
/// On a table-of-contents line containing an em dash the widths ran two
/// entries out of step with the text, so `C` was paired with a 2.67 pt
/// advance where its own is 5.83 while its offset was exactly right. The
/// phantom gaps that opens are what the word-gap clusterer splits on:
/// `Coast Guard, Department` came out as `C|o|ast G|u|ard, D|e|partm|ent`.
#[test]
fn test_char_takes_its_width_from_the_next_offset() {
    // Offsets are correct and evenly 6 pt apart; the widths are nonsense.
    let span = TextSpan {
        text: "Cat".to_string(),
        bbox: Rect::new(100.0, 200.0, 18.0, 8.0),
        char_widths: vec![2.0, 2.0, 2.0],
        char_x_offsets: vec![100.0, 106.0, 112.0],
        font_size: 8.0,
        ..TextSpan::default()
    };

    let chars = span.to_chars();

    assert_eq!(chars.len(), 3);
    assert!(
        (chars[0].bbox.width - 6.0).abs() < 0.001,
        "expected the measured 6.0 pt advance, got {}",
        chars[0].bbox.width
    );
    assert!((chars[1].bbox.width - 6.0).abs() < 0.001);
    // The final glyph has no next offset, so it keeps its nominal width.
    assert!((chars[2].bbox.width - 2.0).abs() < 0.001);
}

/// A zero-length step is not an advance either. A combining mark shares
/// its base glyph's origin — the case the previous comment called the
/// "Indic-guarded model" — so those keep the nominal width rather than
/// collapsing to zero.
#[test]
fn test_zero_offset_step_keeps_the_nominal_width() {
    let span = TextSpan {
        text: "ka".to_string(),
        bbox: Rect::new(100.0, 200.0, 6.0, 8.0),
        char_widths: vec![6.0, 0.0],
        char_x_offsets: vec![100.0, 100.0],
        font_size: 8.0,
        ..TextSpan::default()
    };

    let chars = span.to_chars();

    assert_eq!(chars.len(), 2);
    assert!(
        (chars[0].bbox.width - 6.0).abs() < 0.001,
        "a combining mark at the base glyph's origin must not zero its \
             width, got {}",
        chars[0].bbox.width
    );
}

/// A backward step is not an advance. Visually-stored RTL and mirrored
/// runs place successive glyphs at decreasing x, and subtracting there
/// would give a negative width — those keep the nominal value.
#[test]
fn test_backward_offset_step_keeps_the_nominal_width() {
    let span = TextSpan {
        text: "ab".to_string(),
        bbox: Rect::new(100.0, 200.0, 12.0, 8.0),
        char_widths: vec![5.0, 5.0],
        char_x_offsets: vec![106.0, 100.0],
        font_size: 8.0,
        ..TextSpan::default()
    };

    let chars = span.to_chars();

    assert_eq!(chars.len(), 2);
    assert!(
        (chars[0].bbox.width - 5.0).abs() < 0.001,
        "a decreasing offset pair must fall back to char_widths, got {}",
        chars[0].bbox.width
    );
}
