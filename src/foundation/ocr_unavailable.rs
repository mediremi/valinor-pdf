//! OCR-availability reason — surfaced by the OCR API surface when the
//! engine fails to initialise (missing dylib, model load error, etc.).
//!
//! It lives in the foundation layer because the crate's error type carries
//! it, and every layer returns that error. Its public paths are
//! `crate::extractors::OcrUnavailableReason` and
//! `crate::extractors::status::OcrUnavailableReason`.
//!
//! `OcrUnavailableReason` is the only production-consumed type in
//! this module (used as the payload of `Error::OcrUnavailable`).
//! A broader `ExtractionSignal` enum was prototyped to back per-call
//! `*_status` companion accessors; those accessors never shipped and
//! the speculative enum was removed.

#![forbid(unsafe_code)]

/// Reason that OCR is unavailable on the current call.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)] // some are only made by what this fork leaves out
pub enum OcrUnavailableReason {
    /// `libonnxruntime.so` / `.dylib` / `.dll` failed to load via
    /// `dlopen` / `LoadLibrary`.
    DylibMissing,
    /// OCR feature is compile-time disabled in this build.
    FeatureDisabled,
    /// No `OcrEngine` was supplied to a call that needs one. (The Rust
    /// `extract_text_ocr_only` takes its engine as an argument and never
    /// raises this.) `extract_text_auto` does NOT raise this — it silently
    /// degrades.
    EngineNotProvided,
    /// `ort::Session::run` or `Session::builder().commit()` returned
    /// an error.
    ModelLoadFailed {
        /// Underlying error string from the ORT crate.
        detail: String,
    },
    /// ORT init panicked (e.g. corrupted Mutex from a prior failed init).
    /// Captured by `std::panic::catch_unwind`.
    InitPanicked {
        /// Panic payload as a string.
        detail: String,
    },
}
