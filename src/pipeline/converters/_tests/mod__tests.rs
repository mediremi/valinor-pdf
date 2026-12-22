use super::*;

/// An ellipsis with its full stop is prose, and only a numeral is an entry
/// number: a word of roman letters is not.
#[test]
fn test_an_ellipsis_and_a_roman_looking_word_do_not_end_a_contents_entry() {
    assert!(!ends_with_a_leader("and then...."));
    // A page number directly against the leader run is the entry's number.
    assert!(ends_with_a_leader("Chapter 1.......................................1"));
    assert!(ends_with_a_leader("Chapter 2 . . . . . . . . . . . .14"));
    // ... but a short run beside digits is an ellipsis or a decimal.
    assert!(!ends_with_a_leader("and then...3"));
    assert!(!ends_with_a_leader("version 1.2"));
    assert!(!ends_with_a_leader("Total 12"));
    assert!(!ends_with_a_leader("Wait ... mild"));
    assert!(!ends_with_a_leader("Wait . . . vivid"));
    assert!(ends_with_a_leader("Methods ..... iv"));
    assert!(ends_with_a_leader("Methods ..... XIV"));
    assert!(ends_with_a_leader("Introduction ........ 5"));
}

/// A contents entry ends in a leader run (and its number); a prose
/// ellipsis does not, and neither does a line with no leader at all.
#[test]
fn test_a_leader_run_ends_a_contents_entry_but_a_prose_ellipsis_does_not() {
    assert!(ends_with_a_leader("Introduction ........ 5"));
    assert!(ends_with_a_leader("Introduction ........"));
    assert!(ends_with_a_leader("Methods . . . iv"));
    assert!(!ends_with_a_leader("and so on..."));
    assert!(!ends_with_a_leader("wait for it . . ."));
    assert!(!ends_with_a_leader("The results are in Table 5"));
}

// ========================================================================
// Key-value pair merging tests
// ========================================================================

/// Runs under the placeholder a font that names itself nowhere is
/// reported under are one face when one font drew them and two when two
/// did; a name is one face with itself and with its subset-tagged forms.
#[test]
fn test_runs_under_the_unnamed_font_placeholder_are_told_apart_by_their_font() {
    let unnamed = crate::fonts::font_dict::UNNAMED_FONT;
    let run = |font_key: u32| TextSpan {
        font_name: unnamed.to_string(),
        font_key,
        ..TextSpan::default()
    };
    assert!(same_face_of(&run(1), &run(1)), "one font is one face");
    assert!(!same_face_of(&run(1), &run(2)), "two fonts are two faces");
    let named = TextSpan {
        font_name: "Helvetica".to_string(),
        ..TextSpan::default()
    };
    assert!(!same_face_of(&run(1), &named), "a nameless font is not a named one");
    assert!(!same_face_of(&run(0), &run(1)), "an unkeyed run is not a keyed font's");
    // The same, by font rather than by face.
    assert!(same_font_of(&run(1), &run(1)));
    assert!(!same_font_of(&run(1), &run(2)));
    assert!(
        !same_font_of(
            &named,
            &TextSpan {
                font_name: "ABCDEF+Helvetica".to_string(),
                ..TextSpan::default()
            }
        ),
        "two subsets are two fonts, though one face"
    );
    assert!(same_face(unnamed, unnamed));
    assert!(same_face("ABCDEF+Helvetica", "GHIJKL+Helvetica"));
    assert!(!same_face("Helvetica", "Courier"));
}

// ========================================================================
// has_horizontal_gap CJK suppression tests
// ========================================================================

/// Build a minimal TextSpan for gap tests.
///
/// `x` is the left edge of the span, `w` is its width, `text` is the
/// content.  Font size is set to 10 so that the 0.15em threshold = 1.5.
fn make_span(x: f32, w: f32, text: &str) -> crate::layout::TextSpan {
    crate::layout::TextSpan {
        text: text.to_string(),
        bbox: crate::geometry::Rect::new(x, 0.0, w, 10.0),
        font_size: 10.0,
        ..Default::default()
    }
}

/// A document that declares its hyphens keeps a U+002D at a wrap; its
/// soft hyphen is still the marker that is stripped.
#[test]
fn test_declared_hyphens_keep_a_hard_hyphen_at_a_wrap() {
    let none = std::collections::HashSet::new();
    assert_eq!(
        hyphenated_wrap_len("stored frozen-", "thawed", &none, true),
        Some(WrapClose::KeepHyphen)
    );
    assert!(matches!(
        hyphenated_wrap_len("stored frozen-", "thawed", &none, false),
        Some(WrapClose::StripMarker(1))
    ));
    assert!(matches!(
        hyphenated_wrap_len("hyphen\u{00AD}", "ation", &none, true),
        Some(WrapClose::StripMarker(_))
    ));
}

/// A field's value beside the text it abuts is a word of its own; two
/// runs of the page's text with no gap are one.
#[test]
fn test_a_field_value_abutting_text_is_apart() {
    let label = make_span(0.0, 30.0, "Agree");
    let mut mark = make_span(30.0, 10.0, "[x]");
    assert!(!has_horizontal_gap(&label, &mark));
    mark.sequence = crate::document::WIDGET_SPAN_SEQUENCE_BASE + 3;
    assert!(has_horizontal_gap(&label, &mark));
    assert!(has_horizontal_gap(&mark, &label));
    // Two fields side by side keep the plain gap test.
    let mut other = make_span(40.0, 10.0, "[ ]");
    other.sequence = crate::document::WIDGET_SPAN_SEQUENCE_BASE + 4;
    assert!(!has_horizontal_gap(&mark, &other));
}

/// Korean separates words with spaces, so a word-sized gap between two
/// Hangul runs is a space; between two Chinese runs it is not.
#[test]
fn test_a_gap_between_korean_words_is_a_space() {
    let prev = make_span(0.0, 30.0, "한국어");
    let curr = make_span(33.0, 20.0, "문장");
    assert!(has_horizontal_gap(&prev, &curr));
    let prev = make_span(0.0, 20.0, "中文");
    let curr = make_span(23.0, 20.0, "文本");
    assert!(!has_horizontal_gap(&prev, &curr));
}

/// Which line-final hyphens a wrap continues without a space: one
/// attached to what precedes it, and not a rule or a dash set apart.
#[test]
fn test_a_hyphen_continues_a_wrap_only_when_attached() {
    for joins in [
        "three sub-",
        "COVID-",
        "2020-",
        "(3, 12)-",
        "[1]-",
        "[-0.32,-",
        "*S*-",
    ] {
        assert!(ends_with_word_hyphen(joins), "{joins:?}");
    }
    for apart in ["-------", "-", "1.85 -", "CUP G43C22004580005 -"] {
        assert!(!ends_with_word_hyphen(apart), "{apart:?}");
    }
    // Already followed by a space: nothing is added.
    assert!(ends_with_word_hyphen("Hughes6 - "));
}

/// A wrap between two letters of a script without word spaces, or
/// between one and its full-width punctuation, joins with nothing; any
/// other wrap joins with a space.
#[test]
fn test_a_line_join_takes_a_space_only_where_the_script_spaces_words() {
    for (a, b) in [
        ('外', 'に'),
        ('张', '绿'),
        ('。', '绿'),
        ('ก', 'ข'),
        ('ン', '、'),
    ] {
        assert!(!line_join_needs_space(a, b), "{a}{b}");
    }
    for (a, b) in [
        ('d', 'w'),
        ('а', 'б'),
        ('त', 'छ'),
        ('ה', 'ו'),
        ('F', '文'),
        ('文', 'P'),
        ('.', 'T'),
    ] {
        assert!(line_join_needs_space(a, b), "{a}{b}");
    }
}

/// A Thai or Devanagari word a producer splits into two runs (a font
/// switch for a vowel sign or tone mark) keeps no space at the seam, as
/// in `extract_text`: these scripts carry word breaks as explicit space
/// glyphs, so a gap between two runs of the same one is inside a word. A
/// run of another script beside it still gets its space.
#[test]
fn test_a_gap_inside_a_complex_script_word_is_not_a_space() {
    let prev = make_span(0.0, 30.0, "\u{0E20}\u{0E32}\u{0E29}\u{0E32}");
    let curr = make_span(33.0, 20.0, "\u{0E44}\u{0E17}\u{0E22}");
    assert!(!has_horizontal_gap(&prev, &curr), "Thai");
    let prev = make_span(0.0, 30.0, "\u{0939}\u{093F}\u{0928}\u{094D}");
    let curr = make_span(33.0, 20.0, "\u{0926}\u{0940}");
    assert!(!has_horizontal_gap(&prev, &curr), "Devanagari");
    let prev = make_span(0.0, 30.0, "\u{0E44}\u{0E17}\u{0E22}");
    let curr = make_span(33.0, 20.0, "Thai");
    assert!(has_horizontal_gap(&prev, &curr), "Thai beside Latin");
}

// ========================================================================
// sentence-fragment rejection for heading promotion
// ========================================================================

// ========================================================================
// has_horizontal_gap right-to-left scoping
// ========================================================================

/// Build a span at an explicit x/width/size, for the RTL geometry below.
fn rtl_span(x: f32, w: f32, fs: f32, text: &str) -> crate::layout::TextSpan {
    crate::layout::TextSpan {
        text: text.to_string(),
        bbox: crate::geometry::Rect::new(x, 0.0, w, fs),
        font_size: fs,
        ..Default::default()
    }
}

#[test]
fn arabic_glyphs_stepping_leftward_are_not_separated() {
    // The shape that exposed this: two glyphs of one Arabic word, the
    // second starting well left of the first and carrying a zero
    // advance. A right-to-left continuation steps leftward by definition,
    // so the backward-step discontinuity rule must not claim it.
    let prev = rtl_span(500.0, 0.0, 22.0, "\u{629}");
    let curr = rtl_span(390.0, 0.0, 22.0, "\u{632}");
    assert!(
        !has_horizontal_gap(&prev, &curr),
        "an RTL continuation is not a reading discontinuity"
    );
}

#[test]
fn hebrew_glyphs_stepping_leftward_are_not_separated() {
    let prev = rtl_span(300.0, 0.0, 12.0, "\u{5e9}");
    let curr = rtl_span(288.0, 0.0, 12.0, "\u{5dc}");
    assert!(!has_horizontal_gap(&prev, &curr), "Hebrew advances right-to-left too");
}

#[test]
fn test_latin_backward_step_is_still_a_discontinuity() {
    // The rule the RTL guard narrows must still fire for left-to-right
    // text, where a run beginning left of the previous run's start is a
    // new line or column — this is what stops `It is the` becoming
    // `theisIt`.
    let prev = rtl_span(300.0, 20.0, 12.0, "the");
    let curr = rtl_span(100.0, 12.0, 12.0, "It");
    assert!(
        has_horizontal_gap(&prev, &curr),
        "a Latin run starting 200pt back is a discontinuity"
    );
}

#[test]
fn adjacent_latin_kerning_is_still_not_a_gap() {
    let prev = rtl_span(100.0, 18.0, 12.0, "Effi");
    let curr = rtl_span(118.1, 26.0, 12.0, "ciency");
    assert!(!has_horizontal_gap(&prev, &curr), "a sub-em gap is inter-glyph kerning");
}

/// The four span pairs of a Persian form's issue date, at the geometry the
/// file actually draws. The digits are laid down left-to-right —
/// `1403` `/` `09` `/` `19` at ascending x — and the bidi pass reverses
/// them into reading order, so each consecutive pair in the flow steps
/// leftward. Nothing here carries an Arabic character, so a guard keyed on
/// right-to-left characters cannot see that this is a right-to-left run.
///
/// The last pair is the tell: `/`→`1403` ends at 160.32 against a previous
/// start of 160.22, missing the backward-step test by a tenth of a point
/// where the other three met it. That is why the damage was asymmetric —
/// `19 / 09 /1403`, a space before every separator but not after the last.
#[test]
fn test_date_in_a_right_to_left_run_is_not_split_at_its_separators() {
    let date = [
        (176.54, 11.28, "19"),
        (174.02, 2.48, "/"),
        (162.74, 11.28, "09"),
        (160.22, 2.48, "/"),
        (137.90, 22.42, "1403"),
    ];
    for pair in date.windows(2) {
        let (px, pw, pt) = pair[0];
        let (cx, cw, ct) = pair[1];
        let prev = rtl_span(px, pw, 12.0, pt);
        let curr = rtl_span(cx, cw, 12.0, ct);
        assert!(
            !has_horizontal_gap(&prev, &curr),
            "a date must not gain a break between {pt:?} and {ct:?}"
        );
    }
}

/// A percentage from the same page. `%` is a bidi terminator and the digits
/// are European numbers; neither establishes a direction, so neither can
/// justify reading a leftward step as a discontinuity.
#[test]
fn test_percentage_in_a_right_to_left_run_keeps_its_sign() {
    let prev = rtl_span(202.49, 5.63, 12.0, "5");
    let curr = rtl_span(197.21, 5.24, 12.0, "%");
    assert!(
        !has_horizontal_gap(&prev, &curr),
        "a percent sign must not be separated from its number"
    );
}

/// Two figures of a chart a column apart on one baseline, drawn right
/// to left: neither carries a letter, and the step back is far more
/// than a word space. They are two words.
#[test]
fn test_figures_a_column_apart_drawn_backward_on_one_baseline_are_apart() {
    let prev = rtl_span(473.82, 15.07, 8.0, "-2.9");
    let curr = rtl_span(351.91, 31.16, 8.0, "$95,450");
    assert!(has_horizontal_gap(&prev, &curr));
}

/// A right-to-left word and the number after it in reading order, drawn
/// leftward, read as before: no gap, whether the number stands closer
/// than a word space or a column away — a right-to-left run keeps the
/// plain gap test.
#[test]
fn test_a_right_to_left_word_and_a_number_stepping_back_read_as_before() {
    let prev = rtl_span(180.0, 30.0, 12.0, "\u{0635}\u{0641}\u{062d}\u{0629}");
    assert!(!has_horizontal_gap(&prev, &rtl_span(168.5, 11.0, 12.0, "12")));
    assert!(!has_horizontal_gap(&prev, &rtl_span(60.0, 11.0, 12.0, "12")));
}

/// The counter-case that keeps the narrowing honest. Identical leftward
/// geometry, but with strong left-to-right letters on both sides this is a
/// genuine reading discontinuity and must still separate — it is what stops
/// a re-ordered OCR layer emitting `It is the` as `theisIt`.
#[test]
fn test_latin_backward_step_with_letters_still_separates() {
    let prev = rtl_span(176.54, 11.28, 12.0, "is");
    let curr = rtl_span(160.22, 11.28, 12.0, "the");
    assert!(
        has_horizontal_gap(&prev, &curr),
        "a backward step between Latin words is still a discontinuity"
    );
}

#[test]
fn test_has_horizontal_gap_cjk_cjk_suppressed() {
    // CJK char followed by CJK char with a gap > 0.15em → no space.
    let prev = make_span(0.0, 10.0, "数"); // ends with CJK
    let curr = make_span(12.0, 10.0, "学"); // starts with CJK; gap = 2.0 > 1.5
    assert!(!has_horizontal_gap(&prev, &curr), "CJK→CJK should suppress space insertion");
}

/// Ideographs more than a cell apart are two pieces, and so are two
/// runs most of a line apart in height however close across: a table
/// cell centred beside the first line of its neighbour.
#[test]
fn test_ideograph_runs_apart_are_separated() {
    let prev = make_span(0.0, 20.0, "数学");
    assert!(has_horizontal_gap(&prev, &make_span(29.0, 20.0, "文本")), "0.9 em apart");
    let mut lower = make_span(25.7, 20.0, "文本");
    lower.bbox.y = -9.0;
    assert!(has_horizontal_gap(&prev, &lower), "0.57 em apart, baselines 0.9 em apart");
    assert!(!has_horizontal_gap(&prev, &make_span(25.7, 20.0, "文本")), "same baseline");
}

#[test]
fn test_has_horizontal_gap_cjk_fullwidth_suppressed() {
    // CJK char followed by fullwidth operator → no space.
    let prev = make_span(0.0, 10.0, "Q"); // ends with ASCII (not CJK alone)
                                          // override: use a CJK ending character
    let prev_cjk = make_span(0.0, 10.0, "量");
    let curr = make_span(12.0, 10.0, "＜"); // starts with fullwidth '<'; gap = 2.0
    assert!(
        !has_horizontal_gap(&prev_cjk, &curr),
        "CJK→fullwidth-op should suppress space insertion"
    );
    let _ = prev; // silence unused warning
}

#[test]
fn test_has_horizontal_gap_fullwidth_cjk_suppressed() {
    // Fullwidth operator followed by CJK char → no space.
    let prev = make_span(0.0, 10.0, "≤"); // ends with math op
    let curr = make_span(12.0, 10.0, "Q"); // pure ASCII start — not suppressed
                                           // For suppression we need curr to start with CJK
    let curr_cjk = make_span(12.0, 10.0, "量");
    assert!(
        !has_horizontal_gap(&prev, &curr_cjk),
        "fullwidth-op→CJK should suppress space insertion"
    );
    let _ = curr; // silence unused warning
}

#[test]
fn test_has_horizontal_gap_latin_latin_unchanged() {
    // Latin→Latin: gap-based logic unchanged — gap > threshold → true.
    let prev = make_span(0.0, 10.0, "hello");
    let curr = make_span(12.0, 10.0, "world"); // gap = 2.0 > 1.5
    assert!(
        has_horizontal_gap(&prev, &curr),
        "Latin→Latin with gap > threshold should still insert space"
    );
}

#[test]
fn test_has_horizontal_gap_latin_latin_no_gap() {
    // Latin→Latin: gap ≤ threshold → false (no change from CJK fix).
    let prev = make_span(0.0, 10.0, "hello");
    let curr = make_span(11.0, 10.0, "world"); // gap = 1.0 < 1.5
    assert!(
        !has_horizontal_gap(&prev, &curr),
        "Latin→Latin below threshold should not insert space"
    );
}

#[test]
fn test_has_horizontal_gap_two_pure_math_ops_unchanged() {
    // Two pure math operators (neither is CJK): gap-based logic unchanged.
    let prev = make_span(0.0, 10.0, "≤");
    let curr = make_span(12.0, 10.0, "≥"); // gap = 2.0 > 1.5; neither is CJK
    assert!(
        has_horizontal_gap(&prev, &curr),
        "math-op→math-op (no CJK) should still apply gap-based logic"
    );
}

// ========================================================================
// span_in_table cell-aware regression tests
//
// These guarantee that:
//   * a span inside the outer table bbox is still "in table" when no cell
//     bbox exists (e.g. MCID-based tagged-PDF tables, or unit-test
//     fixtures) — preserves the legacy contract
//   * a span inside the outer bbox but outside every cell bbox is NOT
//     "in table" — sparse score columns whose cells never got detected
//     fall through to paragraph flow instead of being silently dropped
// ========================================================================

// ========================================================================
// reference-marker boundary
// ========================================================================

// ========================================================================
// the body size headings are measured against
// ========================================================================

/// Plain text measures a seam between two runs of different sizes in the
/// smaller run's em, the converters and the word list in the larger's; a
/// sign after a smaller run is measured in its own size on both.
#[test]
fn test_each_surface_measures_a_mixed_size_seam_in_its_own_em() {
    let seam = |p, c, h| word_space_bar(p, c, Some(h), SeamEm::Seam);
    let larger = |p, c, h| word_space_bar(p, c, Some(h), SeamEm::Larger);
    assert!((seam(8.0, 10.0, 'n') - 1.2).abs() < 1e-4);
    assert!((larger(8.0, 10.0, 'n') - 1.5).abs() < 1e-4);
    assert!((seam(10.0, 7.0, '2') - 1.05).abs() < 1e-4);
    assert!((larger(10.0, 7.0, '2') - 1.5).abs() < 1e-4);
    // `R^(NxN),`: the comma after a smaller run takes its own size.
    assert!((seam(7.0, 10.0, ',') - 1.5).abs() < 1e-4);
    // A missing size falls back to the larger on both.
    assert!((seam(0.0, 10.0, 'a') - 1.5).abs() < 1e-4);
}
