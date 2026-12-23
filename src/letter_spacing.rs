//! Joins the letters of headings set with room between them.
//!
//! Some documents set their headings as `R E S U L T A N D O`, by typing
//! spaces or by moving each letter. Read as single letters, a heading
//! can't be found by its word. So are some numbers: `1 2 3 / 2 0 0 0`.

use crate::budget;
use crate::layout::{TextChar, TextSpan};
use std::cell::LazyCell;
use std::sync::Arc;

/// What each letter of a span takes (see [`budget`]).
const CHAR_BUDGET_UNITS: usize = 50;

/// The letters that a run has at least to be a spaced word. Fewer are more
/// likely initials, or the options of a form.
const LEAST_LETTERS: usize = 4;

/// How much wider than the room between a word's letters the room between
/// two words is. The room after a word's last letter can be read as a part of
/// the letter, so what's left of it isn't twice as wide.
const WORD_GAP_RATIO: f32 = 1.5;

/// How far apart, in ems, two spans of one spaced word are at most. A calendar's
/// `L M M J V` are further.
const MAX_SPAN_GAP_EM: f32 = 0.5;

/// `spans` with their spaced words joined. They're only copied if one has any.
pub(crate) fn join(spans: Arc<Vec<TextSpan>>) -> Arc<Vec<TextSpan>> {
    let mut joined = Vec::new();
    let mut first = 0;
    for part in spans.chunk_by(goes_on) {
        let end = first + part.len();
        let span = match part {
            [span] => join_span(span),
            _ => join_span(&as_one(part)),
        };
        joined.extend(span.map(|span| (first..end, span)));
        first = end;
    }
    if joined.is_empty() {
        return spans;
    }
    let mut spans = Arc::unwrap_or_clone(spans).into_iter();
    let mut all = Vec::with_capacity(spans.len());
    let mut next = 0;
    for (part, span) in joined {
        all.extend(spans.by_ref().take(part.start - next));
        all.push(span);
        next = part.end;
        // The spans that it's made of
        spans.by_ref().take(part.len()).for_each(drop);
    }
    all.extend(spans);
    Arc::new(all)
}

/// Whether `next` has more letters of the spaced words that `span` ends with.
/// Letters that are only a little apart are read as spans of two or three.
fn goes_on(span: &TextSpan, next: &TextSpan) -> bool {
    let is_spaced = |span: &TextSpan| {
        let is_per_char = span.char_widths.len() == span.text.chars().count();
        let mut words = span.text.split_whitespace();
        is_per_char && !span.text.trim().is_empty() && words.all(|word| word.chars().count() == 1)
    };
    let gap = next.bbox.x - (span.bbox.x + span.bbox.width);
    (span.text.ends_with(' ') || next.text.starts_with(' '))
        && gap.abs() <= MAX_SPAN_GAP_EM * span.font_size
        && (next.bbox.y - span.bbox.y).abs() <= 0.1 * span.font_size
        && next.font_size == span.font_size
        && next.font_name == span.font_name
        && next.mcid == span.mcid
        && [span, next]
            .iter()
            .all(|span| span.rotation_degrees == 0.0 && span.wmode == 0)
        && is_spaced(span)
        && is_spaced(next)
}

/// Spans of one line as one, with each letter where it was.
fn as_one(spans: &[TextSpan]) -> TextSpan {
    let last = &spans[spans.len() - 1].bbox;
    let mut one = spans[0].clone();
    one.bbox.width = last.x + last.width - one.bbox.x;
    one.text = spans.iter().map(|span| span.text.as_str()).collect();
    (one.char_x_offsets, one.char_widths) = spans
        .iter()
        .filter_map(TextSpan::glyph_advances)
        .flatten()
        .unzip();
    one
}

/// `span` without the white space inside its spaced words, or `None` if it
/// has none of them.
fn join_span(span: &TextSpan) -> Option<TextSpan> {
    // Most spans have no spaced word, and this tells without allocating
    if span.text.len() < 2 * LEAST_LETTERS - 1 || !span.text.contains(' ') {
        return None;
    }
    budget::spend(CHAR_BUDGET_UNITS * span.text.len());
    let chars: Vec<char> = span.text.chars().collect();
    let boxes = LazyCell::new(|| span.to_chars());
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
            join_run(&boxes, &words[first..end], &mut drop);
        }
        first = end.max(first + 1);
    }
    for run in case_numbers(&chars, &words) {
        join_run(&boxes, run, &mut drop);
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

/// Runs of single digits that end in a slash and a year. Any others may be
/// numbers of their own, as in a table's row, but no four numbers of a digit
/// come after a slash.
fn case_numbers<'a>(
    chars: &'a [char],
    words: &'a [(usize, usize)],
) -> impl Iterator<Item = &'a [(usize, usize)]> {
    let is_one =
        |word: &(usize, usize), is: fn(char) -> bool| word.1 - word.0 == 1 && is(chars[word.0]);
    let is_digit = |c: char| c.is_ascii_digit();
    (1..words.len()).filter_map(move |slash| {
        if !is_one(&words[slash], |c| c == '/') {
            return None;
        }
        let year = words.get(slash + 1..slash + 5)?;
        let ends = words
            .get(slash + 5)
            .is_none_or(|word| !is_one(word, is_digit));
        let first = words[..slash]
            .iter()
            .rposition(|word| !is_one(word, is_digit))
            .map_or(0, |before| before + 1);
        let century = [chars[year[0].0], chars[year[1].0]];
        (year.iter().all(|word| is_one(word, is_digit))
            && matches!(century, ['1', '9'] | ['2', '0'])
            && ends
            && first < slash)
            .then(|| &words[first..slash + 5])
    })
}

/// Marks the white space between the letters of `run`, at `boxes`, that isn't between two
/// of its words.
fn join_run(boxes: &[TextChar], run: &[(usize, usize)], drop: &mut [bool]) {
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
