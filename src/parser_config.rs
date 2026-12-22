/// Parser configuration for controlling lenient/strict parsing modes.
/// Parser options for controlling error handling and recovery behavior.
///
/// Only `strict`, `max_decompression_ratio` and `max_decompressed_size` are
/// read. `strict` is read by [`crate::PdfDocument`] when text is extracted
/// from a page; the other two by
/// [`crate::decoders::decode_stream_with_options`], which opening a document
/// does not call. No other field affects how a document is opened or read:
/// that is lenient, with the parser's own fixed bounds, whatever these say.
///
/// # Example
///
/// ```
/// use crate::parser_config::ParserOptions;
///
/// // Strict values; `Default` is `lenient()`.
/// let strict = ParserOptions::strict();
///
/// // Lenient values (the default)
/// let lenient = ParserOptions::lenient();
///
/// // Custom configuration
/// let custom = ParserOptions {
///     strict: false,
///     skip_invalid_objects: true,
///     max_errors: 100,
///     max_nesting: 100,
///     allow_missing_endobj: true,
///     allow_malformed_streams: true,
///     max_decompression_ratio: 100,
///     max_decompressed_size: 100 * 1024 * 1024,
///     max_recursion_depth: 100,
///     max_file_size: 500 * 1024 * 1024,
/// };
/// ```
#[derive(Debug, Clone, Copy)]
pub struct ParserOptions {
    /// Refuse to recover from an unreadable resource (true) or recover and
    /// report it (false).
    ///
    /// With `strict` set on a document (through
    /// [`PdfDocument::open_with_config`](crate::PdfDocument::open_with_config)
    /// or [`PdfDocument::with_parser_options`](crate::PdfDocument::with_parser_options)),
    /// page extraction (`extract_text`, `extract_spans`, `extract_chars`,
    /// `to_markdown`, `to_html`) returns
    /// [`Error::ResourceUnreadable`](crate::error::Error::ResourceUnreadable)
    /// where it would otherwise recover from either of:
    ///
    /// - a form XObject whose `/Resources` entry is present but does not
    ///   resolve to a dictionary (lenient extraction uses the enclosing
    ///   resources and raises a `ResourcesUnresolved` warning);
    /// - a font in a resource dictionary that cannot be built (lenient
    ///   extraction continues without it and raises a `FontLoadFailed`
    ///   warning).
    ///
    /// A form with no `/Resources` entry at all inherits the page's
    /// resources, which ISO 32000-1 §7.8.3 allows, and is not an error.
    /// Parsing of the file itself is lenient whatever this says.
    pub strict: bool,
}

impl Default for ParserOptions {
    /// Default configuration: lenient mode with error limits
    fn default() -> Self {
        Self::lenient()
    }
}

impl ParserOptions {
    /// Lenient values: recover from errors. The default.
    ///
    /// Differs from [`Self::strict`] only in fields the parser does not read
    /// (see the type's documentation).
    pub fn lenient() -> Self {
        Self {
            strict: false,
            // Reasonable limit to prevent infinite loops
            // PDF spec recommended limit
            // 100 MB
            // 500 MB
        }
    }
}

#[cfg(test)]
#[path = "_tests/parser_config__tests.rs"]
mod tests;
