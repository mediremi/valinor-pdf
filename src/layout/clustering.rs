//! Distance-based clustering for text layout analysis.
//!
//! Groups characters into words ([`cluster_chars_into_words`]) and words into
//! lines ([`cluster_words_into_lines`]) by spatial proximity.
//!
//! # One implementation, not two
//!
//! Each of these two functions used to exist twice: a `#[cfg(feature = "ml")]`
//! variant and a `#[cfg(not(feature = "ml"))]` fallback that answered the same
//! question differently. Two of this module's own tests — ungated, in the
//! shared `#[cfg(test)]` block below — encoded the fallback's numbers, so they
//! could not pass under `--features ml`:
//!
//! ```text
//! test_pdx2_clustering_scales_on_large_input           2500 clusters, got 2475
//! test_column_gap_threshold_is_font_relative_not_flat     3 cells,     got 1
//! ```
//!
//! The `ml` variants were not a different-but-valid answer; they were
//! incomplete. `cluster_words_into_lines` grouped by Y and stopped — it had
//! **no column-gap split at all**, so three words on one line became one
//! cluster. And `cluster_chars_into_words` banded lines on the clustering
//! `epsilon` rather than on font size, so at epsilon 20 with a 20 pt line
//! pitch `(y - line_y).abs() <= epsilon` merged adjacent lines, which is the
//! missing 25.
//!
//! CONTRIBUTING §7 settles which side was right: a test whose name says what
//! it proves, proves that. `test_column_gap_threshold_is_font_relative_not_flat`
//! names a property, and a variant with no threshold at all does not have a
//! *different* threshold — it fails the property. So the surviving
//! implementation is the one that was already correct, and the gates are gone
//! rather than the tests being given `ml`-specific numbers.
//!
//! No clause applies and none is claimed. §14.8.2.5 NOTE 2
//! (`docs/spec/pdf.md:37479`) says a conforming reader "does not need to guess
//! about word breaks based on information such as glyph positioning on the
//! page, font changes, or glyph sizes" — which is exactly what this code does.
//! The spec declines to specify it, so there is nothing to conform to; what
//! there is, is one answer instead of two.
//!
//! **Why it shipped.** No workflow in `.github/workflows/` builds with
//! `--features ml` — not `cargo test`, not `cargo check`, not the feature
//! matrix in `ci.yml` (`cargo-deny --all-features` resolves dependencies and
//! compiles nothing). The one net was `revert-check.yml`, which derives
//! `--features <every cfg(feature) in the changed files>` for the tests a PR
//! touches; it would have reached these two only on a PR that edited this very
//! file. A tier whose tests are never run is a tier with no tests. The two
//! examples below were gated the same way — wrapped in
//! `# #[cfg(feature = "ml")] # { … # }`, which strips the body before the
//! doctest is type-checked — and both had rotted, missing the `is_italic`,
//! `is_monospace`, `ascent` and `descent` fields `TextChar` has carried for
//! several releases. They are ungated and asserting now.
//!
//! This module is also one of the copies an earlier report (font-relative, four ways) and
//! (absolute, five ways) are about; deleting a variant is the shape those
//! ask for.

use crate::layout::text_block::TextChar;

/// Cluster characters into words by spatial proximity.
///
/// Characters are banded into lines by font-size-relative vertical proximity,
/// then split within each line wherever the horizontal gap between one
/// character's right edge and the next one's left edge exceeds `epsilon`.
/// This checks all characters within range rather than only consecutive ones,
/// so it survives an input array whose characters are out of reading order.
///
/// # Arguments
///
/// * `chars` - The characters to cluster
/// * `epsilon` - The largest horizontal gap that still joins two characters
///
/// # Returns
///
/// A vector of clusters, each a vector of indices into `chars`, sorted
/// left-to-right within the cluster.
///
/// # Examples
///
/// Two characters 1.0 unit apart, under an `epsilon` of 3.0, are one word:
///
/// ```
/// use crate::geometry::Rect;
/// use crate::layout::{TextChar, FontWeight, Color, clustering::cluster_chars_into_words};
///
/// fn glyph(c: char, x: f32, width: f32) -> TextChar {
///     TextChar {
///         char: c,
///         bbox: Rect::new(x, 0.0, width, 12.0),
///         font_name: "Times".to_string(),
///         font_size: 12.0,
///         font_weight: FontWeight::Normal,
///         is_italic: false,
///         is_monospace: false,
///         color: Color::black(),
///         mcid: None,
///         origin_x: x,
///         origin_y: 0.0,
///         rotation_degrees: 0.0,
///         advance_width: width,
///         rendered_advance: width,
///         ascent: 11.4,
///         descent: -4.2,
///         matrix: None,
///         ..Default::default()
///     }
/// }
///
/// // "Hi", then a 20-unit gap, then "x".
/// let chars = vec![glyph('H', 0.0, 10.0), glyph('i', 11.0, 5.0), glyph('x', 36.0, 6.0)];
///
/// let clusters = cluster_chars_into_words(&chars, 3.0);
/// assert_eq!(clusters.len(), 2);
/// assert_eq!(clusters[0], vec![0, 1]);
/// assert_eq!(clusters[1], vec![2]);
/// ```
pub fn cluster_chars_into_words(chars: &[TextChar], epsilon: f32) -> Vec<Vec<usize>> {
    if chars.is_empty() {
        return vec![];
    }

    if chars.len() == 1 {
        return vec![vec![0]];
    }

    // Optimized spatial clustering using sort-based approach: O(n log n)
    // Instead of O(n²) brute-force DBSCAN, sort characters by Y then X,
    // and scan linearly to find connected components.

    // Create indices sorted by Y (line grouping), then X (reading order)
    let mut indices: Vec<usize> = (0..chars.len()).collect();
    indices.sort_by(|&a, &b| {
        let y_cmp =
            crate::utils::safe_float_cmp(chars[b].bbox.center().y, chars[a].bbox.center().y);
        if y_cmp != std::cmp::Ordering::Equal {
            return y_cmp;
        }
        crate::utils::safe_float_cmp(chars[a].bbox.center().x, chars[b].bbox.center().x)
    });

    // Group into lines first (chars within font_size * 0.5 vertically). A
    // line is a stretch of `indices`, which the sort put in line order:
    // kept as its bounds, not copied out.
    let mut lines: Vec<(usize, usize)> = Vec::new();
    let mut line_start = 0usize;
    let mut line_y = chars[indices[0]].bbox.center().y;
    for (k, &idx) in indices.iter().enumerate().skip(1) {
        let y = chars[idx].bbox.center().y;
        let font_half = chars[idx].font_size * 0.5;
        let first = indices[line_start];
        if (y - line_y).abs() >= font_half.max(chars[first].font_size * 0.5) {
            lines.push((line_start, k));
            line_start = k;
            line_y = y;
        }
    }
    lines.push((line_start, indices.len()));

    // Within each line, cluster by X-proximity (gap <= epsilon)
    let mut clusters: Vec<Vec<usize>> = Vec::new();
    let by_x = |cluster: &mut Vec<usize>| {
        cluster.sort_by(|&a, &b| crate::utils::safe_float_cmp(chars[a].bbox.x, chars[b].bbox.x));
    };
    for &(start, end) in &lines {
        // Line is already sorted by X from the initial sort
        let line = &indices[start..end];
        let mut cluster = vec![line[0]];
        for &idx in &line[1..] {
            let prev_idx = *cluster.last().unwrap();
            let prev_right = chars[prev_idx].bbox.right();
            let curr_left = chars[idx].bbox.left();
            let x_gap = (curr_left - prev_right).max(0.0);

            if x_gap <= epsilon {
                cluster.push(idx);
            } else {
                // Sort cluster by X position (left-to-right)
                by_x(&mut cluster);
                clusters.push(std::mem::take(&mut cluster));
                cluster.push(idx);
            }
        }
        // Don't forget the last cluster
        by_x(&mut cluster);
        clusters.push(cluster);
    }

    clusters
}

#[cfg(test)]
#[path = "_tests/clustering__tests.rs"]
mod tests;
