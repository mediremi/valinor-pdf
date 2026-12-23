// SPDX-License-Identifier: MIT OR Apache-2.0
//! The text of each page of a PDF that someone else made, and PDFs of some of
//! its pages. It's a fork of PDFOxide with only what that needs (see the
//! README).

#![forbid(unsafe_code)]
#![allow(clippy::type_complexity)]
#![allow(clippy::too_many_arguments)]
#![allow(clippy::needless_range_loop)]
#![allow(clippy::enum_variant_names)]
#![allow(clippy::wrong_self_convention)]
#![allow(clippy::explicit_counter_loop)]
#![allow(clippy::doc_overindented_list_items)]
#![allow(clippy::should_implement_trait)]
#![allow(clippy::redundant_guards)]
#![allow(clippy::regex_creation_in_loops)]
#![allow(clippy::manual_find)]
#![allow(clippy::match_like_matches_macro)]
#![allow(clippy::collapsible_match)]

// Error handling
mod error;

// General-purpose caching utilities
mod cache;

// Allocation limits for buffers a file sizes
mod limits;

// Text strings (§7.9.2.2): the one decoder
mod text_string;

// Core PDF parsing
mod document;
// How much work a document can take
mod budget;
// A document's bytes: in memory, or a file read by offset
mod byte_source;
mod lexer;
mod object;
mod objstm;
mod page_read_options;
mod parser;
/// Parser configuration options
mod parser_config;
mod xref;
mod xref_reconstruction;

// Stream decoders
mod decoders;

// PDF function evaluators (Type 4 PostScript calculator)
mod functions;

// Colour management (ICC profile handling)
mod color;

// Pluggable cryptographic backend (FIPS / sovereign-jurisdiction
// providers). An earlier report.
mod crypto;

// Encryption support
mod encryption;

// Layout analysis
/// Helpers every layer may use, using none of them.
#[macro_use]
mod foundation;
mod geometry;
mod layout;
/// The text model every layer passes around (runs, glyphs, styling, marked-content
/// scope, artifact kind, Unicode-mapping provenance), below every reading layer.
mod model;

/// Core annotation types and enums per PDF spec
mod annotation_types;
mod annotations;
mod content;
/// Content elements for PDF generation
mod elements;
mod extractors;
/// File specification strings and dictionaries (ISO 32000-1 §7.11).
mod file_spec;
mod fonts;
/// Multimedia read side: sound parameters, movies and rendition trees (§13.2–§13.4)
mod multimedia;
mod optional_content;
mod text;
#[doc(hidden)]
mod work;

/// PDF logical structure (Tagged PDFs)
mod structure;

// Format converters
mod converters;

// Pipeline architecture for text extraction
mod pipeline;

// Configuration
mod config;

pub(crate) use document::PdfDocument;
pub(crate) use error::{Error, Result};

mod letter_spacing;
mod lost;
mod notes;
mod range;
mod read;
mod sideways;
pub use read::{pages, range, Refusal};

// Internal utilities
mod utils;

#[cfg(fuzzing)]
pub mod fuzzing;
