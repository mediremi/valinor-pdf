//! Output converters for the text extraction pipeline.
//!
//! This module provides the OutputConverter trait and implementations for
//! converting ordered text spans to various output formats.
//!
//! # Available Converters
//!
//! - [`MarkdownOutputConverter`]: Convert to Markdown format
//! - [`HtmlOutputConverter`]: Convert to HTML format
//! - [`PlainTextConverter`]: Convert to plain text
//!
//! # Example
//!
//! ```ignore
//! use crate::pipeline::converters::{OutputConverter, MarkdownOutputConverter};
//! use crate::pipeline::TextPipelineConfig;
//!
//! let converter = MarkdownOutputConverter::new();
//! let config = TextPipelineConfig::default();
//! let output = converter.convert(&ordered_spans, &config)?;
//! ```

mod html;
// For the host-only tests of `document.rs`.
pub mod toc_detector;
use crate::layout::TextSpan;

/// Bullet glyphs commonly used as list markers in PDFs, whatever the font.
///
/// U+F0B7 is the Symbol font's bullet: a symbol font with a Microsoft symbol
/// cmap (3,0) maps byte `xx` to U+F0xx, and Symbol's `0xB7` is its bullet.
const BULLET_CHARS: &[char] = &[
    '►', '•', '▪', '▸', '‣', '◦', '●', '■', '◆', '○', '□', '❍', '❖', '✓', '✔', '➢', '➤', '\x7f',
    '\u{F0B7}',
];

/// Bullets of the Wingdings family, as the private-use code points its
/// symbol cmap gives them (`l` ●, `n` ■, `o` □, `q` ❑, `u` ◆, `v` ❖, `0xA7` ▪,
/// and the arrow and check bullets `0xD8`, `0xFA`, `0xFC`). The same codes
/// in the Symbol font are Greek letters (`l` λ, `n` ν, `u` υ, `q` θ, `o` ο,
/// `v` ϖ), so they are bullets only in a dingbat font.
const DINGBAT_BULLETS: &[char] = &[
    '\u{F06C}', '\u{F06E}', '\u{F06F}', '\u{F071}', '\u{F075}', '\u{F076}', '\u{F0A7}', '\u{F0D8}',
    '\u{F0FA}', '\u{F0FC}',
];

/// A font's face without its subset tag (ISO 32000-1:2008 §9.6.4: six upper
/// case letters and a plus sign before the name), so two subsets of one face
/// are one face.
fn face_of(name: &str) -> &str {
    match name.split_once('+') {
        Some((tag, face)) if tag.len() == 6 && tag.bytes().all(|b| b.is_ascii_uppercase()) => face,
        _ => name,
    }
}

/// Whether `t` is a bracketed key, `[AB09]` or `[ABC+09a]`: a bracketed token
/// with no space inside and a letter or figure in it, in any script. Its width
/// is the caller's to bound, by the line it stands on.
pub(crate) fn is_bracketed_key(t: &str) -> bool {
    t.strip_prefix('[')
        .and_then(|k| k.strip_suffix(']'))
        .is_some_and(|k| {
            k.chars().any(char::is_alphanumeric) && !k.chars().any(char::is_whitespace)
        })
}

/// Does a line of text end in a leader run, with or without the number a
/// contents entry ends in? Such a line is a whole entry: the line after it
/// opens another. A run of three glyphs counts only beside an entry number;
/// bare, three dots are a prose ellipsis. A layout heuristic: the
/// specification has no contents pages.
pub(crate) fn ends_with_a_leader(line: &str) -> bool {
    let t = line.trim_end();
    // A page number set directly against the leader (`Chapter 1 ......1`): the
    // digits are the entry's number, and the run before them must be a leader
    // run of five or more, since a short one beside a number is an ellipsis.
    let attached = t.trim_end_matches(|c: char| c.is_ascii_digit());
    if attached.len() != t.len()
        && attached
            .chars()
            .rev()
            .take_while(|c| toc_detector::is_leader_glyph(*c) || c.is_whitespace())
            .filter(|c| toc_detector::is_leader_glyph(*c))
            .count()
            >= 5
    {
        return true;
    }
    // The entry's own number, set off by a space: digits or a roman numeral.
    let without_number = match t.rsplit_once(char::is_whitespace) {
        Some((head, tail))
            if !tail.is_empty()
                && (tail.chars().all(|c| c.is_numeric()) || is_roman_numeral(tail)) =>
        {
            head.trim_end()
        },
        _ => t,
    };
    let leaders = without_number
        .chars()
        .rev()
        .take_while(|c| toc_detector::is_leader_glyph(*c) || c.is_whitespace())
        .filter(|c| toc_detector::is_leader_glyph(*c))
        .count();
    // A short run is an ellipsis unless an entry number follows it.
    leaders >= 5 || (leaders >= 3 && without_number.len() != t.len())
}

/// Whether `word` is a well-formed roman numeral, all lower or all upper
/// case: a word that merely uses roman letters (`mild`) is not a number.
fn is_roman_numeral(word: &str) -> bool {
    let upper = word.to_ascii_uppercase();
    if word != upper && word != word.to_ascii_lowercase() {
        return false;
    }
    let digits: Vec<u32> = upper
        .chars()
        .map(|c| match c {
            'I' => 1,
            'V' => 5,
            'X' => 10,
            'L' => 50,
            'C' => 100,
            'D' => 500,
            'M' => 1000,
            _ => 0,
        })
        .collect();
    if digits.is_empty() || digits.contains(&0) {
        return false;
    }
    // Value by the subtractive rule, then written back: only a well-formed
    // numeral reproduces itself.
    let mut value = 0i64;
    for (i, d) in digits.iter().enumerate() {
        let d = i64::from(*d);
        if digits.get(i + 1).is_some_and(|n| i64::from(*n) > d) {
            value -= d;
        } else {
            value += d;
        }
    }
    let mut left = u32::try_from(value).unwrap_or(0);
    let mut written = String::new();
    for (n, glyph) in [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ] {
        while left >= n {
            written.push_str(glyph);
            left -= n;
        }
    }
    written == upper
}

/// Whether `text` opens with three or more bullet-shaped glyphs in a row: a
/// rating, a divider or a decoration, not a list marker.
fn opens_with_a_glyph_run(text: &str) -> bool {
    text.chars()
        .take_while(|c| BULLET_CHARS.contains(c) || DINGBAT_BULLETS.contains(c))
        .count()
        >= 3
}

/// Whether `font_name` names a dingbat font (Wingdings, Webdings,
/// ZapfDingbats), whose private-use codes are pictographs, not letters.
pub(crate) fn is_dingbat_font(font_name: &str) -> bool {
    let name = font_name.to_ascii_lowercase();
    name.contains("wingding") || name.contains("webding") || name.contains("dingbat")
}

/// The first character of `span` if it is a bullet in that span's font.
fn leading_bullet(span: &TextSpan) -> Option<char> {
    let text = span.text.trim_start();
    let c = text.chars().next()?;
    if opens_with_a_glyph_run(text) {
        return None;
    }
    (BULLET_CHARS.contains(&c)
        || (DINGBAT_BULLETS.contains(&c) && is_dingbat_font(&span.font_name)))
    .then_some(c)
}

/// Whether `span` is a lone bullet glyph, judged in its own font.
pub(crate) fn span_is_bullet(span: &TextSpan) -> bool {
    leading_bullet(span).is_some() && span.text.trim().chars().count() == 1
}

/// The horizontal extent of `span`'s glyphs, without the advances of white
/// space before and after them. The whole box where the run has no
/// per-character widths to measure with, or nothing but white space.
pub(crate) fn inked_extent(span: &crate::layout::TextSpan) -> (f32, f32) {
    let (x0, x1) = (span.bbox.x, span.bbox.x + span.bbox.width);
    let chars: Vec<char> = span.text.chars().collect();
    if span.char_widths.len() != chars.len() || chars.iter().all(|c| c.is_whitespace()) {
        return (x0, x1);
    }
    let lead: f32 = chars
        .iter()
        .zip(&span.char_widths)
        .take_while(|(c, _)| c.is_whitespace())
        .map(|(_, w)| w)
        .sum();
    let trail: f32 = chars
        .iter()
        .zip(&span.char_widths)
        .rev()
        .take_while(|(c, _)| c.is_whitespace())
        .map(|(_, w)| w)
        .sum();
    let (lo, hi) = (x0 + lead, x1 - trail);
    if hi > lo {
        (lo, hi)
    } else {
        (x0, x1)
    }
}

/// Returns `true` if `c` is a CJK character (Chinese, Japanese, or Korean).
fn is_cjk_char(c: char) -> bool {
    crate::text::script_class::is_cjk_or_hangul(c)
}

/// Returns `true` if `c` is a fullwidth or mathematical operator that is
/// commonly embedded inside CJK text without surrounding spaces.
///
/// These characters have slightly wider advances than typical ASCII characters,
/// which can trigger the gap heuristic and insert a spurious space when they
/// appear between CJK glyphs (e.g. `25000≤Q＜40000`).
fn is_fullwidth_or_math_op(c: char) -> bool {
    crate::text::script_class::is_fullwidth_or_math_op(c)
}

/// Check whether two horizontally adjacent spans have a visible gap between them.
///
/// Returns `true` when the horizontal distance between the end of `prev` and
/// the start of `current` exceeds a small fraction of the font size but is not
/// unreasonably large (which would indicate a column break rather than a word
/// gap).
///
/// CJK scripts do not use spaces between words.  When one side of the boundary
/// is a CJK character and the other side is CJK or a fullwidth/math operator
/// (e.g. `≤`, `＜`, `μ`), no space is inserted even if the geometric gap
/// exceeds the threshold.  This mirrors the CJK-pair suppression in the text
/// extraction path (`document.rs`).
/// True for a character belonging to a right-to-left script.
///
/// Covers Hebrew, Arabic and its supplements and presentation forms, Syriac,
/// Thaana and NKo — the ranges ISO 32000-1:2008 14.8.2.3.3 has in mind when it
/// describes right-to-left show-text runs. Used to keep left-to-right
/// positional reasoning from being applied to a script that advances the other
/// way.
fn is_rtl_char(c: char) -> bool {
    matches!(c as u32,
        0x0590..=0x05FF   // Hebrew
        | 0x0600..=0x06FF // Arabic
        | 0x0700..=0x074F // Syriac
        | 0x0750..=0x077F // Arabic Supplement
        | 0x0780..=0x07BF // Thaana
        | 0x07C0..=0x07FF // NKo
        | 0x08A0..=0x08FF // Arabic Extended-A
        | 0xFB1D..=0xFDFF // Hebrew/Arabic Presentation Forms-A
        | 0xFE70..=0xFEFC // Arabic Presentation Forms-B (U+FEFF is BN, not RTL)
    )
}

/// True for a character that establishes left-to-right reading on its own.
///
/// Unicode Standard Annex #9 sorts characters into strong, weak and neutral
/// types, and only the strong ones carry a direction. A Latin, Greek, Cyrillic
/// or Han letter is strong; digits and `/`, `%`, `-`, `#` are weak or neutral
/// and take their direction from whatever surrounds them. ISO 32000-1:2008
/// Table 344 defers to that annex by name — a writing mode's
/// inline-progression direction "is subject to local override within the text
/// being laid out, as described in Unicode Standard Annex #9, The
/// Bidirectional Algorithm".
///
/// So a run of digits is evidence of nothing. It reads left-to-right in a Latin
/// paragraph and right-to-left in an Arabic one, and its geometry alone cannot
/// say which.
fn is_strong_ltr_char(c: char) -> bool {
    c.is_alphabetic() && !is_rtl_char(c)
}

pub(crate) fn has_horizontal_gap(prev: &TextSpan, current: &TextSpan) -> bool {
    has_horizontal_gap_in(prev, current, false)
}

/// Whether a change of font between two runs is one the reader sees. Only
/// one family drawn from two font resources (`AV` from one, an accented `Ś`
/// from a second of the same family under another vendor's name) changes
/// nothing on the page: one family name, upright in both, of one weight, the
/// seam's letters of one script. Any other change (a text font's `where`
/// meeting a mathematical `𝑟`, two italic faces of two families) is seen.
pub(crate) fn font_change_is_visible(prev: &TextSpan, current: &TextSpan) -> bool {
    let seam_one_script = prev
        .text
        .trim_end()
        .chars()
        .last()
        .zip(current.text.trim_start().chars().next())
        .is_some_and(|(a, b)| one_script(a, b));
    let unseen = !prev.is_italic
        && !current.is_italic
        && prev.font_weight.is_bold() == current.font_weight.is_bold()
        && seam_one_script
        && one_family_name(&prev.font_name, &current.font_name);
    !unseen
}

/// Whether two font names, past any subset tag and style suffix, share the
/// family's name: a common start of six letters or more, at least half the
/// shorter name (`TimesNewRomanMTStd` and `TimesNewRomanPSMT`; not `CMMI10`
/// and `CMR10`).
pub(crate) fn one_family_name(a: &str, b: &str) -> bool {
    let family = |n: &str| {
        let n = crate::fonts::unicode_decode::strip_subset_tag(n);
        n.split(['-', ',']).next().unwrap_or(n).to_string()
    };
    // A font without a name is reported under a placeholder; the placeholder
    // names no family, and two such fonts are not shown to be one face.
    if [a, b]
        .iter()
        .any(|n| n.is_empty() || *n == crate::fonts::font_dict::UNNAMED_FONT)
    {
        return false;
    }
    let (a, b) = (family(a), family(b));
    let common = a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count();
    let shorter = a.chars().count().min(b.chars().count());
    common >= 6 && 2 * common >= shorter
}

/// The size a seam between two runs is measured in: the smaller run's, since a
/// word space is set in one of the two fonts and the smaller makes the lower bar,
/// except at a sign after a smaller run. A script ends before the sign that
/// follows it at the larger size, and the gap there is the script's own spacing,
/// set in that larger size (`x^n)`, `f^(w-1)-i`).
pub(crate) fn seam_em(prev: &TextSpan, current: &TextSpan) -> f32 {
    seam_em_of(prev.font_size, current.font_size, current.text.chars().next())
}

/// [`seam_em`] from the two runs' sizes and the first character after the
/// seam.
pub(crate) fn seam_em_of(prev_size: f32, current_size: f32, current_head: Option<char>) -> f32 {
    let sign_after_smaller = prev_size < current_size
        && current_head.is_some_and(|c| !c.is_alphanumeric() && !c.is_whitespace());
    if sign_after_smaller {
        current_size
    } else {
        prev_size.min(current_size)
    }
}

/// The share of the seam's em ([`seam_em_of`]) a gap must exceed to set two
/// runs on one line a word apart. A word space is about a quarter of an em,
/// so this catches gaps of more than about 60 % of one.
const WORD_SPACE_EM: f32 = 0.15;

/// The least gap, in points, that sets two runs on one line a word apart.
///
/// Nothing in a content stream marks a space between two runs: each run's
/// position is set by the text matrix (ISO 32000-1 §9.4.4), and the gap the
/// page leaves is the only evidence. The gap is measured against 0.15 of an em,
/// and which run's em depends on the surface ([`SeamEm`]): plain text measures
/// it in the seam's em ([`seam_em_of`], the smaller run's), the converters and
/// the word list in the larger run's. Every surface reads its bar here.
///
/// The two conventions differ on purpose, and real documents say why. Measured in
/// the smaller em, a converter split what it renders as one word: small
/// capitals (`R` then `ELATED`), a script stepping back up to its line's size
/// (`Zⱼ` then `T₀`), mixed-size mathematics. Measured in the larger em, plain
/// text fused two words of an OCR layer whose sizes are estimated one by one
/// (a 13 pt word beside a 9 pt one on one baseline), and an affiliation mark to
/// the name before it. Where either size is missing, the larger is used, so a
/// run with no size cannot drive the bar to the floor and split everything.
pub(crate) fn word_space_bar(
    prev_size: f32,
    current_size: f32,
    current_head: Option<char>,
    em: SeamEm,
) -> f32 {
    let em = if prev_size > 0.0 && current_size > 0.0 && em == SeamEm::Seam {
        seam_em_of(prev_size, current_size, current_head)
    } else {
        prev_size.max(current_size)
    };
    em.max(1.0) * WORD_SPACE_EM
}

/// Which run's em a surface measures a seam's gap in ([`word_space_bar`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SeamEm {
    /// Plain text: the seam's em, the smaller run's ([`seam_em_of`]).
    Seam,
    /// The converters and the word list: the larger run's.
    Larger,
}

/// [`word_space_bar`] for the seam between two runs.
pub(crate) fn word_space_bar_between(prev: &TextSpan, current: &TextSpan, em: SeamEm) -> f32 {
    word_space_bar(prev.font_size, sign_size_after(prev, current), current.text.chars().next(), em)
}

/// The size a sign after `prev` is measured in: its own, except for a glyph
/// drawn across several lines — over two and a half times `prev`'s size, its
/// baseline more than `prev`'s size off `prev`'s (a brace beside a stack of
/// lines). Such a glyph is no base `prev` is a script of, and the gap before
/// it is measured in `prev`. A large delimiter of a display formula sits on
/// its line and keeps its own size. Layout heuristic.
pub(crate) fn sign_size_after(prev: &TextSpan, current: &TextSpan) -> f32 {
    // On the baselines the runs were drawn on: a span's box stands on its
    // baseline (`bbox.y`), less the move a script snap made
    // (`drawn_part_of_self`), whatever the glyph's own depth below it.
    let baseline = |s: &TextSpan| s.bbox.y + s.snap_shift;
    let spans_lines = current.font_size > 2.5 * prev.font_size
        && (baseline(current) - baseline(prev)).abs() > prev.font_size;
    if spans_lines {
        prev.font_size
    } else {
        current.font_size
    }
}

/// Is the seam between `prev` and `next` inside CJK writing, which sets no
/// word spaces: two CJK characters, or CJK punctuation (`。`, `、`) or a
/// full-width form (`！`, `（`) on either side, whose own advance carries
/// its spacing. A change of font says nothing about a space there. A CJK
/// character beside a Latin word is not such a seam.
pub(crate) fn cjk_seam_takes_no_space(prev: &str, next: &str) -> bool {
    let punct = |c: char| matches!(c, '\u{3000}'..='\u{303F}' | '\u{FF00}'..='\u{FFEF}');
    let (tail, head) = (prev.chars().next_back(), next.chars().next());
    tail.is_some_and(punct)
        || head.is_some_and(punct)
        || (tail.is_some_and(is_cjk_char) && head.is_some_and(is_cjk_char))
}

/// Is the seam between `prev` and `next` one a font change does not make a
/// word space: before closing punctuation (`M` then `,`), inside a bracket
/// (`(` then `f`, `f` then `)`), at a hyphen (`X` then `-module`), at a
/// solidus (`T` then `/c`), at a script or modifier letter (`N` then `₊₁`,
/// `ˆ`), or a bracket opening on a letter (`f` then `(X)`, a function's
/// argument). Mathematics changes font at each of these, a tenth of an em or
/// so apart, and none is a word boundary.
pub(crate) fn font_change_seam_is_punctuation(prev: &str, next: &str) -> bool {
    let tail = prev.chars().next_back();
    let head = next.chars().next();
    let hyphen = |c: char| matches!(c, '-' | '\u{2010}' | '\u{2011}');
    // A hyphen joining letters; one before a digit is a minus sign opening a
    // number (`0.95` then `-0.02`), a word apart.
    let mut after_head = next.chars().skip(1);
    let mut before_tail = prev.chars().rev().skip(1);
    // Superscript and subscript forms, primes, and spacing modifier letters.
    let attached = |c: char| {
        matches!(c, '/' | '\u{00B2}' | '\u{00B3}' | '\u{00B9}' | '\u{02B0}'..='\u{02FF}'
            | '\u{2032}'..='\u{2037}' | '\u{2070}'..='\u{209F}')
    };
    head.is_some_and(|c| matches!(c, ',' | '.' | ';' | ':' | '!' | '?' | ')' | ']' | '}'))
        || tail.is_some_and(|c| matches!(c, '(' | '[' | '{'))
        || head.is_some_and(attached)
        || tail.is_some_and(attached)
        || (head.is_some_and(hyphen) && after_head.next().is_some_and(char::is_alphabetic))
        || (tail.is_some_and(hyphen) && before_tail.next().is_some_and(char::is_alphabetic))
        || (tail.is_some_and(char::is_alphanumeric) && head.is_some_and(|c| matches!(c, '(' | '[')))
}

/// Whether two names are of one face: a subset's six-letter tag (ISO 32000-1:2008
/// §9.6.4) only says which subset, and a producer may split a face into several.
pub(crate) fn same_face(a: &str, b: &str) -> bool {
    a == b
        || crate::fonts::unicode_decode::strip_subset_tag(a)
            == crate::fonts::unicode_decode::strip_subset_tag(b)
}

/// Whether two runs are of one face: by their names ([`same_face`]), and for
/// runs under the placeholder a font that names itself nowhere is reported
/// under (a Type 3 font with neither a descriptor nor a `/Name`, Table 112),
/// which tells no such font from another, by the font each run was drawn
/// with ([`TextSpan::font_key`]).
pub(crate) fn same_face_of(a: &TextSpan, b: &TextSpan) -> bool {
    let unnamed = crate::fonts::font_dict::UNNAMED_FONT;
    if a.font_name == unnamed && b.font_name == unnamed {
        return a.font_key == b.font_key;
    }
    same_face(&a.font_name, &b.font_name)
}

/// Whether two runs are of one font resource: by their exact names (two
/// subsets of one face are two), and under the unnamed-font placeholder by
/// the font each run was drawn with ([`TextSpan::font_key`]).
pub(crate) fn same_font_of(a: &TextSpan, b: &TextSpan) -> bool {
    a.font_name == b.font_name
        && (a.font_name != crate::fonts::font_dict::UNNAMED_FONT || a.font_key == b.font_key)
}

/// A run's start along its own line, its place across it and its length, in the
/// frame it reads upright in. Its stored box may be turned: `page_bbox` is the box
/// as displayed, and the rotation left in it says which way the run advances there.
/// A half turn applied to a page leaves its runs upright as displayed with nothing
/// of their rotation left to undo (`map_span_into_rotated_frame`); a quarter turn
/// leaves each run's own rotation less the page's.
fn along_and_across(s: &TextSpan) -> (f32, f32, f32) {
    let b = s.page_bbox();
    let applied = if s.page_rotation_applied.rem_euclid(360) == 180 {
        0.0
    } else {
        s.page_rotation_applied as f32
    };
    let residual = (s.rotation_degrees - applied).rem_euclid(360.0);
    if (residual - 90.0).abs() < 0.5 {
        (b.y, -b.x, b.height)
    } else if (residual - 270.0).abs() < 0.5 {
        (-(b.y + b.height), b.x, b.height)
    } else if (residual - 180.0).abs() < 0.5 {
        (-(b.x + b.width), -b.y, b.width)
    } else {
        (b.x, b.y, b.width)
    }
}

/// Where a run ends along its line, and its size: what [`are_labels_drawn_across`]
/// asks of the run before the pair it judges.
#[derive(Debug, Clone, Copy)]
pub(crate) struct RunEnd {
    size: f32,
    end: f32,
    rotation: f32,
}

impl RunEnd {
    pub(crate) fn of(s: &TextSpan) -> Self {
        let (along, _, len) = along_and_across(s);
        Self {
            size: s.font_size.abs(),
            end: along + len,
            rotation: s.rotation_degrees,
        }
    }
}

/// Whether `s` is set smaller than the run drawn before it and begins within that
/// run's em of its end: a script of it, a script's own script, or a piece of a
/// fraction set in it (ISO 32000-1:2008 §9.4.4 places each by its own matrix).
/// The `1.15` is the size step the script pass takes for a base.
fn follows_a_larger_run(before: Option<RunEnd>, s: &TextSpan) -> bool {
    let Some(b) = before else {
        return false;
    };
    let (along, _, _) = along_and_across(s);
    b.rotation == s.rotation_degrees
        && b.size > 1.15 * s.font_size.abs()
        && along - b.end >= -0.25 * b.size
        && along - b.end <= b.size
}

/// [`are_runs_of_two_lines`], unless the first of the pair is set smaller than the
/// run before it, as a script or a fraction's piece is: a subscript and the
/// superscript stacked over it, or a numerator and its denominator, stand across
/// each other as two labels do, and are one word.
pub(crate) fn are_labels_drawn_across(
    before: Option<RunEnd>,
    prev: &TextSpan,
    current: &TextSpan,
) -> bool {
    !follows_a_larger_run(before, prev) && are_runs_of_two_lines(prev, current)
}

/// Whether two runs of one face and size are two labels drawn across each other:
/// the second begins inside the first's advance, past a seam's kern, on baselines
/// further apart than a script is ever raised (`SCRIPT_SHIFT_EM`) and closer than a
/// line of that type, whose body would not reach the other's. No word's glyphs stand
/// so (ISO 32000-1:2008 §9.4.4 places each run by its own matrix), so they are two
/// words whatever a gap test makes of them. Overlapping by half the shorter one or
/// more they are stacked, as a tightly led wrapped line stands under the last, and
/// the line tests have them.
///
/// Within the seam's kern nothing tells a label from a piece of a word set off its
/// baseline, and they stay as the gap test leaves them. A letter or a digit stands
/// on one side at least: two signs overlapping so are pieces of one tall sign, and a
/// mark over its base is its own cluster, not a label.
pub(crate) fn are_runs_of_two_lines(prev: &TextSpan, current: &TextSpan) -> bool {
    let size = prev.font_size.abs().max(current.font_size.abs()).max(1.0);
    if prev.wmode != 0
        || current.wmode != 0
        || prev.rotation_degrees != current.rotation_degrees
        || !same_face_of(prev, current)
        || (prev.font_size - current.font_size).abs() > 0.1 * size
    {
        return false;
    }
    let (prev_along, prev_across, prev_len) = along_and_across(prev);
    let (along, across, len) = along_and_across(current);
    let gap = along - (prev_along + prev_len);
    if along <= prev_along
        || -gap >= 0.5 * prev_len.min(len)
        || gap >= -crate::document::PdfDocument::MIDWORD_SEAM_MAX_EM * size
        || (prev_across - across).abs() <= crate::utils::SCRIPT_SHIFT_EM.1 * size
        || (prev_across - across).abs() >= size
    {
        return false;
    }
    let (Some(p), Some(c)) = (prev.text.chars().next_back(), current.text.chars().next()) else {
        return false;
    };
    let base = crate::text::script_class::base_before_last(&prev.text);
    !crate::text::script_class::continues_cluster(base, p, c, gap / size)
        && (p.is_alphanumeric() || c.is_alphanumeric())
}

/// [`has_horizontal_gap`], with `run_ltr` set when a run the spans were cut
/// from read left to right.
fn has_horizontal_gap_in(prev: &TextSpan, current: &TextSpan, run_ltr: bool) -> bool {
    // Runs on different writing axes are not comparable along page-x at all.
    // ISO 32000-1:2008 9.4.4: a glyph's displacement is interpreted in text
    // space, so a 90-degree run's `bbox.width` is its advance along a
    // physically vertical axis. Subtracting it from a horizontal run's x gave
    // `72 - (32 + 343.30) = -303.30` for a rotated marginal stamp beside a body
    // line, which read as "no gap" and glued the two together.
    if (prev.rotation_degrees - current.rotation_degrees).abs() > 0.5 {
        return true;
    }
    // A field's value and the text beside it are two words, however close
    // (see `is_widget_span`).
    if crate::document::is_widget_span(prev) != crate::document::is_widget_span(current) {
        return true;
    }
    // Past that guard both runs share one writing frame, so the displayed
    // boxes are comparable and are the only ones that mean anything. For a
    // rotated run the stored `bbox` is transposed — the advance sits in
    // `height` and `width` is just the font size — so a month label and the
    // year beneath it on a chart's rotated axis overlapped along x and read as
    // one word (`Nov07`). `page_bbox` is the identity at rotation 0, so
    // upright text cannot move.
    let prev_box = prev.page_bbox();
    let curr_box = current.page_bbox();
    let font_size = prev.font_size.max(current.font_size).max(1.0);
    let prev_end_x = prev_box.x + prev_box.width;
    let gap = curr_box.x - prev_end_x;
    let threshold = word_space_bar_between(prev, current, SeamEm::Larger);
    // Sub-em gaps are inter-glyph kerning — no space needed.  ANY gap
    // larger than that, including gaps >5 em (column boundaries on
    // wide tables), must result in a
    // space.  The previous `gap < 5 em` upper bound made the caller
    // concatenate without separator for huge gaps, gluing tokens like
    // `3.80%` + `4.41%` into `3.80%4.41%` when the rate-table cells
    // sit ~265 pt apart and the table detector wasn't able to capture
    // them as a real grid.
    // A span that ends before the previous one begins cannot be a
    // continuation of it: the two are separated by a reading discontinuity —
    // a new line, a new column, or a re-ordered run on an OCR text layer
    // whose baselines jitter enough to scramble the row grouping. Treating
    // that as "no gap" concatenated tokens that were never adjacent, so
    // `It is the` came out as `theisIt`. Only a *complete* backward step
    // counts: a small negative gap is glyph overlap (accent composition, an
    // over-wide advance estimate) and must stay unseparated.
    //
    // The premise holds only for a left-to-right run. In Arabic, Hebrew and
    // the other right-to-left scripts a continuation steps *leftward* by
    // definition, so every glyph pair in a right-to-left word satisfies the
    // test and the word is split into single letters. Word-final forms often
    // carry a zero advance here as well, which makes the apparent step even
    // larger. So the rule is scoped to runs with no right-to-left character on
    // either side; a right-to-left run falls back to the plain gap test, which
    // is what separated its words correctly before.
    // A *large* backward jump is a discontinuity even when the two boxes still
    // overlap. Requiring a complete step missed the case where a second
    // overlaid layer, or a run re-ordered on an OCR text layer, starts well to
    // the left of where the previous run ended but stretches past its start:
    // "…Labeling Technologies" ending at 396.07 followed by a run beginning at
    // 205.31 is a gap of −190.76 pt, and the two were concatenated as
    // "TechnologiesA Guide". The bound mirrors the one `extract_text` uses for
    // the same judgement (twenty ems), which is far outside the range of the
    // glyph overlap this rule exists to tolerate.
    let backward_em = prev.font_size.max(current.font_size).max(6.0) * 20.0;
    //
    // Carrying no right-to-left character does not establish that a run is
    // left-to-right, because digits and their separators establish no direction
    // at all. A Persian form's `1403/09/19` is drawn right-to-left like the
    // words around it, but `19`, `/` and `09` hold no strong character of
    // either script, so a guard keyed on right-to-left characters never sees
    // them and the rule split every date, percentage and section number it met:
    // `19 / 09 /1403`, `50 %`, `5 2`.
    //
    // The test needs positive evidence rather than the absence of contrary
    // evidence, so it applies only where some strong left-to-right character is
    // present and no right-to-left one is.
    // Where the previous run's glyph widths are known (§9.4.4 puts its end
    // exactly), a run that starts further back than that run's last glyph,
    // by more than half an em, and begins with a letter or a digit is drawn
    // over it — a chart's labels colliding — not the next letters of its
    // word. An accent or a script set back over its base begins with no
    // letter, and the composition pass has taken spacing accents already.
    // Upright runs only: a turned run's page box spans its height across
    // the page's x, so page x says nothing of where along its line it is.
    // On one baseline only: a run starting back on a later line is the
    // next line (a hyphenated word's tail, a date under a line), not one
    // drawn over this run.
    let overdrawn = prev.rotation_degrees == 0.0
        && current.rotation_degrees == 0.0
        && (prev_box.y - curr_box.y).abs() <= 0.25 * font_size
        && prev.char_widths.len() == prev.text.chars().count()
        && prev
            .char_widths
            .last()
            .is_some_and(|&last| gap < -(last.abs() + 0.5 * font_size))
        && current
            .text
            .chars()
            .next()
            .is_some_and(char::is_alphanumeric);
    // A run set wholly back of the previous one on its baseline, more than
    // a word space clear of it, is apart from it whatever the direction its
    // characters set: figures and signs set none, and a chart's figures a
    // column apart, drawn right to left, are two words. No glyph of one
    // word lies a word space from the next, so a run within a word does not
    // part, and the pieces of a right-to-left date or number stand closer
    // than a space. Runs of a right-to-left script keep the plain gap test
    // (their glyphs may carry no advance, and a word steps leftward), as
    // do runs of no width, whose ends are not known.
    let parted_backward = curr_box.x + curr_box.width <= prev_box.x
        && prev_box.x - (curr_box.x + curr_box.width) > threshold
        && prev_box.width > 0.0
        && curr_box.width > 0.0
        && (prev_box.y - curr_box.y).abs() <= 0.25 * font_size
        && !prev.text.chars().any(is_rtl_char)
        && !current.text.chars().any(is_rtl_char);
    let steps_backward = parted_backward
        || (curr_box.x + curr_box.width <= prev_box.x || gap < -backward_em || overdrawn)
            && !prev.text.chars().any(is_rtl_char)
            && !current.text.chars().any(is_rtl_char)
            && (run_ltr
                || prev.text.chars().any(is_strong_ltr_char)
                || current.text.chars().any(is_strong_ltr_char));
    if gap <= threshold && !steps_backward {
        return false;
    }

    // The same two rules `extract_text` applies (`should_insert_space`):
    // inside a grapheme cluster or syllable there is no word break, and
    // between characters of text written without spaces between words — or a
    // full-width or mathematical operator set among them — a gap is spacing
    // unless it is most of a full-width cell (`UNSPACED_SEPARATION_EM`).
    let prev_last = prev.text.chars().next_back();
    let curr_first = current.text.chars().next();
    if let (Some(p), Some(c)) = (prev_last, curr_first) {
        let base = crate::text::script_class::base_before_last(&prev.text);
        if crate::text::script_class::continues_cluster(base, p, c, gap / font_size) {
            return false;
        }
        // Such text runs along one baseline: two runs of it whose baselines
        // stand most of a line apart — a table cell centred beside the
        // first line of its neighbour — are two pieces however close.
        let spaceless = crate::text::script_class::is_spaceless_script_char;
        let one_baseline = (prev_box.y - curr_box.y).abs() <= font_size * 0.5;
        if (spaceless(p) || is_fullwidth_or_math_op(p))
            && (spaceless(c) || is_fullwidth_or_math_op(c))
            && (spaceless(p) || spaceless(c))
            && one_baseline
            && gap <= font_size * crate::text::script_class::UNSPACED_SEPARATION_EM
        {
            return false;
        }
    }

    true
}

/// Two spans a table cell renders one after the other need a separator when
/// they are not on the same line, whatever their horizontal relationship.
///
/// The cell renderers asked only `has_horizontal_gap`, which compares x. A
/// cell that stacks its members vertically — a CAD sheet's contour labels, a
/// wrapped sentence — has consecutive spans at nearly the same x and different
/// y, so that test found no gap and ran them together, inventing words the
/// page never draws (`128` above `126` became `128126`). The paragraph path
/// has always inserted a separator between lines; the cell path had no
/// equivalent.
///
/// The 0.5 × font-size threshold is the same line test used throughout.
pub(crate) fn spans_are_stacked(prev: &TextSpan, current: &TextSpan) -> bool {
    let font_size = prev.font_size.max(current.font_size).max(1.0);
    line_separation_y(prev, current) >= font_size * 0.5
}

/// Does a line ending and the run beneath it form a hyphenated wrap that must
/// be closed?
///
/// Two markers do this job. U+00AD is the one ISO 32000-1:2008 §14.8.2.2.3
/// names — a break offered *inside* a word — and an ordinary hyphen is what a
/// typesetter leaves at a line end when it breaks one. Both mean the same
/// thing to a reader and neither is content.
///
/// The distinction the shared rule already draws, and the reason a fix cannot
/// simply delete every hyphen at a line end: a **lowercase** tail continues a
/// wrapped word, while a capital marks a proper-noun compound that keeps its
/// hyphen (`co-` / `Worker` is not `coWorker`). U+00AD carries no such
/// ambiguity — it is only ever a wrap — so it accepts either case, exactly as
/// `converters::whitespace::dehyphenate_line_breaks` does for the text
/// surface.
///
/// Geometry, not string shape, is what says a line ended here, and it is gone
/// once the output is a string — which is why this lives at assembly rather
/// than in a pass over the result.
/// What to do with the hyphen or soft hyphen at a closing wrap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WrapClose {
    /// Strip this many bytes from the end of the line — the marker — and join.
    StripMarker(usize),
    /// Join, but **keep** the hyphen: it belongs to the word.
    KeepHyphen,
}

/// Marks a compound `hyphenated_words_drawn_mid_line` met more than once.
const COMPOUND_DRAWN_AGAIN_PREFIX: &str = "\u{1}a:";

/// Marks a standalone word among the compounds of `hyphenated_words_drawn_mid_line`.
const STANDALONE_WORD_PREFIX: &str = "\u{1}w:";

/// Marks two neighbouring parts of a longer compound the document draws
/// mid-line (`garden-state` of `store-garden-state`).
const COMPOUND_PAIR_PREFIX: &str = "\u{1}p:";

/// How far, as a share of the larger size, the run read after a line that
/// ends on a wrap hyphen may differ in size from the hyphenated run and still
/// continue its word. A word wraps in its own size; a margin note or a
/// figure's label is set a fifth smaller or more.
pub(crate) const WRAP_SIZE_SLACK: f32 = 0.15;

/// Whether `text` is a number alone (ASCII digits, blank around them): the
/// shape the de-hyphenator sets aside between a wrap's halves, and a margin's
/// line number.
pub(crate) fn is_lone_number(text: &str) -> bool {
    let t = text.trim();
    !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit())
}

/// Whether the run read after `prev`, a line's last run ending on a wrap
/// hyphen, is set in another size and so continues no word: a word wraps in
/// its own size, and a run [`WRAP_SIZE_SLACK`] off it is a note in the margin
/// beside the next line or a figure's label. `span` is the next run; `rest`
/// the runs read after it. A number alone in the margin between the halves —
/// a line or page number left of the next run or right of the broken line —
/// is set aside by the de-hyphenator, so the run measured is the next one
/// with ink; a number inside the column (a note's marker opening a note's
/// line) is measured itself. An OCR layer's sizes are estimates (`Tr` 3 or 7,
/// §9.3.6) and are not compared. Layout heuristic.
pub(crate) fn wrap_run_of_another_size<'a>(
    prev: &TextSpan,
    span: &'a TextSpan,
    rest: impl IntoIterator<Item = &'a TextSpan>,
) -> bool {
    if !prev.text.trim_end().ends_with('-') {
        return false;
    }
    let measured = if is_lone_number(&span.text) {
        rest.into_iter()
            .find(|s| !s.text.trim().is_empty())
            .filter(|next| {
                let margin = 0.5 * next.font_size.max(prev.font_size).max(1.0);
                span.bbox.x + span.bbox.width < next.bbox.x - margin
                    || span.bbox.x > prev.bbox.x + prev.bbox.width + margin
            })
            .unwrap_or(span)
    } else {
        span
    };
    let estimated = |s: &TextSpan| matches!(s.render_mode, 3 | 7);
    !estimated(prev)
        && !estimated(measured)
        && !measured.text.trim().is_empty()
        && (measured.font_size - prev.font_size).abs()
            > WRAP_SIZE_SLACK * measured.font_size.max(prev.font_size)
}

/// Whether `prev` ends in a space that `span`, on its baseline, is drawn over:
/// it starts more than half that space back inside `prev`'s advance, so the
/// space opened no gap on the page (§9.4.4: the next run was drawn over its
/// advance) and parts nothing — two subsets of one face, a value `5k ` and its
/// unit `Ω`. Only for a short run (within an em and a half of its start: past
/// that the overlap is an inflated width table's) whose advances come from a
/// real width table (three distinct advances or more; a missing `/Widths`
/// gives every glyph one advance and overlaps runs that do not meet). Layout
/// heuristic.
pub(crate) fn trailing_space_drawn_over(prev: &TextSpan, span: &TextSpan) -> bool {
    let fs = prev.font_size.max(span.font_size);
    if !(span.bbox.x > prev.bbox.x
        && span.bbox.x - prev.bbox.x <= 1.5 * fs
        && (prev.bbox.y - span.bbox.y).abs() < 2.0f32.min(0.5 * prev.font_size.min(span.font_size))
        && prev.text.ends_with(' ')
        && !prev.text.ends_with("  ")
        && !span.text.starts_with(char::is_whitespace)
        && has_proportional_advances(prev))
    {
        return false;
    }
    let space = (prev.char_widths.len() == prev.text.chars().count())
        .then(|| prev.char_widths.last().copied())
        .flatten()
        .filter(|w| *w > 0.0)
        .unwrap_or(0.25 * prev.font_size);
    // An invisible text layer's word pieces (an OCR layer, render mode 3 or
    // 7, its boxes estimated) drawn back into the previous piece's letters:
    // the pieces are one word (`Le ` + `ad`), whatever the fonts. Drawn text keeps the rule below: a
    // label or a large initial set against the next word is its own word.
    let invisible = |s: &TextSpan| matches!(s.render_mode, 3 | 7);
    // Letters on both sides of the seam: a rule of underscores drawn after a
    // word is a field, not the word's rest.
    let letters_meet = prev.text.trim_end().ends_with(char::is_alphabetic)
        && span.text.starts_with(char::is_alphabetic);
    // Only drawn back into the letters: a piece starting past the last
    // letter's ink, however little, follows the space the layer itself
    // wrote (§14.8.2.5), and a scanner's layer that starts every word a
    // little early over the space before it keeps its words apart.
    let into_the_ink = span.bbox.x < prev.bbox.x + prev.bbox.width - space - 0.05 * fs;
    let ocr_pieces = invisible(prev) && invisible(span) && letters_meet && into_the_ink;
    span.bbox.x - (prev.bbox.x + prev.bbox.width) < -0.5 * space
        && !starts_a_word_space_past_the_ink(prev, span)
        // Two subsets of one face (the value's and its unit's): a space
        // drawn and then overdrawn by the same font's next word is that
        // font's own word boundary (§14.8.2.5), and a change of face (roman
        // to italic, a serif to a sans) is a word boundary in running text;
        // both keep the space however the runs were placed.
        && (ocr_pieces
            || prev.font_name != span.font_name
                && face_of(&prev.font_name) == face_of(&span.font_name))
}

/// Whether `span` starts a word space (a fifth of an em) or more past the
/// last inked glyph of `prev`, a run ending in a space: the space stands
/// there, however far its advance reaches. A space widened by word spacing
/// reaches over the next word (`to ` then `the`), while a unit drawn against
/// a value's last glyph (`5k ` then `Ω`) starts at its ink. Measured by the
/// run's own advances; without them nothing is known past the box.
pub(crate) fn starts_a_word_space_past_the_ink(prev: &TextSpan, span: &TextSpan) -> bool {
    let n = prev.text.chars().count();
    if prev.char_widths.len() != n {
        return false;
    }
    let trailing = prev
        .text
        .chars()
        .rev()
        .take_while(|c| c.is_whitespace())
        .count();
    let ink: f32 = prev.char_widths[..n - trailing].iter().sum();
    let ink_end = prev.bbox.x + ink;
    ink_end.is_finite() && span.bbox.x - ink_end >= 0.2 * prev.font_size.max(span.font_size)
}

/// Whether `span`'s per-glyph advances come from a real width table: three
/// distinct advances or more. A missing `/Widths` falls back to one advance
/// for every glyph, and a coarse table to two.
pub(crate) fn has_proportional_advances(span: &TextSpan) -> bool {
    let mut distinct: Vec<i32> = Vec::with_capacity(3);
    for w in span.char_widths.iter().map(|w| (w * 100.0).round() as i32) {
        if !distinct.contains(&w) {
            distinct.push(w);
            if distinct.len() >= 3 {
                return true;
            }
        }
    }
    false
}

/// Whether `span` is a blank run lying within the run of ink `prev` on its
/// line. Drawn under that run's glyphs it opens no gap where it stands; read
/// after the run, it put a space into the word the next run goes on with
/// (`e` + ` ` + `ffort`). One reaching over the run's last glyph lies under
/// it only when `next`, the run read after the blank, goes on from the ink's
/// end on its baseline (`Vasudev` + ` ` + `an`); with nothing after it on
/// the line it is the word space at the line's end, and dropped it glued the
/// line's last word to the next line's first. Layout heuristic.
pub(crate) fn blank_run_lies_under(
    prev: &TextSpan,
    span: &TextSpan,
    next: Option<&TextSpan>,
) -> bool {
    let fs = prev.font_size.max(1.0);
    let ink_end = prev.bbox.x + prev.bbox.width;
    let within = !span.text.is_empty()
        && span.text.trim().is_empty()
        && !prev.text.trim().is_empty()
        && prev.rotation_degrees == 0.0
        && span.rotation_degrees == 0.0
        && prev.bbox.x < span.bbox.x
        && span.bbox.x + span.bbox.width <= ink_end
        && (prev.bbox.y - span.bbox.y).abs() < 0.5 * fs;
    if !within {
        return false;
    }
    let last_glyph = (prev.char_widths.len() == prev.text.chars().count())
        .then(|| prev.char_widths.last().copied())
        .flatten()
        .filter(|w| *w > 0.0)
        .unwrap_or(0.5 * fs);
    // Ink of the run itself after the blank.
    if span.bbox.x + span.bbox.width <= ink_end - last_glyph {
        return true;
    }
    // The next run goes on from the ink's end on its baseline: a word's rest,
    // or a second blank that is the word space itself (`e` drawn with one
    // blank over it and one after it: one space, not two). A word's rest
    // meets the ink; a run starting a gap past it (a tenth of an em or
    // more) is the next word, and the blank drawn before it is the space
    // between them, however small that blank is drawn.
    next.is_some_and(|n| {
        n.rotation_degrees == 0.0
            && (n.bbox.y - prev.bbox.y).abs() < 0.5 * fs
            && n.bbox.x >= span.bbox.x
            && n.bbox.x < ink_end + 0.1 * fs
    })
}

/// Is `word` part of an address — a URL or a path — whose hyphens are the
/// address's own, never a typesetter's word division?
///
/// A single slash between two plain words does not make one: words joined by
/// a slash (`input/output`, `handheld/desktop`) are prose, and a wrap inside
/// their last word is the typesetter's like any other. An address names its
/// scheme (`https://`), opens with `www.`, `/`, `./`, `../` or `~/`, puts a
/// host before its first slash — a dotted name whose labels are not single
/// letters (`example.org/`, not `e.g./`) — or is path-shaped: two slashes or
/// more, or a part holding an underscore or a digit (`docs/v2/`,
/// `src/main_loop/`). Layout heuristic on the word's own characters.
pub(crate) fn word_is_an_address(word: &str) -> bool {
    if word.contains("://") || word.starts_with("www.") {
        return true;
    }
    let word = word.trim_start_matches(|c: char| !c.is_alphanumeric() && !"/.~".contains(c));
    if ["/", "./", "../", "~/"].iter().any(|p| word.starts_with(p)) {
        return true;
    }
    let Some((host, _)) = word.split_once('/') else {
        return false;
    };
    if word.matches('/').count() >= 2
        || word
            .split('/')
            .any(|p| p.contains('_') || p.chars().any(|c| c.is_ascii_digit()))
    {
        return true;
    }
    // A host: a label longer than one letter on each side of a dot
    // (`example.org`); `e.g.` and `U.S.` are abbreviations.
    let labels: Vec<&str> = host.split('.').collect();
    labels.windows(2).any(|w| {
        w[0].chars().filter(|c| c.is_alphanumeric()).count() >= 2
            && w[1].chars().filter(|c| c.is_alphanumeric()).count() >= 2
    })
}

/// Add to `into` every hyphenated word the spans draw with the hyphen inside
/// one line: the document's own spelling of its compounds.
///
/// Only a span one line tall counts. A line-end hyphen cannot fall inside such
/// a span, so its `x-y` tokens are drawn with the hyphen mid-line — evidence
/// span assembly cannot manufacture by joining a wrap, which is what made a
/// page-level oracle over assembled text vouch for its own output.
/// Is `word` one the document draws whole, inside a line?
fn standalone_word_attested(attested: &std::collections::HashSet<String>, word: &str) -> bool {
    attested.contains(&format!("{STANDALONE_WORD_PREFIX}{}", word.to_lowercase()))
}

/// The widest gap between two words of one run that is still a word space,
/// in ems. A justified line's word spaces, widened by `Tw` (ISO 32000-1:2008
/// §9.3.3), stay under it; a column gutter a run was joined across does not.
const MAX_WORD_SPACE_EM: f32 = 1.0;

/// The width of each gap between the words of `span`, in user-space points:
/// entry `k` is the white space between word `k` and word `k + 1`, as
/// `split_whitespace` counts words. `None` when the run carries no width
/// for each of its characters.
fn word_gap_widths(span: &TextSpan) -> Option<Vec<f32>> {
    if span.char_widths.len() != span.text.chars().count() {
        return None;
    }
    let mut gaps = Vec::new();
    let mut gap = 0.0f32;
    let mut in_word = false;
    let mut seen_word = false;
    for (c, w) in span.text.chars().zip(&span.char_widths) {
        if c.is_whitespace() {
            if in_word {
                gap = 0.0;
                in_word = false;
            }
            gap += w;
        } else {
            if !in_word && seen_word {
                gaps.push(gap);
            }
            in_word = true;
            seen_word = true;
        }
    }
    Some(gaps)
}

pub(crate) fn hyphenated_words_drawn_mid_line<'a>(
    spans: impl IntoIterator<Item = &'a TextSpan>,
    into: &mut std::collections::HashSet<String>,
) {
    for span in spans {
        if span.rotation_degrees.abs() > 0.5 || span.font_size <= 0.0 {
            continue;
        }
        if span.bbox.height > span.font_size * 1.6 {
            continue;
        }
        let token_count = span.text.split_whitespace().count();
        let gaps = word_gap_widths(span);
        for (k, token) in span.text.split_whitespace().enumerate() {
            let t = token.trim_matches(|c: char| !c.is_alphanumeric());
            if !t.contains('-') {
                // A word drawn whole inside a line is evidence of how the
                // document spells it; kept in the same set under a prefix no
                // hyphenated word carries. The first and last word of a run
                // may be half of a wrapped word and are not taken, and nor is
                // a word after a gap wider than a word space: a run that took
                // in the next column's line across the gutter begins a line
                // there, so its word after the gap may be the tail of a word
                // the column divided. The word before the gap ends a line,
                // and is whole unless it ends in the hyphen, which no word
                // taken here does.
                let inside = k > 0
                    && k + 1 < token_count
                    && gaps
                        .as_ref()
                        .is_none_or(|g| g[k - 1] <= MAX_WORD_SPACE_EM * span.font_size);
                if inside && t.chars().count() >= 3 && t.chars().all(char::is_alphabetic) {
                    into.insert(format!("{STANDALONE_WORD_PREFIX}{}", t.to_lowercase()));
                }
                continue;
            }
            // Every hyphen joins two word characters: `x-y`, `out-of-scope`.
            let chars: Vec<char> = t.chars().collect();
            let joined = chars.iter().enumerate().all(|(i, &c)| {
                c != '-'
                    || (i > 0
                        && i + 1 < chars.len()
                        && chars[i - 1].is_alphanumeric()
                        && chars[i + 1].is_alphanumeric())
            });
            if joined {
                let word = t.to_lowercase();
                // Each pair of neighbouring parts of a longer compound is
                // drawn with its hyphen too: a wrap of `fetch-garden-` /
                // `state` beside a drawn `store-garden-state` keeps it.
                let parts: Vec<&str> = word.split('-').collect();
                if parts.len() > 2 {
                    for pair in parts.windows(2) {
                        into.insert(format!("{COMPOUND_PAIR_PREFIX}{}-{}", pair[0], pair[1]));
                    }
                }
                if into.contains(&word) {
                    into.insert(format!("{COMPOUND_DRAWN_AGAIN_PREFIX}{word}"));
                } else {
                    into.insert(word);
                }
            }
        }
    }
}

/// Marks, in the document vocabulary, that the document divides a word at a
/// line-end U+002D; see [`division_candidates`].
pub(crate) const DIVIDES_WORDS_AT_A_HYPHEN: &str = "\u{1}divides-at-hyphen";

/// The document vocabulary read from every page's raw spans: the words
/// [`hyphenated_words_drawn_mid_line`] records, and the
/// [`DIVIDES_WORDS_AT_A_HYPHEN`] mark when [`division_candidates`]
/// finds a word divided at a line-end hyphen. The mark needs every page's
/// words first, so the pages are read twice.
pub(crate) fn document_vocabulary<'a>(
    pages: impl Iterator<Item = &'a [TextSpan]> + Clone,
) -> std::collections::HashSet<String> {
    let mut vocabulary = DocumentVocabulary::default();
    for spans in pages {
        vocabulary.add_page(spans);
    }
    vocabulary.finish()
}

/// [`document_vocabulary`] built one page at a time, so a caller need not
/// hold every page's spans at once. Each page adds its words and the
/// candidate word divisions its line-end hyphens offer (which depend on the
/// page alone); [`DocumentVocabulary::finish`] then tests those candidates
/// against the words of every page — the result
/// [`document_vocabulary`] gives over the same pages.
#[derive(Default)]
pub(crate) struct DocumentVocabulary {
    words: std::collections::HashSet<String>,
    /// Each distinct candidate once: only whether any of them divides an
    /// attested word matters, not which page offered it. Bounded by
    /// [`MAX_VOCABULARY_DIVISIONS`] and [`MAX_VOCABULARY_DIVISION_BYTES`].
    divisions: std::collections::HashSet<Box<[u8]>>,
    /// Bytes of text the kept candidates hold.
    division_bytes: usize,
}

/// Distinct candidate divisions a document keeps until every page's words
/// are known. A page's own search is bounded ([`MAX_DIVISION_PAIRS_PER_PAGE`],
/// [`MAX_DIVISION_BYTES_PER_PAGE`]); this bounds what the pages leave behind,
/// so a document of many pages built to offer many pairs cannot hold more
/// than a fixed amount. Past it no more are kept: a candidate not kept is
/// read as no division, as a page past its own bound already is.
const MAX_VOCABULARY_DIVISIONS: usize = 65_536;

/// Bytes of text the kept candidate divisions may hold; see
/// [`MAX_VOCABULARY_DIVISIONS`].
const MAX_VOCABULARY_DIVISION_BYTES: usize = 8 << 20;

/// A candidate division as one allocation: the length of its head, then its
/// head and tail. A long document holds tens of thousands of them until every
/// page is read, and only asks of each whether it divides a word.
fn division_key(head: &str, tail: &str) -> Box<[u8]> {
    let mut key = Vec::with_capacity(4 + head.len() + tail.len());
    key.extend_from_slice(&(head.len() as u32).to_le_bytes());
    key.extend_from_slice(head.as_bytes());
    key.extend_from_slice(tail.as_bytes());
    key.into_boxed_slice()
}

/// The head and tail of a [`division_key`].
fn division_of_key(key: &[u8]) -> (&str, &str) {
    let (len, text) = key.split_at(4);
    let head_len = u32::from_le_bytes([len[0], len[1], len[2], len[3]]) as usize;
    let (head, tail) = text.split_at(head_len);
    (
        std::str::from_utf8(head).expect("made from a str"),
        std::str::from_utf8(tail).expect("made from a str"),
    )
}

/// What one page offers a [`DocumentVocabulary`]: its words and its
/// candidate divisions, read from the page alone, so that pages can be read
/// apart (on other threads) and added in page order.
pub(crate) struct PageVocabulary {
    words: std::collections::HashSet<String>,
    divisions: Vec<(String, String)>,
}

impl PageVocabulary {
    /// Read one page's words and candidate divisions.
    pub(crate) fn of(spans: &[TextSpan]) -> Self {
        let mut words = std::collections::HashSet::new();
        hyphenated_words_drawn_mid_line(spans.iter(), &mut words);
        words_drawn_alone_mid_line(spans, &mut words);
        Self {
            words,
            divisions: division_candidates(spans),
        }
    }
}

impl DocumentVocabulary {
    /// Read one page, in page order.
    pub(crate) fn add_page(&mut self, spans: &[TextSpan]) {
        self.add_read_page(PageVocabulary::of(spans));
    }

    /// Add one page read by [`PageVocabulary::of`], in page order: the
    /// result is that of [`Self::add_page`] over the same page.
    pub(crate) fn add_read_page(&mut self, page: PageVocabulary) {
        #[expect(
            clippy::iter_over_hash_type,
            reason = "each word is checked against the earlier pages' words alone"
        )]
        for word in page.words {
            // A hyphenated word an earlier page drew too is drawn again, as
            // `hyphenated_words_drawn_mid_line` marks it reading both pages.
            if !word.starts_with('\u{1}') && self.words.contains(&word) {
                self.words
                    .insert(format!("{COMPOUND_DRAWN_AGAIN_PREFIX}{word}"));
            }
            self.words.insert(word);
        }
        for (head, tail) in page.divisions {
            if self.divisions.len() >= MAX_VOCABULARY_DIVISIONS
                || self.division_bytes + head.len() + tail.len() > MAX_VOCABULARY_DIVISION_BYTES
            {
                break;
            }
            // The words only grow: a candidate whose hyphenated spelling is
            // already drawn can never divide a word, so it is not kept.
            if self.words.contains(&format!("{head}-{tail}")) {
                continue;
            }
            let bytes = head.len() + tail.len();
            if self.divisions.insert(division_key(&head, &tail)) {
                self.division_bytes += bytes;
            }
        }
    }

    /// The vocabulary, with [`DIVIDES_WORDS_AT_A_HYPHEN`] when a page
    /// divides a word the document draws whole.
    pub(crate) fn finish(mut self) -> std::collections::HashSet<String> {
        let divides = self.divisions.iter().any(|key| {
            let (head, tail) = division_of_key(key);
            divides_attested_word(&self.words, head, tail)
        });
        if divides {
            self.words.insert(DIVIDES_WORDS_AT_A_HYPHEN.to_string());
        }
        self.words
    }
}

/// Marks a word drawn as a run of its own with runs either side of it on
/// its line, among the words of [`words_drawn_alone_mid_line`].
const ALONE_MID_LINE_PREFIX: &str = "\u{1}m:";

/// Add to `into` every word drawn as a run of its own, inside a line: a run
/// of one word with another run to its left and to its right on the same
/// line. A producer that draws each word as its own run never puts two in
/// one run, so [`hyphenated_words_drawn_mid_line`] finds none of its words;
/// these are recorded apart and read only by [`division_candidates`].
fn words_drawn_alone_mid_line(spans: &[TextSpan], into: &mut std::collections::HashSet<String>) {
    let mut runs: Vec<&TextSpan> = spans
        .iter()
        .filter(|s| {
            s.rotation_degrees.abs() <= 0.5
                && s.font_size > 0.0
                && s.bbox.y.is_finite()
                && s.bbox.x.is_finite()
                && !s.text.trim().is_empty()
        })
        .collect();
    runs.sort_by(|a, b| a.bbox.y.total_cmp(&b.bbox.y));
    let mut start = 0;
    while start < runs.len() {
        // One line: the runs whose baselines lie within half a font size of
        // the first one's.
        let mut end = start + 1;
        while end < runs.len()
            && runs[end].bbox.y - runs[start].bbox.y < runs[start].font_size * 0.5
        {
            end += 1;
        }
        let mut line = runs[start..end].to_vec();
        line.sort_by(|a, b| a.bbox.x.total_cmp(&b.bbox.x));
        for run in line.iter().skip(1).take(line.len().saturating_sub(2)) {
            let word = run.text.trim();
            if word.chars().all(char::is_alphabetic) {
                into.insert(format!("{ALONE_MID_LINE_PREFIX}{}", word.to_lowercase()));
            }
        }
        start = end;
    }
}

/// How many runs [`division_candidates`] may look at on one page,
/// over all its line-end hyphens: a dense page's hyphens see a few runs each.
const MAX_DIVISION_PAIRS_PER_PAGE: usize = 4 * MAX_SEAM_PAGE_RUNS;

/// How many bytes of text [`division_candidates`] may read on one
/// page, over all its hyphens and the runs each looks at.
const MAX_DIVISION_BYTES_PER_PAGE: usize = 1 << 24;

/// The longest half of a divided word read, in characters. A resource bound,
/// not a rule about words: far above any word of any script, it keeps one
/// run of megabytes from being read once per hyphen.
const MAX_DIVIDED_HALF_CHARS: usize = 256;

/// Does the document divide an ordinary word at a line-end U+002D?
///
/// ISO 32000-1 §14.8.2.2.3 has a Tagged PDF write a word division as
/// U+00AD, so its U+002D is a hard hyphen. Many marked files still divide
/// words with U+002D, and show it: a line ends in a letter and `-`, a run on
/// the next line down opens with a letter of the same script, and the two
/// halves joined make a word the document draws whole inside a line
/// (`tempera-` / `ture` and `temperature`) while it never draws the
/// hyphenated spelling.
///
/// The candidate divisions of one page, in the order they are met: each
/// line-end hyphen's head and every continuation one line below it, under
/// the page's work bounds. Whether a candidate divides a word is read
/// against the whole document's words by [`divides_attested_word`].
fn division_candidates(spans: &[TextSpan]) -> Vec<(String, String)> {
    let mut candidates = Vec::new();
    // Runs by height, so each hyphen looks only at the runs a line below it.
    // Each run's text is trimmed once here: a run of megabytes of spaces is
    // then not trimmed again for every hyphen whose window holds it.
    let mut by_height: Vec<(&TextSpan, &str)> = spans
        .iter()
        .filter(|s| s.rotation_degrees.abs() <= 0.5 && s.bbox.y.is_finite())
        .map(|s| (s, s.text.trim_start()))
        .collect();
    by_height.sort_by(|a, b| a.0.bbox.y.total_cmp(&b.0.bbox.y));
    // A page built to put every run in every hyphen's window costs runs × runs;
    // the runs looked at are bounded per page, which ends the page's search.
    let mut budget = MAX_DIVISION_PAIRS_PER_PAGE;
    let mut bytes = MAX_DIVISION_BYTES_PER_PAGE;
    for (i, line) in spans.iter().enumerate() {
        if line.rotation_degrees.abs() > 0.5 || line.font_size <= 0.0 {
            continue;
        }
        let Some(mut before) = line.text.trim_end().strip_suffix('-') else {
            continue;
        };
        // A producer may draw the hyphen as a run of its own; the word it
        // ends is then the run before it, on the same line.
        if before.trim().is_empty() {
            match i.checked_sub(1).map(|k| &spans[k]) {
                Some(prev) if !spans_are_stacked(prev, line) => before = prev.text.trim_end(),
                _ => continue,
            }
        }
        let Some(last) = before.chars().next_back() else {
            continue;
        };
        let head: Vec<char> = before
            .chars()
            .rev()
            .take_while(|c| c.is_alphabetic())
            .take(MAX_DIVIDED_HALF_CHARS + 1)
            .collect();
        if head.is_empty() || head.len() > MAX_DIVIDED_HALF_CHARS {
            continue;
        }
        let head: String = head.into_iter().rev().collect();
        // The continuation is a run on the next line down. Drawing order does
        // not say which: columns, form fields and OCR layers draw the other
        // column's line, or a field beside it, next. Any run one line below
        // that completes a word the document draws whole is the evidence.
        let lowest = line.bbox.y - line.font_size * 2.5;
        let highest = line.bbox.y - line.font_size * 0.5;
        let from = by_height.partition_point(|(s, _)| s.bbox.y < lowest);
        let to = by_height.partition_point(|(s, _)| s.bbox.y <= highest);
        let window = &by_height[from..to.max(from)];
        if window.len() > budget {
            return candidates;
        }
        budget -= window.len();
        let head = head.to_lowercase();
        for &(_, text) in window {
            // Each pair reads the head and at most a half's length of the run.
            let cost = head.len() + MAX_DIVIDED_HALF_CHARS * 4;
            if cost > bytes {
                continue;
            }
            bytes -= cost;
            let Some(first) = text.chars().next() else {
                continue;
            };
            if !wraps_one_word(last, first) {
                continue;
            }
            let tail: String = text
                .chars()
                .take_while(|c| c.is_alphabetic())
                .take(MAX_DIVIDED_HALF_CHARS + 1)
                .collect();
            if tail.chars().count() > MAX_DIVIDED_HALF_CHARS {
                continue;
            }
            candidates.push((head.clone(), tail.to_lowercase()));
        }
    }
    candidates
}

/// Does `head` + `tail` make a word the document draws whole (on its own, or
/// as a run of its own mid-line) while it never draws `head-tail`?
fn divides_attested_word(
    words: &std::collections::HashSet<String>,
    head: &str,
    tail: &str,
) -> bool {
    let whole = format!("{head}{tail}");
    (standalone_word_attested(words, &whole)
        || words.contains(&format!("{ALONE_MID_LINE_PREFIX}{whole}")))
        && !words.contains(&format!("{head}-{tail}"))
}

/// The word a line-end hyphen would form with the hyphen kept: the last word
/// of `before` (the line without its hyphen), a hyphen, and the first word of
/// `next`, lowercased — the key [`hyphenated_words_drawn_mid_line`] records.
pub(crate) fn wrapped_compound(before: &str, next: &str) -> Option<String> {
    let head = before
        .rsplit(char::is_whitespace)
        .next()?
        .trim_start_matches(|c: char| !c.is_alphanumeric());
    let tail = next
        .trim_start()
        .split(char::is_whitespace)
        .next()?
        .trim_end_matches(|c: char| !c.is_alphanumeric());
    (!head.is_empty() && !tail.is_empty()).then(|| format!("{head}-{tail}").to_lowercase())
}

/// Does the document draw the compound broken at this line-end hyphen with its
/// hyphen mid-line, and not also as one word? A word drawn whole outweighs one
/// hyphenated sighting of it: one slip of the printer's would otherwise put its
/// hyphen into every wrap of a common word. A compound drawn again and again is
/// no slip, whatever one sighting of the letters run together says.
pub(crate) fn compound_attested_at_wrap(
    before: &str,
    next: &str,
    attested: &std::collections::HashSet<String>,
) -> bool {
    wrapped_compound(before, next).is_some_and(|compound| {
        if !attested.contains(&compound) {
            // The wrap's last two parts drawn inside a longer compound.
            let pair = compound
                .rsplit_once('-')
                .and_then(|(head, tail)| Some((head.rsplit('-').next()?, tail)))
                .map(|(last, tail)| format!("{COMPOUND_PAIR_PREFIX}{last}-{tail}"));
            // A word the document draws whole still outweighs it.
            return compound.rsplit_once('-').is_some_and(|(head, tail)| {
                let last = head.rsplit('-').next().unwrap_or(head);
                let whole = format!("{last}{tail}");
                pair.as_ref().is_some_and(|p| attested.contains(p))
                    && !standalone_word_attested(attested, &whole)
                    && !attested.contains(&whole)
            });
        }
        if attested.contains(&format!("{COMPOUND_DRAWN_AGAIN_PREFIX}{compound}")) {
            return true;
        }
        // The wrap's own hyphen is the last: one inside the head is the word's.
        !compound.rsplit_once('-').is_some_and(|(head, tail)| {
            let whole = format!("{head}{tail}");
            standalone_word_attested(attested, &whole) || attested.contains(&whole)
        })
    })
}

/// How many runs a page may have for [`column_seam`] to look for a column's
/// foot and head. Well above a dense two-column page; it bounds the work of a
/// page built to make every line a candidate seam.
const MAX_SEAM_PAGE_RUNS: usize = 8000;

/// Does the run `next` continue a word `prev` broke at the foot of a column,
/// at the head of the next column?
///
/// A wrap inside a column drops about one line and returns left. One across a
/// column break does neither: the continuation stands more than two lines
/// higher and starts right of where `prev` began. That alone is also true of
/// a table cell, a form field or a side column read next, so the seam must
/// also be a column's foot and a column's head: no run of the `page` lies
/// below `prev` across its width, and none above `next` across its width.
/// Whether a word was broken there at all is still decided by the line
/// itself — a word hyphen and a lowercase continuation (see
/// [`hyphenated_wrap_len`]).
pub(crate) fn column_seam<'a, I>(prev: &TextSpan, next: &TextSpan, em: f32, page: I) -> bool
where
    I: IntoIterator<Item = &'a TextSpan>,
    I::IntoIter: Clone,
{
    let rise = next.bbox.y - prev.bbox.y;
    if rise <= em * 2.0 || next.bbox.x <= prev.bbox.x + prev.bbox.width - em {
        return false;
    }
    // Each question reads the whole page, and a page may ask it once per
    // hyphenated line; past this many runs the seam is left unjoined rather
    // than pay a square of the page.
    let page = page.into_iter();
    if page.clone().take(MAX_SEAM_PAGE_RUNS + 1).count() > MAX_SEAM_PAGE_RUNS {
        return false;
    }
    let overlaps = |a: &TextSpan, b: &TextSpan| {
        a.bbox.x < b.bbox.x + b.bbox.width && b.bbox.x < a.bbox.x + a.bbox.width
    };
    !page.into_iter().any(|s| {
        !s.text.trim().is_empty()
            && ((s.bbox.y < prev.bbox.y - em * 0.5 && overlaps(s, prev))
                || (s.bbox.y > next.bbox.y + em * 0.5 && overlaps(s, next)))
    })
}

/// Does `line` end in a hyphen the next line continues without a space?
///
/// A hyphen attached to what precedes it (`three sub-`, `2020-`, `(3, 12)-`,
/// `[1]-`) breaks a word or a compound across the wrap. A rule of dashes
/// (`------`), a lone dash, or a dash set apart by a space (`1.85 -`) does
/// not: joining the next line to them glued a receipt's separator to the
/// item below it (`------2% MILK`). A line that already ends in whitespace
/// needs no space added either way.
pub(crate) fn ends_with_word_hyphen(line: &str) -> bool {
    let trimmed = line.trim_end();
    let mut rev = trimmed.chars().rev();
    if rev.next() != Some('-') {
        return false;
    }
    let attached = rev.next().is_some_and(|c| c != '-' && !c.is_whitespace());
    attached || trimmed.len() != line.len()
}

/// Whether a line ending in `last` joins the next line, starting with
/// `first`, with a space. A line break is a word break only in a script
/// that spaces its words: Chinese, Japanese, Thai, Lao, Khmer and Myanmar
/// write none, so a wrap between two of their letters, or between one and
/// the full-width punctuation they set, joins with nothing (UAX #14 allows a
/// break there without a space, and taking the break out takes nothing).
pub(crate) fn line_join_needs_space(last: char, first: char) -> bool {
    use unicode_script::{Script, UnicodeScript};
    let unspaced = |c: char| {
        matches!(
            c.script(),
            Script::Han
                | Script::Hiragana
                | Script::Katakana
                | Script::Thai
                | Script::Lao
                | Script::Khmer
                | Script::Myanmar
        )
    };
    // CJK punctuation and the full-width forms, which these scripts set.
    let east_asian_mark = |c: char| matches!(c as u32, 0x3000..=0x303F | 0x30FB | 0xFF01..=0xFF0F | 0xFF1A..=0xFF20 | 0xFF5B..=0xFF65);
    !((unspaced(last) || east_asian_mark(last))
        && (unspaced(first) || east_asian_mark(first))
        && (unspaced(last) || unspaced(first)))
}

/// Can `c`, the character before a line-end hyphen, end the first half of a
/// wrapped word? A letter that is not a capital, in any script: lowercase in
/// a cased script, any letter in a caseless one.
pub(crate) fn breaks_a_word(c: char) -> bool {
    c.is_alphabetic() && !c.is_uppercase()
}

/// Can `c`, the first character after a line-end hyphen, continue a wrapped
/// word? The same test: a capital opens a name or a new word (`Jean-` /
/// `Pierre`), so the break stays; a letter of a caseless script continues.
pub(crate) fn continues_a_wrapped_word(c: char) -> bool {
    c.is_alphabetic() && !c.is_uppercase()
}

/// Are `a` and `b` letters of one script (Unicode Script, UAX #24)? A
/// character of no script of its own (Common, Inherited) shares none.
pub(crate) fn one_script(a: char, b: char) -> bool {
    use unicode_script::{Script, UnicodeScript};
    let script = a.script();
    script == b.script() && !matches!(script, Script::Common | Script::Inherited | Script::Unknown)
}

/// Are `before` and `after`, either side of a line-end hyphen, two halves of
/// one wrapped word? Each must be a letter that can break or continue a word
/// (`breaks_a_word`, `continues_a_wrapped_word`), and both of one script: a
/// word is set in one script, while a Greek letter or a mathematical symbol
/// before a hyphen is a prefix of a compound (`α-` / `synuclein`, `𝑑-` /
/// `dimensional`), whose hyphen stays.
pub(crate) fn wraps_one_word(before: char, after: char) -> bool {
    breaks_a_word(before) && continues_a_wrapped_word(after) && one_script(before, after)
}

pub(crate) fn hyphenated_wrap_len(
    line: &str,
    next: &str,
    attested: &std::collections::HashSet<String>,
    hyphens_declared: bool,
) -> Option<WrapClose> {
    let head = line.trim_end_matches(' ');
    let tail_starts = next.trim_start().chars().next()?;
    if let Some(before) = head.strip_suffix('\u{00AD}') {
        // The character before the marker may itself be part of the word. A
        // compound hyphenated at its own hyphen is written `Cross-` + U+00AD:
        // the marker is the wrap, the hyphen is content, and closing the wrap
        // must leave `Cross-sectional` rather than `Crosssectional`, which is
        // not a word in any language. Requiring a letter there kept the marker
        // instead and emitted both.
        let word_char_before = before.ends_with(char::is_alphabetic)
            || before
                .strip_suffix('-')
                .is_some_and(|b| b.ends_with(char::is_alphabetic));
        if word_char_before && tail_starts.is_alphabetic() {
            return Some(WrapClose::StripMarker(line.len() - head.len() + '\u{00AD}'.len_utf8()));
        }
    }
    if let Some(before) = head.strip_suffix('-') {
        if before.ends_with(char::is_alphanumeric) && continues_a_wrapped_word(tail_starts) {
            // A letter of another script before the hyphen is a compound's
            // prefix (`α-` / `synuclein`): the break closes, the hyphen stays.
            let other_script = before
                .chars()
                .next_back()
                .is_some_and(|b| b.is_alphabetic() && !one_script(b, tail_starts));
            // §14.8.2.2.3: a document that declares its hyphens writes a
            // word division as U+00AD, so this one is part of the word.
            // The document draws this compound with its hyphen mid-line
            // elsewhere (see `hyphenated_words_drawn_mid_line`).
            let attested_here = compound_attested_at_wrap(before, next, attested);
            if other_script
                || hyphens_declared
                || attested_here
                || hyphen_belongs_to_the_word(before, next, line)
            {
                return Some(WrapClose::KeepHyphen);
            }
            return Some(WrapClose::StripMarker(line.len() - head.len() + 1));
        }
    }
    None
}

/// How wide, in its own em, a run must be to be a line of text rather than
/// a label: well under any column's measure, well over a figure's panel
/// letter or an axis tick.
pub(crate) const LINE_OF_TEXT_MIN_EM: f32 = 10.0;

/// Is the hyphen at this line end part of the word rather than a wrap marker?
///
/// **Deliberately narrow.** Two broader rules were implemented, tried on real
/// documents, and removed because each traded one regression for another:
///
/// * *"the continuation is itself hyphenated"* — meant for `signal-` /
///   `to-noise`, it also fires on `sig-` / `nal-to-noise` and yields
///   `sig-nal-to-noise`, and on `molyb-` / `denum-containing`. The second
///   hyphen belongs to a later compound, not to this break, and nothing in the
///   string says which.
/// * *"the document spells it unbroken elsewhere"* — the oracle every reviewer
///   proposed. It cannot be read from here: the text reaching a
///   converter has already been through span assembly, which joins some wraps
///   itself, so the oracle reads the release's own output as evidence. On a
///   paper that breaks `singular` across lines twice it turned a correct
///   `singular` into `sin-gular` at one sighting and at two, because the witness manufactures its own
///   testimony. Doing it properly needs the content stream's show strings,
///   which are pre-assembly; that is upstream of every converter.
///
/// What is left are two statements about the text that cannot be wrong.
fn hyphen_belongs_to_the_word(before: &str, next: &str, line: &str) -> bool {
    let _ = line;
    let head_word = before
        .rsplit(|c: char| c.is_whitespace())
        .next()
        .unwrap_or(before);
    // A URL's hyphens are address, not typography. A file whose entire
    // content is one URL had a hyphen deleted from its path, so the link
    // stopped resolving.
    //
    // Scoped to the **word**, not the line. Testing the accumulated line was
    // measurably wrong: any paragraph that happens to contain a URL — an
    // arXiv stamp, a references block — then kept every hyphen on that line,
    // which is how `singular`, `signal` and `Interpreters` came back as
    // `sin-gular`, `sig-nal` and `In-terpreters` on four documents.
    if word_is_an_address(head_word) {
        return true;
    }
    let tail_word = next
        .trim_start()
        .split(|c: char| c.is_whitespace())
        .next()
        .unwrap_or("");
    // One character before the hyphen is never a hyphenation point: §14.8.2.2.3
    // offers the break *inside* a word, and there is no inside after one glyph.
    // `G-equivariant`, `𝑚-charges` and `N-effects` are the subject terms of
    // their own papers and the release was writing `Gequivariant`.
    //
    // The tail must be a substantive word, not a function word: `C-` / `or` is
    // a grade followed by "or" in `… minimum grade of C- or ECON 402H`, and
    // joining it gives the non-word `C-or`. Four characters separates
    // `equivariant`, `charges`, `conjugate` and `effects` from `or`.
    let head_len = head_word.chars().count();
    let tail_len = tail_word.chars().count();
    // And the second element begins with a letter. `5-` / `9to` on a
    // cross-column scan is not a compound, and a digit-led tail is never the
    // second half of one.
    let tail_is_wordlike = tail_word.starts_with(char::is_alphabetic);
    (head_len <= 1 || head_word.ends_with(|c: char| c.is_ascii_digit()))
        && tail_len >= 4
        && tail_is_wordlike
}

/// Vertical separation of two runs' lines, in the frame the page displays.
///
/// Every surface asks this question — is the next run on a new line? — and
/// each asked it of [`TextSpan::bbox`] directly. For a run in a rotated
/// writing frame that box is transposed: the advance sits in `height` and
/// `width` is only the font size. A chart's month label and the year beneath
/// it, drawn with `Tm [0 18 -18 0]` one `1.2 Td` step apart, therefore
/// differed in raw y by about 7.6 pt where the real line step was 21.6 — under
/// every surface's half-em threshold, so all of them read the two as one line
/// and fused them into `Nov07`, which no consumer can split back apart.
///
/// [`TextSpan::page_bbox`] is the identity at `rotation_degrees == 0`, so
/// upright text — everything but the rotated runs this exists for — cannot
/// move.
///
/// ISO 32000-1:2008 §9.4.4 (`docs/spec/pdf.md`): a glyph's displacement is
/// applied in text space, so which page axis a line advances along is a
/// property of the text matrix and not an assumption a consumer may make.
///
/// Two runs turned to the same free angle (not a quarter turn) are measured
/// across their shared writing axis, between their origins: the hull of a
/// box turned 48° drops with the run's length, so a word's first letter
/// shown alone stood a line above the rest of the word (`d` / `iagnosed`).
/// The turned measure only joins: runs the page sets on one row stay on it.
pub(crate) fn line_separation_y(prev: &TextSpan, current: &TextSpan) -> f32 {
    let r = prev.rotation_degrees;
    let free_angle = r != 0.0 && (r / 90.0 - (r / 90.0).round()).abs() > 1e-3;
    if free_angle
        && (current.rotation_degrees - r).abs() <= 0.5
        && !prev.mirrored
        && !current.mirrored
        && prev.page_rotation_applied == 0
        && current.page_rotation_applied == 0
    {
        // Only ever joins: slanted labels side by side (an axis's tick
        // labels turned 45°) stand on parallel baselines a label apart, yet
        // the page reads them as one row.
        let (sin, cos) = r.to_radians().sin_cos();
        let (dx, dy) = (current.bbox.x - prev.bbox.x, current.bbox.y - prev.bbox.y);
        return (-sin * dx + cos * dy)
            .abs()
            .min((current.page_bbox().y - prev.page_bbox().y).abs());
    }
    (current.page_bbox().y - prev.page_bbox().y).abs()
}

#[cfg(test)]
#[path = "_tests/mod__tests.rs"]
mod tests;

#[cfg(test)]
#[path = "_tests/mod__span_ownership_tests.rs"]
mod span_ownership_tests;

#[cfg(test)]
#[path = "_tests/mod__chrome_paragraph_tests.rs"]
mod chrome_paragraph_tests;
