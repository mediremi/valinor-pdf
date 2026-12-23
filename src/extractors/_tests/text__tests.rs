/// Near-black greys a scan sampled are one ink; red, blue or a mid grey
/// against black are not.
#[test]
fn test_near_black_greys_are_one_ink_and_colours_are_not() {
    assert!(same_ink((0.0157, 0.0157, 0.0157), (0.1451, 0.1451, 0.1451)));
    assert!(same_ink((0.0, 0.0, 0.0), (0.2, 0.2, 0.2)));
    assert!(!same_ink((0.0, 0.0, 0.0), (1.0, 0.0, 0.0)), "red against black");
    assert!(!same_ink((0.0, 0.0, 0.0), (0.0, 0.0, 0.5)), "dark blue against black");
    assert!(!same_ink((0.0, 0.0, 0.0), (0.5, 0.5, 0.5)), "mid grey against black");
}

/// A copy drawn over a line lies inside it; a run beside the line, or
/// one only grazing it, does not.
#[test]
fn test_a_run_drawn_over_a_line_lies_mostly_inside_it() {
    let line = Rect::new(60.0, 700.0, 150.0, 9.0);
    assert!(lies_mostly_inside(&Rect::new(60.0, 700.0, 108.0, 9.0), &line));
    assert!(!lies_mostly_inside(&Rect::new(220.0, 700.0, 50.0, 9.0), &line));
    assert!(!lies_mostly_inside(&Rect::new(190.0, 700.0, 40.0, 9.0), &line));
    assert!(!lies_mostly_inside(&Rect::new(60.0, 706.0, 108.0, 9.0), &line));
    assert!(!lies_mostly_inside(&Rect::new(60.0, 700.0, 0.0, 9.0), &line));
}

/// A piece of an OCR layer drawn back over the space the piece before
/// it ends in, in another near-black shade, is not merged into it: the
/// page's reading joins the two without the space.
#[test]
fn test_a_run_drawn_over_the_last_ones_space_is_not_merged_into_it() {
    let piece = |text: &str, x: f32, widths: Vec<f32>, grey: f32| TextSpan {
        text: text.to_string(),
        bbox: Rect::new(x, 673.57, widths.iter().sum(), 9.1),
        font_name: "Times-Roman".to_string(),
        font_size: 9.1,
        color: Color {
            r: grey,
            g: grey,
            b: grey,
        },
        render_mode: 3,
        char_widths: widths,
        ..Default::default()
    };
    let mut extractor = TextExtractor::new();
    extractor.spans = vec![
        piece("Le ", 43.15, vec![5.81, 4.29, 2.28], 0.0157),
        piece("ad", 52.47, vec![4.04, 4.55], 0.0784),
    ];
    extractor.merging_config = SpanMergingConfig::default();
    extractor.merge_adjacent_spans();
    let texts: Vec<&str> = extractor.spans.iter().map(|s| s.text.as_str()).collect();
    assert!(!texts.contains(&"Le ad"), "{texts:?}");
}

use super::*;
use crate::fonts::unicode_decode::fallback_char_to_unicode;

/// A mathematical extension font's runs hang from their baseline: its
/// box moves down to the declared box's centre. A text font's stays.
#[test]
fn test_a_font_whose_glyphs_hang_below_the_baseline_is_set_on_its_ink() {
    // A large operator hanging a full em below its baseline: its box's
    // centre goes to the ink's, an em down.
    assert!((hanging_glyph_shift_em(Some((-1.0, 0.04))) - (-0.98)).abs() < 1e-4);
    // A display integral, 2.2 em deep: down to its middle.
    assert!((hanging_glyph_shift_em(Some((-2.2, 0.0))) - (-1.6)).abs() < 1e-4);
    // A brace piece at the baseline and a wide accent over it stay.
    assert_eq!(hanging_glyph_shift_em(Some((-0.21, 0.01))), 0.0);
    assert_eq!(hanging_glyph_shift_em(Some((0.55, 0.75))), 0.0);
    // Ink unknown, or not hanging from the baseline: no move.
    assert_eq!(hanging_glyph_shift_em(None), 0.0);
    assert_eq!(hanging_glyph_shift_em(Some((f32::NAN, f32::NAN))), 0.0);
    assert_eq!(hanging_glyph_shift_em(Some((-1.2, 0.6))), 0.0);
    assert_eq!(hanging_glyph_shift(Some((-1.0, 0.0)), 10.0, 1), 0.0);
}

#[test]
fn test_a_raised_run_is_measured_with_the_runs_that_carry_its_line_on() {
    // (x, baseline, width, size, rise, rotation, accented)
    let run = |x: f32, y: f32, w: f32, fs: f32| (x, y, w, fs, 0.0, 0.0, false);
    let snapshot = vec![
        run(106.0, 476.0, 10.0, 10.0),  // 0: `he`, beside a drop cap's top
        run(120.0, 476.0, 18.0, 10.0),  // 1: `quick`, a word gap on
        run(141.0, 476.0, 250.0, 10.0), // 2: the rest of the line
        run(106.0, 464.0, 20.0, 10.0),  // 3: the line below
        run(500.0, 476.0, 30.0, 10.0),  // 4: far off, another column
        run(395.0, 476.0, 20.0, 24.0),  // 5: on the baseline, another size
    ];
    let mut by_order: Vec<usize> = (0..snapshot.len()).collect();
    by_order.sort_by(|&a, &b| crate::utils::safe_float_cmp(snapshot[a].1, snapshot[b].1));
    let ys: Vec<f32> = by_order.iter().map(|&k| snapshot[k].1).collect();
    let reach = |i| raised_line_extent(&snapshot, &by_order, &ys, i);
    assert_eq!(reach(0), 285.0, "the line runs on to 391");
    assert_eq!(reach(3), 20.0, "the line below is its own");
    assert_eq!(reach(4), 30.0, "nothing carries a lone run on");
    // A script and the script after it stay a few glyphs wide.
    let scripts = vec![run(110.0, 480.0, 5.0, 7.0), run(116.0, 480.0, 8.0, 7.0)];
    let ys2 = vec![480.0, 480.0];
    assert_eq!(raised_line_extent(&scripts, &[0, 1], &ys2, 0), 14.0);
    // A size that is not a number reads as the run alone.
    let odd = vec![run(1.0, 2.0, 3.0, f32::NAN)];
    assert_eq!(raised_line_extent(&odd, &[0], &[2.0], 0), 3.0);
}

#[test]
fn test_a_font_hangs_when_its_descent_is_half_an_em_deeper_than_its_ascent() {
    assert!(font_hangs(Some(0.04), Some(-0.6)));
    assert!(font_hangs(Some(0.75), Some(-1.759)));
    assert!(font_hangs(Some(0.04), Some(-2.96)));
    assert!(!font_hangs(Some(0.75), Some(-0.96)));
    assert!(!font_hangs(Some(0.75), Some(-0.25)));
    assert!(!font_hangs(None, Some(-1.759)));
}

/// A space drawn between two runs a clip hides is hidden with them; a
/// space between a hidden run and a visible one, or two visible ones,
/// stays.
#[test]
fn test_a_space_between_two_clipped_runs_is_hidden_with_them() {
    let mut runs: Vec<TextSpan> = [")", " ", "Word", " ", "kept", " ", "more"]
        .iter()
        .enumerate()
        .map(|(i, t)| run_at(t, 10.0 * i as f32, 5.0))
        .collect();
    runs[0].clipped = true;
    runs[2].clipped = true;
    assert_eq!(
        white_space_between_clipped_runs(&runs),
        vec![false, true, false, false, false, false, false]
    );
}

/// M2: a condensed bold heading typeset with no space glyph — the
/// intra-word glyph gaps cluster near zero (tight/overlapping side-bearings)
/// while inter-word gaps sit at ~0.18 em. The split must land between the
/// clusters so a gap of ~0.18 em reads as a word boundary.
fn run_at(text: &str, x: f32, width: f32) -> TextSpan {
    TextSpan {
        text: text.to_string(),
        bbox: Rect::new(x, 700.0, width, 10.0),
        font_size: 10.0,
        ..TextSpan::default()
    }
}

/// A line and a copy of it set in two pieces over it: the pieces go, the
/// line stays; a piece of other words at the same place stays too.
#[test]
fn test_runs_drawn_over_glyph_for_glyph_by_a_longer_run_are_dropped() {
    let mut ex = TextExtractor::new();
    ex.spans = vec![
        run_at("abcdefgh", 0.0, 40.0),
        run_at("abcd", 0.0, 20.0),
        run_at("efgh", 20.0, 20.0),
        run_at("wxyz", 20.0, 20.0),
    ];
    ex.drop_runs_drawn_over_glyph_for_glyph();
    let left: Vec<&str> = ex.spans.iter().map(|s| s.text.as_str()).collect();
    assert_eq!(left, ["abcdefgh", "wxyz"]);
}

/// The same word drawn from one point in two directions is two runs, each
/// advancing along its own axis (ISO 32000-1 §9.4.4); drawn twice in one
/// direction it is one drawing, read once.
#[test]
fn test_a_word_drawn_again_in_another_direction_is_kept() {
    let mut ex = TextExtractor::new();
    let mut a = run_at("world!", 0.0, 30.0);
    a.rotation_degrees = -135.0;
    let mut b = run_at("world!", 0.0, 30.0);
    b.rotation_degrees = 45.0;
    ex.spans = vec![a, b];
    ex.drop_runs_drawn_over_glyph_for_glyph();
    assert_eq!(ex.spans.len(), 2, "a run in another direction was dropped");

    let mut c = run_at("world!", 0.0, 30.0);
    c.rotation_degrees = 45.0;
    let mut d = run_at("world!", 0.0, 30.0);
    d.rotation_degrees = 45.0;
    ex.spans = vec![c, d];
    ex.drop_runs_drawn_over_glyph_for_glyph();
    assert_eq!(ex.spans.len(), 1, "a run drawn twice in one direction was kept twice");
}

/// A dot set half a dot's advance off the dots of a leader is a dot of its
/// own, not one of the leader's drawn again.
#[test]
fn test_a_dot_between_the_dots_of_a_leader_is_kept() {
    let mut ex = TextExtractor::new();
    ex.spans = vec![run_at("........", 0.0, 22.24), run_at(".", 12.51, 2.78)];
    ex.drop_runs_drawn_over_glyph_for_glyph();
    assert_eq!(ex.spans.len(), 2);
}

/// The same glyphs a line further down, or at another size, are not the
/// same drawing.
#[test]
fn test_runs_on_another_baseline_or_size_are_kept() {
    let mut ex = TextExtractor::new();
    let mut lower = run_at("abcd", 0.0, 20.0);
    lower.bbox.y = 688.0;
    let mut larger = run_at("abcd", 0.0, 20.0);
    larger.font_size = 12.0;
    ex.spans = vec![run_at("abcdefgh", 0.0, 40.0), lower, larger];
    ex.drop_runs_drawn_over_glyph_for_glyph();
    assert_eq!(ex.spans.len(), 3);
}

/// Glyphs are listed only for runs that share a line with another: a
/// page of lines a line apart lists none, however many there are, and a
/// line drawn twice lists the two runs compared.
#[test]
fn test_glyphs_are_listed_only_for_runs_sharing_a_line() {
    let lines = |n: usize| -> Vec<TextSpan> {
        (0..n)
            .map(|l| {
                let mut r = run_at("the quick brown fox", 0.0, 90.0);
                r.bbox.y = 700.0 - 12.0 * l as f32;
                r
            })
            .collect()
    };
    for n in [50, 400] {
        let mut ex = TextExtractor::new();
        ex.spans = lines(n);
        crate::work::reset();
        ex.drop_runs_drawn_over_glyph_for_glyph();
        assert_eq!(ex.spans.len(), n, "every line is kept");
        assert_eq!(
            crate::work::count(crate::work::Work::GlyphListsBuilt),
            0,
            "{n} lines apart: no run has another on its line"
        );
    }
    let mut ex = TextExtractor::new();
    ex.spans = lines(400);
    ex.spans.push(run_at("abcdefgh", 0.0, 40.0));
    ex.spans.push(run_at("abcd", 0.0, 20.0));
    crate::work::reset();
    ex.drop_runs_drawn_over_glyph_for_glyph();
    assert_eq!(ex.spans.len(), 401, "the piece drawn over the line goes");
    let built = crate::work::count(crate::work::Work::GlyphListsBuilt);
    // The two runs drawn at 700 and the first line, set on that baseline.
    assert!((2..=3).contains(&built), "{built} glyph lists for one shared line");
}

#[test]
fn test_rejoin_rtl_pieces_reads_a_word_drawn_in_two_runs_whole() {
    let span = |t: &str| TextSpan {
        text: t.to_string(),
        ..Default::default()
    };
    // Page order: the lone last letter lies left of the rest of its word.
    let pieces = vec!["ر".to_string(), "النه".to_string()];
    let mut merged = span("رالنه");
    TextExtractor::rejoin_rtl_pieces(&mut merged, &pieces, true);
    assert_eq!(merged.text, "النهر");
    // A letter and its mark are one glyph, not a word and a letter.
    let marked = vec!["ن".to_string(), "ب\u{64f}".to_string()];
    let mut line = span("نب\u{64f}");
    TextExtractor::rejoin_rtl_pieces(&mut line, &marked, true);
    assert_eq!(line.text, "نب\u{64f}");
    // A run of lone glyphs keeps its visual text and is marked visual,
    // for the plain-text pass to turn with its line.
    let glyphs = vec!["ر".to_string(), "ه".to_string()];
    let mut line = span("ره");
    TextExtractor::rejoin_rtl_pieces(&mut line, &glyphs, true);
    assert_eq!(line.text, "ره");
    assert!(line.visual_order);
}

/// A gap that is not a number says nothing about spacing: the answer is the
/// one the other gaps give, and sorting them does not panic in whatever
/// order such gaps fall.
#[test]
fn test_bimodal_gap_split_ignores_gaps_that_are_not_numbers() {
    let finite = [0.1_f32, 0.2, 0.1, 3.0, 0.2, 3.1];
    let clean = TextExtractor::bimodal_gap_split(&finite, 12.0);
    assert!(clean.is_some());
    for odd in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let mut gaps = finite.to_vec();
        gaps.insert(1, odd);
        gaps.insert(4, odd);
        assert_eq!(TextExtractor::bimodal_gap_split(&gaps, 12.0), clean, "{odd}");
    }
    // Fewer than three gaps that are numbers is too few to split.
    let few = [0.1_f32, f32::NAN, 3.0, f32::NAN];
    assert_eq!(TextExtractor::bimodal_gap_split(&few, 12.0), None);
    // The ordering a malformed line produced, which the sort notices.
    let mut line: Vec<f32> = (0..21).map(|i| (i as f32 * 1.7) % 5.3).collect();
    for at in [2, 4, 6] {
        line[at] = f32::NAN;
    }
    let numbers: Vec<f32> = line.iter().copied().filter(|g| g.is_finite()).collect();
    assert_eq!(
        TextExtractor::bimodal_gap_split(&line, 12.0),
        TextExtractor::bimodal_gap_split(&numbers, 12.0)
    );
}

#[test]
fn test_bimodal_gap_split_heading() {
    // fs = 20.5; intra-word ~0/negative, inter-word ~3.7pt (0.18 em).
    let gaps = [-0.5, -0.7, -0.3, 3.72, 3.70, 3.68, -0.4, 3.71];
    let split = TextExtractor::bimodal_gap_split(&gaps, 20.5);
    let split = split.expect("clearly bimodal line must yield a split");
    assert!(
        split > 0.0 && split < 3.5,
        "split {split} must separate the ~0 and ~3.7pt clusters"
    );
}

/// A normally-spaced line (all gaps already a full word-space) is NOT
/// bimodal — there is no narrow-gap rescue to perform, so `None`.
#[test]
fn test_bimodal_gap_split_uniform_word_spacing_none() {
    let gaps = [6.0, 6.1, 5.9, 6.05, 5.95];
    assert!(TextExtractor::bimodal_gap_split(&gaps, 12.0).is_none());
}

/// A single word (all gaps intra-word, near zero) has no inter-word
/// cluster — must return `None`, never fabricate a boundary.
#[test]
fn test_bimodal_gap_split_single_word_none() {
    let gaps = [-0.5, -0.7, -0.3, 0.1, -0.4];
    assert!(TextExtractor::bimodal_gap_split(&gaps, 20.5).is_none());
}

/// Multi-level condensed footer: near-zero/overlapping intra-word gaps, a
/// NARROW ~0.10 em word gap (1.14 pt @ 11 pt), AND a wide ~0.25 em real
/// space (2.75 pt) on one line. The split must land just above the
/// intra-word cluster — below the narrow gap — so BOTH the narrow word gap
/// and the wide space read as boundaries (recovering `All` / `rights` in
/// `© ISO 2021 - All rights…`, matching pdfminer/poppler).
#[test]
fn test_bimodal_gap_split_multilevel_footer() {
    let gaps = [-0.1, -0.2, -0.15, 1.14, -0.1, -0.05, 2.75, -0.2];
    let split = TextExtractor::bimodal_gap_split(&gaps, 11.0)
        .expect("a multi-level line must yield a split");
    assert!(
        split > 0.0 && split < 1.14,
        "split {split} must sit below the narrow 1.14pt word gap so both it and the wide space split"
    );
}

/// The narrow-gap rescue's math guard: a full subscript glyph occupying the
/// gap between a variable and the next symbol must be detected (suppress the
/// split, `λᵢr` stays whole), while a mere descender/ascender edge clipping
/// the gap band must NOT (so ordinary prose word gaps are still recovered).
/// The ink index answers as a scan over every box does: on a field of
/// glyph boxes, with piles of identical boxes and a box wider than the
/// grid, for gaps of every size.
#[test]
fn test_the_ink_index_answers_as_a_scan_of_every_box() {
    fn scan(boxes: &[Rect], left: &Rect, right: &Rect) -> bool {
        let (gap_start, gap_end) = (left.x + left.width, right.x);
        let gap_w = gap_end - gap_start;
        if gap_w <= 0.5 {
            return false;
        }
        let band_bottom = left.y.min(right.y);
        let band_top = (left.y + left.height).max(right.y + right.height);
        boxes.iter().any(|b| {
            let overlap = (b.x + b.width).min(gap_end) - b.x.max(gap_start);
            overlap > gap_w * 0.35 && b.y < band_top && b.y + b.height > band_bottom
        })
    }
    let mut boxes = Vec::new();
    for row in 0..40 {
        for col in 0..30 {
            let x = 20.0 + col as f32 * 19.0 + (row % 3) as f32;
            let y = 700.0 - row as f32 * 14.0;
            boxes.push(Rect::new(x, y, 9.0 + (col % 4) as f32, 10.0));
        }
    }
    for _ in 0..50 {
        boxes.push(Rect::new(300.0, 400.0, 4.0, 6.0));
    }
    boxes.push(Rect::new(10.0, 100.0, 1500.0, 10.0));
    let index = InkIndex::new(&boxes);
    for a in boxes.iter().step_by(37) {
        for b in boxes.iter().step_by(41) {
            assert_eq!(index.gap_has_intervening_glyph(a, b), scan(&boxes, a, b), "{a:?} {b:?}");
        }
    }
}

/// However large the boxes, each is filed in at most four cells, and the
/// answers still match the scan.
#[test]
fn test_the_ink_index_files_each_box_in_a_few_cells() {
    let mut boxes = Vec::new();
    for i in 0..200 {
        let f = i as f32;
        boxes.push(Rect::new(f * 3.0, f * 2.0, 40.0 + f * 50.0, 10.0 + f * 7.0));
    }
    boxes.push(Rect::new(-1.0e30, -1.0e30, 3.0e30, 3.0e30));
    let index = InkIndex::new(&boxes);
    let entries: usize = index
        .levels
        .iter()
        .flat_map(|(_, cells)| cells.iter().map(|(_, boxes)| boxes))
        .map(<[u32]>::len)
        .sum();
    assert!(
        entries <= 4 * index.boxes.len(),
        "{entries} entries for {} boxes",
        index.boxes.len()
    );
    let left = Rect::new(100.0, 100.0, 10.0, 10.0);
    let right = Rect::new(130.0, 100.0, 10.0, 10.0);
    assert!(index.gap_has_intervening_glyph(&left, &right), "the huge box covers the gap");
}

/// Using up the budget changes an answer, so the flat cells must take the
/// same work as a map of each cell's boxes: the same filled cells, the same
/// boxes widest first with equal widths in filing order.
#[test]
fn test_the_ink_cells_hold_what_a_map_of_cells_holds() {
    let mut boxes = Vec::new();
    for k in 0..400 {
        let f = k as f32;
        let width = [4.0, 4.0, 9.0, 40.0, 700.0][k % 5];
        boxes.push(Rect::new((f * 37.0) % 610.0, (f * 53.0) % 790.0, width, 8.0));
    }
    let index = InkIndex::new(&boxes);
    // The map the flat lists stand for, filed as the index files.
    let mut map: std::collections::BTreeMap<u32, std::collections::BTreeMap<(i64, i64), Vec<u32>>> =
        std::collections::BTreeMap::new();
    for (i, b) in index.boxes.iter().enumerate() {
        let extent = f64::from(b.width.max(b.height).max(0.0));
        let mut level = 0;
        while InkIndex::cell_side(level) < extent {
            level += 1;
        }
        let side = InkIndex::cell_side(level);
        let (x0, x1) = (InkIndex::cell(b.x, side), InkIndex::cell(b.x + b.width.max(0.0), side));
        let (y0, y1) = (InkIndex::cell(b.y, side), InkIndex::cell(b.y + b.height.max(0.0), side));
        let cells = map.entry(level).or_default();
        for cx in x0..=x1.min(x0.saturating_add(1)) {
            for cy in y0..=y1.min(y0.saturating_add(1)) {
                cells.entry((cx, cy)).or_default().push(i as u32);
            }
        }
    }
    for cells in map.values_mut() {
        for list in cells.values_mut() {
            list.sort_by(|&a, &b| {
                index.boxes[b as usize]
                    .width
                    .total_cmp(&index.boxes[a as usize].width)
            });
        }
    }
    assert_eq!(index.levels.len(), map.len());
    for ((level, cells), (model_level, model)) in index.levels.iter().zip(&map) {
        assert_eq!(level, model_level);
        assert_eq!(cells.len(), model.len());
        let flat: Vec<((i64, i64), Vec<u32>)> =
            cells.iter().map(|(c, list)| (*c, list.to_vec())).collect();
        let expected: Vec<((i64, i64), Vec<u32>)> =
            model.iter().map(|(c, list)| (*c, list.clone())).collect();
        assert_eq!(flat, expected);
        for (cell, list) in model {
            assert_eq!(cells.get(cell), Some(list.as_slice()));
        }
        assert_eq!(cells.get(&(i64::MAX, i64::MAX)), None);
    }
}

/// A dense page of small type set one letter per run, every neighbouring
/// pair asked, leaves most of the budget: it is spent only on pages built
/// to spend it.
#[test]
fn test_the_ink_index_budget_covers_a_dense_page() {
    let mut boxes = Vec::new();
    for row in 0..120 {
        for col in 0..110 {
            let x = 20.0 + col as f32 * 5.1;
            let y = 760.0 - row as f32 * 6.0;
            boxes.push(Rect::new(x, y, 4.2, 5.5));
        }
    }
    let index = InkIndex::new(&boxes);
    let start = index.budget.get();
    for pair in boxes.windows(2) {
        let _ = index.gap_has_intervening_glyph(&pair[0], &pair[1]);
        // Wider gaps too, as a word gap test asks.
        let _ = index
            .gap_has_intervening_glyph(&pair[0], &Rect::new(pair[1].x + 9.0, pair[1].y, 4.2, 5.5));
    }
    assert!(index.budget.get() > start / 2, "{} of {start} left", index.budget.get());
}

/// The gap tests of one page share a work budget in proportion to its
/// boxes; once it is spent, a gap is taken to hold no glyph.
#[test]
fn test_the_ink_index_stops_at_its_work_budget() {
    let boxes = vec![Rect::new(115.0, 100.0, 10.0, 10.0)];
    let index = InkIndex::new(&boxes);
    let left = Rect::new(100.0, 100.0, 10.0, 10.0);
    let right = Rect::new(130.0, 100.0, 10.0, 10.0);
    assert!(index.gap_has_intervening_glyph(&left, &right));
    index.budget.set(0);
    assert!(!index.gap_has_intervening_glyph(&left, &right));
}

#[test]
fn test_gap_has_intervening_glyph() {
    let r = |x, y, w, h| crate::geometry::Rect {
        x,
        y,
        width: w,
        height: h,
    };
    // `left` ends at x=10, `right` starts at x=24: a 14-unit gap on the
    // baseline band [0, 10].
    let left = r(0.0, 0.0, 10.0, 10.0);
    let right = r(24.0, 0.0, 10.0, 10.0);
    // A subscript glyph centred in the gap (x 13..21 = 8 units ≈ 57% of the
    // 14-unit gap), shifted down but overlapping the band.
    let subscript = r(13.0, -3.0, 8.0, 8.0);
    assert!(
        gap_has_intervening_glyph(&[left, right, subscript], &left, &right),
        "a full subscript occupying the gap must be detected"
    );
    // A descender edge just clipping the gap (x 9..12 = only ~2 units into
    // the 14-unit gap, < 35%) must NOT count.
    let descender_edge = r(9.0, -4.0, 3.0, 6.0);
    assert!(
        !gap_has_intervening_glyph(&[left, right, descender_edge], &left, &right),
        "a descender edge clipping the gap must not be treated as an intervening glyph"
    );
}

/// A `Tm` back to a run's own start, or a hair from it, draws the run
/// again (a bold faked by drawing twice) and starts a new run, for a
/// long word or a short one, in every direction and under a scaled text
/// matrix. A step back nearer the pen (a kern, an accent set back over a
/// wide capital) continues the run, and so does an accent over a run's
/// only letter. (A vertical column needs no such rule: a move back up
/// to the column's start is off the run's line already.)
#[test]
fn test_a_move_back_to_the_runs_start_starts_a_new_run() {
    use std::f32::consts::FRAC_1_SQRT_2;
    // A 10 pt font set as `10 Tf` under a unit matrix, and as `1 Tf`
    // under a matrix scaled by 10: the same text either way.
    for (font_size, scale) in [(10.0_f32, 1.0_f32), (1.0, 10.0)] {
        for (a, b) in [
            (1.0, 0.0),
            (0.0, 1.0),
            (-1.0, 0.0),
            (0.0, -1.0),
            (FRAC_1_SQRT_2, FRAC_1_SQRT_2),
        ] {
            let m = Matrix {
                a: a * scale,
                b: b * scale,
                c: -b * scale,
                d: a * scale,
                e: 100.0,
                f: 500.0,
            };
            // `along` and `advanced` in ems of text space.
            let continues = |along: f32, advanced: f32| {
                let d = along * font_size * scale;
                TextExtractor::run_continuation_along(
                    m,
                    0,
                    m.e + a * d,
                    m.f + b * d,
                    font_size,
                    advanced * font_size,
                )
                .is_some()
            };
            let at = format!("along ({a}, {b}) at scale {scale}");
            assert!(!continues(0.0, 3.0), "back to the start continued, {at}");
            assert!(!continues(0.2, 3.0), "a fifth of an em past the start continued, {at}");
            assert!(continues(0.3, 3.0), "back past a quarter em from the start split, {at}");
            assert!(continues(2.36, 3.0), "an accent set back over a wide capital split, {at}");
            assert!(continues(2.9, 3.0), "a kern back split, {at}");
            assert!(continues(0.0, 0.45), "a set-back over the run's only letter split, {at}");
            assert!(continues(0.09, 0.5), "an accent centred over a half-em letter split, {at}");
            assert!(
                !continues(0.0, 0.83),
                "a short word drawn again from its start continued, {at}"
            );
            assert!(!continues(0.03, 0.83), "a short word drawn again a hair on continued, {at}");
            assert!(continues(0.06, 0.83), "a step back past a twentieth of an em split, {at}");
        }
    }
}

/// The writing-axis continuation test, quadrant by quadrant.
///
/// This is now the whole continuation rule rather than one veto ANDed onto
/// a raw-matrix pair, so each quadrant pins all three of its questions: on
/// the line, forward along it, and near enough to the run's end to be the
/// next glyph.
#[test]
fn test_run_continuation_by_quadrant() {
    let m = |a, b, c, d| Matrix {
        a,
        b,
        c,
        d,
        e: 100.0,
        f: 500.0,
    };
    let fs = 10.0;
    // A run that has already advanced 14 pt, so a 14 pt displacement puts
    // the new origin exactly at its end — the contiguous case.
    let at = |mat: Matrix, de: f32, df: f32| {
        TextExtractor::run_continuation_along(mat, 0, mat.e + de, mat.f + df, fs, 14.0).is_some()
    };

    // Upright: the frame the raw `e`/`f` comparison was already right for.
    let upright = m(1.0, 0.0, 0.0, 1.0);
    assert!(at(upright, 14.0, 0.0), "upright advance must continue");
    assert!(!at(upright, 0.0, -14.0), "upright line break must not");
    assert!(!at(upright, -14.0, 0.0), "upright backwards must not");
    // Perpendicular tolerance: 0.5 × font size (5pt here) admits a
    // sub-glyph baseline offset; a full line step is vetoed.
    assert!(at(upright, 14.0, 4.0), "upright sub-glyph offset must not be vetoed");
    assert!(!at(upright, 14.0, 8.0), "upright line step must be vetoed");

    // Advances along +y; lines separate along +x.
    let cw = m(0.0, 1.0, -1.0, 0.0);
    assert!(at(cw, 0.0, 14.0), "90° along-axis advance must continue");
    assert!(!at(cw, 14.0, 0.0), "90° line break must not");
    assert!(at(cw, -4.0, 14.0), "90° sub-glyph offset must not be vetoed");
    assert!(!at(cw, -8.0, 14.0), "90° line step must be vetoed");

    // Advances along -y; the sign a single-rotation fixture cannot catch.
    let ccw = m(0.0, -1.0, 1.0, 0.0);
    assert!(at(ccw, 0.0, -14.0), "270° along-axis advance must continue");
    assert!(!at(ccw, 0.0, 14.0), "270° backwards advance must not");
    assert!(!at(ccw, 14.0, 0.0), "270° line break must not");

    // 180°: advances along -x.
    let flip = m(-1.0, 0.0, 0.0, -1.0);
    assert!(at(flip, -14.0, 0.0), "180° along-axis advance must continue");
    assert!(!at(flip, 14.0, 0.0), "180° backwards advance must not");

    // No writing direction: falls back to +x, as before.
    let degenerate = m(0.0, 0.0, 0.0, 0.0);
    assert!(at(degenerate, 14.0, 0.0));
    assert!(!at(degenerate, -14.0, 0.0));
}

/// The gap bound, in every quadrant. A jump past the run's end by more
/// than a column gap is a new run wherever the run happens to point — the
/// rule that keeps two columns of rotated text from gluing into one span.
///
/// The threshold is `max(3 x font size, 30 pt)`, the same one the line
/// grouping uses to separate columns, so the two levels agree about what
/// counts as a separating gap.
#[test]
fn test_run_continuation_bounds_the_gap_in_every_quadrant() {
    let m = |a, b, c, d| Matrix {
        a,
        b,
        c,
        d,
        e: 100.0,
        f: 500.0,
    };
    let fs = 10.0;
    // The run has advanced 14 pt and the threshold at 10 pt type is
    // max(30, 30) = 30 pt, so a displacement of 44 lands exactly at the
    // bound and 60 is well beyond it.
    let at = |mat: Matrix, de: f32, df: f32| {
        TextExtractor::run_continuation_along(mat, 0, mat.e + de, mat.f + df, fs, 14.0).is_some()
    };
    for (name, mat, unit) in [
        ("upright", m(1.0, 0.0, 0.0, 1.0), (1.0f32, 0.0f32)),
        ("90°", m(0.0, 1.0, -1.0, 0.0), (0.0, 1.0)),
        ("270°", m(0.0, -1.0, 1.0, 0.0), (0.0, -1.0)),
        ("180°", m(-1.0, 0.0, 0.0, -1.0), (-1.0, 0.0)),
    ] {
        let step = |d: f32| (unit.0 * d, unit.1 * d);
        let (e44, f44) = step(44.0);
        assert!(at(mat, e44, f44), "{name}: a gap of exactly the threshold must continue");
        let (e60, f60) = step(60.0);
        assert!(!at(mat, e60, f60), "{name}: a gap beyond the threshold must end the run");
    }
}

/// Vertical writing mode continues a run down its column (§9.7.4.3, §9.4.4):
/// the same `e`, a lower `f`. A step along a row, or back up the column,
/// ends the run.
#[test]
fn test_run_continuation_in_vertical_writing_mode_follows_the_column() {
    let upright = Matrix {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 100.0,
        f: 500.0,
    };
    let fs = 10.0;
    assert_eq!(
        TextExtractor::run_continuation_along(upright, 1, 100.0, 488.0, fs, 0.0),
        Some(12.0),
        "the next glyph of the column continues the run, and reports its offset"
    );
    assert!(
        TextExtractor::run_continuation_along(upright, 1, 140.0, 500.0, fs, 0.0).is_none(),
        "a step along a row is another column"
    );
    assert!(
        TextExtractor::run_continuation_along(upright, 1, 100.0, 520.0, fs, 0.0).is_none(),
        "a step back up the column ends the run"
    );
    assert!(
        TextExtractor::run_continuation_along(upright, 1, 100.0, 300.0, fs, 12.0).is_none(),
        "a gap of a column's width is a separation, not the next glyph"
    );
    // The bound is relative to the type: three ems, not a fixed 30 pt. At
    // 6 pt a step of 24 pt is four ems.
    assert!(
        TextExtractor::run_continuation_along(upright, 1, 100.0, 476.0, 6.0, 0.0).is_none(),
        "a step of four ems is a separation in small type"
    );
    // Glyphs of a vertical font set along one baseline are a row, not a
    // column: a glyph at the start's height, or barely under it, is not the
    // pen's next position.
    assert!(
        TextExtractor::run_continuation_along(upright, 1, 105.0, 500.0, fs, 0.0).is_none(),
        "a glyph set beside the start on its own baseline is not the next of the column"
    );
    assert!(
        TextExtractor::run_continuation_along(upright, 1, 100.0, 499.0, fs, 0.0).is_none(),
        "a step under a quarter em is not a pen advance"
    );
    // A run's extent is negative (w1 < 0); its magnitude is what has been covered.
    assert_eq!(
        TextExtractor::run_continuation_along(upright, 1, 100.0, 464.0, fs, -24.0),
        Some(36.0),
        "the covered distance is the magnitude of the negative extent"
    );
}

/// The extent a vertical run reports is in text space, the unit the glyph
/// advances accumulate in: a `2 0 0 2` matrix puts glyphs 12 translation
/// units apart 6 text-space units apart.
#[test]
fn test_a_vertical_run_continuation_is_reported_in_text_space() {
    for scale in [2.0_f32, 0.5] {
        let start = Matrix {
            a: scale,
            b: 0.0,
            c: 0.0,
            d: scale,
            e: 100.0,
            f: 500.0,
        };
        let fs = 6.0 / scale;
        let step = 12.0;
        assert_eq!(
            TextExtractor::run_continuation_along(start, 1, 100.0, 500.0 - step, fs, 0.0),
            Some(step / scale),
            "scale {scale}"
        );
    }
}

/// §9.4.2: the text rendering matrix is `Tm × CTM`. A text matrix that
/// rotates and flips (`0 41 41 0`) under a flipped CTM reads down the
/// page, -90°; the reverse composition reads it up, +90°.
#[test]
fn test_rotation_is_taken_from_the_text_matrix_then_the_ctm() {
    let m = |a, b, c, d| Matrix {
        a,
        b,
        c,
        d,
        e: 0.0,
        f: 0.0,
    };
    let tm = m(0.0, 41.0, 41.0, 0.0);
    let ctm = m(0.24, 0.0, 0.0, -0.24);
    assert_eq!(snap_run_rotation(&tm.multiply(&ctm)), -90.0);
    assert!(!run_is_mirrored(&tm.multiply(&ctm)));
    assert_eq!(snap_run_rotation(&ctm.multiply(&tm)), 90.0);
}

#[test]
fn test_snap_run_rotation() {
    let m = |a, b, c, d| Matrix {
        a,
        b,
        c,
        d,
        e: 0.0,
        f: 0.0,
    };
    // Horizontal identity-scale → 0.0 (byte-identical path).
    assert_eq!(snap_run_rotation(&m(12.0, 0.0, 0.0, 12.0)), 0.0);
    // Tiny float noise still counts as horizontal.
    assert_eq!(snap_run_rotation(&m(12.0, 1e-5, -1e-5, 12.0)), 0.0);
    // 90° CCW (a=0, b=+s, c=-s, d=0).
    assert_eq!(snap_run_rotation(&m(0.0, 12.0, -12.0, 0.0)), 90.0);
    // 270° / -90° (a=0, b=-s, c=+s, d=0).
    assert_eq!(snap_run_rotation(&m(0.0, -12.0, 12.0, 0.0)), -90.0);
    // 180° (a=-s, d=-s, b=c=0) must not alias to 0° — both have
    // b≈0, c≈0, so only the sign of `a` (cos 0° vs cos 180°)
    // distinguishes them.
    assert_eq!(snap_run_rotation(&m(-12.0, 0.0, 0.0, -12.0)), 180.0);
    // Tiny float noise on a 180° matrix still counts as 180°, not 0°.
    assert_eq!(snap_run_rotation(&m(-12.0, 1e-5, -1e-5, -12.0)), 180.0);
    // ~88° snaps to 90.
    let r = 12.0_f32;
    let th = 88.0_f32.to_radians();
    assert_eq!(
        snap_run_rotation(&m(r * th.cos(), r * th.sin(), -r * th.sin(), r * th.cos())),
        90.0
    );
    // 45° watermark is NOT snapped (kept as its own block downstream).
    let th = 45.0_f32.to_radians();
    let got = snap_run_rotation(&m(r * th.cos(), r * th.sin(), -r * th.sin(), r * th.cos()));
    assert!((got - 45.0).abs() < 0.5, "45° should pass through, got {got}");
}

/// §9.3.3: word spacing widens a single-byte space, not a 0x20 inside
/// a two-byte GBK character.
#[test]
fn test_gbk_char_widths_add_word_spacing_to_a_lone_space() {
    // `A`, space, then the two-byte character B0 A1.
    let widths = gbk_char_widths(&[b'A', b' ', 0xB0, 0xA1], |_| 5.0, 10.0);
    assert_eq!(widths, vec![5.0, 15.0, 10.0]);
    // 0x81 0x20 is one malformed two-byte unit: no word spacing.
    assert_eq!(gbk_char_widths(&[0x81, b' '], |_| 5.0, 10.0), vec![10.0]);
}

#[test]
fn test_extract_no_font() {
    let mut extractor = TextExtractor::new();
    // Don't add any fonts

    let stream = b"BT /F1 12 Tf (ABC) Tj ET";
    let chars = extractor.extract(stream).unwrap();

    // Should still extract, using identity mapping
    assert_eq!(chars.len(), 3);
}

/// Test unified space decision: Boundary space already present
#[test]
fn test_space_decision_boundary_space() {
    let config = SpanMergingConfig::default();
    let fonts = std::collections::HashMap::new();

    // Preceding text ends with space
    let decision = should_insert_space(
        "word ", "next", 0.0, 12.0, "TestFont", &fonts, false, &config, None, None, 12.0, 12.0,
    );
    assert!(!decision.insert_space);
    assert_eq!(decision.source, SpaceSource::AlreadyPresent);

    // Following text starts with space
    let decision = should_insert_space(
        "word", " next", 0.0, 12.0, "TestFont", &fonts, false, &config, None, None, 12.0, 12.0,
    );
    assert!(!decision.insert_space);
    assert_eq!(decision.source, SpaceSource::AlreadyPresent);
}

/// A 10.04 pt word ends; 1.22 pt later a Greek letter from a symbol face
/// starts (a new text object). The gap is the word gap before a math
/// symbol.
#[test]
#[ignore = "open: a symbol-face letter after a word loses its gap to its subscript"]
fn test_a_symbol_letter_set_a_gap_after_a_word_starts_a_word() {
    let config = SpanMergingConfig::default();
    let fonts = std::collections::HashMap::new();
    let prev = crate::geometry::Rect::new(304.74, 513.32, 105.58, 10.04);
    let next = crate::geometry::Rect::new(411.54, 513.32, 6.87, 10.01);
    let d = should_insert_space(
        "surakoden",
        "ω",
        1.22,
        10.04,
        "F1",
        &fonts,
        false,
        &config,
        Some(&prev),
        Some(&next),
        10.04,
        10.01,
    );
    assert!(d.insert_space, "the word and the letter are two words");
}

#[test]
fn test_space_decision_digit_digit_gap_threshold() {
    let config = SpanMergingConfig::default();
    let fonts = std::collections::HashMap::new();

    // Kerning-sized gap (0.3pt) between digit spans — must NOT insert.
    // For 12pt font with no font-info fallback, geometric_threshold is
    // typically around 1.5pt, so half of that is 0.75pt.
    let kerning = should_insert_space(
        "123", "456", 0.3, 12.0, "TestFont", &fonts, false, &config, None, None, 12.0, 12.0,
    );
    assert!(
        !kerning.insert_space,
        "Kerning-sized gap (0.3pt) between digits must not split the number, got: {:?}",
        kerning
    );

    // Larger gap (2pt) between digit spans — adjacent table cell values,
    // must still insert a space.
    let table_cells = should_insert_space(
        "123", "456", 2.0, 12.0, "TestFont", &fonts, false, &config, None, None, 12.0, 12.0,
    );
    assert!(
        table_cells.insert_space,
        "2pt gap between digits should still split adjacent table values, got: {:?}",
        table_cells
    );
}

/// Test split boundary merging with space insertion
///
/// When split_boundary_before=true, it indicates the span is part of a boundary
/// that was previously split (e.g., from CamelCase fusion like "theGeneral").
/// These spans should be merged WITH a space to preserve word separation.
#[test]
fn test_split_boundary_merges_with_space() {
    let spans = vec![
        TextSpan {
            provenance: None,
            snap_shift: 0.0,
            drawn_parts: Vec::new(),
            text_rise: 0.0,
            artifact_type: None,
            text: "the".to_string(),
            bbox: Rect {
                x: 0.0,
                y: 100.0,
                width: 10.0,
                height: 12.0,
            },
            font_name: "Arial".to_string(),
            font_size: 12.0,
            font_weight: FontWeight::Normal,
            color: Color::black(),
            mcid: None,
            mcid_scope: None,
            sequence: 0,
            bdc_seq: 0,
            split_boundary_before: false,
            offset_semantic: false,
            is_italic: false,
            is_monospace: false,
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
        },
        TextSpan {
            provenance: None,
            snap_shift: 0.0,
            drawn_parts: Vec::new(),
            text_rise: 0.0,
            artifact_type: None,
            text: "General".to_string(),
            bbox: Rect {
                x: 10.0,
                y: 100.0,
                width: 25.0,
                height: 12.0,
            },
            font_name: "Arial".to_string(),
            font_size: 12.0,
            font_weight: FontWeight::Normal,
            color: Color::black(),
            mcid: None,
            mcid_scope: None,
            sequence: 1,
            bdc_seq: 0,
            split_boundary_before: true, // Marks this as part of a split boundary
            offset_semantic: false,
            primary_detected: false,
            is_italic: false,
            is_monospace: false,
            char_spacing: 0.0,
            word_spacing: 0.0,
            horizontal_scaling: 100.0,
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
        },
    ];

    // Simulate extraction state
    let mut extractor = TextExtractor::new();
    extractor.spans = spans;
    extractor.merging_config = SpanMergingConfig::default();

    // Merge adjacent spans
    extractor.merge_adjacent_spans();

    // Per PDF Spec ISO 32000-1:2008 Section 9.4.4 and implementation design:
    // split_boundary_before=true means "merge with a space, never without"
    // This ensures "length" + "This" becomes "length This" not "lengthThis"
    // The spans are merged INTO ONE span with space-separated text
    assert_eq!(extractor.spans.len(), 1);
    assert_eq!(extractor.spans[0].text, "the General");
}

/// Runs merged into fewer spans leave the page's span list holding only
/// the room those spans use, not the room of every run before merging:
/// the document-wide pass keeps every page's spans at once.
#[test]
fn test_merged_spans_keep_only_the_room_they_use() {
    let run = TextSpan {
        provenance: None,
        snap_shift: 0.0,
        drawn_parts: Vec::new(),
        text_rise: 0.0,
        artifact_type: None,
        text: "the".to_string(),
        bbox: Rect {
            x: 0.0,
            y: 100.0,
            width: 10.0,
            height: 12.0,
        },
        font_name: "Arial".to_string(),
        font_size: 12.0,
        font_weight: FontWeight::Normal,
        color: Color::black(),
        mcid: None,
        mcid_scope: None,
        sequence: 0,
        bdc_seq: 0,
        split_boundary_before: false,
        offset_semantic: false,
        is_italic: false,
        is_monospace: false,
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
    };
    let spans: Vec<TextSpan> = (0..8)
        .map(|i| {
            let mut s = run.clone();
            s.text = "ab".to_string();
            s.bbox.x = 20.0 * i as f32;
            s.bbox.width = 20.0;
            s.sequence = i;
            s
        })
        .collect();
    let mut extractor = TextExtractor::new();
    extractor.spans = spans;
    extractor.merging_config = SpanMergingConfig::default();
    extractor.merge_adjacent_spans();
    assert!(extractor.spans.len() < 8, "the runs merge");
    assert_eq!(extractor.spans.capacity(), extractor.spans.len());
}

// Removed: test_should_insert_space_heuristic - function doesn't exist in current codebase

/// Test boundary space detection
#[test]
fn test_has_boundary_space() {
    // Preceding text with trailing space
    assert!(has_boundary_space("word ", "next"));

    // Following text with leading space
    assert!(has_boundary_space("word", " next"));

    // Both with space
    assert!(has_boundary_space("word ", " next"));

    // Neither
    assert!(!has_boundary_space("word", "next"));

    // Only whitespace characters count
    assert!(has_boundary_space("word\t", "next"));
    assert!(has_boundary_space("word\n", "next"));
    assert!(has_boundary_space("word", "\tnext"));
}

// ========================================================================
// NEW COMPREHENSIVE TESTS: TextExtractionConfig
// ========================================================================

#[test]
fn test_text_extraction_config_new_defaults() {
    let config = TextExtractionConfig::new();
    assert_eq!(config.space_insertion_threshold, -120.0);
    assert_eq!(config.word_margin_ratio, 0.1);
    assert!(!config.use_adaptive_tj_threshold);
    assert!(config.profile.is_none());
}

// ========================================================================
// NEW COMPREHENSIVE TESTS: SpanMergingConfig
// ========================================================================

// ========================================================================
// NEW COMPREHENSIVE TESTS: SpaceDecision
// ========================================================================

#[test]
fn test_space_decision_insert() {
    let d = SpaceDecision::insert(SpaceSource::TjOffset, 0.95);
    assert!(d.insert_space);
    assert_eq!(d.source, SpaceSource::TjOffset);
    assert_eq!(d.confidence, 0.95);
}

#[test]
fn test_space_decision_no_space() {
    let d = SpaceDecision::no_space(SpaceSource::NoSpace, 1.0);
    assert!(!d.insert_space);
    assert_eq!(d.source, SpaceSource::NoSpace);
    assert_eq!(d.confidence, 1.0);
}

#[test]
fn test_space_decision_clamp_confidence() {
    let d = SpaceDecision::insert(SpaceSource::GeometricGap, 1.5);
    assert_eq!(d.confidence, 1.0); // clamped
    let d2 = SpaceDecision::insert(SpaceSource::GeometricGap, -0.5);
    assert_eq!(d2.confidence, 0.0); // clamped
}

// ========================================================================
// NEW COMPREHENSIVE TESTS: Text operators via execute_operator
// ========================================================================

// ========================================================================
// NEW COMPREHENSIVE TESTS: Color operators
// ========================================================================

// ========================================================================
// NEW COMPREHENSIVE TESTS: Graphics state save/restore
// ========================================================================

// ========================================================================
// NEW COMPREHENSIVE TESTS: Span extraction mode
// ========================================================================

// ========================================================================
// NEW COMPREHENSIVE TESTS: TJ array processing (span mode)
// ========================================================================

// ========================================================================
// NEW COMPREHENSIVE TESTS: fallback_char_to_unicode
// ========================================================================

#[test]
fn test_fallback_common_punctuation() {
    assert_eq!(fallback_char_to_unicode(0x2014), "\u{2014}"); // Em dash
    assert_eq!(fallback_char_to_unicode(0x2013), "\u{2013}"); // En dash
    assert_eq!(fallback_char_to_unicode(0x2022), "\u{2022}"); // Bullet
    assert_eq!(fallback_char_to_unicode(0x2026), "\u{2026}"); // Ellipsis
    assert_eq!(fallback_char_to_unicode(0x00B0), "\u{00B0}"); // Degree
}

#[test]
fn test_fallback_math_operators() {
    assert_eq!(fallback_char_to_unicode(0x00B1), "\u{00B1}"); // Plus-minus
    assert_eq!(fallback_char_to_unicode(0x00D7), "\u{00D7}"); // Multiply
    assert_eq!(fallback_char_to_unicode(0x221E), "\u{221E}"); // Infinity
    assert_eq!(fallback_char_to_unicode(0x2264), "\u{2264}"); // Less or equal
    assert_eq!(fallback_char_to_unicode(0x2265), "\u{2265}"); // Greater or equal
    assert_eq!(fallback_char_to_unicode(0x2260), "\u{2260}"); // Not equal
    assert_eq!(fallback_char_to_unicode(0x221A), "\u{221A}"); // Square root
    assert_eq!(fallback_char_to_unicode(0x222B), "\u{222B}"); // Integral
    assert_eq!(fallback_char_to_unicode(0x2211), "\u{2211}"); // Summation
}

#[test]
fn test_fallback_greek_letters() {
    assert_eq!(fallback_char_to_unicode(0x03B1), "\u{03B1}"); // alpha
    assert_eq!(fallback_char_to_unicode(0x03B2), "\u{03B2}"); // beta
    assert_eq!(fallback_char_to_unicode(0x03C0), "\u{03C0}"); // pi
    assert_eq!(fallback_char_to_unicode(0x03C9), "\u{03C9}"); // omega
    assert_eq!(fallback_char_to_unicode(0x0393), "\u{0393}"); // Gamma
    assert_eq!(fallback_char_to_unicode(0x03A9), "\u{03A9}"); // Omega
}

#[test]
fn test_fallback_currency() {
    assert_eq!(fallback_char_to_unicode(0x20AC), "\u{20AC}"); // Euro
    assert_eq!(fallback_char_to_unicode(0x00A3), "\u{00A3}"); // Pound
    assert_eq!(fallback_char_to_unicode(0x00A5), "\u{00A5}"); // Yen
    assert_eq!(fallback_char_to_unicode(0x00A2), "\u{00A2}"); // Cent
}

#[test]
fn test_fallback_direct_unicode() {
    // Valid ASCII character
    assert_eq!(fallback_char_to_unicode(0x41), "A");
    assert_eq!(fallback_char_to_unicode(0x20), " ");
}

#[test]
fn test_fallback_invalid_code_point() {
    // Surrogate pair range is invalid Unicode
    assert_eq!(fallback_char_to_unicode(0xD800), "?");
    assert_eq!(fallback_char_to_unicode(0xDFFF), "?");
}

#[test]
fn test_fallback_private_use_area() {
    // PUA characters should still be returned (not replaced with ?)
    let result = fallback_char_to_unicode(0xE000);
    assert_ne!(result, "?");
}

// ========================================================================
// NEW COMPREHENSIVE TESTS: decode_text_to_unicode
// ========================================================================

#[test]
fn test_decode_text_no_font_latin1() {
    let result = decode_text_to_unicode(b"Hello", None);
    assert_eq!(result, "Hello");
}

#[test]
fn test_decode_text_no_font_high_bytes() {
    // Latin-1 high bytes should map to Unicode code points
    let bytes = vec![0xC0, 0xE9]; // A-grave, e-acute in Latin-1
    let result = decode_text_to_unicode(&bytes, None);
    assert!(result.contains('\u{00C0}'), "Should contain A-grave");
    assert!(result.contains('\u{00E9}'), "Should contain e-acute");
}

#[test]
fn test_decode_text_filters_control_chars() {
    // Control characters (except tab, newline, carriage return) should be filtered
    let bytes = vec![0x01, 0x02, 0x41, 0x09, 0x0A]; // ctrl chars, 'A', tab, newline
    let result = decode_text_to_unicode(&bytes, None);
    assert!(result.contains('A'), "Should contain 'A'");
    assert!(result.contains('\t'), "Should keep tab");
    assert!(result.contains('\n'), "Should keep newline");
    assert!(!result.contains('\x01'), "Should filter ctrl-A");
}

// ========================================================================
// NEW COMPREHENSIVE TESTS: cmyk_to_rgb
// ========================================================================

#[test]
fn test_cmyk_to_rgb_black() {
    // The K ink is #231F20, not #000000 - see color::cmyk_to_rgb.
    let (r, g, b) = cmyk_to_rgb(0.0, 0.0, 0.0, 1.0);
    assert!((r - 0.1373).abs() < 0.01);
    assert!((g - 0.1216).abs() < 0.01);
    assert!((b - 0.1255).abs() < 0.01);
}

#[test]
fn test_cmyk_to_rgb_white() {
    let (r, g, b) = cmyk_to_rgb(0.0, 0.0, 0.0, 0.0);
    assert!((r - 1.0).abs() < 0.01);
    assert!((g - 1.0).abs() < 0.01);
    assert!((b - 1.0).abs() < 0.01);
}

#[test]
fn test_cmyk_to_rgb_cyan() {
    // Process cyan, #00ADEF.
    let (r, g, b) = cmyk_to_rgb(1.0, 0.0, 0.0, 0.0);
    assert!((r - 0.0).abs() < 0.01);
    assert!((g - 0.6784).abs() < 0.01);
    assert!((b - 0.9373).abs() < 0.01);
}

#[test]
fn test_cmyk_to_rgb_magenta() {
    // Process magenta, #EC008C.
    let (r, g, b) = cmyk_to_rgb(0.0, 1.0, 0.0, 0.0);
    assert!((r - 0.9255).abs() < 0.01);
    assert!((g - 0.0).abs() < 0.01);
    assert!((b - 0.5490).abs() < 0.01);
}

#[test]
fn test_cmyk_to_rgb_yellow() {
    // Process yellow, #FFF200.
    let (r, g, b) = cmyk_to_rgb(0.0, 0.0, 1.0, 0.0);
    assert!((r - 1.0).abs() < 0.01);
    assert!((g - 0.9490).abs() < 0.01);
    assert!((b - 0.0).abs() < 0.01);
}

// ========================================================================
// NEW COMPREHENSIVE TESTS: has_boundary_space edge cases
// ========================================================================

#[test]
fn test_has_boundary_space_empty_strings() {
    assert!(!has_boundary_space("", ""));
    assert!(!has_boundary_space("", "hello"));
    assert!(!has_boundary_space("hello", ""));
}

#[test]
fn test_has_boundary_space_only_spaces() {
    assert!(has_boundary_space(" ", " "));
    assert!(has_boundary_space(" ", "word"));
    assert!(has_boundary_space("word", " "));
}

#[test]
fn test_has_boundary_space_unicode_whitespace() {
    // Non-breaking space (U+00A0)
    assert!(has_boundary_space("word\u{00A0}", "next"));
}

/// Two runs merged into one keep a glyph origin per character: the first
/// run's, then the second's where it was drawn. Merged without them, the
/// run kept only the first run's origins, short of its text.
#[test]
fn test_merged_runs_keep_the_glyph_origins_of_both() {
    let mut a = snap_span("ab", 100.0, 700.0, 10.0, 10.0, 0);
    a.char_widths = vec![5.0, 5.0];
    a.char_x_offsets = vec![100.0, 105.0];
    let mut b = snap_span("cd", 112.0, 700.0, 10.0, 10.0, 1);
    b.char_widths = vec![5.0, 5.0];
    b.char_x_offsets = vec![112.0, 117.0];
    let mut extractor = TextExtractor::new();
    extractor.spans = vec![a, b];
    extractor.merging_config = SpanMergingConfig::default();
    extractor.merge_adjacent_spans();
    assert_eq!(extractor.spans.len(), 1, "{:?}", extractor.spans);
    let merged = &extractor.spans[0];
    let n = merged.text.chars().count();
    assert_eq!(merged.char_x_offsets.len(), n, "{merged:?}");
    assert_eq!(&merged.char_x_offsets[..2], &[100.0, 105.0]);
    assert_eq!(&merged.char_x_offsets[n - 2..], &[112.0, 117.0]);
}

// Snap_superscript_baselines was O(n²) (every span scanned against
// every other), hanging >30 s on archive.org/Google-Books pages whose
// invisible hOCR layer emits tens of thousands of spans. The Y-windowed
// rewrite must (a) still snap a superscript onto its base and (b) scale —
// 50k spans take ~10-20 s under the old double loop but milliseconds now,
// so a generous wall-clock bound catches a quadratic regression without
// being flaky.
fn snap_span(text: &str, x: f32, y: f32, w: f32, fs: f32, seq: usize) -> TextSpan {
    TextSpan {
        provenance: None,
        snap_shift: 0.0,
        drawn_parts: Vec::new(),
        text_rise: 0.0,
        artifact_type: None,
        text: text.to_string(),
        bbox: Rect::new(x, y, w, fs),
        font_name: "F1".to_string(),
        font_size: fs,
        font_weight: FontWeight::Normal,
        color: Color::black(),
        mcid: None,
        mcid_scope: None,
        sequence: seq,
        bdc_seq: 0,
        split_boundary_before: false,
        offset_semantic: false,
        is_italic: false,
        is_monospace: false,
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

/// An upper bound over a lower bound beside one base: once the upper
/// bound's first run is on the base's line, its rest and the whole lower
/// bound go there too, and each run keeps the baseline it was drawn on.
/// A raised run with no run starting under it stays where it is.
#[test]
fn test_a_stacked_upper_and_lower_bound_are_put_on_their_base_line_whole() {
    let mut extractor = TextExtractor::new();
    let mut first = snap_span("+0", 120.0, 700.0, 8.0, 8.0, 1);
    first.snap_shift = 4.9;
    extractor.spans = vec![
        snap_span("1.5", 100.0, 700.0, 20.0, 12.0, 0),
        first,
        snap_span(".42", 128.0, 704.9, 9.0, 8.0, 2),
        snap_span("\u{2212}0.31", 120.0, 697.1, 18.0, 8.0, 3),
        snap_span("7", 300.0, 704.9, 4.0, 8.0, 4),
    ];
    extractor.snap_stacked_bounds();
    let s = &extractor.spans;
    for k in 1..=3 {
        assert_eq!(s[k].bbox.y, 700.0, "{:?} is on the base's line", s[k].text);
    }
    assert!((s[2].bbox.y + s[2].snap_shift - 704.9).abs() < 1e-3, "drawn height kept");
    assert!((s[3].bbox.y + s[3].snap_shift - 697.1).abs() < 1e-3, "drawn depth kept");
    assert_eq!(s[4].bbox.y, 704.9, "a lone raised run is left alone");
}

/// The stacked-bounds step leaves alone what is not a split pair of
/// signed bounds, and takes a lower bound opened by an en dash.
#[test]
fn test_the_stacked_bounds_step_takes_only_split_signed_bounds() {
    // `(upper first text, upper second, lower)`; the upper bound's first
    // run moved onto the line, its second left raised.
    let lower_y_after = |upper_first: &str, lower: &str, rotation: f32, rest_moved: bool| {
        let mut extractor = TextExtractor::new();
        let mut first = snap_span(upper_first, 120.0, 700.0, 8.0, 8.0, 1);
        first.snap_shift = 4.9;
        let mut rest = snap_span(".42", 128.0, 704.9, 9.0, 8.0, 2);
        if rest_moved {
            rest.bbox.y = 700.0;
            rest.snap_shift = 4.9;
        }
        let mut low = snap_span(lower, 120.0, 697.1, 18.0, 8.0, 3);
        for s in [&mut first, &mut rest, &mut low] {
            s.rotation_degrees = rotation;
        }
        extractor.spans = vec![
            snap_span("1.5", 100.0, 700.0, 20.0, 12.0, 0),
            first,
            rest,
            low,
        ];
        extractor.snap_stacked_bounds();
        extractor.spans[3].bbox.y
    };
    assert_eq!(lower_y_after("+0", "\u{2212}0.31", 0.0, false), 700.0);
    assert_eq!(lower_y_after("+0", "\u{2013}0.31", 0.0, false), 700.0, "en dash");
    assert_eq!(lower_y_after("a", "b", 0.0, false), 697.1, "unsigned: a script pair");
    assert_eq!(lower_y_after("+0", "\u{2212}0.31", 0.0, true), 697.1, "moved whole");
    assert_eq!(lower_y_after("+0", "\u{2212}0.31", 90.0, false), 697.1, "turned");
    // A bound that continues a run of its size (`−β` after `α`) is the
    // middle of a piece, not a bound.
    let mut extractor = TextExtractor::new();
    let mut first = snap_span("\u{2212}b", 120.0, 700.0, 8.0, 8.0, 2);
    first.snap_shift = 4.9;
    extractor.spans = vec![
        snap_span("1.5", 100.0, 700.0, 12.0, 12.0, 0),
        {
            let mut a = snap_span("a", 112.0, 700.0, 8.0, 8.0, 1);
            a.snap_shift = 4.9;
            a
        },
        first,
        snap_span(".42", 128.0, 704.9, 9.0, 8.0, 3),
        snap_span("+c", 120.0, 697.1, 18.0, 8.0, 4),
    ];
    extractor.snap_stacked_bounds();
    assert_eq!(extractor.spans[4].bbox.y, 697.1, "a piece in the middle");
}

/// A column of values with bounds, aligned on their decimal points so that
/// every row's pieces start at the same x as the others': each row's
/// bounds are found, however many rows share those edges.
#[test]
fn test_stacked_bounds_in_a_long_aligned_column_are_each_put_on_their_line() {
    let mut extractor = TextExtractor::new();
    let mut spans = Vec::new();
    for row in 0..12 {
        let y = 700.0 - 20.0 * row as f32;
        spans.push(snap_span("1.5", 100.0, y, 20.0, 12.0, spans.len()));
        let mut first = snap_span("+0", 120.0, y, 8.0, 8.0, spans.len() + 1);
        first.snap_shift = 4.9;
        spans.push(first);
        spans.push(snap_span(".42", 128.0, y + 4.9, 9.0, 8.0, spans.len() + 1));
        spans.push(snap_span("\u{2212}0", 120.0, y - 2.9, 8.0, 8.0, spans.len() + 1));
        spans.push(snap_span(".31", 128.0, y - 2.9, 9.0, 8.0, spans.len() + 1));
    }
    extractor.spans = spans;
    extractor.snap_stacked_bounds();
    for row in 0..12 {
        let y = 700.0 - 20.0 * row as f32;
        for k in 1..5 {
            let s = &extractor.spans[row * 5 + k];
            assert_eq!(s.bbox.y, y, "row {row}: {:?} on its line", s.text);
        }
    }
}

/// Raised runs drawn in pieces, the last piece past the reach of a script
/// of the run before them, with a run stepping back under them. Over a
/// denominator centred under them, set a space after their relation or
/// right after an atom, a numerator is moved onto the line whole. Over a
/// run set from their own left edge (a prescript pair, a lower bound
/// under an upper one, a sum's lower limit under its upper one), or over
/// a denominator with a script of its own, the rest keeps its height.
#[test]
fn test_a_numerator_in_pieces_over_its_denominator_is_moved_whole() {
    // Snap `spans` and return the y of run `k` after it.
    let snapped = |spans: Vec<TextSpan>, k: usize| -> f32 {
        let mut extractor = TextExtractor::new();
        extractor.spans = spans;
        extractor.snap_superscript_baselines(&[]);
        extractor.spans[k].bbox.y
    };
    // A numerator `3(b+2)` a space after `4,`, over `b-1` centred.
    let fraction = vec![
        snap_span(" 4,", 243.7, 100.0, 11.5, 10.9, 0),
        snap_span("3", 260.1, 104.4, 4.2, 8.0, 1),
        snap_span("(b", 264.3, 104.4, 7.7, 8.0, 2),
        snap_span("+2)", 272.0, 104.4, 14.1, 8.0, 3),
        snap_span("b-1", 265.5, 96.2, 15.2, 8.0, 4),
    ];
    assert_eq!(snapped(fraction.clone(), 3), 100.0, "the numerator's rest was left raised");
    // The same numerator set right after an atom, 1.2 pt on.
    let mut after_atom = fraction.clone();
    after_atom[0] = snap_span("2", 252.95, 100.0, 5.95, 10.9, 0);
    assert_eq!(snapped(after_atom, 3), 100.0, "after an atom the rest was left raised");
    // Over a denominator `b` with a `2` of its own.
    let mut squared = fraction.clone();
    squared[4] = snap_span("b", 268.5, 96.2, 4.4, 8.0, 4);
    squared.push(snap_span("2", 272.9, 98.5, 3.4, 6.0, 5));
    assert_eq!(snapped(squared, 3), 104.4, "the rest over a scripted denominator moved");
    // A prescript pair `123` over `6` a space after `the`, set from one
    // left edge.
    let prescript = vec![
        snap_span("the", 230.0, 100.0, 15.6, 10.9, 0),
        snap_span("12", 248.6, 104.4, 8.0, 8.0, 1),
        snap_span("3", 256.6, 104.4, 4.2, 8.0, 2),
        snap_span("6", 248.6, 96.2, 4.2, 8.0, 3),
        snap_span("C", 261.5, 100.0, 7.3, 10.9, 4),
    ];
    assert_eq!(snapped(prescript, 2), 104.4, "a prescript's rest moved");
    // Bounds `+0.42` over `-0.31` a space after their value.
    let bounds = vec![
        snap_span("0.73", 224.0, 100.0, 21.2, 10.9, 0),
        snap_span("+0", 248.2, 104.4, 8.0, 8.0, 1),
        snap_span(".", 256.2, 104.4, 2.0, 8.0, 2),
        snap_span("42", 258.2, 104.4, 8.0, 8.0, 3),
        snap_span("-0", 248.2, 96.2, 8.0, 8.0, 4),
        snap_span(".", 256.2, 96.2, 2.0, 8.0, 5),
        snap_span("31", 258.2, 96.2, 8.0, 8.0, 6),
    ];
    assert_eq!(snapped(bounds, 3), 104.4, "an upper bound's rest moved");
    // A sum's limits from its end: `nn-m` over `k=0`.
    let sum = vec![
        snap_span("S", 240.0, 100.0, 10.0, 10.9, 0),
        snap_span("nn", 250.0, 104.4, 12.0, 8.0, 1),
        snap_span("-", 262.0, 104.4, 5.0, 8.0, 2),
        snap_span("m", 267.0, 104.4, 6.0, 8.0, 3),
        snap_span("k=0", 250.0, 96.2, 13.0, 8.0, 4),
    ];
    assert_eq!(snapped(sum, 3), 104.4, "an upper limit's rest moved");
    // A sum sign drawn after its upper limit and stepping back under it
    // is no denominator: it is not in the limit's size.
    let operator = vec![
        snap_span("=", 240.0, 100.0, 8.0, 10.9, 0),
        snap_span("nn", 251.0, 104.4, 12.0, 8.0, 1),
        snap_span("-", 263.0, 104.4, 5.0, 8.0, 2),
        snap_span("m", 268.0, 104.4, 6.0, 8.0, 3),
        snap_span("S", 256.5, 96.2, 13.0, 10.9, 4),
    ];
    assert_eq!(snapped(operator, 3), 104.4, "a limit's rest moved over an operator");
    // Recorded: a numerator as wide as its denominator starts at one left
    // edge with it, as a script stack does, and keeps the reading it had.
    let even = vec![
        snap_span(" 4,", 243.7, 100.0, 11.5, 10.9, 0),
        snap_span("3", 260.1, 104.4, 4.2, 8.0, 1),
        snap_span("(b", 264.3, 104.4, 7.7, 8.0, 2),
        snap_span("+2)", 272.0, 104.4, 14.1, 8.0, 3),
        snap_span("3(b-2)", 260.1, 96.2, 26.0, 8.0, 4),
    ];
    assert_eq!(snapped(even, 3), 104.4, "an even-width numerator's rest moved");
}

/// A superscript drawn in pieces after `(−1)`: its base is `1)`, the
/// glyph whose advance ends where it starts, not the `−` before it on
/// the same baseline; its pieces past the base's reach go onto the line
/// with it.
#[test]
fn test_a_script_in_pieces_takes_the_glyph_it_follows_as_its_base() {
    let mut extractor = TextExtractor::new();
    extractor.spans = vec![
        snap_span("(", 100.0, 511.9, 3.9, 9.96, 0),
        snap_span("−", 103.9, 511.9, 7.7, 9.96, 1),
        snap_span("1)", 111.6, 511.9, 8.8, 9.96, 2),
        snap_span("|", 120.4, 515.98, 1.9, 6.97, 3),
        snap_span("K", 122.3, 515.98, 6.0, 6.97, 4),
        snap_span("∩{", 128.6, 515.98, 9.5, 6.97, 5),
        snap_span("h", 138.4, 515.98, 4.0, 6.97, 6),
        snap_span("}|", 142.4, 515.98, 5.4, 6.97, 7),
    ];
    extractor.snap_superscript_baselines(&[]);
    for k in 3..8 {
        assert_eq!(extractor.spans[k].bbox.y, 511.9, "piece {k} left off the line");
    }
}

#[test]
fn test_snap_superscript_baselines_correctness() {
    let mut extractor = TextExtractor::new();
    // Base: 12pt body glyph at y=700, right edge x=130.
    // Superscript: 6pt glyph just above-right (y=704, x=130).
    extractor.spans = vec![
        snap_span("x", 100.0, 700.0, 30.0, 12.0, 0),
        snap_span("2", 130.0, 704.0, 4.0, 6.0, 1),
    ];
    extractor.snap_superscript_baselines(&[]);
    assert_eq!(
        extractor.spans[1].bbox.y, 700.0,
        "superscript must snap onto the base baseline (y=700)"
    );
}

/// A genuine superscript on the same writing axis as its base still goes
/// onto the base's row for reading, while a run on another axis does
/// not claim it: the rotation gate narrows the snap, it does not switch
/// it off. (The public span reports the marker where it is drawn.)
#[test]
fn test_an_upright_marker_snaps_to_an_upright_base_and_not_to_a_turned_one() {
    let mut extractor = TextExtractor::new();
    let mut stamp = snap_span("STAMP", 32.0, 222.0, 366.64, 20.0, 0);
    stamp.rotation_degrees = 90.0;
    extractor.spans = vec![
        stamp,
        snap_span("BASE", 100.0, 400.0, 40.0, 20.0, 1),
        snap_span("7", 140.0, 403.0, 4.0, 8.0, 2),
        snap_span(", 22]", 394.25, 231.62, 20.0, 9.0, 3),
    ];
    extractor.snap_superscript_baselines(&[]);
    assert_eq!(extractor.spans[2].bbox.y, 400.0, "the marker left its base's row");
    assert_eq!(extractor.spans[2].snap_shift, 3.0);
    assert_eq!(extractor.spans[3].bbox.y, 231.62, "a turned stamp claimed a body run");
}

/// Lines set beside an initial several lines deep are not its
/// superscripts: each keeps its own baseline, and the initial is set on
/// the first of them; a single raised run beside a larger glyph still
/// snaps.
#[test]
fn test_lines_beside_a_drop_cap_keep_their_baselines() {
    let mut extractor = TextExtractor::new();
    extractor.spans = vec![
        snap_span(" T", 42.0, 344.0, 40.0, 71.0, 0),
        snap_span("first line of the paragraph", 82.0, 377.0, 120.0, 9.0, 1),
        snap_span("second line of the paragraph", 82.0, 366.0, 120.0, 9.0, 2),
        snap_span("third line of the paragraph", 82.0, 355.0, 120.0, 9.0, 3),
        snap_span("fourth line", 82.0, 344.0, 60.0, 9.0, 4),
        snap_span("x", 300.0, 700.0, 30.0, 12.0, 5),
        snap_span("2", 330.0, 704.0, 4.0, 6.0, 6),
    ];
    extractor.snap_superscript_baselines(&[]);
    let ys: Vec<f32> = extractor.spans.iter().map(|s| s.bbox.y).collect();
    assert_eq!(&ys[1..5], &[377.0, 366.0, 355.0, 344.0]);
    assert_eq!(ys[0], 377.0, "the initial stands on its paragraph's first line");
    assert_eq!(ys[6], 700.0, "a lone script still snaps to its base");
}

/// Lines a line apart that claim one large run — a scanned page's text
/// layer, each word at its own size and edge — keep their baselines; the
/// large run stays where it is, as no drop cap.
#[test]
fn test_lines_beside_a_large_word_of_a_text_layer_keep_their_baselines() {
    let mut extractor = TextExtractor::new();
    // A 24 pt word; beside it, 11 pt and 8.5 pt runs 10 pt apart, both
    // within half its em above its baseline.
    extractor.spans = vec![
        snap_span("SPECIAL", 100.0, 500.0, 60.0, 24.0, 0),
        snap_span("first words", 161.0, 511.0, 50.0, 11.0, 1),
        snap_span("second", 163.0, 501.0, 40.0, 8.5, 2),
    ];
    extractor.snap_superscript_baselines(&[]);
    let ys: Vec<f32> = extractor.spans.iter().map(|s| s.bbox.y).collect();
    assert_eq!(ys, vec![500.0, 511.0, 501.0]);
}

/// A drop cap two lines tall has one line raised beside it, many times
/// its width: that line keeps its baseline, and the initial is set on
/// it — it begins the paragraph's first line.
#[test]
fn test_the_one_line_beside_a_two_line_drop_cap_keeps_its_baseline() {
    let mut extractor = TextExtractor::new();
    extractor.spans = vec![
        snap_span("P", 58.0, 644.0, 19.0, 32.0, 0),
        snap_span("roducing nanoporous metals has been a dif-", 77.2, 658.0, 200.0, 11.0, 1),
        snap_span("ficult and, depending on the type of metal,", 77.2, 644.0, 200.0, 11.0, 2),
    ];
    extractor.snap_superscript_baselines(&[]);
    let ys: Vec<f32> = extractor.spans.iter().map(|s| s.bbox.y).collect();
    assert_eq!(ys, vec![658.0, 658.0, 644.0]);
}

/// A title set large beside a column, a gutter away from its lines, is
/// no initial of that column: it keeps its own baseline, and the lines
/// beside it keep theirs.
#[test]
fn test_a_large_title_a_gutter_away_from_a_column_keeps_its_baseline() {
    let mut extractor = TextExtractor::new();
    extractor.spans = vec![
        snap_span("PRACTICE", 14.17, 486.57, 198.43, 72.45, 0),
        snap_span("first line of the column beside it", 241.47, 525.8, 238.0, 10.0, 1),
        snap_span("second line of that column", 241.47, 513.8, 125.0, 10.0, 2),
        snap_span("third line of the same column here", 241.47, 498.97, 236.0, 10.0, 3),
        snap_span("fourth line of the column", 241.47, 486.97, 220.0, 10.0, 4),
    ];
    extractor.snap_superscript_baselines(&[]);
    let ys: Vec<f32> = extractor.spans.iter().map(|s| s.bbox.y).collect();
    assert_eq!(ys, vec![486.57, 525.8, 513.8, 498.97, 486.97]);
    assert_eq!(extractor.spans[0].font_size, 72.45);
}

/// A word of a headline drawn as its own run, the headline beside a
/// narrow column a gutter away, stays on the headline's baseline.
#[test]
fn test_a_headline_run_beside_a_narrow_column_keeps_its_baseline() {
    let mut extractor = TextExtractor::new();
    extractor.spans = vec![
        snap_span("Out", 19.11, 219.4, 42.13, 27.0, 0),
        snap_span("look", 61.22, 219.4, 48.01, 27.0, 1),
        snap_span("of the units is still", 132.23, 234.75, 60.0, 7.0, 2),
        snap_span("the plain one, as", 132.23, 227.64, 63.0, 7.0, 3),
        snap_span("a rule that all", 132.23, 220.52, 50.0, 7.0, 4),
    ];
    extractor.snap_superscript_baselines(&[]);
    let ys: Vec<f32> = extractor.spans.iter().map(|s| s.bbox.y).collect();
    assert_eq!(ys, vec![219.4, 219.4, 234.75, 227.64, 220.52]);
}

/// A drop cap set on its paragraph's first line takes that line's size
/// and line box with its baseline: it is part of the line it opens.
#[test]
fn test_a_drop_cap_set_on_its_first_line_takes_that_lines_size() {
    let mut extractor = TextExtractor::new();
    extractor.spans = vec![
        snap_span("T", 72.0, 698.0, 22.0, 36.0, 0),
        snap_span("he first line of the story runs on", 97.0, 722.0, 200.0, 10.0, 1),
        snap_span("initial and keeps going for a while", 97.0, 710.0, 200.0, 10.0, 2),
        snap_span("third line ends the drop and the", 97.0, 698.0, 200.0, 10.0, 3),
    ];
    extractor.snap_superscript_baselines(&[]);
    let initial = &extractor.spans[0];
    assert_eq!(initial.bbox.y, 722.0, "the initial begins the first line");
    assert_eq!(initial.font_size, 10.0, "and takes its size");
    assert_eq!(initial.bbox.height, 10.0, "and its line box");
    assert_eq!(initial.bbox.x + initial.bbox.width, 97.0, "up to the line's text");
}

/// An initial set half an em of the line's type or more off the line
/// beside it is a word of its own: it takes the line's size and baseline
/// but its box does not reach the line, so the gap stays.
#[test]
fn test_an_initial_set_well_off_its_line_keeps_its_gap() {
    let mut extractor = TextExtractor::new();
    extractor.spans = vec![
        snap_span("A", 72.0, 698.0, 6.0, 8.6, 0),
        snap_span("quiet river bends past the mill", 80.6, 702.0, 60.0, 4.0, 1),
        snap_span("where light falls on the stones", 80.6, 706.5, 60.0, 4.0, 2),
    ];
    extractor.snap_superscript_baselines(&[]);
    let initial = &extractor.spans[0];
    assert_eq!(initial.font_size, 4.0, "the initial takes the line's size");
    assert_eq!(initial.bbox.x + initial.bbox.width, 78.0, "but keeps its own box");
}

/// A large numeral beside raised lines it stands level with (a figure's
/// `1` on a slide) is read with them as an initial is, but opens no word
/// of the line it is set on: it keeps its own size.
#[test]
fn test_a_large_numeral_beside_raised_lines_keeps_its_size() {
    let mut extractor = TextExtractor::new();
    extractor.spans = vec![
        snap_span("1", 150.0, 144.0, 31.69, 57.0, 0),
        snap_span("first line set beside it", 184.53, 172.0, 260.0, 23.54, 1),
        snap_span("second line here", 184.53, 162.66, 190.0, 23.54, 2),
    ];
    extractor.snap_superscript_baselines(&[]);
    assert_eq!(extractor.spans[0].font_size, 57.0);
    assert_eq!(extractor.spans[0].bbox.width, 31.69);
}

/// A name of several letters and figures set large beside lines of
/// smaller text from one left edge (a form's name beside its title) is
/// no initial letter: it opens the first line but keeps its size and
/// box, so the gap after it stays.
#[test]
fn test_a_large_name_of_several_glyphs_beside_lines_keeps_its_size() {
    let mut extractor = TextExtractor::new();
    extractor.spans = vec![
        snap_span("K-7", 57.6, 432.86, 39.98, 24.0, 0),
        snap_span("Summary of the yearly toll", 106.5, 437.45, 125.4, 11.0, 1),
        snap_span("Office of the river board", 106.5, 446.0, 120.0, 7.0, 2),
    ];
    extractor.snap_superscript_baselines(&[]);
    assert_eq!(extractor.spans[0].font_size, 24.0);
    assert_eq!(extractor.spans[0].bbox.width, 39.98);
    // An initial letter beside the same lines still takes the line's size.
    let mut extractor = TextExtractor::new();
    extractor.spans = vec![
        snap_span("K", 57.6, 432.86, 20.0, 24.0, 0),
        snap_span("ummary of the yearly toll", 80.0, 437.45, 125.4, 11.0, 1),
        snap_span("of the river board and its", 80.0, 450.0, 120.0, 11.0, 2),
    ];
    extractor.snap_superscript_baselines(&[]);
    assert_eq!(extractor.spans[0].font_size, 11.0);
}

/// A short word beside a caution mark, set a word space off it and
/// raised to the line above's pitch, is a line beside the mark: the mark
/// is read at the start of the paragraph's first line, as before, and the
/// word is not snapped onto the mark's baseline as its script.
#[test]
fn test_a_short_line_set_off_a_caution_mark_is_a_line_beside_it() {
    let mut extractor = TextExtractor::new();
    extractor.spans = vec![
        snap_span("!", 50.48, 294.38, 7.04, 22.0, 0),
        snap_span("following.", 79.2, 300.79, 38.49, 9.0, 1),
        snap_span("Do not file this schedule to report the", 79.2, 310.54, 194.37, 9.0, 2),
    ];
    extractor.snap_superscript_baselines(&[]);
    let ys: Vec<f32> = extractor.spans.iter().map(|s| s.bbox.y).collect();
    assert_eq!(ys, vec![310.54, 300.79, 310.54]);
    assert_eq!(extractor.spans[0].font_size, 22.0, "a mark keeps its size");
}

/// A script a few of its own ems long beside a tall narrow glyph (a
/// bracket set large) is three of the glyph's widths and under half its
/// size, but no line of text: it snaps to the glyph's line.
#[test]
fn test_a_short_script_beside_a_tall_narrow_glyph_snaps_to_it() {
    let mut extractor = TextExtractor::new();
    extractor.spans = vec![
        snap_span("(", 100.0, 500.0, 8.0, 24.0, 0),
        snap_span("i=1,...,n", 108.5, 508.0, 35.0, 9.0, 1),
    ];
    extractor.snap_superscript_baselines(&[]);
    let ys: Vec<f32> = extractor.spans.iter().map(|s| s.bbox.y).collect();
    assert_eq!(ys, vec![500.0, 500.0]);
}

/// A list item's text beside an oversized bullet glyph stands a few points
/// above the bullet's baseline and starts a few points after it. It is a
/// line of text, many bullet widths long and a third of its size, and keeps
/// its baseline, the bullet being set on it; snapped to the bullet's it
/// fused with the line below.
#[test]
fn test_an_item_beside_an_oversized_bullet_keeps_its_baseline() {
    let mut extractor = TextExtractor::new();
    extractor.spans = vec![
        snap_span("\u{2022}", 40.0, 276.11, 10.0, 29.25, 0),
        snap_span("Low volume, high value", 55.0, 283.06, 95.0, 9.75, 1),
        snap_span("manufacturing", 55.0, 271.33, 60.0, 9.75, 2),
    ];
    extractor.snap_superscript_baselines(&[]);
    let ys: Vec<f32> = extractor.spans.iter().map(|s| s.bbox.y).collect();
    assert_eq!(ys, vec![283.06, 283.06, 271.33]);
}

/// A long superscript (`2,select` over `d`) is many times its base's
/// width but a script all the same: it snaps to its base's line.
#[test]
fn test_a_long_superscript_still_snaps_to_its_base() {
    let mut extractor = TextExtractor::new();
    extractor.spans = vec![
        snap_span("d", 300.0, 500.0, 5.5, 10.0, 0),
        snap_span("2,select", 305.6, 504.0, 26.0, 7.0, 1),
    ];
    extractor.snap_superscript_baselines(&[]);
    assert_eq!(extractor.spans[1].bbox.y, 500.0);
}

/// A script drawn in pieces goes to its base's line whole: the piece past
/// one base em is still next to the piece before it. A run of that size off
/// that baseline, or one a gap away, is not a piece of it.
#[test]
fn test_the_pieces_of_a_script_follow_it_to_its_base() {
    let mut extractor = TextExtractor::new();
    extractor.spans = vec![
        snap_span("word", 100.0, 500.0, 80.0, 10.0, 0),
        snap_span("31", 181.0, 503.6, 8.0, 7.0, 1),
        snap_span("-", 189.0, 503.6, 4.0, 7.0, 2),
        snap_span("37", 193.0, 503.6, 8.0, 7.0, 3),
        snap_span("far", 230.0, 503.6, 10.0, 7.0, 4),
        snap_span("line", 240.0, 480.0, 10.0, 7.0, 5),
    ];
    extractor.snap_superscript_baselines(&[]);
    let ys: Vec<f32> = extractor.spans.iter().map(|s| s.bbox.y).collect();
    assert_eq!(ys, [500.0, 500.0, 500.0, 500.0, 503.6, 480.0]);
}

/// A long exponent takes its own scripts along, at their height over it, as it
/// goes to the base's line, and a
/// superscript stacked over a subscript of one base stays as it stood.
#[test]
fn test_a_scripts_pieces_bring_their_own_scripts_but_a_stack_stays() {
    let mut extractor = TextExtractor::new();
    extractor.spans = vec![
        snap_span("e", 100.0, 500.0, 5.0, 10.0, 0),
        snap_span("-m", 105.0, 504.0, 6.0, 7.0, 1),
        snap_span("2", 111.0, 507.0, 3.0, 5.0, 2),
        snap_span("pi", 114.0, 504.0, 12.0, 7.0, 3),
        snap_span("t", 126.0, 504.0, 12.0, 7.0, 4),
    ];
    extractor.snap_superscript_baselines(&[]);
    let ys: Vec<f32> = extractor.spans.iter().map(|s| s.bbox.y).collect();
    // The exponent's own script keeps its height over the exponent.
    assert_eq!(ys, [500.0, 500.0, 503.0, 500.0, 500.0]);

    // Subscript drawn first, then the superscript's two pieces.
    let mut extractor = TextExtractor::new();
    extractor.spans = vec![
        snap_span("S", 100.0, 500.0, 7.0, 10.0, 0),
        snap_span("mix", 107.0, 498.0, 12.0, 7.0, 1),
        snap_span("Fe", 107.0, 504.0, 12.0, 7.0, 2),
        snap_span("1-x", 119.0, 504.0, 12.0, 7.0, 3),
    ];
    extractor.snap_superscript_baselines(&[]);
    assert_eq!(extractor.spans[3].bbox.y, 504.0, "the stack keeps its pieces");

    // Superscript's pieces first, then the subscript stepping back.
    let mut extractor = TextExtractor::new();
    extractor.spans = vec![
        snap_span("S", 100.0, 500.0, 7.0, 10.0, 0),
        snap_span("Fe", 107.0, 504.0, 12.0, 7.0, 1),
        snap_span("1-x", 119.0, 504.0, 12.0, 7.0, 2),
        snap_span("mix", 107.0, 498.0, 12.0, 7.0, 3),
    ];
    extractor.snap_superscript_baselines(&[]);
    assert_eq!(extractor.spans[2].bbox.y, 504.0, "the stack keeps its pieces");
}

/// A script of a script's piece keeps its height over that piece as the piece
/// goes down to its base's line.
#[test]
fn test_a_script_of_a_piece_keeps_its_height_over_it() {
    let mut extractor = TextExtractor::new();
    extractor.spans = vec![
        snap_span("R", 311.0, 408.36, 7.9, 10.91, 0),
        snap_span("N", 318.9, 412.32, 6.7, 7.97, 1),
        snap_span("2", 325.7, 415.13, 3.6, 5.98, 2),
    ];
    extractor.snap_superscript_baselines(&[]);
    let ys: Vec<f32> = extractor.spans.iter().map(|s| s.bbox.y).collect();
    assert_eq!(ys[1], 408.36);
    assert!((ys[2] - (415.13 - (412.32 - 408.36))).abs() < 0.01, "{ys:?}");
}

/// A run that is the rest of two scripts goes with the outermost one.
#[test]
fn test_the_outermost_script_decides_for_a_shared_piece() {
    let mut extractor = TextExtractor::new();
    extractor.spans = vec![
        snap_span("e", 100.0, 500.0, 5.0, 10.0, 0),
        snap_span("-m", 105.0, 504.0, 6.0, 7.0, 1),
        snap_span("2", 111.0, 507.0, 3.0, 5.0, 2),
        snap_span("x", 114.0, 507.0, 3.0, 5.0, 3),
    ];
    extractor.snap_superscript_baselines(&[]);
    let ys: Vec<f32> = extractor.spans.iter().map(|s| s.bbox.y).collect();
    // The script of the exponent keeps its height over it, whichever claim
    // reaches it.
    assert_eq!(ys, [500.0, 500.0, 503.0, 503.0]);
}

/// Only blanks may stand between a base and its script in drawing order, and
/// between its pieces, in any size.
#[test]
fn test_blanks_between_a_base_and_its_script_change_nothing() {
    let mut extractor = TextExtractor::new();
    extractor.spans = vec![
        snap_span("word", 100.0, 500.0, 80.0, 10.0, 0),
        snap_span(" ", 180.0, 500.0, 1.0, 10.0, 1),
        snap_span("31", 181.0, 503.6, 8.0, 7.0, 2),
        snap_span(" ", 189.0, 503.6, 2.0, 10.0, 3),
        snap_span("37", 191.0, 503.6, 8.0, 7.0, 4),
    ];
    extractor.snap_superscript_baselines(&[]);
    assert_eq!(extractor.spans[4].bbox.y, 500.0);
    // A word between them is no blank.
    let mut extractor = TextExtractor::new();
    extractor.spans = vec![
        snap_span("word", 100.0, 500.0, 80.0, 10.0, 0),
        snap_span("other", 300.0, 400.0, 30.0, 10.0, 1),
        snap_span("31", 181.0, 503.6, 8.0, 7.0, 2),
        snap_span("37", 193.0, 503.6, 8.0, 7.0, 3),
    ];
    extractor.snap_superscript_baselines(&[]);
    assert_eq!(extractor.spans[3].bbox.y, 503.6);
}

/// Run set at under half a large initial's size, or standing over a run on the
/// initial's baseline, is the line beside it: its words keep their baseline.
#[test]
fn test_a_line_beside_an_initial_is_no_script_in_pieces() {
    // Too small to be a script: the run within the initial's reach goes to it, as
    // a limit does to a large operator; the rest of the line stays.
    let mut extractor = TextExtractor::new();
    extractor.spans = vec![
        snap_span("T", 100.0, 500.0, 14.7, 24.0, 0),
        snap_span("he ", 116.0, 512.0, 13.0, 10.0, 1),
        snap_span("quick ", 129.0, 512.0, 27.0, 10.0, 2),
        snap_span("brown", 156.0, 512.0, 27.0, 10.0, 3),
    ];
    extractor.snap_superscript_baselines(&[]);
    assert_eq!(extractor.spans[3].bbox.y, 512.0);
    // Large enough, with the next line on the initial's baseline under it: the
    // line's first runs, within the initial's reach, keep their baseline too.
    let mut extractor = TextExtractor::new();
    extractor.spans = vec![
        snap_span("T", 100.0, 500.0, 14.7, 24.0, 0),
        snap_span("he ", 116.0, 512.0, 13.0, 12.0, 1),
        snap_span("quick ", 129.0, 512.0, 27.0, 12.0, 2),
        snap_span("brown", 156.0, 512.0, 27.0, 12.0, 3),
        snap_span("second row", 116.0, 500.0, 60.0, 12.0, 4),
    ];
    extractor.snap_superscript_baselines(&[]);
    assert_eq!(extractor.spans[1].bbox.y, 512.0);
    assert_eq!(extractor.spans[2].bbox.y, 512.0);
    assert_eq!(extractor.spans[3].bbox.y, 512.0);
    // A numerator alone over its denominator still goes to its base.
    let mut extractor = TextExtractor::new();
    extractor.spans = vec![
        snap_span("x", 100.0, 500.0, 6.0, 12.0, 0),
        snap_span("1", 107.0, 504.0, 4.0, 8.0, 1),
        snap_span("2", 107.0, 500.0, 4.0, 8.0, 2),
    ];
    extractor.snap_superscript_baselines(&[]);
    assert_eq!(extractor.spans[1].bbox.y, 500.0);
}

/// A large operator's raised limit snaps to it even with the body run
/// after the operator also on its baseline: the two stand at different
/// x and sizes, no lines beside an initial.
#[test]
fn test_an_operators_raised_limit_still_snaps_beside_its_body_run() {
    let mut extractor = TextExtractor::new();
    extractor.spans = vec![
        snap_span("\u{2211}", 100.0, 500.0, 14.0, 20.0, 0),
        snap_span("n", 114.0, 507.0, 4.0, 7.0, 1),
        snap_span("x", 119.0, 500.0, 5.0, 10.0, 2),
    ];
    extractor.snap_superscript_baselines(&[]);
    assert_eq!(extractor.spans[1].bbox.y, 500.0, "the limit snaps to the operator");
}

// ========================================================================
// NEW COMPREHENSIVE TESTS: TextExtractor configuration
// ========================================================================

#[test]
fn test_extractor_set_resources() {
    let mut extractor = TextExtractor::new();
    assert!(extractor.scope.resources.is_none());
    extractor.set_resources(Object::Null);
    assert!(extractor.scope.resources.is_some());
}

// ========================================================================
// NEW COMPREHENSIVE TESTS: analyze_tj_distribution
// ========================================================================

#[test]
fn test_analyze_tj_distribution_empty() {
    let extractor = TextExtractor::new();
    let (is_justified, cv) = extractor.analyze_tj_distribution();
    assert!(!is_justified);
    assert_eq!(cv, 0.0);
}

#[test]
fn test_analyze_tj_distribution_uniform() {
    let mut extractor = TextExtractor::new();
    // Uniform offsets (all the same) = low CV = not justified
    extractor.tj_offset_history = vec![-100.0; 50];
    let (is_justified, cv) = extractor.analyze_tj_distribution();
    assert!(!is_justified, "Uniform offsets should not be justified");
    assert!(cv < 0.01, "CV should be ~0 for uniform offsets, got {}", cv);
}

#[test]
fn test_analyze_tj_distribution_high_variance() {
    let mut extractor = TextExtractor::new();
    // High variance offsets = justified text
    let mut offsets = Vec::new();
    for i in 0..100 {
        offsets.push(if i % 2 == 0 { -50.0 } else { -200.0 });
    }
    extractor.tj_offset_history = offsets;
    let (is_justified, cv) = extractor.analyze_tj_distribution();
    assert!(is_justified, "High variance should indicate justified text, cv={}", cv);
    assert!(cv > 0.5, "CV should be > 0.5 for justified text, got {}", cv);
}

/// The O(1) accumulator path and the recompute-from-slice fallback must
/// produce identical results (same f64 formula, same sum order).
#[test]
fn test_tj_accumulator_matches_recompute() {
    let vals = vec![
        -50.0f32, -200.0, -75.0, -180.0, -60.0, -210.0, -90.0, -150.0,
    ];

    // O(1) path: accumulators kept consistent with the history (as `push` does).
    let mut a = TextExtractor::new();
    let mut sum = 0.0f64;
    let mut sq = 0.0f64;
    for &v in &vals {
        let x = v as f64;
        sum += x;
        sq += x * x;
        a.tj_offset_history.push(v);
    }
    a.tj_sum = sum;
    a.tj_sum_sq = sq;
    a.tj_stats_len = a.tj_offset_history.len();
    let (ja, cva) = a.analyze_tj_distribution();

    // Recompute path: only the history is set (stale accumulators).
    let mut b = TextExtractor::new();
    b.tj_offset_history = vals.clone();
    let (jb, cvb) = b.analyze_tj_distribution();

    assert_eq!(ja, jb, "is_justified must agree across paths");
    assert!((cva - cvb).abs() < 1e-6, "O(1) cv {cva} must equal recompute cv {cvb}");
}

// ========================================================================
// NEW COMPREHENSIVE TESTS: calculate_adaptive_tj_threshold
// ========================================================================

#[test]
fn test_adaptive_threshold_disabled() {
    let config = TextExtractionConfig {
        use_adaptive_tj_threshold: false,
        space_insertion_threshold: -120.0,
        ..TextExtractionConfig::default()
    };
    let extractor = TextExtractor::with_config(config);
    let threshold = extractor.calculate_adaptive_tj_threshold();
    assert_eq!(threshold, -120.0);
}

#[test]
fn test_adaptive_threshold_enabled() {
    let config = TextExtractionConfig {
        use_adaptive_tj_threshold: true,
        word_margin_ratio: 0.1,
        ..TextExtractionConfig::default()
    };
    let mut extractor = TextExtractor::with_config(config);
    // Set font size
    extractor.state_stack.current_mut().font_size = 12.0;
    let threshold = extractor.calculate_adaptive_tj_threshold();
    assert!(threshold < 0.0, "Adaptive threshold should be negative");
}

// ========================================================================
// NEW COMPREHENSIVE TESTS: update_artifact_state
// ========================================================================

#[test]
fn test_update_artifact_state_empty_stack() {
    let mut extractor = TextExtractor::new();
    extractor.update_artifact_state();
    assert!(!extractor.inside_artifact);
}

// ========================================================================
// NEW COMPREHENSIVE TESTS: parse_artifact_type
// ========================================================================

#[test]
fn test_parse_artifact_type_page() {
    let mut props = HashMap::new();
    props.insert("Type".to_string(), Object::Name("Page".to_string()));
    let result = TextExtractor::parse_artifact_type(&props);
    assert_eq!(result, Some(ArtifactType::Page));
}

#[test]
fn test_parse_artifact_type_pagination_page_number() {
    let mut props = HashMap::new();
    props.insert("Type".to_string(), Object::Name("Pagination".to_string()));
    props.insert("Subtype".to_string(), Object::Name("PageNumber".to_string()));
    let result = TextExtractor::parse_artifact_type(&props);
    assert_eq!(result, Some(ArtifactType::Pagination(PaginationSubtype::PageNumber)));
}

#[test]
fn test_parse_artifact_type_pagination_other_subtype() {
    let mut props = HashMap::new();
    props.insert("Type".to_string(), Object::Name("Pagination".to_string()));
    props.insert("Subtype".to_string(), Object::Name("SomethingElse".to_string()));
    let result = TextExtractor::parse_artifact_type(&props);
    assert_eq!(result, Some(ArtifactType::Pagination(PaginationSubtype::Other)));
}

#[test]
fn test_parse_artifact_type_unknown_type() {
    let mut props = HashMap::new();
    props.insert("Type".to_string(), Object::Name("UnknownType".to_string()));
    let result = TextExtractor::parse_artifact_type(&props);
    assert_eq!(result, None);
}

#[test]
fn test_parse_artifact_type_subtype_footer_only() {
    let mut props = HashMap::new();
    props.insert("Subtype".to_string(), Object::Name("Footer".to_string()));
    let result = TextExtractor::parse_artifact_type(&props);
    assert_eq!(result, Some(ArtifactType::Pagination(PaginationSubtype::Footer)));
}

#[test]
fn test_pagination_artifact_without_subtype_takes_its_role_from_the_attached_edge() {
    let attached = |edges: &[&str]| {
        let mut props = HashMap::new();
        props.insert("Type".to_string(), Object::Name("Pagination".to_string()));
        props.insert(
            "Attached".to_string(),
            Object::Array(
                edges
                    .iter()
                    .map(|e| Object::Name((*e).to_string()))
                    .collect(),
            ),
        );
        TextExtractor::parse_artifact_type(&props)
    };
    let pagination = |s| Some(ArtifactType::Pagination(s));
    assert_eq!(attached(&["Top"]), pagination(PaginationSubtype::Header));
    assert_eq!(attached(&["Bottom"]), pagination(PaginationSubtype::Footer));
    assert_eq!(attached(&["Top", "Bottom"]), pagination(PaginationSubtype::Other));
    assert_eq!(attached(&["Left"]), pagination(PaginationSubtype::Other));
    assert_eq!(attached(&[]), pagination(PaginationSubtype::Other));
}

#[test]
fn test_pagination_that_names_no_role_is_told_by_its_place_on_the_page() {
    let page = crate::geometry::Rect::new(0.0, 0.0, 612.0, 792.0);
    let at = |y: f32, h: f32| crate::geometry::Rect::new(72.0, y, 100.0, h);
    assert_eq!(
        TextExtractor::pagination_role_at(&at(760.0, 9.0), &page, 0),
        Some(PaginationSubtype::Header)
    );
    assert_eq!(
        TextExtractor::pagination_role_at(&at(30.0, 9.0), &page, 0),
        Some(PaginationSubtype::Footer)
    );
    // Up the side margin, across the middle: neither.
    assert_eq!(TextExtractor::pagination_role_at(&at(100.0, 500.0), &page, 0), None);
    // A box off the origin is placed against its own middle.
    let shifted = crate::geometry::Rect::new(0.0, 200.0, 612.0, 792.0);
    assert_eq!(
        TextExtractor::pagination_role_at(&at(560.0, 9.0), &shifted, 0),
        Some(PaginationSubtype::Footer)
    );
}

#[test]
fn test_pagination_that_names_no_role_is_placed_as_the_page_is_displayed() {
    let page = crate::geometry::Rect::new(0.0, 0.0, 612.0, 792.0);
    // A run near the left edge, across the page's height in the middle.
    let left = crate::geometry::Rect::new(20.0, 300.0, 9.0, 100.0);
    let right = crate::geometry::Rect::new(580.0, 300.0, 9.0, 100.0);
    let low = crate::geometry::Rect::new(72.0, 30.0, 100.0, 9.0);
    // Turned a quarter clockwise, the left edge is the displayed head.
    assert_eq!(
        TextExtractor::pagination_role_at(&left, &page, 90),
        Some(PaginationSubtype::Header)
    );
    assert_eq!(
        TextExtractor::pagination_role_at(&right, &page, 90),
        Some(PaginationSubtype::Footer)
    );
    // A quarter the other way, the right edge is.
    assert_eq!(
        TextExtractor::pagination_role_at(&right, &page, 270),
        Some(PaginationSubtype::Header)
    );
    // Upside down, the bottom of the user space is the displayed head.
    assert_eq!(
        TextExtractor::pagination_role_at(&low, &page, 180),
        Some(PaginationSubtype::Header)
    );
    assert_eq!(
        TextExtractor::pagination_role_at(&low, &page, -180),
        Some(PaginationSubtype::Header)
    );
}

#[test]
fn test_only_pagination_without_a_subtype_or_an_edge_names_no_role() {
    let props = |entries: &[(&str, Object)]| -> HashMap<String, Object> {
        let mut p = HashMap::new();
        p.insert("Type".to_string(), Object::Name("Pagination".to_string()));
        for (k, v) in entries {
            p.insert((*k).to_string(), v.clone());
        }
        p
    };
    let edges =
        |e: &[&str]| Object::Array(e.iter().map(|n| Object::Name((*n).to_string())).collect());
    assert!(TextExtractor::pagination_names_no_role(&props(&[])));
    assert!(TextExtractor::pagination_names_no_role(&props(&[("Attached", edges(&[]))])));
    // An edge named, even one of no single role, says where it belongs.
    for named in [&["Top", "Bottom"][..], &["Left"], &["Bottom"]] {
        assert!(
            !TextExtractor::pagination_names_no_role(&props(&[("Attached", edges(named))])),
            "{named:?}"
        );
    }
    assert!(!TextExtractor::pagination_names_no_role(&props(&[(
        "Subtype",
        Object::Name("Bates".to_string())
    )])));
}

#[test]
fn test_an_artifact_bbox_is_read_as_its_extent() {
    let with = |v: Object| {
        let mut p = HashMap::new();
        p.insert("BBox".to_string(), v);
        p
    };
    let nums = |n: &[f64]| Object::Array(n.iter().map(|v| Object::Real(*v)).collect());
    assert_eq!(
        TextExtractor::artifact_bbox(&with(nums(&[500.0, 760.0, 72.0, 772.0]))),
        Some(crate::geometry::Rect::new(72.0, 760.0, 428.0, 12.0))
    );
    assert_eq!(
        TextExtractor::artifact_bbox(&with(Object::Array(vec![
            Object::Integer(0),
            Object::Integer(0),
            Object::Integer(10),
            Object::Integer(20)
        ]))),
        Some(crate::geometry::Rect::new(0.0, 0.0, 10.0, 20.0))
    );
    assert_eq!(TextExtractor::artifact_bbox(&with(nums(&[0.0, 0.0, 1.0]))), None);
    assert_eq!(TextExtractor::artifact_bbox(&with(nums(&[0.0, 0.0, f64::NAN, 1.0]))), None);
    assert_eq!(TextExtractor::artifact_bbox(&HashMap::new()), None);
}

#[test]
fn test_an_explicit_subtype_wins_over_the_attached_edge() {
    let mut props = HashMap::new();
    props.insert("Type".to_string(), Object::Name("Pagination".to_string()));
    props.insert("Subtype".to_string(), Object::Name("Footer".to_string()));
    props.insert("Attached".to_string(), Object::Array(vec![Object::Name("Top".to_string())]));
    assert_eq!(
        TextExtractor::parse_artifact_type(&props),
        Some(ArtifactType::Pagination(PaginationSubtype::Footer))
    );
}

#[test]
fn test_parse_artifact_type_subtype_watermark_only() {
    let mut props = HashMap::new();
    props.insert("Subtype".to_string(), Object::Name("Watermark".to_string()));
    let result = TextExtractor::parse_artifact_type(&props);
    assert_eq!(result, Some(ArtifactType::Pagination(PaginationSubtype::Watermark)));
}

// ========================================================================
// NEW COMPREHENSIVE TESTS: decode_pdf_text_string
// ========================================================================

#[test]
fn test_decode_pdf_text_string_utf8() {
    let result = TextExtractor::decode_pdf_text_string(b"Hello World");
    assert_eq!(result, "Hello World");
}

#[test]
fn test_decode_pdf_text_string_utf16be_bom() {
    // UTF-16BE with BOM: FE FF, then "Hi" in UTF-16BE
    let bytes: Vec<u8> = vec![0xFE, 0xFF, 0x00, 0x48, 0x00, 0x69];
    let result = TextExtractor::decode_pdf_text_string(&bytes);
    assert_eq!(result, "Hi");
}

#[test]
fn test_decode_pdf_text_string_utf16le_bom() {
    // UTF-16LE with BOM: FF FE, then "Hi" in UTF-16LE
    let bytes: Vec<u8> = vec![0xFF, 0xFE, 0x48, 0x00, 0x69, 0x00];
    let result = TextExtractor::decode_pdf_text_string(&bytes);
    assert_eq!(result, "Hi");
}

#[test]
fn test_decode_pdf_text_string_empty() {
    let result = TextExtractor::decode_pdf_text_string(b"");
    assert_eq!(result, "");
}

// ========================================================================
// NEW COMPREHENSIVE TESTS: is_ligature_code
// ========================================================================

#[test]
fn test_is_ligature_code() {
    // Standard ligatures: U+FB00-U+FB04
    assert!(TextExtractor::is_ligature_code(0xFB00)); // ff
    assert!(TextExtractor::is_ligature_code(0xFB01)); // fi
    assert!(TextExtractor::is_ligature_code(0xFB02)); // fl
    assert!(TextExtractor::is_ligature_code(0xFB03)); // ffi
    assert!(TextExtractor::is_ligature_code(0xFB04)); // ffl
}

#[test]
fn test_is_not_ligature_code() {
    assert!(!TextExtractor::is_ligature_code(0x41)); // 'A'
    assert!(!TextExtractor::is_ligature_code(0xFAFF)); // Before range
    assert!(!TextExtractor::is_ligature_code(0xFB05)); // After range
}

// ========================================================================
// NEW COMPREHENSIVE TESTS: BT/ET operators
// ========================================================================

// ========================================================================
// NEW COMPREHENSIVE TESTS: Marked content operators
// ========================================================================

#[test]
fn test_bmc_non_artifact() {
    let mut extractor = TextExtractor::new();

    extractor
        .execute_operator_public(crate::content::operators::Operator::BeginMarkedContent {
            tag: "Span".to_string(),
        })
        .unwrap();

    assert!(!extractor.inside_artifact, "Non-artifact BMC should not set inside_artifact");
}

// ========================================================================
// NEW COMPREHENSIVE TESTS: Font switching
// ========================================================================

// ========================================================================
// NEW COMPREHENSIVE TESTS: Cm operator (CTM modification)
// ========================================================================

// ========================================================================
// NEW COMPREHENSIVE TESTS: Deduplication
// ========================================================================

#[test]
fn test_deduplicate_overlapping_chars_empty() {
    let mut extractor = TextExtractor::new();
    extractor.deduplicate_overlapping_chars();
    assert!(extractor.chars.is_empty());
}

// ========================================================================
// NEW COMPREHENSIVE TESTS: Span deduplication
// ========================================================================

#[test]
fn test_deduplicate_overlapping_spans_geometric() {
    let mut extractor = TextExtractor::new();
    extractor.spans = vec![
        TextSpan {
            provenance: None,
            snap_shift: 0.0,
            drawn_parts: Vec::new(),
            text_rise: 0.0,
            artifact_type: None,
            text: "Hello".to_string(),
            bbox: Rect::new(100.0, 700.0, 30.0, 12.0),
            font_name: "F1".to_string(),
            font_size: 12.0,
            font_weight: FontWeight::Normal,
            color: Color::black(),
            mcid: None,
            mcid_scope: None,
            sequence: 0,
            bdc_seq: 0,
            split_boundary_before: false,
            offset_semantic: false,
            is_italic: false,
            is_monospace: false,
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
        },
        TextSpan {
            provenance: None,
            snap_shift: 0.0,
            drawn_parts: Vec::new(),
            text_rise: 0.0,
            artifact_type: None,
            text: "Hello".to_string(),
            bbox: Rect::new(101.0, 700.0, 30.0, 12.0), // Very close
            font_name: "F1".to_string(),
            font_size: 12.0,
            font_weight: FontWeight::Normal,
            color: Color::black(),
            mcid: None,
            mcid_scope: None,
            sequence: 1,
            bdc_seq: 0,
            split_boundary_before: false,
            offset_semantic: false,
            is_italic: false,
            is_monospace: false,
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
        },
    ];

    extractor.deduplicate_overlapping_spans();
    assert_eq!(extractor.spans.len(), 1, "Geometric duplicates should be removed");
}

/// The same word on two lines of 1 pt text, 1.2 pt apart, is two words;
/// the same word drawn twice on one baseline is one.
#[test]
fn test_deduplicate_spans_keeps_the_same_word_on_neighbouring_small_lines() {
    let word = |y: f32| TextSpan {
        text: "ab".to_string(),
        bbox: Rect::new(20.0, y, 1.1, 1.0),
        font_size: 1.0,
        ..TextSpan::default()
    };
    let mut ex = TextExtractor::new();
    ex.spans = vec![word(100.0), word(98.8), word(97.6)];
    ex.deduplicate_overlapping_spans();
    assert_eq!(ex.spans.len(), 3, "three lines");
    ex.spans = vec![word(100.0), word(100.05)];
    ex.deduplicate_overlapping_spans();
    assert_eq!(ex.spans.len(), 1, "one word drawn twice");
}

#[test]
fn test_deduplicate_overlapping_spans_empty() {
    let mut extractor = TextExtractor::new();
    extractor.deduplicate_overlapping_spans();
    assert!(extractor.spans.is_empty());
}

#[test]
fn test_deduplicate_spans_keeps_narrow_glyph_doublets() {
    // Regression: PDFs that emit kerned text glyph-by-glyph produce
    // consecutive single-character spans. Two adjacent narrow-glyph
    // spans (`l`, `r`, `I`, `i` at ≤ 9 pt) sit roughly one advance-width
    // apart, which used to fall under the hardcoded 2 pt geometric
    // threshold and get collapsed. The threshold now scales with each
    // span's per-glyph width so legitimate doublets survive.
    //
    // Exercises the matrix of four narrow glyphs across three small
    // body-text sizes.
    let narrow_span = |glyph: char, x: f32, font_size: f32, advance: f32, seq: usize| TextSpan {
        provenance: None,
        snap_shift: 0.0,
        drawn_parts: Vec::new(),
        text_rise: 0.0,
        artifact_type: None,
        text: glyph.to_string(),
        bbox: Rect::new(x, 700.0, advance, font_size),
        font_name: "Helvetica".to_string(),
        font_size,
        font_weight: FontWeight::Normal,
        color: Color::black(),
        mcid: None,
        mcid_scope: None,
        sequence: seq,
        bdc_seq: 0,
        split_boundary_before: false,
        offset_semantic: false,
        is_italic: false,
        is_monospace: false,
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
    };

    // (glyph, Helvetica per-em advance width)
    let cases: &[(char, f32)] = &[('l', 0.278), ('r', 0.333), ('I', 0.278), ('i', 0.278)];
    let sizes: &[f32] = &[7.0, 9.0, 11.0];

    for &(glyph, advance_em) in cases {
        for &font_size in sizes {
            let advance = advance_em * font_size;
            let mut extractor = TextExtractor::new();
            extractor.spans = vec![
                narrow_span(glyph, 100.0, font_size, advance, 0),
                narrow_span(glyph, 100.0 + advance, font_size, advance, 1),
            ];

            extractor.deduplicate_overlapping_spans();
            assert_eq!(
                extractor.spans.len(),
                2,
                "Adjacent single-glyph narrow-doublet spans ('{glyph}{glyph}') \
                     at {font_size} pt (advance = {advance:.2} pt) must not be collapsed",
            );
        }
    }
}

#[test]
fn test_deduplicate_spans_still_collapses_stroke_fill_narrow_glyphs() {
    // Positive regression: stroke+fill single-glyph narrow spans at
    // ~0 pt offset must still be collapsed by the geometric dedup
    // phase. The ratio (0.30) comfortably catches real duplicates
    // while preserving legitimate doublets.
    let mut extractor = TextExtractor::new();

    let narrow_at = |x: f32, seq: usize| TextSpan {
        provenance: None,
        snap_shift: 0.0,
        drawn_parts: Vec::new(),
        text_rise: 0.0,
        artifact_type: None,
        text: "l".to_string(),
        bbox: Rect::new(x, 700.0, 2.5, 9.0),
        font_name: "Helvetica".to_string(),
        font_size: 9.0,
        font_weight: FontWeight::Normal,
        color: Color::black(),
        mcid: None,
        mcid_scope: None,
        sequence: seq,
        bdc_seq: 0,
        split_boundary_before: false,
        offset_semantic: false,
        is_italic: false,
        is_monospace: false,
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
    };

    // Stroke pass + fill pass at ~2 % of advance apart.
    extractor.spans = vec![narrow_at(100.0, 0), narrow_at(100.05, 1)];

    extractor.deduplicate_overlapping_spans();
    assert_eq!(
        extractor.spans.len(),
        1,
        "Stroke+fill narrow-glyph duplicate spans (same text at ~0 pt offset) \
             must still be collapsed"
    );
}

// ========================================================================
// NEW COMPREHENSIVE TESTS: Column detection
// ========================================================================

#[test]
fn test_detect_span_columns_empty() {
    let extractor = TextExtractor::new();
    let columns = extractor.detect_span_columns();
    assert!(columns.is_empty());
}

#[test]
fn test_detect_span_columns_single_column() {
    let mut extractor = TextExtractor::new();
    // Create spans all in one column
    for i in 0..10 {
        extractor.spans.push(TextSpan {
            provenance: None,
            snap_shift: 0.0,
            drawn_parts: Vec::new(),
            text_rise: 0.0,
            artifact_type: None,
            text: format!("Line {}", i),
            bbox: Rect::new(50.0, 700.0 - (i as f32 * 14.0), 200.0, 12.0),
            font_name: "F1".to_string(),
            font_size: 12.0,
            font_weight: FontWeight::Normal,
            color: Color::black(),
            mcid: None,
            mcid_scope: None,
            sequence: i,
            bdc_seq: 0,
            split_boundary_before: false,
            offset_semantic: false,
            is_italic: false,
            is_monospace: false,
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
        });
    }

    let columns = extractor.detect_span_columns();
    assert_eq!(columns.len(), 1, "Should detect single column");
}

// ========================================================================
// NEW COMPREHENSIVE TESTS: Sort by reading order
// ========================================================================

// ========================================================================
// NEW COMPREHENSIVE TESTS: merge_adjacent_spans
// ========================================================================

/// A smaller run touching a word, of another marked-content sequence, is
/// not merged into it — and so its text is not appended to it either:
/// each stays one span with its own text and advances.
#[test]
fn test_a_smaller_run_of_another_mcid_is_kept_once() {
    let span = |text: &str, x: f32, size: f32, mcid: u32, widths: Vec<f32>| TextSpan {
        text: text.to_string(),
        bbox: Rect::new(x, 700.0, widths.iter().sum(), size),
        font_name: "F1".to_string(),
        font_size: size,
        mcid: Some(mcid),
        sequence: mcid as usize,
        char_widths: widths,
        ..Default::default()
    };
    let mut extractor = TextExtractor::new();
    extractor.spans = vec![
        span("Web", 72.0, 12.0, 0, vec![11.33, 6.67, 6.67]),
        span("SM", 96.67, 7.0, 1, vec![4.67, 5.83]),
    ];
    extractor.merge_adjacent_spans();
    let texts: Vec<&str> = extractor.spans.iter().map(|s| s.text.as_str()).collect();
    assert_eq!(texts.concat().matches("SM").count(), 1, "{texts:?}");
    for s in &extractor.spans {
        assert_eq!(s.char_widths.len(), s.text.chars().count(), "{texts:?}");
    }
}

/// A lowered subscript drawn between a symbol and the rest of its line
/// sits in the gap between them: the two do not merge across it, so the
/// merged box does not swallow the subscript.
#[test]
fn test_merge_adjacent_spans_not_across_a_subscript() {
    let span = |text: &str, bbox: Rect, size: f32, sequence| TextSpan {
        provenance: None,
        snap_shift: 0.0,
        drawn_parts: Vec::new(),
        text_rise: 0.0,
        artifact_type: None,
        text: text.to_string(),
        bbox,
        font_name: "F1".to_string(),
        font_size: size,
        font_weight: FontWeight::Normal,
        color: Color::black(),
        mcid: None,
        mcid_scope: None,
        sequence,
        bdc_seq: 0,
        split_boundary_before: false,
        offset_semantic: false,
        is_italic: false,
        is_monospace: false,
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
    };
    let mut extractor = TextExtractor::new();
    // Row order: the symbol and the rest of the line, then the subscript.
    extractor.spans = vec![
        span("I", Rect::new(100.0, 700.0, 2.2, 8.0), 8.0, 0),
        span(" = 50 mA", Rect::new(105.6, 700.0, 30.0, 8.0), 8.0, 2),
        span("F", Rect::new(102.2, 698.4, 3.4, 5.6), 5.6, 1),
    ];
    extractor.merge_adjacent_spans();
    assert!(
        extractor.spans.iter().all(|s| s.text != "I = 50 mA"),
        "merged across the subscript: {:?}",
        extractor.spans.iter().map(|s| &s.text).collect::<Vec<_>>()
    );

    // Without a run in the gap, the same pair merges.
    let mut extractor = TextExtractor::new();
    extractor.spans = vec![
        span("I", Rect::new(100.0, 700.0, 2.2, 8.0), 8.0, 0),
        span(" = 50 mA", Rect::new(105.6, 700.0, 30.0, 8.0), 8.0, 1),
    ];
    extractor.merge_adjacent_spans();
    assert_eq!(extractor.spans.len(), 1);
}

#[test]
fn test_merge_adjacent_spans_empty() {
    let mut extractor = TextExtractor::new();
    extractor.merge_adjacent_spans();
    assert!(extractor.spans.is_empty());
}

/// A justified column's line ends on a word space that word spacing
/// stretches to the measure, so its box reaches the next column's first
/// glyph on the same baseline. Drawn elsewhere in the content stream,
/// the next column's line is not merged into it: an em of white lies
/// between the last glyph and it. Parts of one line drawn one after the
/// other still merge across the same box.
#[test]
fn test_a_stretched_last_word_space_does_not_merge_the_next_columns_line() {
    let run = |text: &str, x: f32, widths: Vec<f32>, sequence: usize| TextSpan {
        text: text.to_string(),
        bbox: Rect::new(x, 700.0, widths.iter().sum(), 8.0),
        font_name: "F1".to_string(),
        font_size: 8.0,
        color: Color::black(),
        sequence,
        horizontal_scaling: 100.0,
        char_widths: widths,
        ..Default::default()
    };
    // "ab " whose last space is stretched from 2 pt to 11 pt: the box
    // ends at 120, the last glyph at 109.
    let left = || run("ab ", 100.0, vec![4.5, 4.5, 11.0], 0);
    let mut extractor = TextExtractor::new();
    extractor.spans = vec![left(), run("cd", 120.5, vec![4.5, 4.5], 40)];
    extractor.merge_adjacent_spans();
    assert_eq!(extractor.spans.len(), 2, "the next column's line was merged");

    let mut extractor = TextExtractor::new();
    extractor.spans = vec![left(), run("cd", 120.5, vec![4.5, 4.5], 1)];
    extractor.merge_adjacent_spans();
    assert_eq!(extractor.spans.len(), 1, "the parts of one line were not merged");
}

// ========================================================================
// NEW COMPREHENSIVE TESTS: partition_characters_by_boundaries
// ========================================================================

// ========================================================================
// NEW COMPREHENSIVE TESTS: create_boundary_context
// ========================================================================

#[test]
fn test_create_boundary_context() {
    let mut extractor = TextExtractor::new();
    extractor.state_stack.current_mut().font_size = 12.0;
    extractor.state_stack.current_mut().horizontal_scaling = 100.0;
    extractor.state_stack.current_mut().word_space = 2.0;
    extractor.state_stack.current_mut().char_space = 0.5;

    let ctx = extractor.create_boundary_context();
    assert_eq!(ctx.font_size, 12.0);
    assert_eq!(ctx.horizontal_scaling, 100.0);
    assert_eq!(ctx.word_spacing, 2.0);
    assert_eq!(ctx.char_spacing, 0.5);
}

// ========================================================================
// NEW COMPREHENSIVE TESTS: build_boundary_characters
// ========================================================================

#[test]
fn test_a_glyphs_advance_is_estimated_per_character_not_per_byte() {
    let prev_bbox = Rect::new(100.0, 700.0, 36.0, 12.0);
    let next_bbox = Rect::new(140.0, 700.0, 36.0, 12.0);
    let (latin, _) =
        build_boundary_characters("abc", "def", &prev_bbox, &next_bbox, 12.0, false, None);
    let (han, _) = build_boundary_characters(
        "\u{6F22}\u{5B57}\u{6587}",
        "\u{5316}\u{4E2D}\u{56FD}",
        &prev_bbox,
        &next_bbox,
        12.0,
        false,
        None,
    );
    assert_eq!(latin[0].width, han[0].width, "three characters, three advances");
    assert_eq!(latin[0].x_position, han[0].x_position);
    assert!((han[0].width - 12.0).abs() < 0.01, "{}", han[0].width);
}

#[test]
fn test_build_boundary_characters() {
    let prev_bbox = Rect::new(10.0, 100.0, 50.0, 12.0);
    let next_bbox = Rect::new(65.0, 100.0, 40.0, 12.0);

    let (chars, ctx) =
        build_boundary_characters("Hello", "World", &prev_bbox, &next_bbox, 12.0, false, None);

    assert_eq!(chars.len(), 2);
    assert_eq!(chars[0].code, 'o' as u32); // Last char of "Hello"
    assert_eq!(chars[1].code, 'W' as u32); // First char of "World"
    assert_eq!(ctx.font_size, 12.0);
}

#[test]
fn test_build_boundary_characters_with_tj_offset() {
    let prev_bbox = Rect::new(10.0, 100.0, 50.0, 12.0);
    let next_bbox = Rect::new(65.0, 100.0, 40.0, 12.0);

    let (chars, _ctx) =
        build_boundary_characters("Hello", "World", &prev_bbox, &next_bbox, 12.0, true, None);

    assert_eq!(chars[0].tj_offset, Some(-200)); // TJ offset triggered
    assert_eq!(chars[1].tj_offset, None);
}

// ========================================================================
// NEW COMPREHENSIVE TESTS: TjBuffer
// ========================================================================

#[test]
fn test_tj_buffer_empty() {
    let state = crate::content::graphics_state::GraphicsStateStack::new();
    let buffer = TjBuffer::new(state.current(), None, None);
    assert!(buffer.is_empty());
}

#[test]
fn test_tj_buffer_append() {
    let state = crate::content::graphics_state::GraphicsStateStack::new();
    let mut buffer = TjBuffer::new(state.current(), None, None);
    buffer.append(b"Hello").unwrap();
    assert!(!buffer.is_empty());
    assert_eq!(buffer.unicode, "Hello");
}

#[test]
fn test_tj_buffer_append_keeps_a_string_past_annex_c_length() {
    let state = crate::content::graphics_state::GraphicsStateStack::new();
    let mut buffer = TjBuffer::new(state.current(), None, None);
    // Longer than Annex C's 32,767 bytes, which is a floor for readers.
    let long_bytes = vec![0x41u8; 40_000];
    buffer.append(&long_bytes).unwrap();
    assert_eq!(buffer.unicode.len(), 40_000);
}

// ========================================================================
// NEW COMPREHENSIVE TESTS: advance_position_for_offset
// ========================================================================

#[test]
fn test_advance_position_for_offset_positive() {
    let mut extractor = TextExtractor::new();
    extractor.state_stack.current_mut().font_size = 12.0;
    extractor.state_stack.current_mut().horizontal_scaling = 100.0;

    let initial_e = extractor.state_stack.current().text_matrix.e;
    extractor.advance_position_for_offset(100.0).unwrap();
    let new_e = extractor.state_stack.current().text_matrix.e;

    // Positive offset should move text position left (negative tx)
    // tx = -offset / 1000.0 * font_size * horizontal_scaling / 100.0
    // tx = -100 / 1000 * 12 * 100 / 100 = -1.2
    assert!((new_e - initial_e - (-1.2)).abs() < 0.01);
}

#[test]
fn test_advance_position_for_offset_negative() {
    let mut extractor = TextExtractor::new();
    extractor.state_stack.current_mut().font_size = 12.0;
    extractor.state_stack.current_mut().horizontal_scaling = 100.0;

    let initial_e = extractor.state_stack.current().text_matrix.e;
    extractor.advance_position_for_offset(-200.0).unwrap();
    let new_e = extractor.state_stack.current().text_matrix.e;

    // Negative offset should move text position right (positive tx)
    // tx = -(-200) / 1000 * 12 * 100/100 = 2.4
    assert!((new_e - initial_e - 2.4).abs() < 0.01);
}

// ========================================================================
// NEW COMPREHENSIVE TESTS: should_insert_space function
// ========================================================================

#[test]
fn test_should_insert_space_boundary_already_present_trailing() {
    let config = SpanMergingConfig::default();
    let fonts = HashMap::new();

    let decision = should_insert_space(
        "word ", "next", 5.0, 12.0, "F1", &fonts, true, &config, None, None, 12.0, 12.0,
    );
    assert!(!decision.insert_space);
    assert_eq!(decision.source, SpaceSource::AlreadyPresent);
}

#[test]
fn test_should_insert_space_boundary_already_present_leading() {
    let config = SpanMergingConfig::default();
    let fonts = HashMap::new();

    let decision = should_insert_space(
        "word", " next", 5.0, 12.0, "F1", &fonts, true, &config, None, None, 12.0, 12.0,
    );
    assert!(!decision.insert_space);
    assert_eq!(decision.source, SpaceSource::AlreadyPresent);
}

#[test]
fn test_should_insert_space_strong_geometric() {
    let config = SpanMergingConfig::default();
    let fonts = HashMap::new();

    // Very large gap should trigger strong geometric rule
    // geometric_threshold = 12.0 * 0.25 = 3.0 (fallback)
    // strong threshold = 3.0 * 2.0 = 6.0
    let decision = should_insert_space(
        "word", "next", 10.0, 12.0, "F1", &fonts, false, &config, None, None, 12.0, 12.0,
    );
    assert!(decision.insert_space, "Large gap should insert space");
    assert_eq!(decision.source, SpaceSource::GeometricGap);
}

#[test]
fn test_should_insert_space_consensus_tj_and_geometric() {
    let config = SpanMergingConfig::default();
    let fonts = HashMap::new();

    // Both TJ offset and geometric gap triggered
    // geometric_threshold = 12.0 * 0.25 = 3.0 (fallback)
    let decision = should_insert_space(
        "word", "next", 4.0, 12.0, "F1", &fonts, true, &config, None, None, 12.0, 12.0,
    );
    assert!(decision.insert_space, "Consensus should insert space");
    assert_eq!(decision.source, SpaceSource::TjOffset);
    assert_eq!(decision.confidence, 1.0);
}

#[test]
fn test_should_insert_space_no_consensus_small_gap() {
    let config = SpanMergingConfig::default();
    let fonts = HashMap::new();

    // Small gap, no TJ offset - should not insert
    let decision = should_insert_space(
        "word", "next", 0.5, 12.0, "F1", &fonts, false, &config, None, None, 12.0, 12.0,
    );
    assert!(!decision.insert_space, "Small gap without TJ should not insert space");
    assert_eq!(decision.source, SpaceSource::NoSpace);
}

// ========================================================================
// NEW COMPREHENSIVE TESTS: Line break detection in should_insert_space
// ========================================================================

#[test]
fn test_should_insert_space_line_break_hard() {
    let config = SpanMergingConfig::default();
    let fonts = HashMap::new();

    // Simulate line break: prev at Y=700, next at Y=680
    let prev_bbox = Rect::new(100.0, 700.0, 200.0, 12.0);
    let next_bbox = Rect::new(100.0, 680.0, 200.0, 12.0);

    let decision = should_insert_space(
        "end of line",
        "start of next",
        0.0,
        12.0,
        "F1",
        &fonts,
        false,
        &config,
        Some(&prev_bbox),
        Some(&next_bbox),
        12.0,
        12.0,
    );
    // Line break detected, same column, not ending with hyphen => insert space
    assert!(decision.insert_space, "Hard line break should insert space");
}

#[test]
fn test_should_insert_space_line_break_hyphen() {
    let config = SpanMergingConfig::default();
    let fonts = HashMap::new();

    // Line break with hyphen: should NOT insert space
    let prev_bbox = Rect::new(100.0, 700.0, 200.0, 12.0);
    let next_bbox = Rect::new(100.0, 680.0, 200.0, 12.0);

    let decision = should_insert_space(
        "self-contain-",
        "ed text",
        0.0,
        12.0,
        "F1",
        &fonts,
        false,
        &config,
        Some(&prev_bbox),
        Some(&next_bbox),
        12.0,
        12.0,
    );
    assert!(!decision.insert_space, "Hyphenated line break should not insert space");
}

// ========================================================================
// NEW COMPREHENSIVE TESTS: Full extraction pipeline via content streams
// ========================================================================

// ========================================================================
// NEW COMPREHENSIVE TESTS: Inline images should not affect text
// ========================================================================

// ========================================================================
// NEW COMPREHENSIVE TESTS: Tm operator batching optimization
// ========================================================================

// ========================================================================
// TESTS: merge_tm_tj_runs opt-out
// ========================================================================

// ========================================================================
// NEW COMPREHENSIVE TESTS: Edge cases
// ========================================================================

// ========================================================================
// COVERAGE TESTS: Color space operators (SetFillColor/SetStrokeColor)
// ========================================================================

#[test]
fn test_set_fill_color_device_rgb() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetFillColorSpace {
            name: "DeviceRGB".to_string(),
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::SetFillColor {
            components: vec![0.2, 0.4, 0.6],
        })
        .unwrap();

    let state = extractor.state_stack.current();
    assert!((state.fill_color_rgb.0 - 0.2).abs() < 0.01);
    assert!((state.fill_color_rgb.1 - 0.4).abs() < 0.01);
    assert!((state.fill_color_rgb.2 - 0.6).abs() < 0.01);
}

#[test]
fn test_set_fill_color_device_cmyk() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetFillColorSpace {
            name: "DeviceCMYK".to_string(),
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::SetFillColor {
            components: vec![0.0, 0.0, 0.0, 1.0], // the K ink
        })
        .unwrap();

    let state = extractor.state_stack.current();
    assert!((state.fill_color_rgb.0 - 0.1373).abs() < 0.01);
    assert!((state.fill_color_rgb.1 - 0.1216).abs() < 0.01);
    assert!((state.fill_color_rgb.2 - 0.1255).abs() < 0.01);
    assert!(state.fill_color_cmyk.is_some());
}

#[test]
fn test_set_fill_color_lab() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetFillColorSpace {
            name: "Lab".to_string(),
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::SetFillColor {
            components: vec![50.0, 20.0, -10.0],
        })
        .unwrap();

    let state = extractor.state_stack.current();
    // Lab simplified to grayscale: L/100
    assert!((state.fill_color_rgb.0 - 0.5).abs() < 0.01);
}

#[test]
fn test_set_fill_color_iccbased_rgb() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetFillColorSpace {
            name: "ICCBased".to_string(),
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::SetFillColor {
            components: vec![0.1, 0.2, 0.3],
        })
        .unwrap();

    let state = extractor.state_stack.current();
    assert!((state.fill_color_rgb.0 - 0.1).abs() < 0.01);
    assert!((state.fill_color_rgb.1 - 0.2).abs() < 0.01);
    assert!((state.fill_color_rgb.2 - 0.3).abs() < 0.01);
}

#[test]
fn test_set_fill_color_iccbased_gray() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetFillColorSpace {
            name: "ICCBased".to_string(),
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::SetFillColor {
            components: vec![0.7],
        })
        .unwrap();

    let state = extractor.state_stack.current();
    assert!((state.fill_color_rgb.0 - 0.7).abs() < 0.01);
}

#[test]
fn test_set_fill_color_iccbased_cmyk() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetFillColorSpace {
            name: "ICCBased".to_string(),
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::SetFillColor {
            components: vec![1.0, 0.0, 0.0, 0.0], // cyan
        })
        .unwrap();

    let state = extractor.state_stack.current();
    assert!(state.fill_color_cmyk.is_some());
}

#[test]
fn test_set_fill_color_separation() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetFillColorSpace {
            name: "Separation".to_string(),
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::SetFillColor {
            components: vec![0.8], // tint
        })
        .unwrap();

    let state = extractor.state_stack.current();
    // gray = 1.0 - tint = 0.2
    assert!((state.fill_color_rgb.0 - 0.2).abs() < 0.01);
}

#[test]
fn test_set_fill_color_devicen_cmyk() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetFillColorSpace {
            name: "DeviceN".to_string(),
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::SetFillColor {
            components: vec![0.0, 0.0, 0.0, 0.5], // 4-component DeviceN
        })
        .unwrap();

    let state = extractor.state_stack.current();
    assert!(state.fill_color_cmyk.is_some());
}

#[test]
fn test_set_fill_color_devicen_single() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetFillColorSpace {
            name: "DeviceN".to_string(),
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::SetFillColor {
            components: vec![0.3], // single-component DeviceN
        })
        .unwrap();

    let state = extractor.state_stack.current();
    // gray = 1.0 - 0.3 = 0.7
    assert!((state.fill_color_rgb.0 - 0.7).abs() < 0.01);
}

#[test]
fn test_set_fill_color_unknown_space() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetFillColorSpace {
            name: "CustomUnknown".to_string(),
        })
        .unwrap();
    // This should log warning but not panic
    extractor
        .execute_operator_public(Operator::SetFillColor {
            components: vec![0.5, 0.5],
        })
        .unwrap();
}

#[test]
fn test_set_fill_color_cal_gray() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetFillColorSpace {
            name: "CalGray".to_string(),
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::SetFillColor {
            components: vec![0.8],
        })
        .unwrap();

    let state = extractor.state_stack.current();
    assert!((state.fill_color_rgb.0 - 0.8).abs() < 0.01);
}

#[test]
fn test_set_fill_color_cal_rgb() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetFillColorSpace {
            name: "CalRGB".to_string(),
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::SetFillColor {
            components: vec![0.9, 0.1, 0.5],
        })
        .unwrap();

    let state = extractor.state_stack.current();
    assert!((state.fill_color_rgb.0 - 0.9).abs() < 0.01);
    assert!((state.fill_color_rgb.1 - 0.1).abs() < 0.01);
    assert!((state.fill_color_rgb.2 - 0.5).abs() < 0.01);
}

// ========================================================================
// COVERAGE TESTS: Stroke color operators
// ========================================================================

#[test]
fn test_set_stroke_color_device_gray() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetStrokeColorSpace {
            name: "DeviceGray".to_string(),
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::SetStrokeColor {
            components: vec![0.4],
        })
        .unwrap();

    let state = extractor.state_stack.current();
    assert!((state.stroke_color_rgb.0 - 0.4).abs() < 0.01);
}

#[test]
fn test_set_stroke_color_device_rgb() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetStrokeColorSpace {
            name: "DeviceRGB".to_string(),
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::SetStrokeColor {
            components: vec![0.1, 0.2, 0.3],
        })
        .unwrap();

    let state = extractor.state_stack.current();
    assert!((state.stroke_color_rgb.0 - 0.1).abs() < 0.01);
}

#[test]
fn test_set_stroke_color_lab() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetStrokeColorSpace {
            name: "Lab".to_string(),
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::SetStrokeColor {
            components: vec![75.0, 10.0, -5.0],
        })
        .unwrap();

    let state = extractor.state_stack.current();
    assert!((state.stroke_color_rgb.0 - 0.75).abs() < 0.01);
}

#[test]
fn test_set_stroke_color_device_cmyk() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetStrokeColorSpace {
            name: "DeviceCMYK".to_string(),
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::SetStrokeColor {
            components: vec![0.0, 1.0, 0.0, 0.0], // magenta
        })
        .unwrap();

    let state = extractor.state_stack.current();
    assert!(state.stroke_color_cmyk.is_some());
}

#[test]
fn test_set_stroke_color_iccbased_gray() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetStrokeColorSpace {
            name: "ICCBased".to_string(),
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::SetStrokeColor {
            components: vec![0.3],
        })
        .unwrap();

    let state = extractor.state_stack.current();
    assert!((state.stroke_color_rgb.0 - 0.3).abs() < 0.01);
}

#[test]
fn test_set_stroke_color_iccbased_rgb() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetStrokeColorSpace {
            name: "ICCBased".to_string(),
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::SetStrokeColor {
            components: vec![0.9, 0.8, 0.7],
        })
        .unwrap();

    let state = extractor.state_stack.current();
    assert!((state.stroke_color_rgb.0 - 0.9).abs() < 0.01);
}

#[test]
fn test_set_stroke_color_iccbased_cmyk() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetStrokeColorSpace {
            name: "ICCBased".to_string(),
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::SetStrokeColor {
            components: vec![0.1, 0.2, 0.3, 0.4],
        })
        .unwrap();

    let state = extractor.state_stack.current();
    assert!(state.stroke_color_cmyk.is_some());
}

#[test]
fn test_set_stroke_color_separation() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetStrokeColorSpace {
            name: "Separation".to_string(),
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::SetStrokeColor {
            components: vec![0.6],
        })
        .unwrap();

    let state = extractor.state_stack.current();
    // gray = 1.0 - 0.6 = 0.4
    assert!((state.stroke_color_rgb.0 - 0.4).abs() < 0.01);
}

#[test]
fn test_set_stroke_color_devicen_cmyk() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetStrokeColorSpace {
            name: "DeviceN".to_string(),
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::SetStrokeColor {
            components: vec![0.1, 0.2, 0.3, 0.4],
        })
        .unwrap();

    let state = extractor.state_stack.current();
    assert!(state.stroke_color_cmyk.is_some());
}

#[test]
fn test_set_stroke_color_devicen_single() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetStrokeColorSpace {
            name: "DeviceN".to_string(),
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::SetStrokeColor {
            components: vec![0.5],
        })
        .unwrap();

    let state = extractor.state_stack.current();
    assert!((state.stroke_color_rgb.0 - 0.5).abs() < 0.01);
}

#[test]
fn test_set_stroke_color_cal_rgb() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetStrokeColorSpace {
            name: "CalRGB".to_string(),
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::SetStrokeColor {
            components: vec![0.5, 0.6, 0.7],
        })
        .unwrap();

    let state = extractor.state_stack.current();
    assert!((state.stroke_color_rgb.0 - 0.5).abs() < 0.01);
}

#[test]
fn test_set_stroke_color_cal_gray() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetStrokeColorSpace {
            name: "CalGray".to_string(),
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::SetStrokeColor {
            components: vec![0.9],
        })
        .unwrap();

    let state = extractor.state_stack.current();
    assert!((state.stroke_color_rgb.0 - 0.9).abs() < 0.01);
}

#[test]
fn test_set_stroke_color_unknown() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetStrokeColorSpace {
            name: "UnknownCS".to_string(),
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::SetStrokeColor {
            components: vec![0.5],
        })
        .unwrap();
    // Should not panic
}

// ========================================================================
// COVERAGE TESTS: SetFillColorN / SetStrokeColorN
// ========================================================================

#[test]
fn test_set_fill_color_n_with_pattern() {
    let mut extractor = TextExtractor::new();
    // Pattern color space with name
    extractor
        .execute_operator_public(Operator::SetFillColorN {
            components: vec![],
            name: Some(Box::new("P1".to_string())),
        })
        .unwrap();
    // Should not panic (pattern ignored)
}

#[test]
fn test_set_fill_color_n_without_pattern_gray() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetFillColorSpace {
            name: "DeviceGray".to_string(),
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::SetFillColorN {
            components: vec![0.3],
            name: None,
        })
        .unwrap();

    let state = extractor.state_stack.current();
    assert!((state.fill_color_rgb.0 - 0.3).abs() < 0.01);
}

#[test]
fn test_set_fill_color_n_without_pattern_rgb() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetFillColorSpace {
            name: "DeviceRGB".to_string(),
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::SetFillColorN {
            components: vec![0.1, 0.2, 0.3],
            name: None,
        })
        .unwrap();

    let state = extractor.state_stack.current();
    assert!((state.fill_color_rgb.0 - 0.1).abs() < 0.01);
}

#[test]
fn test_set_fill_color_n_lab() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetFillColorSpace {
            name: "Lab".to_string(),
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::SetFillColorN {
            components: vec![80.0, 0.0, 0.0],
            name: None,
        })
        .unwrap();

    let state = extractor.state_stack.current();
    assert!((state.fill_color_rgb.0 - 0.8).abs() < 0.01);
}

#[test]
fn test_set_fill_color_n_cmyk() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetFillColorSpace {
            name: "DeviceCMYK".to_string(),
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::SetFillColorN {
            components: vec![0.0, 0.0, 0.0, 0.0],
            name: None,
        })
        .unwrap();

    let state = extractor.state_stack.current();
    // White (no ink)
    assert!((state.fill_color_rgb.0 - 1.0).abs() < 0.01);
}

#[test]
fn test_set_fill_color_n_iccbased() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetFillColorSpace {
            name: "ICCBased".to_string(),
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::SetFillColorN {
            components: vec![0.5, 0.6, 0.7],
            name: None,
        })
        .unwrap();

    let state = extractor.state_stack.current();
    assert!((state.fill_color_rgb.0 - 0.5).abs() < 0.01);
}

#[test]
fn test_set_fill_color_n_iccbased_gray() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetFillColorSpace {
            name: "ICCBased".to_string(),
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::SetFillColorN {
            components: vec![0.9],
            name: None,
        })
        .unwrap();

    let state = extractor.state_stack.current();
    assert!((state.fill_color_rgb.0 - 0.9).abs() < 0.01);
}

#[test]
fn test_set_fill_color_n_iccbased_cmyk() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetFillColorSpace {
            name: "ICCBased".to_string(),
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::SetFillColorN {
            components: vec![0.1, 0.2, 0.3, 0.4],
            name: None,
        })
        .unwrap();

    let state = extractor.state_stack.current();
    assert!(state.fill_color_cmyk.is_some());
}

#[test]
fn test_set_fill_color_n_separation() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetFillColorSpace {
            name: "Separation".to_string(),
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::SetFillColorN {
            components: vec![0.4],
            name: None,
        })
        .unwrap();

    let state = extractor.state_stack.current();
    assert!((state.fill_color_rgb.0 - 0.6).abs() < 0.01);
}

#[test]
fn test_set_fill_color_n_devicen() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetFillColorSpace {
            name: "DeviceN".to_string(),
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::SetFillColorN {
            components: vec![0.1, 0.2, 0.3, 0.4],
            name: None,
        })
        .unwrap();

    let state = extractor.state_stack.current();
    assert!(state.fill_color_cmyk.is_some());
}

#[test]
fn test_set_fill_color_n_devicen_single() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetFillColorSpace {
            name: "DeviceN".to_string(),
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::SetFillColorN {
            components: vec![0.2],
            name: None,
        })
        .unwrap();

    let state = extractor.state_stack.current();
    assert!((state.fill_color_rgb.0 - 0.8).abs() < 0.01);
}

#[test]
fn test_set_stroke_color_n_with_pattern() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetStrokeColorN {
            components: vec![],
            name: Some(Box::new("P2".to_string())),
        })
        .unwrap();
    // Should not panic
}

#[test]
fn test_set_stroke_color_n_gray() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetStrokeColorSpace {
            name: "DeviceGray".to_string(),
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::SetStrokeColorN {
            components: vec![0.6],
            name: None,
        })
        .unwrap();

    let state = extractor.state_stack.current();
    assert!((state.stroke_color_rgb.0 - 0.6).abs() < 0.01);
}

#[test]
fn test_set_stroke_color_n_rgb() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetStrokeColorSpace {
            name: "DeviceRGB".to_string(),
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::SetStrokeColorN {
            components: vec![0.8, 0.7, 0.6],
            name: None,
        })
        .unwrap();

    let state = extractor.state_stack.current();
    assert!((state.stroke_color_rgb.0 - 0.8).abs() < 0.01);
}

#[test]
fn test_set_stroke_color_n_lab() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetStrokeColorSpace {
            name: "Lab".to_string(),
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::SetStrokeColorN {
            components: vec![60.0, 0.0, 0.0],
            name: None,
        })
        .unwrap();

    let state = extractor.state_stack.current();
    assert!((state.stroke_color_rgb.0 - 0.6).abs() < 0.01);
}

#[test]
fn test_set_stroke_color_n_cmyk() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetStrokeColorSpace {
            name: "DeviceCMYK".to_string(),
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::SetStrokeColorN {
            components: vec![0.0, 0.0, 1.0, 0.0], // yellow
            name: None,
        })
        .unwrap();

    let state = extractor.state_stack.current();
    assert!(state.stroke_color_cmyk.is_some());
}

#[test]
fn test_set_stroke_color_n_iccbased_rgb() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetStrokeColorSpace {
            name: "ICCBased".to_string(),
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::SetStrokeColorN {
            components: vec![0.2, 0.3, 0.4],
            name: None,
        })
        .unwrap();

    let state = extractor.state_stack.current();
    assert!((state.stroke_color_rgb.0 - 0.2).abs() < 0.01);
}

#[test]
fn test_set_stroke_color_n_iccbased_gray() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetStrokeColorSpace {
            name: "ICCBased".to_string(),
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::SetStrokeColorN {
            components: vec![0.5],
            name: None,
        })
        .unwrap();

    let state = extractor.state_stack.current();
    assert!((state.stroke_color_rgb.0 - 0.5).abs() < 0.01);
}

#[test]
fn test_set_stroke_color_n_iccbased_cmyk() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetStrokeColorSpace {
            name: "ICCBased".to_string(),
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::SetStrokeColorN {
            components: vec![0.1, 0.2, 0.3, 0.4],
            name: None,
        })
        .unwrap();

    let state = extractor.state_stack.current();
    assert!(state.stroke_color_cmyk.is_some());
}

#[test]
fn test_set_stroke_color_n_separation() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetStrokeColorSpace {
            name: "Separation".to_string(),
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::SetStrokeColorN {
            components: vec![1.0],
            name: None,
        })
        .unwrap();

    let state = extractor.state_stack.current();
    assert!((state.stroke_color_rgb.0 - 0.0).abs() < 0.01);
}

#[test]
fn test_set_stroke_color_n_devicen_cmyk() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetStrokeColorSpace {
            name: "DeviceN".to_string(),
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::SetStrokeColorN {
            components: vec![0.5, 0.5, 0.5, 0.5],
            name: None,
        })
        .unwrap();

    let state = extractor.state_stack.current();
    assert!(state.stroke_color_cmyk.is_some());
}

#[test]
fn test_set_stroke_color_n_devicen_single() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetStrokeColorSpace {
            name: "DeviceN".to_string(),
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::SetStrokeColorN {
            components: vec![0.1],
            name: None,
        })
        .unwrap();

    let state = extractor.state_stack.current();
    assert!((state.stroke_color_rgb.0 - 0.9).abs() < 0.01);
}

// ========================================================================
// REGRESSION: named / unknown color space references
// ========================================================================

/// Named color space reference like "Cs1" should fall back by component
/// count rather than emitting a warn! (regression: warn spam on PDFs
/// with ICCBased color spaces registered under user-defined names).
#[test]
fn test_named_fill_color_space_fallback_gray() {
    let mut e = TextExtractor::new();
    e.execute_operator_public(Operator::SetFillColorSpace {
        name: "Cs1".to_string(),
    })
    .unwrap();
    e.execute_operator_public(Operator::SetFillColor {
        components: vec![0.4],
    })
    .unwrap();
    let state = e.state_stack.current();
    let (r, g, b) = state.fill_color_rgb;
    assert!((r - 0.4).abs() < 0.01 && (g - 0.4).abs() < 0.01 && (b - 0.4).abs() < 0.01);
}

#[test]
fn test_named_fill_color_space_fallback_rgb() {
    let mut e = TextExtractor::new();
    e.execute_operator_public(Operator::SetFillColorSpace {
        name: "Cs2".to_string(),
    })
    .unwrap();
    e.execute_operator_public(Operator::SetFillColor {
        components: vec![0.1, 0.2, 0.3],
    })
    .unwrap();
    let state = e.state_stack.current();
    assert!((state.fill_color_rgb.0 - 0.1).abs() < 0.01);
    assert!((state.fill_color_rgb.1 - 0.2).abs() < 0.01);
    assert!((state.fill_color_rgb.2 - 0.3).abs() < 0.01);
}

#[test]
fn test_named_fill_color_space_fallback_cmyk() {
    let mut e = TextExtractor::new();
    e.execute_operator_public(Operator::SetFillColorSpace {
        name: "Cs3".to_string(),
    })
    .unwrap();
    e.execute_operator_public(Operator::SetFillColor {
        components: vec![0.0, 0.0, 0.0, 0.5],
    })
    .unwrap();
    let state = e.state_stack.current();
    assert!(state.fill_color_cmyk.is_some());
}

#[test]
fn test_named_stroke_color_space_fallback_rgb() {
    let mut e = TextExtractor::new();
    e.execute_operator_public(Operator::SetStrokeColorSpace {
        name: "Cs1".to_string(),
    })
    .unwrap();
    e.execute_operator_public(Operator::SetStrokeColor {
        components: vec![0.5, 0.6, 0.7],
    })
    .unwrap();
    let state = e.state_stack.current();
    assert!((state.stroke_color_rgb.0 - 0.5).abs() < 0.01);
    assert!((state.stroke_color_rgb.1 - 0.6).abs() < 0.01);
    assert!((state.stroke_color_rgb.2 - 0.7).abs() < 0.01);
}

#[test]
fn test_a_stroke_space_named_lab_converts_by_its_own_definition() {
    use std::collections::HashMap;
    // A resource merely named `Lab`, defined as a Lab space: L* 50, a* 80,
    // b* 60 is a strong red, not the grey that L* alone would give.
    let lab = Object::Array(vec![
        Object::Name("Lab".to_string()),
        Object::Dictionary(HashMap::from([
            (
                "WhitePoint".to_string(),
                Object::Array(vec![Object::Real(0.9505), Object::Real(1.0), Object::Real(1.089)]),
            ),
            (
                "Range".to_string(),
                Object::Array(vec![
                    Object::Integer(-128),
                    Object::Integer(127),
                    Object::Integer(-128),
                    Object::Integer(127),
                ]),
            ),
        ])),
    ]);
    let resources = Object::Dictionary(HashMap::from([(
        "ColorSpace".to_string(),
        Object::Dictionary(HashMap::from([("Lab".to_string(), lab)])),
    )]));
    let mut e = TextExtractor::new();
    e.set_resources(resources);
    e.execute_operator_public(Operator::SetStrokeColorSpace {
        name: "Lab".to_string(),
    })
    .unwrap();
    e.execute_operator_public(Operator::SetStrokeColor {
        components: vec![50.0, 80.0, 60.0],
    })
    .unwrap();
    let (r, g, b) = e.state_stack.current().stroke_color_rgb;
    assert!(r > g + 0.2 && r > b + 0.2, "red, not grey: ({r}, {g}, {b})");
    e.execute_operator_public(Operator::SetStrokeColorN {
        components: vec![50.0, -80.0, 60.0],
        name: None,
    })
    .unwrap();
    let (r, g, b) = e.state_stack.current().stroke_color_rgb;
    assert!(g > r + 0.2, "green, not grey: ({r}, {g}, {b})");
}

/// Sets the stroke colour `components` in the space `definition`, named
/// `name` in the page resources, and returns the stroke colour read back.
fn stroke_in_space(
    name: &str,
    definition: Object,
    components: Vec<f32>,
    via_n: bool,
) -> (f32, f32, f32) {
    use std::collections::HashMap;
    let resources = Object::Dictionary(HashMap::from([(
        "ColorSpace".to_string(),
        Object::Dictionary(HashMap::from([(name.to_string(), definition)])),
    )]));
    let mut e = TextExtractor::new();
    e.set_resources(resources);
    e.execute_operator_public(Operator::SetStrokeColorSpace {
        name: name.to_string(),
    })
    .unwrap();
    let op = if via_n {
        Operator::SetStrokeColorN {
            components,
            name: None,
        }
    } else {
        Operator::SetStrokeColor { components }
    };
    e.execute_operator_public(op).unwrap();
    e.state_stack.current().stroke_color_rgb
}

#[test]
fn test_a_stroke_lab_converts_by_its_definition_under_any_name() {
    use std::collections::HashMap;
    for name in ["F1", "Separation", "CS0", "ICCBased"] {
        for via_n in [false, true] {
            let lab = Object::Array(vec![
                Object::Name("Lab".to_string()),
                Object::Dictionary(HashMap::from([
                    (
                        "WhitePoint".to_string(),
                        Object::Array(vec![
                            Object::Real(0.9505),
                            Object::Real(1.0),
                            Object::Real(1.089),
                        ]),
                    ),
                    (
                        "Range".to_string(),
                        Object::Array(vec![
                            Object::Integer(-128),
                            Object::Integer(127),
                            Object::Integer(-128),
                            Object::Integer(127),
                        ]),
                    ),
                ])),
            ]);
            let (r, g, b) = stroke_in_space(name, lab, vec![50.0, 80.0, 60.0], via_n);
            assert!(r > g + 0.2 && r > b + 0.2, "{name} n={via_n}: red: ({r}, {g}, {b})");
        }
    }
}

#[test]
fn test_a_stroke_indexed_space_looks_its_palette_up_under_any_name() {
    for name in ["F1", "Lab", "Indexed", "CS0"] {
        for via_n in [false, true] {
            let indexed = Object::Array(vec![
                Object::Name("Indexed".to_string()),
                Object::Name("DeviceRGB".to_string()),
                Object::Integer(1),
                Object::String(vec![0xFF, 0x00, 0x00, 0x00, 0x00, 0xFF]),
            ]);
            let (r, g, b) = stroke_in_space(name, indexed.clone(), vec![0.0], via_n);
            assert!(r > 0.8 && g < 0.2 && b < 0.2, "{name} n={via_n}: entry 0: ({r}, {g}, {b})");
            let (r, g, b) = stroke_in_space(name, indexed, vec![1.0], via_n);
            assert!(b > 0.8 && r < 0.2 && g < 0.2, "{name} n={via_n}: entry 1: ({r}, {g}, {b})");
        }
    }
}

#[test]
fn test_a_stroke_device_space_uses_its_components_under_any_name() {
    for name in ["F1", "Lab", "CS0"] {
        let (r, g, b) = stroke_in_space(
            name,
            Object::Name("DeviceRGB".to_string()),
            vec![0.2, 0.4, 0.6],
            false,
        );
        assert!((r - 0.2).abs() < 0.01 && (g - 0.4).abs() < 0.01 && (b - 0.6).abs() < 0.01);
    }
}

// ========================================================================
// COVERAGE TESTS: Line style & misc operators
// ========================================================================

#[test]
fn test_set_line_cap() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetLineCap { cap_style: 2 })
        .unwrap();
    assert_eq!(extractor.state_stack.current().line_cap, 2);
}

#[test]
fn test_set_line_join() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetLineJoin { join_style: 1 })
        .unwrap();
    assert_eq!(extractor.state_stack.current().line_join, 1);
}

#[test]
fn test_set_miter_limit() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetMiterLimit { limit: 5.0 })
        .unwrap();
    assert!((extractor.state_stack.current().miter_limit - 5.0).abs() < 0.01);
}

#[test]
fn test_set_rendering_intent() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetRenderingIntent {
            intent: "RelativeColorimetric".to_string(),
        })
        .unwrap();
    assert_eq!(extractor.state_stack.current().rendering_intent, "RelativeColorimetric");
}

#[test]
fn test_set_flatness() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetFlatness { tolerance: 0.5 })
        .unwrap();
    assert!((extractor.state_stack.current().flatness - 0.5).abs() < 0.01);
}

#[test]
fn test_set_ext_gstate() {
    let mut extractor = TextExtractor::new();
    // Should not panic, just logs debug info
    extractor
        .execute_operator_public(Operator::SetExtGState {
            dict_name: "GS1".to_string(),
        })
        .unwrap();
}

#[test]
fn test_paint_shading() {
    let mut extractor = TextExtractor::new();
    // Should not panic, just logs debug info
    extractor
        .execute_operator_public(Operator::PaintShading {
            name: "sh1".to_string(),
        })
        .unwrap();
}

#[test]
fn test_inline_image_operator() {
    let mut extractor = TextExtractor::new();
    let mut dict = HashMap::new();
    dict.insert("W".to_string(), Object::Integer(100));
    dict.insert("H".to_string(), Object::Integer(50));
    extractor
        .execute_operator_public(Operator::InlineImage {
            dict: Box::new(dict),
            data: vec![0u8; 100],
        })
        .unwrap();
    // Should not panic and not produce text
}

#[test]
fn test_inline_image_no_dimensions() {
    let mut extractor = TextExtractor::new();
    let dict = HashMap::new(); // no W/H
    extractor
        .execute_operator_public(Operator::InlineImage {
            dict: Box::new(dict),
            data: vec![0u8; 10],
        })
        .unwrap();
}

#[test]
fn test_is_pictographic_ranges() {
    assert!(is_pictographic('📄'));
    assert!(is_pictographic('✅'));
    assert!(!is_pictographic('A'));
    assert!(!is_pictographic('→')); // arrow excluded (math/symbol text)
    assert!(!is_pictographic('5'));
}

#[test]
fn test_should_insert_space_emoji_letter_boundary() {
    let config = SpanMergingConfig::default();
    let fonts = HashMap::new();
    // The real case: a wide emoji glyph abuts the next
    // token, so the gap is exactly 0. The space must still be kept.
    let decision0 = should_insert_space(
        "📄", "README", 0.0, 12.0, "F1", &fonts, false, &config, None, None, 12.0, 12.0,
    );
    assert!(
        decision0.insert_space,
        "emoji→letter with a zero (abutting) gap must keep space"
    );

    // A positive gap also keeps it.
    let decision = should_insert_space(
        "📄", "README", 0.5, 12.0, "F1", &fonts, false, &config, None, None, 12.0, 12.0,
    );
    assert!(decision.insert_space, "emoji→letter with a positive gap keeps the space");

    // A combined emoji sequence (next char is another pictograph, not a
    // letter) must NOT be forced into a space by this rule.
    let combined = should_insert_space(
        "📄", "📄", 0.0, 12.0, "F1", &fonts, false, &config, None, None, 12.0, 12.0,
    );
    assert!(!combined.insert_space, "emoji→emoji must not be forced into a space");
}

// ========================================================================
// COVERAGE TESTS: Line break detection
// ========================================================================

#[test]
fn test_line_break_different_column() {
    let config = SpanMergingConfig::default();
    let fonts = HashMap::new();

    // prev and next at very different X positions (different columns)
    let prev_bbox = Rect::new(50.0, 700.0, 200.0, 12.0);
    let next_bbox = Rect::new(400.0, 680.0, 200.0, 12.0);

    let _decision = should_insert_space(
        "end",
        "start",
        0.0,
        12.0,
        "F1",
        &fonts,
        false,
        &config,
        Some(&prev_bbox),
        Some(&next_bbox),
        12.0,
        12.0,
    );
    // Different column - should not trigger same_column line break path
    // The default no space path should apply
}

#[test]
fn test_line_break_not_triggered_small_vertical_gap() {
    let config = SpanMergingConfig::default();
    let fonts = HashMap::new();

    // Small vertical gap - not a line break
    let prev_bbox = Rect::new(100.0, 700.0, 200.0, 12.0);
    let next_bbox = Rect::new(100.0, 699.0, 200.0, 12.0);

    let _decision = should_insert_space(
        "word",
        "next",
        0.0,
        12.0,
        "F1",
        &fonts,
        false,
        &config,
        Some(&prev_bbox),
        Some(&next_bbox),
        12.0,
        12.0,
    );
    // Small vertical gap should not trigger line break
}

// ========================================================================
// COVERAGE TESTS: WordBoundary tiebreaker path
// ========================================================================

#[test]
fn test_should_insert_space_tiebreaker_with_bboxes() {
    let config = SpanMergingConfig::default();
    let fonts = HashMap::new();

    let prev_bbox = Rect::new(100.0, 700.0, 50.0, 12.0);
    let next_bbox = Rect::new(155.0, 700.0, 50.0, 12.0);

    // TJ triggered but gap does not suggest space (conflict)
    // Should go through tiebreaker
    let _decision = should_insert_space(
        "word",
        "next",
        1.0,
        12.0,
        "F1",
        &fonts,
        true,
        &config,
        Some(&prev_bbox),
        Some(&next_bbox),
        12.0,
        12.0,
    );
    // Result depends on WordBoundaryDetector
}

#[test]
fn test_should_insert_space_geometric_only_conflict() {
    let config = SpanMergingConfig::default();
    let fonts = HashMap::new();

    let prev_bbox = Rect::new(100.0, 700.0, 50.0, 12.0);
    let next_bbox = Rect::new(155.0, 700.0, 50.0, 12.0);

    // No TJ but gap suggests space (conflict with no TJ)
    let _decision = should_insert_space(
        "word",
        "next",
        5.0,
        12.0,
        "F1",
        &fonts,
        false,
        &config,
        Some(&prev_bbox),
        Some(&next_bbox),
        12.0,
        12.0,
    );
    // Geometric alone - should go through tiebreaker path
}

// ========================================================================
// COVERAGE TESTS: Font-aware spacing in should_insert_space
// ========================================================================

// ── spec-aligned gap correction (§9.4.4): the fallback-width
//    inflation that splits "SalesForce" → "SalesF orce" is only applied
//    when glyphs actually overlap (raw_gap < 0), per corrected_space_gap ──

/// Adjacent glyphs (raw_gap == 0) on a fallback-width font must NOT be
/// inflated into a phantom gap — this is the "SalesF"+"orce" case. The
/// reported gap stays 0 so no spurious word space is inserted.
#[test]
fn test_corrected_space_gap_no_inflation_when_adjacent() {
    // raw_gap 0.0, unreliable widths, non-empty: must stay 0.0.
    assert_eq!(corrected_space_gap(0.0, false, 34.23, false), 0.0);
    // small positive raw gap (academic "XGBoostX"+"provides") untouched.
    assert_eq!(corrected_space_gap(0.47, false, 50.0, false), 0.47);
}

/// A gap between two ideographs or kana is letter-spacing, even with a
/// TJ offset behind it; Hangul and Latin keep the threshold of the
/// font's space glyph.
#[test]
fn test_letter_spacing_between_ideographs_is_not_a_word_space() {
    let fonts = std::collections::HashMap::new();
    let config = SpanMergingConfig::default();
    let decide = |a: &str, b: &str, gap: f32, tj: bool| {
        should_insert_space(a, b, gap, 7.0, "F0", &fonts, tj, &config, None, None, 7.0, 7.0)
            .insert_space
    };
    assert!(!decide("流", "体", 2.0, false));
    assert!(!decide("流", "体", 5.0, true));
    assert!(!decide("あ", "っ", 3.4, false));
    assert!(!decide("た", "。", 2.0, false));
    assert!(!decide("学", "を", 2.0, false));
    assert!(decide("会", "JSME", 2.0, false), "only between two such characters");
    assert!(decide("한", "국", 2.0, false), "Korean has word spaces");
    assert!(decide("word", "next", 2.0, false));
    assert!(is_spaceless_script_char('、') && !is_spaceless_script_char('\u{3000}'));
    assert!(!is_spaceless_script_char('가') && !is_spaceless_script_char('a'));
}

#[test]
fn test_strip_cjk_digit_boundary_spaces() {
    // A space between a CJK ideograph and an embedded number is dropped at
    // both ends; the number itself is preserved.
    assert_eq!(strip_cjk_digit_boundary_spaces("公元前 1000 年"), "公元前1000年");
    assert_eq!(strip_cjk_digit_boundary_spaces("追溯至 10,000 年前"), "追溯至10,000年前");
    // Works for Japanese ideographs/kana too.
    assert_eq!(strip_cjk_digit_boundary_spaces("西暦 2024 年"), "西暦2024年");
    // Korean (Hangul) is EXCLUDED — Korean uses inter-word spaces, so a
    // space between a syllable and a number is a real word boundary and
    // must be preserved ("14 예" = "14 cases", "7 예중").
    assert_eq!(strip_cjk_digit_boundary_spaces("약 1 만년"), "약 1 만년");
    assert_eq!(strip_cjk_digit_boundary_spaces("기질은 14 예에서"), "기질은 14 예에서");
    // Legitimate spacing is preserved.
    assert_eq!(strip_cjk_digit_boundary_spaces("貓 通常"), "貓 通常"); // CJK↔CJK
    assert_eq!(strip_cjk_digit_boundary_spaces("catus 펠리스"), "catus 펠리스"); // letter↔CJK
    assert_eq!(strip_cjk_digit_boundary_spaces("10 000"), "10 000"); // digit↔digit
    assert_eq!(strip_cjk_digit_boundary_spaces("page 12 of 30"), "page 12 of 30"); // Latin
                                                                                   // No-op fast path.
    assert_eq!(strip_cjk_digit_boundary_spaces("中文"), "中文");

    // Brackets hug their content: a space between a CJK/Hangul character and
    // an adjacent bracket is a layout artifact, dropped on both sides and
    // for both ASCII paren/square/brace shapes.
    assert_eq!(strip_cjk_digit_boundary_spaces("고양이 (학명"), "고양이(학명"); // Hangul→(
    assert_eq!(strip_cjk_digit_boundary_spaces("카투스 [*]) 는"), "카투스[*])는"); // Hangul→[ , )→Hangul
    assert_eq!(strip_cjk_digit_boundary_spaces("漢字 (注)"), "漢字(注)"); // CJK↔paren
                                                                          // A space between Latin and a bracket is left alone (English may write
                                                                          // "study (note)" with a space).
    assert_eq!(strip_cjk_digit_boundary_spaces("study (note)"), "study (note)");
}

/// A table's cell gap between an ideograph and a figure is marked and
/// outlives the spacing normalisation and the strip; a single space in a
/// cell is not marked, and neither is a gap between two words of a script.
#[test]
fn test_a_cell_gap_between_an_ideograph_and_a_figure_outlives_the_strip() {
    let marked = mark_cjk_digit_cell_gaps("股票    1133.60  22.16\n现金 225   4.40  收入");
    assert_eq!(marked, format!("股票{CELL_GAP}1133.60  22.16\n现金 225   4.40{CELL_GAP}收入"));
    let normalised =
        crate::converters::whitespace::cleanup_plain_text_with_words(&marked, false, None);
    let stripped = restore_cell_gaps(&strip_cjk_digit_boundary_spaces(&normalised));
    assert_eq!(stripped, "股票 1133.60 22.16\n现金225 4.40 收入");
    assert_eq!(mark_cjk_digit_cell_gaps("收入  支出"), "收入  支出");
    assert_eq!(mark_cjk_digit_cell_gaps("12  34"), "12  34");
    assert_eq!(
        mark_cjk_digit_cell_gaps("计数(WBC)  仪器法"),
        format!("计数(WBC){CELL_GAP}仪器法")
    );
    assert_eq!(restore_cell_gaps(&format!("a {CELL_GAP}  b{CELL_GAP}c")), "a b c");
}

#[test]
fn test_strip_prime_decimal_boundary_spaces() {
    // Artifact space between the prime and the decimal point is dropped.
    assert_eq!(
        strip_prime_decimal_boundary_spaces("0\u{2032}\u{2032} .28"),
        "0\u{2032}\u{2032}.28"
    );
    // Artifact space between the prime's decimal point and its digits.
    assert_eq!(
        strip_prime_decimal_boundary_spaces("0\u{2032}\u{2032}. 28"),
        "0\u{2032}\u{2032}.28"
    );
    // Single prime and double-prime (U+2033) both handled.
    assert_eq!(strip_prime_decimal_boundary_spaces("1\u{2032}.47"), "1\u{2032}.47"); // already tight: no-op
    assert_eq!(strip_prime_decimal_boundary_spaces("12\u{2033} .5"), "12\u{2033}.5");
    // Feet-and-inches keeps its space: prime → DIGIT (not a decimal point).
    assert_eq!(
        strip_prime_decimal_boundary_spaces("5\u{2032} 6\u{2033}"),
        "5\u{2032} 6\u{2033}"
    );
    // A prime ending a sentence followed by prose is untouched (next not . / digit).
    assert_eq!(strip_prime_decimal_boundary_spaces("see 3\u{2032} and"), "see 3\u{2032} and");
    // A lone decimal with no preceding prime is untouched.
    assert_eq!(strip_prime_decimal_boundary_spaces("v1. 0 release"), "v1. 0 release");
    // No-op fast path.
    assert_eq!(
        strip_prime_decimal_boundary_spaces("0\u{2032}\u{2032}.28"),
        "0\u{2032}\u{2032}.28"
    );
}

/// Overlap (raw_gap < 0) on a fallback-width font IS corrected — this is
/// the reported case where the 0.55 em fallback over-reports
/// width and swallows a real word gap. The correction lifts the gap.
#[test]
fn test_corrected_space_gap_corrects_overlap() {
    // raw_gap -2.0, width 30 → -2.0 + 30*(1 - 1/1.22) ≈ -2.0 + 5.41 = 3.41
    let g = corrected_space_gap(-2.0, false, 30.0, false);
    assert!(g > 0.0, "overlap on fallback-width font must be lifted positive, got {g}");
}

/// Reliable-width fonts (explicit /Widths) are never corrected — the
/// bbox gap is authoritative regardless of sign.
#[test]
fn test_corrected_space_gap_reliable_widths_untouched() {
    assert_eq!(corrected_space_gap(-2.0, true, 30.0, false), -2.0);
    assert_eq!(corrected_space_gap(5.0, true, 30.0, false), 5.0);
}

// ========================================================================
// COVERAGE TESTS: SpanMergingConfig builder variants
// ========================================================================

// ========================================================================
// COVERAGE TESTS: Fallback char to unicode (more symbols)
// ========================================================================

#[test]
fn test_fallback_quotation_marks() {
    assert_eq!(fallback_char_to_unicode(0x2018), "\u{2018}"); // Left single quote
    assert_eq!(fallback_char_to_unicode(0x2019), "\u{2019}"); // Right single quote
    assert_eq!(fallback_char_to_unicode(0x201C), "\u{201C}"); // Left double quote
    assert_eq!(fallback_char_to_unicode(0x201D), "\u{201D}"); // Right double quote
}

#[test]
fn test_fallback_math_extended() {
    assert_eq!(fallback_char_to_unicode(0x00F7), "\u{00F7}"); // Division
    assert_eq!(fallback_char_to_unicode(0x2202), "\u{2202}"); // Partial diff
    assert_eq!(fallback_char_to_unicode(0x2207), "\u{2207}"); // Nabla
    assert_eq!(fallback_char_to_unicode(0x220F), "\u{220F}"); // Product
    assert_eq!(fallback_char_to_unicode(0x2261), "\u{2261}"); // Identical
    assert_eq!(fallback_char_to_unicode(0x2248), "\u{2248}"); // Almost equal
}

#[test]
fn test_fallback_set_theory() {
    assert_eq!(fallback_char_to_unicode(0x2282), "\u{2282}"); // Subset
    assert_eq!(fallback_char_to_unicode(0x2283), "\u{2283}"); // Superset
    assert_eq!(fallback_char_to_unicode(0x2286), "\u{2286}"); // Subset or equal
    assert_eq!(fallback_char_to_unicode(0x2287), "\u{2287}"); // Superset or equal
    assert_eq!(fallback_char_to_unicode(0x2208), "\u{2208}"); // Element of
    assert_eq!(fallback_char_to_unicode(0x2209), "\u{2209}"); // Not element
    assert_eq!(fallback_char_to_unicode(0x2200), "\u{2200}"); // For all
    assert_eq!(fallback_char_to_unicode(0x2203), "\u{2203}"); // There exists
    assert_eq!(fallback_char_to_unicode(0x2205), "\u{2205}"); // Empty set
}

#[test]
fn test_fallback_logic() {
    assert_eq!(fallback_char_to_unicode(0x2227), "\u{2227}"); // Logical and
    assert_eq!(fallback_char_to_unicode(0x2228), "\u{2228}"); // Logical or
    assert_eq!(fallback_char_to_unicode(0x00AC), "\u{00AC}"); // Not
}

#[test]
fn test_fallback_arrows() {
    assert_eq!(fallback_char_to_unicode(0x2192), "\u{2192}"); // Right arrow
    assert_eq!(fallback_char_to_unicode(0x2190), "\u{2190}"); // Left arrow
    assert_eq!(fallback_char_to_unicode(0x2194), "\u{2194}"); // Left right arrow
    assert_eq!(fallback_char_to_unicode(0x21D2), "\u{21D2}"); // Double right
    assert_eq!(fallback_char_to_unicode(0x21D4), "\u{21D4}"); // Double left-right
}

#[test]
fn test_fallback_greek_lowercase_extended() {
    assert_eq!(fallback_char_to_unicode(0x03B5), "\u{03B5}"); // epsilon
    assert_eq!(fallback_char_to_unicode(0x03B6), "\u{03B6}"); // zeta
    assert_eq!(fallback_char_to_unicode(0x03B7), "\u{03B7}"); // eta
    assert_eq!(fallback_char_to_unicode(0x03B9), "\u{03B9}"); // iota
    assert_eq!(fallback_char_to_unicode(0x03BA), "\u{03BA}"); // kappa
    assert_eq!(fallback_char_to_unicode(0x03BB), "\u{03BB}"); // lambda
    assert_eq!(fallback_char_to_unicode(0x03BC), "\u{03BC}"); // mu
    assert_eq!(fallback_char_to_unicode(0x03BD), "\u{03BD}"); // nu
    assert_eq!(fallback_char_to_unicode(0x03BE), "\u{03BE}"); // xi
    assert_eq!(fallback_char_to_unicode(0x03BF), "\u{03BF}"); // omicron
    assert_eq!(fallback_char_to_unicode(0x03C1), "\u{03C1}"); // rho
    assert_eq!(fallback_char_to_unicode(0x03C2), "\u{03C2}"); // final sigma
    assert_eq!(fallback_char_to_unicode(0x03C3), "\u{03C3}"); // sigma
    assert_eq!(fallback_char_to_unicode(0x03C4), "\u{03C4}"); // tau
    assert_eq!(fallback_char_to_unicode(0x03C5), "\u{03C5}"); // upsilon
    assert_eq!(fallback_char_to_unicode(0x03C6), "\u{03C6}"); // phi
    assert_eq!(fallback_char_to_unicode(0x03C7), "\u{03C7}"); // chi
    assert_eq!(fallback_char_to_unicode(0x03C8), "\u{03C8}"); // psi
}

#[test]
fn test_fallback_greek_uppercase_extended() {
    assert_eq!(fallback_char_to_unicode(0x0391), "\u{0391}"); // Alpha
    assert_eq!(fallback_char_to_unicode(0x0392), "\u{0392}"); // Beta
    assert_eq!(fallback_char_to_unicode(0x0394), "\u{0394}"); // Delta
    assert_eq!(fallback_char_to_unicode(0x0395), "\u{0395}"); // Epsilon
    assert_eq!(fallback_char_to_unicode(0x0396), "\u{0396}"); // Zeta
    assert_eq!(fallback_char_to_unicode(0x0397), "\u{0397}"); // Eta
    assert_eq!(fallback_char_to_unicode(0x0398), "\u{0398}"); // Theta
    assert_eq!(fallback_char_to_unicode(0x0399), "\u{0399}"); // Iota
    assert_eq!(fallback_char_to_unicode(0x039A), "\u{039A}"); // Kappa
    assert_eq!(fallback_char_to_unicode(0x039B), "\u{039B}"); // Lambda
    assert_eq!(fallback_char_to_unicode(0x039C), "\u{039C}"); // Mu
    assert_eq!(fallback_char_to_unicode(0x039D), "\u{039D}"); // Nu
    assert_eq!(fallback_char_to_unicode(0x039E), "\u{039E}"); // Xi
    assert_eq!(fallback_char_to_unicode(0x039F), "\u{039F}"); // Omicron
    assert_eq!(fallback_char_to_unicode(0x03A0), "\u{03A0}"); // Pi
    assert_eq!(fallback_char_to_unicode(0x03A1), "\u{03A1}"); // Rho
    assert_eq!(fallback_char_to_unicode(0x03A3), "\u{03A3}"); // Sigma
    assert_eq!(fallback_char_to_unicode(0x03A4), "\u{03A4}"); // Tau
    assert_eq!(fallback_char_to_unicode(0x03A5), "\u{03A5}"); // Upsilon
    assert_eq!(fallback_char_to_unicode(0x03A6), "\u{03A6}"); // Phi
    assert_eq!(fallback_char_to_unicode(0x03A7), "\u{03A7}"); // Chi
    assert_eq!(fallback_char_to_unicode(0x03A8), "\u{03A8}"); // Psi
}

#[test]
fn test_fallback_currency_extended() {
    assert_eq!(fallback_char_to_unicode(0x20A3), "\u{20A3}"); // Franc
    assert_eq!(fallback_char_to_unicode(0x20A4), "\u{20A4}"); // Lira
    assert_eq!(fallback_char_to_unicode(0x20A9), "\u{20A9}"); // Won
    assert_eq!(fallback_char_to_unicode(0x20AA), "\u{20AA}"); // Shekel
    assert_eq!(fallback_char_to_unicode(0x20AB), "\u{20AB}"); // Dong
    assert_eq!(fallback_char_to_unicode(0x20B9), "\u{20B9}"); // Rupee
}

// ========================================================================
// COVERAGE TESTS: decode_text_to_unicode edge cases
// ========================================================================

// ========================================================================
// COVERAGE TESTS: Color space resets
// ========================================================================

#[test]
fn test_set_fill_color_space_resets_color() {
    let mut extractor = TextExtractor::new();
    // Set RGB color first
    extractor
        .execute_operator_public(Operator::SetFillRgb {
            r: 1.0,
            g: 0.0,
            b: 0.0,
        })
        .unwrap();

    let state = extractor.state_stack.current();
    assert!((state.fill_color_rgb.0 - 1.0).abs() < 0.01);

    // Change color space should reset to black
    extractor
        .execute_operator_public(Operator::SetFillColorSpace {
            name: "DeviceGray".to_string(),
        })
        .unwrap();

    let state = extractor.state_stack.current();
    assert!((state.fill_color_rgb.0 - 0.0).abs() < 0.01);
    assert!(state.fill_color_cmyk.is_none());
}

#[test]
fn test_set_stroke_color_space_resets_color() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetStrokeRgb {
            r: 0.0,
            g: 1.0,
            b: 0.0,
        })
        .unwrap();

    extractor
        .execute_operator_public(Operator::SetStrokeColorSpace {
            name: "DeviceRGB".to_string(),
        })
        .unwrap();

    let state = extractor.state_stack.current();
    assert!((state.stroke_color_rgb.0 - 0.0).abs() < 0.01);
    assert!(state.stroke_color_cmyk.is_none());
}

// ========================================================================
// COVERAGE TESTS: CMYK color operators
// ========================================================================

#[test]
fn test_set_stroke_cmyk() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetStrokeCmyk {
            c: 1.0,
            m: 0.0,
            y: 0.0,
            k: 0.0,
        })
        .unwrap();

    // The colour is converted when a glyph reads it.
    assert!(is_stroke_not_converted(extractor.state_stack.current().stroke_color_rgb));
    extractor.resolve_stroke_colour();
    let state = extractor.state_stack.current();
    assert!(state.stroke_color_cmyk.is_some());
    // Cyan: R=0, G=1, B=1
    assert!((state.stroke_color_rgb.0 - 0.0).abs() < 0.01);
}

#[test]
fn test_set_stroke_gray() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetStrokeGray { gray: 0.7 })
        .unwrap();

    let state = extractor.state_stack.current();
    assert!((state.stroke_color_rgb.0 - 0.7).abs() < 0.01);
    assert!((state.stroke_color_rgb.1 - 0.7).abs() < 0.01);
    assert!((state.stroke_color_rgb.2 - 0.7).abs() < 0.01);
}

#[test]
fn test_set_stroke_rgb() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetStrokeRgb {
            r: 0.3,
            g: 0.6,
            b: 0.9,
        })
        .unwrap();

    let state = extractor.state_stack.current();
    assert!((state.stroke_color_rgb.0 - 0.3).abs() < 0.01);
    assert!((state.stroke_color_rgb.1 - 0.6).abs() < 0.01);
    assert!((state.stroke_color_rgb.2 - 0.9).abs() < 0.01);
}

// ========================================================================
// COVERAGE TESTS: CMYK to RGB edge cases
// ========================================================================

#[test]
fn test_cmyk_to_rgb_mixed() {
    let (r, g, b) = cmyk_to_rgb(0.5, 0.3, 0.1, 0.2);
    assert!((0.0..=1.0).contains(&r));
    assert!((0.0..=1.0).contains(&g));
    assert!((0.0..=1.0).contains(&b));
}

#[test]
fn test_cmyk_to_rgb_all_ones() {
    let (r, g, b) = cmyk_to_rgb(1.0, 1.0, 1.0, 1.0);
    assert!((r - 0.0).abs() < 0.01);
    assert!((g - 0.0).abs() < 0.01);
    assert!((b - 0.0).abs() < 0.01);
}

// ========================================================================
// COVERAGE TESTS: Content deduplication - content-based
// ========================================================================

#[test]
fn test_deduplicate_content_based() {
    let mut extractor = TextExtractor::new();
    extractor.spans = vec![
        TextSpan {
            provenance: None,
            snap_shift: 0.0,
            drawn_parts: Vec::new(),
            text_rise: 0.0,
            artifact_type: None,
            text: "Hello World".to_string(), // >= 5 chars
            bbox: Rect::new(100.0, 700.0, 60.0, 12.0),
            font_name: "F1".to_string(),
            font_size: 12.0,
            font_weight: FontWeight::Normal,
            color: Color::black(),
            mcid: None,
            mcid_scope: None,
            sequence: 0,
            bdc_seq: 0,
            split_boundary_before: false,
            offset_semantic: false,
            is_italic: false,
            is_monospace: false,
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
        },
        TextSpan {
            provenance: None,
            snap_shift: 0.0,
            drawn_parts: Vec::new(),
            text_rise: 0.0,
            artifact_type: None,
            text: "Hello World".to_string(), // Same text, overlapping position
            bbox: Rect::new(102.0, 700.0, 60.0, 12.0), // X within 5pt
            font_name: "F1".to_string(),
            font_size: 12.0,
            font_weight: FontWeight::Normal,
            color: Color::black(),
            mcid: None,
            mcid_scope: None,
            sequence: 1,
            bdc_seq: 0,
            split_boundary_before: false,
            offset_semantic: false,
            is_italic: false,
            is_monospace: false,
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
        },
    ];

    extractor.deduplicate_overlapping_spans();
    assert_eq!(extractor.spans.len(), 1, "Content duplicates should be removed");
}

#[test]
fn test_deduplicate_content_not_overlapping() {
    let mut extractor = TextExtractor::new();
    extractor.spans = vec![
        TextSpan {
            provenance: None,
            snap_shift: 0.0,
            drawn_parts: Vec::new(),
            text_rise: 0.0,
            artifact_type: None,
            text: "Hello World".to_string(),
            bbox: Rect::new(100.0, 700.0, 60.0, 12.0),
            font_name: "F1".to_string(),
            font_size: 12.0,
            font_weight: FontWeight::Normal,
            color: Color::black(),
            mcid: None,
            mcid_scope: None,
            sequence: 0,
            bdc_seq: 0,
            split_boundary_before: false,
            offset_semantic: false,
            is_italic: false,
            is_monospace: false,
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
        },
        TextSpan {
            provenance: None,
            snap_shift: 0.0,
            drawn_parts: Vec::new(),
            text_rise: 0.0,
            artifact_type: None,
            text: "Hello World".to_string(), // Same text but far apart
            bbox: Rect::new(500.0, 700.0, 60.0, 12.0), // X > 5pt difference
            font_name: "F1".to_string(),
            font_size: 12.0,
            font_weight: FontWeight::Normal,
            color: Color::black(),
            mcid: None,
            mcid_scope: None,
            sequence: 1,
            bdc_seq: 0,
            split_boundary_before: false,
            offset_semantic: false,
            is_italic: false,
            is_monospace: false,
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
        },
    ];

    extractor.deduplicate_overlapping_spans();
    assert_eq!(extractor.spans.len(), 2, "Non-overlapping content should not be deduped");
}

// ========================================================================
// COVERAGE TESTS: advance_position_for_string
// ========================================================================

#[test]
fn test_advance_position_no_font() {
    let mut extractor = TextExtractor::new();
    extractor.state_stack.current_mut().font_size = 12.0;
    extractor.state_stack.current_mut().horizontal_scaling = 100.0;

    let width = extractor.advance_position_for_string(b"Hello").unwrap();
    assert!(width > 0.0, "Width should be positive even without font");
}

#[test]
fn test_advance_position_with_word_space() {
    let mut extractor = TextExtractor::new();
    extractor.state_stack.current_mut().font_size = 12.0;
    extractor.state_stack.current_mut().horizontal_scaling = 100.0;
    extractor.state_stack.current_mut().word_space = 5.0;

    let width = extractor.advance_position_for_string(b"A B").unwrap();
    assert!(width > 0.0);
}

// ========================================================================
// COVERAGE TESTS: insert_space_as_span
// ========================================================================

#[test]
fn test_insert_space_as_span() {
    let mut extractor = TextExtractor::new();
    extractor.state_stack.current_mut().font_size = 12.0;
    extractor.state_stack.current_mut().horizontal_scaling = 100.0;
    extractor.state_stack.current_mut().font_name = Some("F1".to_string());

    let before = extractor.spans.len();
    extractor.insert_space_as_span().unwrap();
    assert_eq!(extractor.spans.len(), before + 1);
    assert_eq!(extractor.spans.last().unwrap().text, " ");
    assert!(extractor.spans.last().unwrap().offset_semantic);
}

// ========================================================================
// COVERAGE TESTS: calculate_average_glyph_width
// ========================================================================

// ========================================================================
// COVERAGE TESTS: Adaptive TJ threshold with justified text
// ========================================================================

#[test]
fn test_adaptive_threshold_with_justified_text() {
    let config = TextExtractionConfig {
        use_adaptive_tj_threshold: true,
        word_margin_ratio: 0.1,
        ..TextExtractionConfig::default()
    };
    let mut extractor = TextExtractor::with_config(config);
    extractor.state_stack.current_mut().font_size = 12.0;

    // Simulate justified text (high CV)
    for i in 0..100 {
        extractor
            .tj_offset_history
            .push(if i % 2 == 0 { -50.0 } else { -200.0 });
    }

    let threshold = extractor.calculate_adaptive_tj_threshold();
    // Justified text uses 3x ratio, so threshold should be more negative
    assert!(threshold < 0.0);
}

#[test]
fn test_analyze_tj_distribution_zero_mean() {
    let mut extractor = TextExtractor::new();
    // Push offsets that average to near zero
    extractor.tj_offset_history = vec![100.0, -100.0, 100.0, -100.0];
    let (_is_justified, cv) = extractor.analyze_tj_distribution();
    // Mean ~0, so CV should be 0 (avoid division by zero)
    assert_eq!(cv, 0.0);
}

// ========================================================================
// COVERAGE TESTS: Quote and DoubleQuote operators in span mode
// ========================================================================

// ========================================================================
// COVERAGE TESTS: Sort spans by columns (multi-column)
// ========================================================================

#[test]
fn test_sort_spans_by_columns() {
    let mut extractor = TextExtractor::new();
    // Create spans in two distinct columns
    let columns = vec![(0.0, 250.0), (300.0, 550.0)];

    extractor.spans = vec![
        TextSpan {
            provenance: None,
            snap_shift: 0.0,
            drawn_parts: Vec::new(),
            text_rise: 0.0,
            artifact_type: None,
            text: "Right Col".to_string(),
            bbox: Rect::new(350.0, 700.0, 100.0, 12.0),
            font_name: "F1".to_string(),
            font_size: 12.0,
            font_weight: FontWeight::Normal,
            color: Color::black(),
            mcid: None,
            mcid_scope: None,
            sequence: 0,
            bdc_seq: 0,
            split_boundary_before: false,
            offset_semantic: false,
            is_italic: false,
            is_monospace: false,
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
        },
        TextSpan {
            provenance: None,
            snap_shift: 0.0,
            drawn_parts: Vec::new(),
            text_rise: 0.0,
            artifact_type: None,
            text: "Left Col".to_string(),
            bbox: Rect::new(50.0, 700.0, 100.0, 12.0),
            font_name: "F1".to_string(),
            font_size: 12.0,
            font_weight: FontWeight::Normal,
            color: Color::black(),
            mcid: None,
            mcid_scope: None,
            sequence: 1,
            bdc_seq: 0,
            split_boundary_before: false,
            offset_semantic: false,
            is_italic: false,
            is_monospace: false,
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
        },
    ];

    extractor.sort_spans_by_columns(&columns);
    // Left column should come first
    assert_eq!(extractor.spans[0].text, "Left Col");
    assert_eq!(extractor.spans[1].text, "Right Col");
}

// ========================================================================
// COVERAGE TESTS: TJ buffer with MCID
// ========================================================================

#[test]
fn test_tj_buffer_with_mcid() {
    let state = crate::content::graphics_state::GraphicsStateStack::new();
    let buffer = TjBuffer::new(state.current(), Some(42), None);
    assert!(buffer.is_empty());
    assert_eq!(buffer.mcid, Some(42));
}

// ========================================================================
// COVERAGE TESTS: Word boundary mode primary
// ========================================================================

// ========================================================================
// COVERAGE TESTS: Merge adjacent spans - double space prevention
// ========================================================================

// ========================================================================
// COVERAGE TESTS: TextExtractor with_config builder
// ========================================================================

#[test]
fn test_extractor_with_config_copies_word_boundary_mode() {
    let config = TextExtractionConfig {
        word_boundary_mode: WordBoundaryMode::Primary,
        ..TextExtractionConfig::default()
    };
    let extractor = TextExtractor::with_config(config);
    assert_eq!(extractor.word_boundary_mode, WordBoundaryMode::Primary);
}

// ========================================================================
// COVERAGE TESTS: Partition characters boundary at start
// ========================================================================

// ========================================================================
// COVERAGE TESTS: Color space resets (fill_color_cmyk cleared)
// ========================================================================

#[test]
fn test_fill_cmyk_then_change_color_space() {
    let mut extractor = TextExtractor::new();
    extractor
        .execute_operator_public(Operator::SetFillCmyk {
            c: 0.5,
            m: 0.5,
            y: 0.5,
            k: 0.5,
        })
        .unwrap();
    assert!(extractor.state_stack.current().fill_color_cmyk.is_some());

    // Changing color space should reset CMYK
    extractor
        .execute_operator_public(Operator::SetFillColorSpace {
            name: "DeviceRGB".to_string(),
        })
        .unwrap();
    assert!(extractor.state_stack.current().fill_color_cmyk.is_none());
}

// ========================================================================
// COVERAGE TESTS: Marked content with BDC
// ========================================================================

#[test]
fn test_bdc_with_mcid() {
    let mut extractor = TextExtractor::new();
    let mut props = HashMap::new();
    props.insert("MCID".to_string(), Object::Integer(5));

    extractor
        .execute_operator_public(Operator::BeginMarkedContentDict {
            tag: "P".to_string(),
            properties: Box::new(Object::Dictionary(props)),
        })
        .unwrap();

    assert_eq!(extractor.current_mcid, Some(5));
    assert!(!extractor.inside_artifact);
}

#[test]
fn test_bdc_artifact_with_type() {
    let mut extractor = TextExtractor::new();
    let mut props = HashMap::new();
    props.insert("Type".to_string(), Object::Name("Pagination".to_string()));
    props.insert("Subtype".to_string(), Object::Name("Header".to_string()));

    extractor
        .execute_operator_public(Operator::BeginMarkedContentDict {
            tag: "Artifact".to_string(),
            properties: Box::new(Object::Dictionary(props)),
        })
        .unwrap();

    assert!(extractor.inside_artifact);
}

#[test]
fn test_emc_with_empty_stack() {
    let mut extractor = TextExtractor::new();
    // Should not panic
    extractor
        .execute_operator_public(Operator::EndMarkedContent)
        .unwrap();
}

// ========================================================================
// COVERAGE TESTS: BDC with ActualText and Expansion
// ========================================================================

#[test]
fn test_bdc_with_actual_text() {
    let mut extractor = TextExtractor::new();
    let mut props = HashMap::new();
    props.insert("ActualText".to_string(), Object::String(b"fi".to_vec()));

    extractor
        .execute_operator_public(Operator::BeginMarkedContentDict {
            tag: "Span".to_string(),
            properties: Box::new(Object::Dictionary(props)),
        })
        .unwrap();

    let actual = extractor.get_current_actual_text();
    assert_eq!(actual, Some("fi".to_string()));
}

/// An ActualText replacement (§14.9.4) shown by `TJ` takes the extent of
/// the glyphs the array draws, as it does when shown by `Tj`; it was a
/// span of zero width.
#[test]
fn test_actual_text_shown_by_tj_takes_the_extent_of_the_array() {
    let width_of = |op: Operator| {
        let mut extractor = TextExtractor::new();
        extractor.extract_spans = true;
        let mut props = HashMap::new();
        props.insert("ActualText".to_string(), Object::String(b"fi".to_vec()));
        extractor
            .execute_operator_public(Operator::BeginText)
            .unwrap();
        extractor
            .execute_operator_public(Operator::BeginMarkedContentDict {
                tag: "Span".to_string(),
                properties: Box::new(Object::Dictionary(props)),
            })
            .unwrap();
        extractor.execute_operator_public(op).unwrap();
        extractor.flush_tj_span_buffer().unwrap();
        let span = extractor
            .spans
            .iter()
            .find(|s| s.text.contains("fi"))
            .expect("the replacement span")
            .clone();
        span.bbox.width
    };
    let shown = width_of(Operator::Tj {
        text: b"xy".to_vec(),
    });
    let arrayed = width_of(Operator::TJ {
        array: vec![TextElement::String(b"xy".to_vec())],
    });
    assert!(shown > 0.0, "{shown}");
    assert!((arrayed - shown).abs() < 0.001, "TJ {arrayed} vs Tj {shown}");
}

/// A number before the first string or after the last of an array an
/// ActualText replacement stands over moves the pen, not a drawn glyph,
/// so it is not part of the replacement's extent (§9.4.3, §14.9.4).
#[test]
fn test_numbers_outside_the_strings_do_not_change_the_replacement_extent() {
    let width_of = |array: Vec<TextElement>| {
        let mut extractor = TextExtractor::new();
        extractor.extract_spans = true;
        let mut props = HashMap::new();
        props.insert("ActualText".to_string(), Object::String(b"fi".to_vec()));
        extractor
            .execute_operator_public(Operator::BeginText)
            .unwrap();
        extractor
            .execute_operator_public(Operator::BeginMarkedContentDict {
                tag: "Span".to_string(),
                properties: Box::new(Object::Dictionary(props)),
            })
            .unwrap();
        extractor
            .execute_operator_public(Operator::TJ { array })
            .unwrap();
        extractor
            .execute_operator_public(Operator::EndMarkedContent)
            .unwrap();
        extractor.flush_tj_span_buffer().unwrap();
        extractor
            .spans
            .iter()
            .find(|s| s.text.contains("fi"))
            .expect("the replacement span")
            .bbox
            .width
    };
    let plain = width_of(vec![TextElement::String(b"xy".to_vec())]);
    for array in [
        vec![
            TextElement::String(b"xy".to_vec()),
            TextElement::Offset(1000.0),
        ],
        vec![
            TextElement::String(b"xy".to_vec()),
            TextElement::Offset(-333.0),
        ],
        vec![
            TextElement::Offset(-500.0),
            TextElement::String(b"xy".to_vec()),
        ],
    ] {
        let w = width_of(array);
        assert!((w - plain).abs() < 0.001, "{w} vs {plain}");
    }
}

/// A number before the first string of a `TJ` array is a word gap after
/// the text drawn before the array when the pen goes on from that text,
/// and puts a space there; with the pen set back behind text already
/// drawn on its line (the line's origin set again), it only places a
/// string opening with a letter or digit (§9.4.3) and puts no space,
/// while before leader dots it keeps the gap. Between two strings of the
/// array it is a word gap.
#[test]
fn test_a_number_before_the_first_string_of_an_array_puts_a_space_only_after_the_pen() {
    let tm = |e: f32| Operator::Tm {
        a: 10.0,
        b: 0.0,
        c: 0.0,
        d: 10.0,
        e,
        f: 700.0,
    };
    let runs = |ops: Vec<Operator>| {
        let mut extractor = TextExtractor::new();
        extractor.extract_spans = true;
        extractor
            .execute_operator_public(Operator::BeginText)
            .unwrap();
        extractor
            .execute_operator_public(Operator::Tf {
                font: "F1".to_string(),
                size: 1.0,
            })
            .unwrap();
        for op in ops {
            extractor.execute_operator_public(op).unwrap();
        }
        extractor.flush_tj_span_buffer().unwrap();
        extractor
            .spans
            .iter()
            .map(|s| s.text.clone())
            .collect::<Vec<_>>()
    };
    let blank = |rs: &[String]| rs.iter().any(|t| t.trim().is_empty());
    let tj = |t: &[u8]| Operator::Tj { text: t.to_vec() };
    let array = |n: f32, t: &[u8]| Operator::TJ {
        array: vec![TextElement::Offset(n), TextElement::String(t.to_vec())],
    };
    // Drawn on from where the word before it ends: a word gap.
    let on = runs(vec![tm(100.0), tj(b"word"), array(-3000.0, b"next")]);
    assert!(blank(&on), "{on:?}");
    // From a pen set back behind the word drawn on its line: no space.
    let back = runs(vec![tm(100.0), tj(b"gro"), tm(60.0), array(-3000.0, b"und")]);
    assert!(!blank(&back), "{back:?}");
    // The same move before leader dots: a gap, which keeps its space.
    let leader = runs(vec![tm(100.0), tj(b"gro"), tm(60.0), array(-3000.0, b"....")]);
    assert!(blank(&leader), "{leader:?}");
    // Between two strings of one array: a word gap.
    let between = runs(vec![
        tm(100.0),
        Operator::TJ {
            array: vec![
                TextElement::String(b"und".to_vec()),
                TextElement::Offset(-3000.0),
                TextElement::String(b"rules".to_vec()),
            ],
        },
    ]);
    assert!(blank(&between), "{between:?}");
}

/// Table 109: `'` and `"` show their string as `Tj` does, so an enclosing
/// ActualText (§14.9.4) replaces their glyphs too.
#[test]
fn test_quote_operators_inside_actual_text_show_the_replacement() {
    for op in [
        Operator::Quote {
            text: b"xy".to_vec(),
        },
        Operator::DoubleQuote {
            word_space: 0.0,
            char_space: 0.0,
            text: b"xy".to_vec(),
        },
    ] {
        for span_mode in [true, false] {
            let mut extractor = TextExtractor::new();
            extractor.extract_spans = span_mode;
            let mut props = HashMap::new();
            props.insert("ActualText".to_string(), Object::String(b"fi".to_vec()));
            extractor
                .execute_operator_public(Operator::BeginText)
                .unwrap();
            extractor
                .execute_operator_public(Operator::BeginMarkedContentDict {
                    tag: "Span".to_string(),
                    properties: Box::new(Object::Dictionary(props)),
                })
                .unwrap();
            extractor.execute_operator_public(op.clone()).unwrap();
            extractor.flush_tj_span_buffer().unwrap();
            let text: String = if span_mode {
                extractor.spans.iter().map(|s| s.text.as_str()).collect()
            } else {
                extractor.chars.iter().map(|c| c.char).collect()
            };
            assert!(text.contains("fi") && !text.contains('x'), "{span_mode}: {text:?}");
        }
    }
}

/// A `TJ` array between two `Tj` strings closes the run the first string
/// opened, so the three runs come out in drawing order.
#[test]
fn test_tj_array_closes_the_pending_tj_run() {
    let mut extractor = TextExtractor::new();
    extractor.extract_spans = true;
    extractor
        .execute_operator_public(Operator::BeginText)
        .unwrap();
    extractor
        .execute_operator_public(Operator::Tj {
            text: b"ab".to_vec(),
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::TJ {
            array: vec![TextElement::String(b"cd".to_vec())],
        })
        .unwrap();
    extractor
        .execute_operator_public(Operator::Tj {
            text: b"ef".to_vec(),
        })
        .unwrap();
    extractor.flush_tj_span_buffer().unwrap();
    let runs: Vec<&str> = extractor.spans.iter().map(|s| s.text.as_str()).collect();
    assert_eq!(runs.concat(), "abcdef", "{runs:?}");
}

// ========================================================================
// COVERAGE TESTS: Do operator without document
// ========================================================================

#[test]
fn test_do_operator_without_document() {
    let mut extractor = TextExtractor::new();
    // Do without document set should not panic
    extractor
        .execute_operator_public(Operator::Do {
            name: "Im1".to_string(),
        })
        .unwrap();
}

// ========================================================================
// COVERAGE TESTS: flush_tj_span_buffer when buffer is Some but empty
// ========================================================================

#[test]
fn test_flush_tj_span_buffer_empty_buffer() {
    let mut extractor = TextExtractor::new();
    let state = extractor.state_stack.current().clone();
    extractor.tj_span_buffer = Some(TjBuffer::new(&state, None, None));
    // Empty buffer should not produce a span
    let before = extractor.spans.len();
    extractor.flush_tj_span_buffer().unwrap();
    assert_eq!(extractor.spans.len(), before);
}

#[test]
fn test_flush_tj_span_buffer_with_content() {
    let mut extractor = TextExtractor::new();
    let state_stack = crate::content::graphics_state::GraphicsStateStack::new();
    let mut buffer = TjBuffer::new(state_stack.current(), Some(7), None);
    buffer.append(b"Test").unwrap();
    buffer.accumulated_width = 20.0;
    extractor.tj_span_buffer = Some(buffer);

    extractor.flush_tj_span_buffer().unwrap();
    assert_eq!(extractor.spans.len(), 1);
    assert!(extractor.spans[0].text.contains("Test"));
}

// ========================================================================
// COVERAGE TESTS: TJ array with adaptive threshold - full pipeline
// ========================================================================

// ========================================================================
// COVERAGE TESTS: Sort spans reading order (single vs multi column)
// ========================================================================

#[test]
fn test_sort_spans_single_column() {
    let mut extractor = TextExtractor::new();
    extractor.spans = vec![
        TextSpan {
            provenance: None,
            snap_shift: 0.0,
            drawn_parts: Vec::new(),
            text_rise: 0.0,
            artifact_type: None,
            text: "Line2".to_string(),
            bbox: Rect::new(50.0, 680.0, 100.0, 12.0),
            font_name: "F1".to_string(),
            font_size: 12.0,
            font_weight: FontWeight::Normal,
            color: Color::black(),
            mcid: None,
            mcid_scope: None,
            sequence: 0,
            bdc_seq: 0,
            split_boundary_before: false,
            offset_semantic: false,
            is_italic: false,
            is_monospace: false,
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
        },
        TextSpan {
            provenance: None,
            snap_shift: 0.0,
            drawn_parts: Vec::new(),
            text_rise: 0.0,
            artifact_type: None,
            text: "Line1".to_string(),
            bbox: Rect::new(50.0, 700.0, 100.0, 12.0),
            font_name: "F1".to_string(),
            font_size: 12.0,
            font_weight: FontWeight::Normal,
            color: Color::black(),
            mcid: None,
            mcid_scope: None,
            sequence: 1,
            bdc_seq: 0,
            split_boundary_before: false,
            offset_semantic: false,
            is_italic: false,
            is_monospace: false,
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
        },
    ];

    extractor.sort_spans_by_reading_order();
    assert_eq!(extractor.spans[0].text, "Line1"); // higher Y first
    assert_eq!(extractor.spans[1].text, "Line2");
}

/// A scanned vertical-CJK OCR layer can emit hundreds of single-glyph
/// `wmode=1` spans whose X-centers step by a fraction of the median
/// span width: every adjacent pair looks "same column" under a pairwise
/// `|a - b| <= tol` check, but the first and last span are hundreds of
/// points apart, so the comparator claims contradictory orderings
/// (A<B, B<C, C<A) and Rust's `sort_by` panics with "does not correctly
/// implement a total order" instead of returning a reading order.
#[test]
fn test_sort_spans_vertical_tategaki_chained_x_centers_does_not_panic() {
    let mut extractor = TextExtractor::new();
    extractor.spans = (0..240)
        .map(|i| TextSpan {
            text: format!("g{i}"),
            bbox: Rect::new(20.0 + i as f32 * 0.8, 700.0 - ((i * 37) % 96) as f32 * 7.0, 1.0, 12.0),
            font_size: 12.0,
            wmode: 1,
            ..TextSpan::default()
        })
        .collect();

    extractor.sort_spans_by_reading_order(); // must not panic
    assert_eq!(extractor.spans.len(), 240);
}

// ========================================================================
// COVERAGE TESTS: Tm continuation optimization
// ========================================================================

// ========================================================================
// COVERAGE TESTS: decode_pdf_text_string edge cases
// ========================================================================

#[test]
fn test_decode_pdf_text_string_single_byte() {
    let result = TextExtractor::decode_pdf_text_string(&[0x41]);
    assert_eq!(result, "A");
}

#[test]
fn test_decode_pdf_text_string_invalid_utf16() {
    // UTF-16BE BOM followed by invalid pair
    let bytes = vec![0xFE, 0xFF, 0xD8, 0x00]; // invalid surrogate half
    let result = TextExtractor::decode_pdf_text_string(&bytes);
    // Should fall back to lossy conversion
    assert!(!result.is_empty() || result.is_empty()); // Just don't panic
}

#[test]
fn test_decode_pdf_text_string_utf16le_invalid() {
    // UTF-16LE BOM followed by odd byte count
    let bytes = vec![0xFF, 0xFE, 0x41]; // odd after BOM
    let _result = TextExtractor::decode_pdf_text_string(&bytes);
    // Should handle gracefully
}

// ========================================================================
// TDD: decode_pdf_text_string — PDFDocEncoding fallback correctness
// Bytes 0xA0–0xFF and the special 0x80–0x9E zone must decode through
// PDFDocEncoding, not through from_utf8_lossy (which produces U+FFFD).
// ========================================================================

#[test]
fn test_decode_pdfdocencoding_latin_byte() {
    // 0xE9 = PDFDocEncoding for é (U+00E9). Not valid UTF-8 on its own.
    let result = TextExtractor::decode_pdf_text_string(&[0xE9]);
    assert_eq!(result, "é", "0xE9 must decode as 'é' via PDFDocEncoding, not produce U+FFFD");
}

#[test]
fn test_decode_pdfdocencoding_bullet() {
    // 0x80 = PDFDocEncoding for • (U+2022 BULLET)
    let result = TextExtractor::decode_pdf_text_string(&[0x80]);
    assert_eq!(result, "•", "0x80 must decode as bullet '•' via PDFDocEncoding");
}

#[test]
fn test_decode_pdfdocencoding_emdash() {
    // 0x84 = PDFDocEncoding for — (U+2014 EM DASH)
    let result = TextExtractor::decode_pdf_text_string(&[0x84]);
    assert_eq!(result, "—", "0x84 must decode as em-dash '—' via PDFDocEncoding");
}

#[test]
fn test_decode_pdfdocencoding_trademark() {
    // 0x92 = PDFDocEncoding for ™ (U+2122 TRADE MARK SIGN)
    let result = TextExtractor::decode_pdf_text_string(&[0x92]);
    assert_eq!(result, "™", "0x92 must decode as trademark '™' via PDFDocEncoding");
}

#[test]
fn test_decode_pdfdocencoding_undefined_9f_is_dropped() {
    // 0x9F is undefined in PDFDocEncoding — must be silently dropped.
    let result = TextExtractor::decode_pdf_text_string(&[0x41, 0x9F, 0x42]);
    assert_eq!(result, "AB", "0x9F is undefined in PDFDocEncoding and must be dropped");
}

#[test]
fn test_decode_pdfdocencoding_mixed_ascii_and_latin() {
    // "Hello" followed by 0xE9 (é): 6 bytes → "Helloé"
    let bytes: Vec<u8> = b"Hello".iter().copied().chain([0xE9]).collect();
    let result = TextExtractor::decode_pdf_text_string(&bytes);
    assert_eq!(result, "Helloé", "Mixed ASCII + PDFDocEncoding bytes must decode correctly");
}

#[test]
fn test_decode_pdfdocencoding_utf8_bytes_still_work() {
    // Valid UTF-8 without BOM: must still decode correctly (for lenient PDFs).
    // ASCII is a subset of UTF-8, so this path always works.
    let result = TextExtractor::decode_pdf_text_string(b"ASCII text");
    assert_eq!(result, "ASCII text");
}

// ========================================================================
// COVERAGE TESTS: shared truetype cmaps (no donors)
// ========================================================================

// ========================================================================
// COVERAGE TESTS: Extract with WithConfig
// ========================================================================

// ========================================================================
// COVERAGE TESTS: Merge with offset_semantic space span suppression
// ========================================================================
