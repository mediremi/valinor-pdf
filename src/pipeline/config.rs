//! Unified configuration for the text extraction pipeline.
//!
//! This module consolidates configuration that was previously scattered across:
//! - TextExtractionConfig
//! - SpanMergingConfig
//! - SpacingConfig
//! - ConversionOptions

// The presets and defaults below still fill the two deprecated spacing
// fields of `TextPipelineConfig` (kept until 0.4.0).
#![allow(deprecated)]

/// Word boundary detection mode for TJ array processing.
///
/// Per ISO 32000-1:2008 Section 9.4.4, word boundaries can be detected
/// using multiple signals (TJ offsets, geometric gaps, character properties).
///
/// Tiebreaker mode (default): Uses WordBoundaryDetector only when TJ offset
/// and geometric signals contradict each other (backward compatible).
///
/// Primary mode: Uses WordBoundaryDetector to detect boundaries BEFORE creating
/// TextSpans, partitioning the tj_character_array into word-level clusters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[allow(dead_code)] // some are only made by what this fork leaves out
pub enum WordBoundaryMode {
    /// Use WordBoundaryDetector only as tiebreaker (backward compatible, default)
    #[default]
    Tiebreaker,
    /// Use WordBoundaryDetector as primary detector before span creation
    Primary,
}

/// Unified configuration for the text extraction pipeline.
///
/// This replaces the scattered configuration across multiple modules
/// and provides a single configuration point for the entire pipeline.
#[derive(Debug, Clone, Default)]
pub struct TextPipelineConfig {
    /// Reading order strategy to use
    pub reading_order: ReadingOrderConfig,
}

/// Configuration for reading order strategy.
#[derive(Debug, Clone)]
pub struct ReadingOrderConfig {
    /// The reading order strategy to use for horizontal (left-to-right,
    /// top-to-bottom) pages.
    ///
    /// **Vertical-writing override.** When a page is detected as
    /// vertical-majority — at least half of the page's spans carry
    /// `wmode == 1` from a `/WMode 1` CMap or a `-V`-suffixed encoding
    /// (Identity-V, UniJIS-UTF16-V, …) — the configured strategy is
    /// bypassed and the page is routed through a tategaki-aware
    /// right-to-left column ordering instead. None of the four
    /// horizontal strategies (`Simple`, `Geometric`, `XYCut`,
    /// `StructureTreeFirst`) can produce correct right-to-left column
    /// order for vertical writing, so the override is unconditional.
    /// Per-span `wmode` is preserved on every output span regardless of
    /// which path the page took, so downstream consumers can still
    /// distinguish the two modes.
    pub strategy: ReadingOrderStrategyType,
}

impl Default for ReadingOrderConfig {
    fn default() -> Self {
        Self {
            strategy: ReadingOrderStrategyType::StructureTreeFirst,
        }
    }
}

/// Available reading order strategy types.
///
/// All four variants are horizontal (left-to-right, top-to-bottom)
/// strategies. Vertical-majority (tategaki) pages bypass the configured
/// variant entirely — see [`ReadingOrderConfig::strategy`] for the
/// override rule.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)] // some are only made by what this fork leaves out
pub enum ReadingOrderStrategyType {
    /// Use structure tree MCIDs for reading order, fallback to geometric.
    ///
    /// This is the PDF-spec-compliant approach for Tagged PDFs
    /// (ISO 32000-1:2008 Section 14.7).
    StructureTreeFirst,

    /// Column-aware geometric analysis.
    ///
    /// Uses horizontal gap detection to identify columns and
    /// processes each column top-to-bottom.
    Geometric,

    /// Recursive XY-Cut spatial partitioning.
    ///
    /// Uses projection profiles to detect columns in complex layouts
    /// like newspapers and academic papers. More sophisticated than
    /// simple gap detection (ISO 32000-1:2008 Section 9.4).
    XYCut,

    /// Simple top-to-bottom, left-to-right ordering.
    ///
    /// Sorts spans by Y coordinate (descending) then X coordinate (ascending).
    Simple,
}

/// Behavior for bold markers around whitespace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)] // some are only made by what this fork leaves out
pub enum BoldMarkerBehavior {
    /// Don't apply bold markers to whitespace-only spans.
    ///
    /// This prevents patterns like "** **" in output.
    Conservative,

    /// Apply bold markers to any span with bold font weight.
    Aggressive,
}

impl Default for BoldMarkerBehavior {
    /// Default behavior is Conservative mode.
    fn default() -> Self {
        Self::Conservative
    }
}
