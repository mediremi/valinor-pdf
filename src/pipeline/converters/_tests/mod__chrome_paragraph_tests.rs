use super::*;

#[cfg(test)]
mod line_separation_tests {
    use super::*;

    /// A word turned 48° clockwise (text matrix 2.10 −2.35 2.35 2.10, 3.15 pt
    /// glyphs): its first letter is one run, the rest a second run starting
    /// where the letter's advance ends. Both runs share one baseline, so they
    /// are on one line however long each run is; the hull of a longer run
    /// reaches further down the page, which is no line step.
    #[test]
    fn test_two_runs_on_one_slanted_baseline_are_one_line() {
        let run = |text: &str, x: f32, y: f32, width: f32| TextSpan {
            text: text.to_string(),
            font_size: 3.15,
            bbox: crate::geometry::Rect::new(x, y, width, 3.15),
            rotation_degrees: -48.26,
            ..TextSpan::default()
        };
        let letter = run("k", 363.86, 492.6, 2.1);
        let rest = run("aremotil us", 365.2, 491.16, 18.48);
        let step = line_separation_y(&letter, &rest);
        assert!(step < 0.5 * 3.15, "a line step of {step} between runs on one baseline");
    }

    /// An axis's tick labels each turned 45°, set side by side along the
    /// axis: their baselines are parallel and a label apart, but the page
    /// sets them on one row, and they stay on it.
    #[test]
    fn test_slanted_tick_labels_side_by_side_stay_on_one_row() {
        let tick = |text: &str, x: f32| TextSpan {
            text: text.to_string(),
            font_size: 7.0,
            bbox: crate::geometry::Rect::new(x, 100.0, 18.0, 7.0),
            rotation_degrees: 45.0,
            ..TextSpan::default()
        };
        let step = line_separation_y(&tick("0.0025", 130.0), &tick("0.0050", 160.0));
        assert!(step < 0.5 * 7.0, "a line step of {step} between ticks on one row");
    }
}
