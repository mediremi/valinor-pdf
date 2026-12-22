//! Allocation limits for buffers whose size the file declares.
//!
//! A dictionary can declare any `/Width` and `/Height` (ISO 32000-1:2008
//! Table 89 sets no ceiling), and the product of a few integers read from the
//! file is not a size the process can be trusted to allocate: an allocation
//! the allocator cannot satisfy aborts the process rather than returning an
//! error. Annex C leaves implementation limits to the implementation; this is
//! the crate's one limit for a decoded sample buffer, asked before the buffer
//! is allocated, so every decode path refuses the same sizes.

/// Largest decoded sample buffer any one image may need: 256 MiB.
///
/// A 600 dpi A4 page in RGB is 104 MB of samples and a 1200 dpi A4 page in
/// grey 139 MB, so a legitimate image does not reach it; a hostile
/// `/Width` × `/Height` does.
pub(crate) const MAX_SAMPLE_BUFFER_BYTES: usize = 256 * 1024 * 1024;

/// The furthest from a page's corner that text is read, and the biggest it
/// can be, in points: seven times the biggest page (ISO 32000-1 Annex C.2). The
/// passes that order a page's text go through all its rows, which a damaged
/// number can make four thousand million.
const FURTHEST_TEXT: f32 = 100_000.0;

/// Whether text is where and as big as a page's could be.
pub(crate) fn text_fits_a_page(span: &crate::layout::TextSpan) -> bool {
    let b = &span.bbox;
    [b.x, b.y, b.width, b.height, span.font_size]
        .iter()
        // Not a number is no further than anything, so it's asked for this way
        .all(|n| n.abs() <= FURTHEST_TEXT)
}
