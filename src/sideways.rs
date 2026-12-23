//! Reads text that crosses a page's lines sideways apart from them.
//!
//! Some documents have a mark such as `XYZ - Edición Púrpura` up the page, over
//! its text. In a table it's read as a part of a row.

use crate::layout::TextSpan;
use std::sync::Arc;

/// How many lines with text on both of its sides it crosses at least. A
/// column's heading or the name of a group of rows can be sideways as well, but
/// it has the table on one side, or only a line or two.
const LEAST_LINES: usize = 3;

/// The most sideways spans that are looked at, as a drawing can have thousands.
const MAX_SIDEWAYS: usize = 64;

/// `spans` without those that cross the others, and what these say.
pub(crate) fn part(spans: Arc<Vec<TextSpan>>) -> (Arc<Vec<TextSpan>>, Option<String>) {
    let sideways: Vec<&TextSpan> = spans.iter().filter(|span| is_sideways(span)).collect();
    if sideways.is_empty() || sideways.len() > MAX_SIDEWAYS {
        return (spans, None);
    }
    let crosses = |line: &[&TextSpan]| crosses(line, &spans);
    let mut lines = lines(&sideways);
    lines.retain(|line| crosses(line));
    if lines.is_empty() {
        return (spans, None);
    }
    let text: Vec<String> = lines
        .iter()
        .map(|line| {
            let words = line.iter().map(|span| span.text.trim());
            words.collect::<Vec<_>>().join(" ")
        })
        .collect();
    let is_apart = |span: &TextSpan| {
        lines
            .iter()
            .flatten()
            .any(|apart| std::ptr::eq(*apart, span))
    };
    let rest = spans.iter().filter(|span| !is_apart(span)).cloned();
    (Arc::new(rest.collect()), Some(text.join("\n")))
}

fn is_sideways(span: &TextSpan) -> bool {
    let is_turned = (span.rotation_degrees.rem_euclid(180.0) - 90.0).abs() < 1.0;
    is_turned && span.wmode == 0 && !span.text.trim().is_empty()
}

/// `spans` by the line that they're in.
fn lines<'a>(spans: &[&'a TextSpan]) -> Vec<Vec<&'a TextSpan>> {
    let mut lines: Vec<Vec<&TextSpan>> = Vec::new();
    for span in spans {
        let is_after = |line: &&mut Vec<&TextSpan>| {
            line.last().is_some_and(|last| {
                let (at, before) = (span.page_bbox(), last.page_bbox());
                let gap = (at.y - (before.y + before.height)).max(before.y - (at.y + at.height));
                span.rotation_degrees == last.rotation_degrees
                    && (at.x - before.x).abs() <= 0.1 * span.font_size
                    && gap <= span.font_size
            })
        };
        match lines.iter_mut().find(is_after) {
            Some(line) => line.push(span),
            None => lines.push(vec![span]),
        }
    }
    lines
}

/// Whether a sideways line has enough lines of `spans` on both of its sides.
fn crosses(line: &[&TextSpan], spans: &[TextSpan]) -> bool {
    let boxes: Vec<_> = line.iter().map(|span| span.page_bbox()).collect();
    let least =
        |of: fn(&crate::geometry::Rect) -> f32| boxes.iter().map(of).fold(f32::INFINITY, f32::min);
    let most = |of: fn(&crate::geometry::Rect) -> f32| {
        boxes.iter().map(of).fold(f32::NEG_INFINITY, f32::max)
    };
    let (left, right) = (least(|b| b.x), most(|b| b.x + b.width));
    let (bottom, top) = (least(|b| b.y), most(|b| b.y + b.height));
    // The middle of each upright span that's beside it, by side. One that goes
    // under it is on both
    let mut sides = [Vec::new(), Vec::new()];
    for span in spans {
        let at = &span.bbox;
        let middle = at.y + at.height / 2.0;
        if span.rotation_degrees != 0.0
            || !(bottom..=top).contains(&middle)
            || span.text.trim().is_empty()
        {
            continue;
        }
        if at.x < left {
            sides[0].push(middle);
        }
        if at.x + at.width > right {
            sides[1].push(middle);
        }
    }
    sides.into_iter().all(|mut side| {
        side.sort_by(f32::total_cmp);
        side.dedup_by(|a, b| (*a - *b).abs() < 3.0);
        side.len() >= LEAST_LINES
    })
}
