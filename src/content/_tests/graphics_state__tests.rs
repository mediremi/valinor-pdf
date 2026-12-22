use super::*;

/// Saves past the bound are counted, not stored: the stack stops
/// growing, and each `Q` of an uncounted save keeps the state, so the
/// saves inside the bound still restore in order.
#[test]
fn test_saves_past_the_bound_are_counted_not_stored() {
    let mut stack = GraphicsStateStack::new();
    for _ in 0..MAX_SAVE_DEPTH + 500 {
        stack.save();
    }
    // The depth counts the initial state as well as every save.
    assert_eq!(stack.depth(), MAX_SAVE_DEPTH + 501);
    stack.current_mut().font_size = 30.0;
    for _ in 0..500 {
        stack.restore();
    }
    assert_eq!(stack.depth(), MAX_SAVE_DEPTH + 1);
    assert_eq!(stack.current().font_size, 30.0);
    for _ in 0..MAX_SAVE_DEPTH {
        stack.restore();
    }
    assert_eq!(stack.depth(), 1);
}

/// A form drawn past the bound: its implicit save is counted, its own
/// surplus `Q`s cannot reach the page's saves, and ending it leaves the
/// page's count of saves as it was, so the page's `Q`s still pair.
#[test]
fn test_a_scope_past_the_bound_keeps_the_callers_saves() {
    let mut stack = GraphicsStateStack::new();
    for _ in 0..MAX_SAVE_DEPTH + 10 {
        stack.save();
    }
    let before = stack.depth();
    assert!(stack.at_save_bound());
    stack.save(); // the form's implicit q
    let caller = stack.set_floor(stack.depth());
    for _ in 0..5 {
        stack.restore(); // surplus Qs in the form
    }
    assert_eq!(stack.depth(), before + 1, "the floor holds");
    stack.set_floor(caller);
    stack.restore_to_depth(before);
    assert_eq!(stack.depth(), before, "the page's saves are all still there");
    for _ in 0..MAX_SAVE_DEPTH + 10 {
        stack.restore();
    }
    assert_eq!(stack.depth(), 1);
}

#[test]
fn test_matrix_identity() {
    let m = Matrix::identity();
    assert_eq!(m.a, 1.0);
    assert_eq!(m.b, 0.0);
    assert_eq!(m.c, 0.0);
    assert_eq!(m.d, 1.0);
    assert_eq!(m.e, 0.0);
    assert_eq!(m.f, 0.0);
}

#[test]
fn test_matrix_translation() {
    let m = Matrix::translation(10.0, 20.0);
    assert_eq!(m.e, 10.0);
    assert_eq!(m.f, 20.0);

    let p = m.transform_point(5.0, 10.0);
    assert_eq!(p.x, 15.0);
    assert_eq!(p.y, 30.0);
}

/// `advance_text_matrix` in horizontal mode adds `displacement * (a, b)`
/// to the text matrix translation. This is the single hot-path math
/// used by every Tj/TJ operator extractor + measure-only path.
#[test]
fn test_advance_text_matrix_horizontal() {
    let mut gs = GraphicsState::new();
    gs.text_wmode = 0;
    gs.text_matrix = Matrix {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 100.0,
        f: 200.0,
    };
    let (de, df) = gs.advance_text_matrix(15.0);
    assert_eq!(de, 15.0);
    assert_eq!(df, 0.0);
    assert_eq!(gs.text_matrix.e, 115.0);
    assert_eq!(gs.text_matrix.f, 200.0);
}

/// In vertical mode the displacement multiplies `(c, d)` instead of
/// `(a, b)` per ISO 32000-1 §9.4.4. With an identity Tm `c = 0`, `d = 1`,
/// the cursor moves only in y.
#[test]
fn test_advance_text_matrix_vertical() {
    let mut gs = GraphicsState::new();
    gs.text_wmode = 1;
    gs.text_matrix = Matrix {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 100.0,
        f: 200.0,
    };
    let (de, df) = gs.advance_text_matrix(-12.0);
    assert_eq!(de, 0.0);
    assert_eq!(df, -12.0);
    assert_eq!(gs.text_matrix.e, 100.0);
    assert_eq!(gs.text_matrix.f, 188.0);
}

/// Sanity: a 90° rotation Tm in horizontal mode and the same `Tm` in
/// vertical mode produce different deltas. This is the math that
/// guarantees the rasterizer + extractor lay glyphs out along the
/// correct axis when the CTM is itself rotated (e.g., a label that
/// uses CTM rotation to stand text up vertically — that case must NOT
/// be conflated with WMode 1, which is a font-level signal).
#[test]
fn test_advance_text_matrix_rotated_matrix() {
    let rotated = Matrix {
        a: 0.0,
        b: 1.0,
        c: -1.0,
        d: 0.0,
        e: 0.0,
        f: 0.0,
    };
    let mut h = GraphicsState::new();
    h.text_wmode = 0;
    h.text_matrix = rotated;
    let (he, hf) = h.advance_text_matrix(10.0);
    assert_eq!((he, hf), (0.0, 10.0));

    let mut v = GraphicsState::new();
    v.text_wmode = 1;
    v.text_matrix = rotated;
    let (ve, vf) = v.advance_text_matrix(10.0);
    assert_eq!((ve, vf), (-10.0, 0.0));
}

#[test]
fn test_graphics_state_new() {
    let state = GraphicsState::new();
    assert_eq!(state.font_size, 12.0);
    assert_eq!(state.horizontal_scaling, 100.0);
    assert_eq!(state.char_space, 0.0);
    assert_eq!(state.word_space, 0.0);
    assert_eq!(state.leading, 0.0);
    assert!(state.font_name.is_none());
}

#[test]
fn test_graphics_state_default() {
    let state = GraphicsState::default();
    assert_eq!(state.font_size, 12.0);
}

#[test]
fn test_graphics_state_stack_new() {
    let stack = GraphicsStateStack::new();
    assert_eq!(stack.depth(), 1);
    assert_eq!(stack.current().font_size, 12.0);
}

#[test]
fn test_graphics_state_stack_save_restore() {
    let mut stack = GraphicsStateStack::new();

    // Modify current state
    stack.current_mut().font_size = 14.0;
    assert_eq!(stack.current().font_size, 14.0);

    // Save state
    stack.save();
    assert_eq!(stack.depth(), 2);
    assert_eq!(stack.current().font_size, 14.0);

    // Modify again
    stack.current_mut().font_size = 16.0;
    assert_eq!(stack.current().font_size, 16.0);

    // Restore
    stack.restore();
    assert_eq!(stack.depth(), 1);
    assert_eq!(stack.current().font_size, 14.0);
}

#[test]
fn test_graphics_state_stack_restore_limit() {
    let mut stack = GraphicsStateStack::new();
    assert_eq!(stack.depth(), 1);

    // Try to restore when only one state exists
    stack.restore();
    assert_eq!(stack.depth(), 1); // Should still have one state

    // Save and restore multiple times
    stack.save();
    stack.save();
    stack.save();
    assert_eq!(stack.depth(), 4);

    stack.restore();
    stack.restore();
    stack.restore();
    assert_eq!(stack.depth(), 1);

    // One more restore should have no effect
    stack.restore();
    assert_eq!(stack.depth(), 1);
}

#[test]
fn test_graphics_state_color() {
    let mut state = GraphicsState::new();
    assert_eq!(state.fill_color_rgb, (0.0, 0.0, 0.0));
    assert_eq!(state.stroke_color_rgb, (0.0, 0.0, 0.0));

    state.fill_color_rgb = (1.0, 0.0, 0.0);
    state.stroke_color_rgb = (0.0, 1.0, 0.0);

    assert_eq!(state.fill_color_rgb, (1.0, 0.0, 0.0));
    assert_eq!(state.stroke_color_rgb, (0.0, 1.0, 0.0));
}

#[test]
fn test_graphics_state_clone() {
    let mut state1 = GraphicsState::new();
    state1.font_size = 14.0;

    let state2 = state1.clone();
    assert_eq!(state2.font_size, 14.0);
}

#[test]
fn test_matrix_transform_origin() {
    let m = Matrix::identity();
    let p = m.transform_point(0.0, 0.0);
    assert_eq!(p.x, 0.0);
    assert_eq!(p.y, 0.0);
}

#[test]
fn test_matrix_default() {
    let m = Matrix::default();
    assert_eq!(m.a, 1.0);
    assert_eq!(m.d, 1.0);
}
