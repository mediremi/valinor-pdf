//! Joins the letters of headings set with room between them.
//!
//! Some documents set their headings as `R E S U L T A N D O`, by
//! typing spaces or by moving each letter. Read as single letters, a heading
//! can't be found by its word.

use crate::layout::TextSpan;
use std::sync::Arc;

/// The letters that a run has at least to be a spaced word. Fewer are more
/// likely initials, or the options of a form.
const LEAST_LETTERS: usize = 4;

/// How much wider than the room between a word's letters the room between
/// two words is.
const WORD_GAP_RATIO: f32 = 2.0;

/// `spans` with their spaced words joined. They're only copied if one has any.
pub(crate) fn join(spans: Arc<Vec<TextSpan>>) -> Arc<Vec<TextSpan>> {
    let joined: Vec<(usize, TextSpan)> = spans
        .iter()
        .enumerate()
        .filter_map(|(i, span)| Some((i, join_span(span)?)))
        .collect();
    if joined.is_empty() {
        return spans;
    }
    let mut spans = Arc::unwrap_or_clone(spans);
    for (i, span) in joined {
        spans[i] = span;
    }
    Arc::new(spans)
}

/// `span` without the white space inside its spaced words, or `None` if it
/// has none of them.
fn join_span(span: &TextSpan) -> Option<TextSpan> {
    // Most spans have no spaced word, and this tells without allocating
    if span.text.len() < 2 * LEAST_LETTERS - 1 || !span.text.contains(' ') {
        return None;
    }
    let chars: Vec<char> = span.text.chars().collect();
    let words = word_starts_and_ends(&chars);
    let mut drop = vec![false; chars.len()];
    let mut first = 0;
    while first < words.len() {
        let mut last = first;
        while last < words.len() && is_letter(&chars, words[last]) {
            last += 1;
        }
        // The last letter may have its punctuation: `R E S U E L V E :-`
        let end = if last < words.len() && opens_with_letter_then_marks(&chars, words[last]) {
            last + 1
        } else {
            last
        };
        if end - first >= LEAST_LETTERS && !is_alphabet(&chars, &words[first..end]) {
            join_run(span, &words[first..end], &mut drop);
        }
        first = end.max(first + 1);
    }
    if !drop.contains(&true) {
        return None;
    }

    let mut joined = span.clone();
    let kept = |i: &usize| !drop[*i];
    joined.text = (0..chars.len()).filter(kept).map(|i| chars[i]).collect();
    for per_char in [&mut joined.char_widths, &mut joined.char_x_offsets] {
        if per_char.len() == chars.len() {
            *per_char = (0..chars.len()).filter(kept).map(|i| per_char[i]).collect();
        }
    }
    Some(joined)
}

/// Marks the white space between the letters of `run` that isn't between two
/// of its words.
fn join_run(span: &TextSpan, run: &[(usize, usize)], drop: &mut [bool]) {
    let boxes = span.to_chars();
    let gaps: Vec<f32> = run
        .windows(2)
        .map(|pair| {
            let letter = &boxes[pair[0].1 - 1].bbox;
            boxes[pair[1].0].bbox.x - (letter.x + letter.width)
        })
        .collect();
    let mut sorted = gaps.clone();
    sorted.sort_by(f32::total_cmp);
    let usual = sorted[sorted.len() / 2];
    // Typed spaces say it better than the boxes, which a font's may not
    let typed = |pair: &[(usize, usize)]| pair[1].0 - pair[0].1;
    let fewest = run.windows(2).map(typed).min().unwrap_or(1);
    for (pair, gap) in run.windows(2).zip(gaps) {
        let parts_words = typed(pair) > fewest || gap > (usual * WORD_GAP_RATIO).max(0.01);
        if !parts_words {
            drop[pair[0].1..pair[1].0].fill(true);
        }
    }
}

/// Where each word starts and ends, by white space.
fn word_starts_and_ends(chars: &[char]) -> Vec<(usize, usize)> {
    let mut words = Vec::new();
    let mut start = None;
    for (i, c) in chars.iter().enumerate() {
        match (c.is_whitespace(), start) {
            (false, None) => start = Some(i),
            (true, Some(from)) => {
                words.push((from, i));
                start = None;
            },
            _ => {},
        }
    }
    if let Some(from) = start {
        words.push((from, chars.len()));
    }
    words
}

fn is_letter(chars: &[char], (start, end): (usize, usize)) -> bool {
    end - start == 1 && chars[start].is_uppercase()
}

fn opens_with_letter_then_marks(chars: &[char], (start, end): (usize, usize)) -> bool {
    end - start > 1
        && chars[start].is_uppercase()
        && chars[start + 1..end].iter().all(char::is_ascii_punctuation)
}

/// Whether the letters are in the alphabet's order, as a form's columns or
/// options are: `A B C D`.
fn is_alphabet(chars: &[char], run: &[(usize, usize)]) -> bool {
    run.windows(2)
        .all(|pair| chars[pair[1].0] as u32 == chars[pair[0].0] as u32 + 1)
}
