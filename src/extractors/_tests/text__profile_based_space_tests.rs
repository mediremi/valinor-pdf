use super::*;

// ========================================================================
// Digit runs a gap apart are never joined with an invented decimal point
// ========================================================================

#[test]
fn test_cross_font_word_glue_single_letter_prefix() {
    // A single-letter span in one font, tight-kerned against a
    // multi-letter span in another font, is the drop-cap pattern.
    // These must merge into one word with the longer run's font
    // metadata — emitting per-letter emphasis runs corrupts proper
    // nouns.
    let mut extractor = TextExtractor::new();
    extractor.merging_config = SpanMergingConfig::default();

    extractor.spans = vec![
        TextSpan {
            text: "S".to_string(),
            bbox: Rect::new(72.0, 700.0, 10.0, 12.0),
            font_name: "Helvetica-Bold".to_string(),
            font_weight: FontWeight::Bold,
            font_size: 12.0,
            ..TextSpan::default()
        },
        TextSpan {
            text: "ales".to_string(),
            bbox: Rect::new(82.0, 700.0, 30.0, 12.0),
            font_name: "Helvetica".to_string(),
            font_weight: FontWeight::Normal,
            font_size: 12.0,
            ..TextSpan::default()
        },
    ];

    extractor.merge_adjacent_spans();

    assert_eq!(
        extractor.spans.len(),
        1,
        "cross_font_word_glue should merge 'S' + 'ales' into 'Sales'"
    );
    assert_eq!(extractor.spans[0].text, "Sales");
    // Dominant-font swap: the longer run (regular weight) should win.
    assert_eq!(extractor.spans[0].font_weight, FontWeight::Normal);
}

/// A drop cap three lines tall, its baseline on its third line and lines
/// of text beside it, is not glued to the word on that baseline: its word
/// opens the first line. A raised initial as large, nothing beside it,
/// and the same letter at the text's size still glue.
#[test]
fn test_a_drop_cap_spanning_lines_is_not_glued_to_its_baselines_word() {
    let run = |cap_size: f32| {
        let mut extractor = TextExtractor::new();
        extractor.merging_config = SpanMergingConfig::default();
        extractor.spans = vec![
            TextSpan {
                text: "A".to_string(),
                bbox: Rect::new(72.0, 676.0, 0.7 * cap_size, cap_size),
                font_name: "Times-Bold".to_string(),
                font_weight: FontWeight::Bold,
                font_size: cap_size,
                ..TextSpan::default()
            },
            TextSpan {
                text: "lamp".to_string(),
                bbox: Rect::new(72.0 + 0.7 * cap_size, 676.0, 22.0, 10.0),
                font_name: "Times-Roman".to_string(),
                font_weight: FontWeight::Normal,
                font_size: 10.0,
                ..TextSpan::default()
            },
        ];
        extractor.merge_adjacent_spans();
        extractor
            .spans
            .iter()
            .map(|s| s.text.clone())
            .collect::<Vec<_>>()
    };
    let texts = run(34.0);
    assert!(
        texts.iter().any(|t| t == "Alamp"),
        "a raised initial, nothing beside it: {texts:?}"
    );
    // A raised initial whose line goes on a little raised (a rise of
    // 2 pt) has no line beside it either.
    let mut extractor = TextExtractor::new();
    extractor.merging_config = SpanMergingConfig::default();
    extractor.spans = vec![
        TextSpan {
            text: "A".to_string(),
            bbox: Rect::new(72.0, 676.0, 23.8, 34.0),
            font_name: "Times-Bold".to_string(),
            font_weight: FontWeight::Bold,
            font_size: 34.0,
            ..TextSpan::default()
        },
        TextSpan {
            text: "lamp".to_string(),
            bbox: Rect::new(95.8, 676.0, 22.0, 10.0),
            font_name: "Times-Roman".to_string(),
            font_size: 10.0,
            ..TextSpan::default()
        },
        TextSpan {
            text: "and its rest".to_string(),
            bbox: Rect::new(121.0, 678.0, 60.0, 10.0),
            font_name: "Times-Roman".to_string(),
            font_size: 10.0,
            ..TextSpan::default()
        },
    ];
    extractor.merge_adjacent_spans();
    let raised: Vec<String> = extractor.spans.iter().map(|s| s.text.clone()).collect();
    assert!(raised.iter().any(|t| t.starts_with("Alamp")), "{raised:?}");
    // The same cap with two lines of text beside it above its baseline.
    let mut extractor = TextExtractor::new();
    extractor.merging_config = SpanMergingConfig::default();
    let line = |text: &str, y: f32| TextSpan {
        text: text.to_string(),
        bbox: Rect::new(97.0, y, 200.0, 10.0),
        font_name: "Times-Roman".to_string(),
        font_size: 10.0,
        ..TextSpan::default()
    };
    extractor.spans = vec![
        line("first line of the paragraph", 700.0),
        line("second line of the paragraph", 688.0),
        TextSpan {
            text: "A".to_string(),
            bbox: Rect::new(72.0, 676.0, 23.8, 34.0),
            font_name: "Times-Bold".to_string(),
            font_weight: FontWeight::Bold,
            font_size: 34.0,
            ..TextSpan::default()
        },
        TextSpan {
            text: "lamp".to_string(),
            bbox: Rect::new(95.8, 676.0, 22.0, 10.0),
            font_name: "Times-Roman".to_string(),
            ..TextSpan::default()
        },
    ];
    extractor.spans[3].font_size = 10.0;
    extractor.merge_adjacent_spans();
    let texts: Vec<String> = extractor.spans.iter().map(|s| s.text.clone()).collect();
    assert!(!texts.iter().any(|t| t == "Alamp"), "a three-line cap: {texts:?}");
    let texts = run(10.0);
    assert!(texts.iter().any(|t| t == "Alamp"), "an initial at the text's size: {texts:?}");
}

/// A gap of a run is a cut candidate only where the spacing in it — `Tc`,
/// `Tw`, a `Tm` skip — reaches the word bar, and it is cut only where a
/// glyph centre of another run stands in it; a piece ends at its glyph's
/// ink, and the whitespace of the gap goes.
#[test]
fn test_a_spread_run_is_cut_only_where_another_runs_glyph_stands_in_its_gap() {
    // `()` spread by 7 pt of spacing, a word bar of 3.5 pt.
    let blank = [false, false];
    let extras = [7.0, 7.0];
    let gaps = spread_gaps(&blank, &extras, 3.5);
    assert_eq!(
        gaps,
        vec![
            SpreadGap {
                end: 0,
                next: Some(1)
            },
            SpreadGap { end: 1, next: None }
        ]
    );
    let starts = [104.0, 115.7];
    let widths = [11.7, 11.7];
    let between = |at: f32| move |lo: f32, hi: f32| lo < at && at < hi;
    // A glyph centre at 112.2 stands in the first gap (108.7..115.7).
    let cuts = spread_cuts(&gaps, &starts, &widths, &extras, 127.4, between(112.2));
    assert_eq!(
        cuts,
        vec![SpreadGap {
            end: 0,
            next: Some(1)
        }]
    );
    // A centre over a glyph's own ink is in no gap.
    assert!(spread_cuts(&gaps, &starts, &widths, &extras, 127.4, between(106.0)).is_empty());
    // Spacing under the bar makes no candidate, whatever stands there.
    assert!(spread_gaps(&blank, &[2.0, 2.0], 3.5).is_empty());
    // A real space with no spacing in it is no candidate; the space for a
    // `Tm` skip is all spacing.
    assert!(spread_gaps(&[false, true, false], &[0.0, 0.0, 0.0], 3.5).is_empty());
    assert_eq!(
        spread_gaps(&[false, true, false], &[0.0, 7.0, 0.0], 3.5),
        vec![SpreadGap {
            end: 0,
            next: Some(2)
        }]
    );
    // A space glyph the run draws closes its gap: a word space, read
    // already. A space standing for a skip is all spacing and does not.
    assert!(run_spread_gaps("a c", &[5.0, 32.8, 5.0], &[0.0, 30.0, 0.0], 3.5).is_empty());
    assert!(!run_has_spread_gap("a c", &[5.0, 32.8, 5.0], &[0.0, 30.0, 0.0], 3.5));
    assert_eq!(
        run_spread_gaps("a c", &[5.0, 30.0, 5.0], &[0.0, 30.0, 0.0], 3.5),
        vec![SpreadGap {
            end: 0,
            next: Some(2)
        }]
    );
    assert!(run_has_spread_gap("a c", &[5.0, 30.0, 5.0], &[0.0, 30.0, 0.0], 3.5));

    let span = TextSpan {
        text: "( )".to_string(),
        bbox: Rect::new(104.0, 700.0, 16.362, 14.0),
        char_widths: vec![4.662, 7.038, 4.662],
        sequence: 3,
        ..TextSpan::default()
    };
    let extras = [0.0, 7.038, 0.0];
    let pieces = cut_span_at(
        &span,
        &extras,
        &[SpreadGap {
            end: 0,
            next: Some(2),
        }],
        true,
    );
    let texts: Vec<&str> = pieces.iter().map(|p| p.text.as_str()).collect();
    assert_eq!(texts, vec!["(", ")"]);
    assert!((pieces[0].bbox.width - 4.662).abs() < 1e-3);
    assert!((pieces[1].bbox.x - 115.7).abs() < 1e-3);
    assert!((pieces[1].bbox.width - 4.662).abs() < 1e-3);
    assert!(pieces.iter().all(|p| p.sequence == 3));
    assert!(pieces
        .iter()
        .all(|p| p.char_widths.len() == p.text.chars().count()));
    // A cut after the last glyph trims the trailing spacing only.
    let trailing = TextSpan {
        text: "b".to_string(),
        bbox: Rect::new(148.7, 700.0, 40.0, 14.0),
        char_widths: vec![40.0],
        ..TextSpan::default()
    };
    let trimmed = cut_span_at(&trailing, &[33.0], &[SpreadGap { end: 0, next: None }], false);
    assert_eq!(trimmed.len(), 1);
    assert!((trimmed[0].bbox.width - 7.0).abs() < 1e-3);
    // The last piece of a run cut inside ends at its ink when the
    // caller finds its trailing spacing over another run's box, and
    // keeps the spacing otherwise.
    let spread = TextSpan {
        text: "()".to_string(),
        bbox: Rect::new(104.0, 700.0, 23.4, 14.0),
        char_widths: vec![11.7, 11.7],
        ..TextSpan::default()
    };
    let gap = [SpreadGap {
        end: 0,
        next: Some(1),
    }];
    let pieces = cut_span_at(&spread, &[7.038, 7.038], &gap, true);
    let texts: Vec<&str> = pieces.iter().map(|p| p.text.as_str()).collect();
    assert_eq!(texts, vec!["(", ")"]);
    assert!((pieces[1].bbox.x - 115.7).abs() < 1e-3);
    assert!((pieces[1].bbox.width - 4.662).abs() < 1e-3, "{:?}", pieces[1].bbox);
    assert!((pieces[1].char_widths[0] - 4.662).abs() < 1e-3);
    let pieces = cut_span_at(&spread, &[7.038, 7.038], &gap, false);
    assert!((pieces[1].bbox.width - 11.7).abs() < 1e-3, "{:?}", pieces[1].bbox);
}

/// The work a gap query does is bounded by the glyph centres on the
/// page, however far the band it asks about reaches: a run whose box
/// spans an extreme height looks at the filled rows, not every row
/// between its ends.
#[test]
fn test_a_gap_query_over_a_tall_band_looks_only_at_filled_rows() {
    let centres: Vec<(i64, f32, f32, u32)> = (0..8)
        .map(|k| {
            let y = 700.0 - 40.0 * k as f32;
            (GlyphCentres::row(y), 100.0 + k as f32, y, k)
        })
        .collect();
    let index = GlyphCentres::new(centres);
    let budget = WorkBudget::new(u64::MAX);
    let bound = 4 * 8 + 4;
    for reach in [1.0e9f32, 1.0e30, f32::MAX, f32::INFINITY] {
        spread_cut_probe::take_steps();
        let found = index.any_between(200.0, 300.0, -reach, reach, &[99], &budget);
        assert_eq!(found, Some(false));
        let steps = spread_cut_probe::take_steps();
        assert!(steps <= bound, "{steps} steps for a band of ±{reach}");
        let found = index.any_between(99.0, 102.0, -reach, reach, &[99], &budget);
        assert_eq!(found, Some(true));
        let steps = spread_cut_probe::take_steps();
        assert!(steps <= bound, "{steps} steps for a band of ±{reach}");
    }
    spread_cut_probe::take_steps();
    let nan = f32::NAN;
    assert_eq!(index.any_between(nan, 300.0, 0.0, 800.0, &[99], &budget), Some(false));
    assert_eq!(index.any_between(99.0, 300.0, nan, nan, &[99], &budget), Some(false));
    assert!(spread_cut_probe::take_steps() <= bound);
    // A spent budget stops the query rather than answering it.
    let none = WorkBudget::new(0);
    assert_eq!(index.any_between(99.0, 102.0, 0.0, 800.0, &[99], &none), None);
}

/// The work of the whole pass over a page stays in proportion to the
/// glyph centres it files, however many tall spread runs ask about bands
/// holding many rows of glyphs none of which stands in their gaps.
#[test]
fn test_the_spread_cut_does_work_in_proportion_to_the_glyphs_of_the_page() {
    let n = 5000usize;
    let mut extractor = TextExtractor::new();
    for k in 0..n {
        extractor.spans.push(TextSpan {
            text: "ab".to_string(),
            bbox: Rect::new(100.0, -5.0e5, 40.0, 1.0e6),
            char_widths: vec![20.0, 20.0],
            font_size: 10.0,
            sequence: k,
            ..TextSpan::default()
        });
        extractor.spacing_records.push(SpacingRecord {
            sequence: k,
            extras: vec![15.0, 0.0],
            bar: 3.0,
            candidate: true,
        });
    }
    for k in 0..n {
        // Over the second glyph's ink, in a row of its own: in no gap.
        extractor.spans.push(TextSpan {
            text: "x".to_string(),
            bbox: Rect::new(125.0, 40.0 * k as f32, 5.0, 10.0),
            char_widths: vec![5.0],
            font_size: 10.0,
            sequence: n + k,
            ..TextSpan::default()
        });
    }
    let centres = 3 * n as u64;
    spread_cut_probe::take_steps();
    extractor.cut_spread_runs_at_other_glyphs(&mut Vec::new());
    let steps = spread_cut_probe::take_steps();
    assert!(steps <= 16 * centres + 64, "{steps} steps for {centres} glyph centres");
    assert_eq!(extractor.spans.len(), 2 * n, "nothing stands in a gap: nothing is cut");
}

/// The advance-fold folds a sub-threshold TJ offset into the run's stored
/// advance using the exact ISO 32000-1 §9.4.4 displacement
/// (`-Tj/1000 * Tfs * Th`), keeping `char_widths.last` and
/// `accumulated_width` in lockstep so the reconstructed geometry equals the
/// text-matrix position. An empty buffer is a no-op (the next glyph
/// re-anchors to the matrix).
#[test]
fn test_fold_offset_into_buffer_matches_spec_displacement() {
    let mut extractor = TextExtractor::new();
    {
        let st = extractor.state_stack.current_mut();
        st.font_size = 10.0;
        st.horizontal_scaling = 100.0; // Th = 1.0
    }
    let mut buffer = TjBuffer::new(extractor.state_stack.current(), None, None);
    buffer.char_widths.push(5.0);
    buffer.accumulated_width = 5.0;

    // -120 TJ units => -(-120)/1000 * 10 * (100/100) = 1.2 (text space).
    extractor.fold_offset_into_buffer(&mut buffer, -120.0);
    let expected = 1.2_f32;
    assert!((buffer.char_widths.last().unwrap() - (5.0 + expected)).abs() < 1e-4);
    assert!((buffer.accumulated_width - (5.0 + expected)).abs() < 1e-4);
    // Invariant: sum(char_widths) == accumulated_width by construction.
    let sum: f32 = buffer.char_widths.iter().sum();
    assert!((sum - buffer.accumulated_width).abs() < 1e-4);

    // Empty buffer: nothing to fold into, must not panic or fabricate width.
    let mut empty = TjBuffer::new(extractor.state_stack.current(), None, None);
    extractor.fold_offset_into_buffer(&mut empty, -120.0);
    assert!(empty.char_widths.is_empty());
    assert_eq!(empty.accumulated_width, 0.0);
}

/// The cross-font glue ceiling (0.12em) must NOT glue a real word followed
/// by a single-letter variable set in a different font run across a
/// word-space gap (roman `solution` -> math-italic `U`, gap ~0.24em). This
/// is the mirror of the drop-cap case above (gap ~0): a word space is a
/// genuine boundary poppler/PDFium keep, so the two spans stay separate.
#[test]
fn test_cross_font_word_variable_not_glued() {
    let mut extractor = TextExtractor::new();
    extractor.merging_config = SpanMergingConfig::default();
    // fs 10; "solution" ends at x=112, "U" starts at x=114.4 => gap 2.4pt = 0.24em.
    extractor.spans = vec![
        TextSpan {
            text: "solution".to_string(),
            bbox: Rect::new(72.0, 700.0, 40.0, 10.0),
            font_name: "NimbusRomNo9L-Regu".to_string(),
            font_size: 10.0,
            ..TextSpan::default()
        },
        TextSpan {
            text: "U".to_string(),
            bbox: Rect::new(114.4, 700.0, 7.0, 10.0),
            font_name: "NimbusRomNo9L-Ital".to_string(),
            font_size: 10.0,
            ..TextSpan::default()
        },
    ];
    extractor.merge_adjacent_spans();
    assert_eq!(
        extractor.spans.len(),
        2,
        "a 0.24em word-space gap across a font change must NOT glue (drop-cap glue is for ~0 gaps)"
    );
}

/// A line draws white space when any run on its baseline holds a drawn
/// space; a space made for a `TJ` offset is none. Lines are told apart by
/// baseline.
#[test]
fn test_a_line_draws_white_space_when_any_run_on_it_holds_one() {
    let run = |text: &str, y: f32, offset_semantic: bool| TextSpan {
        text: text.to_string(),
        bbox: Rect::new(72.0, y, 10.0, 10.0),
        font_size: 10.0,
        offset_semantic,
        ..TextSpan::default()
    };
    let spans = vec![
        run("ab", 700.0, false),
        run("c", 700.2, false),
        run("de", 680.0, false),
        run(" ", 680.0, true),
        run("f", 680.0, false),
        run("gh ", 660.0, false),
    ];
    assert_eq!(
        TextExtractor::lines_drawing_white_space(&spans),
        vec![false, false, false, false, false, true]
    );
}

/// The narrow-gap rescue reads a gap the kerning guard suppressed as a
/// word space on one baseline with no ink in the gap; on a line that
/// draws a space glyph, only a gap of half the font's space or more.
#[test]
fn test_the_narrow_gap_rescue_takes_a_narrow_gap_on_a_spaced_line_for_tracking() {
    let applies = |source, draws, narrow, reversed, baseline, ink: bool| {
        TextExtractor::narrow_gap_rescue_applies(source, draws, narrow, reversed, baseline, || ink)
    };
    let kern = SpaceSource::IntraWordKerning;
    assert!(applies(kern, false, false, false, true, false));
    assert!(applies(kern, false, true, false, true, false));
    // A line that draws a space glyph reads a gap of half a space or more,
    // and takes a narrower one for tracking.
    assert!(applies(kern, true, false, false, true, false));
    assert!(!applies(kern, true, true, false, true, false));
    assert!(!applies(kern, false, false, true, true, false));
    assert!(!applies(kern, false, false, false, false, false));
    assert!(!applies(kern, false, false, false, true, true));
    assert!(!applies(SpaceSource::NoSpace, false, false, false, true, false));
    // The ink test is not asked where the line already rules it out.
    assert!(!TextExtractor::narrow_gap_rescue_applies(kern, true, true, false, true, || {
        panic!("asked for the ink in the gap of tracking")
    }));
}
