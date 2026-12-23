//! Stream decoder implementations for PDF filters.
//!
//! This module provides decoders for various PDF compression and encoding filters:
//! - FlateDecode (zlib/deflate) - most common
//! - ASCIIHexDecode - hexadecimal encoding
//! - ASCII85Decode - base85 encoding
//! - LZWDecode - LZW compression
//! - RunLengthDecode - run-length encoding
//! - DCTDecode - JPEG (image codec: its decoder passes the codestream through)
//! - CCITTFaxDecode - CCITT Fax compression (image codec, pass-through)
//! - JBIG2Decode - JBIG2 compression (image codec, pass-through)
//! - JPXDecode - JPEG 2000 (image codec, pass-through)
//!
//! The image codecs restore samples (§7.4.1, Table 6), which the byte-level
//! `decode_stream*` functions do not produce, so they refuse a chain that
//! names one with `UnsupportedFilter`; the image path decodes them
//! (`PdfDocument::extract_images`).
//!
//! Decoders can be chained together in a filter pipeline.

use crate::error::{Error, Result};

mod ascii85;
mod ascii_hex;
mod brotli;
pub(crate) mod ccitt;
mod dct;
mod flate;
pub(crate) mod jbig2;
pub(crate) mod jpx;
mod lzw;
mod predictor;
mod runlength;

pub use ascii85::Ascii85Decoder;
pub use ascii_hex::AsciiHexDecoder;
pub use brotli::BrotliDecoder;
pub use ccitt::CcittFaxDecoder;
pub use dct::DctDecoder;
pub(crate) use flate::decompression_limit;
pub use flate::FlateDecoder;
pub use jbig2::Jbig2Decoder;
pub use lzw::LzwDecoder;
pub use predictor::{decode_predictor, CcittParams, DecodeParams};
pub use runlength::RunLengthDecoder;

/// Trait for PDF stream decoders.
///
/// Each decoder implements a specific PDF filter algorithm and can decode
/// compressed or encoded stream data.
pub trait StreamDecoder {
    /// Decode the input data.
    ///
    /// # Arguments
    ///
    /// * `input` - The encoded/compressed data
    ///
    /// # Returns
    ///
    /// The decoded data or an error if decoding fails.
    fn decode(&self, input: &[u8]) -> Result<Vec<u8>>;
}

/// Normalize a PDF filter name, handling spec abbreviations and case variations.
///
/// PDF Spec: ISO 32000-1:2008, Table 6 — Standard filter abbreviations.
fn normalize_filter_name(name: &str) -> Result<&'static str> {
    // Fast path: exact match
    match name {
        "FlateDecode" => return Ok("FlateDecode"),
        "ASCIIHexDecode" => return Ok("ASCIIHexDecode"),
        "ASCII85Decode" => return Ok("ASCII85Decode"),
        "LZWDecode" => return Ok("LZWDecode"),
        "RunLengthDecode" => return Ok("RunLengthDecode"),
        "DCTDecode" => return Ok("DCTDecode"),
        "CCITTFaxDecode" => return Ok("CCITTFaxDecode"),
        "JBIG2Decode" => return Ok("JBIG2Decode"),
        "JPXDecode" => return Ok("JPXDecode"),
        "BrotliDecode" => return Ok("BrotliDecode"),
        _ => {},
    }

    // PDF spec abbreviations (Table 6)
    match name {
        "Fl" => return Ok("FlateDecode"),
        "AHx" => return Ok("ASCIIHexDecode"),
        "A85" => return Ok("ASCII85Decode"),
        "LZW" => return Ok("LZWDecode"),
        "RL" => return Ok("RunLengthDecode"),
        "DCT" => return Ok("DCTDecode"),
        "CCF" => return Ok("CCITTFaxDecode"),
        _ => {},
    }

    // Case-insensitive fallback
    let lower = name.to_ascii_lowercase();
    match lower.as_str() {
        "flatedecode" => Ok("FlateDecode"),
        "asciihexdecode" => Ok("ASCIIHexDecode"),
        "ascii85decode" => Ok("ASCII85Decode"),
        "lzwdecode" => Ok("LZWDecode"),
        "runlengthdecode" => Ok("RunLengthDecode"),
        "dctdecode" => Ok("DCTDecode"),
        "ccittfaxdecode" => Ok("CCITTFaxDecode"),
        "jbig2decode" => Ok("JBIG2Decode"),
        "jpxdecode" => Ok("JPXDecode"),
        "brotlidecode" => Ok("BrotliDecode"),
        _ => Err(Error::UnsupportedFilter(name.to_string())),
    }
}

fn create_decoder(filter_name: &str) -> Result<Box<dyn StreamDecoder>> {
    let canonical = normalize_filter_name(filter_name)?;
    Ok(match canonical {
        "FlateDecode" => Box::new(FlateDecoder::default()),
        "ASCIIHexDecode" => Box::new(AsciiHexDecoder),
        "ASCII85Decode" => Box::new(Ascii85Decoder),
        "LZWDecode" => Box::new(LzwDecoder),
        "RunLengthDecode" => Box::new(RunLengthDecoder),
        "DCTDecode" => Box::new(DctDecoder),
        "CCITTFaxDecode" => Box::new(CcittFaxDecoder),
        "JBIG2Decode" => Box::new(Jbig2Decoder),
        "JPXDecode" => Box::new(jpx::JpxDecoder),
        "BrotliDecode" => Box::new(BrotliDecoder),
        // normalize_filter_name already returns Err for unknown filters
        _ => unreachable!(),
    })
}

/// Refuse an image codec in a chain decoded for its bytes. `DCTDecode`,
/// `JBIG2Decode`, `JPXDecode` and `CCITTFaxDecode` restore sample data (§7.4.1,
/// Table 6), which these functions do not produce: their decoders pass the
/// codestream through for the image path, which decodes it. Returned here, the
/// codestream would be taken for samples.
fn refuse_image_codec<'a>(filters: impl IntoIterator<Item = &'a String>) -> Result<()> {
    for name in filters {
        let canonical = normalize_filter_name(name)?;
        if matches!(canonical, "DCTDecode" | "JBIG2Decode" | "JPXDecode" | "CCITTFaxDecode") {
            return Err(Error::UnsupportedFilter(format!(
                "{canonical} is an image codec: its samples come from the image API \
                 (PdfDocument::extract_images), not from decoding the stream's bytes"
            )));
        }
    }
    Ok(())
}

/// Decode stream data through a filter pipeline whose filters each carry
/// their own parameters.
///
/// ISO 32000-1:2008 Table 5: `/DecodeParms` holds one parameter dictionary
/// per filter, in the filters' order. A predictor (Table 8) belongs to the
/// Flate or LZW filter it is paired with and is undone right after that
/// filter, before the next one runs.
pub fn decode_stream_chain(
    data: &[u8],
    chain: &[(String, Option<DecodeParams>)],
) -> Result<Vec<u8>> {
    refuse_image_codec(chain.iter().map(|(name, _)| name))?;
    decode_stream_chain_with_early_change(data, chain, &[])
}

/// [`decode_stream_chain`] with each filter's `/EarlyChange` (Table 8):
/// `early_change[i]` belongs to `chain[i]` and is read only by an LZW
/// filter; a filter past the end of the slice takes the default, 1.
pub(crate) fn decode_stream_chain_with_early_change(
    data: &[u8],
    chain: &[(String, Option<DecodeParams>)],
    early_change: &[bool],
) -> Result<Vec<u8>> {
    decode_chain_within(data, chain, early_change, flate::decompression_limit())
}

/// The most filters one stream's `/Filter` may chain. ISO 32000-1:2008 §7.4
/// sets no length; real streams name one or two (an ASCII armour before
/// `FlateDecode`), and a fixed cap of 16, as other readers use, refuses a
/// crafted chain before any of it runs.
const MAX_FILTER_CHAIN: usize = 16;

/// What decoding a byte takes of the document's budget, and reading it at least
/// once.
const BUDGET_UNITS_PER_BYTE: usize = 3;

/// [`decode_stream_chain_with_early_change`] with the chain's output budget
/// `limit`, in bytes.
fn decode_chain_within(
    data: &[u8],
    chain: &[(String, Option<DecodeParams>)],
    early_change: &[bool],
    limit: u64,
) -> Result<Vec<u8>> {
    // Each filter bounds its own output, the last one's included. The chain
    // also bounds the sum of its intermediate layers, each the input of the
    // next: a stack of filters that each stay under the limit (ISO
    // 32000-1:2008 §7.4 sets no length for a chain) cannot multiply the work
    // or the memory a stream costs. A real chain's intermediate layers are
    // the compressed or encoded forms of its output, so they are small next
    // to it, and the output itself keeps the whole limit. Running out is an
    // error, not a truncated stream.
    if chain.len() > MAX_FILTER_CHAIN {
        return Err(Error::Decode(format!(
            "filter chain of {} filters is longer than the {MAX_FILTER_CHAIN} a stream may name",
            chain.len()
        )));
    }
    let mut produced: u64 = 0;
    // The first filter reads the caller's bytes where they are; only a chain
    // of no filters copies them, as its result.
    let mut current = std::borrow::Cow::Borrowed(data);
    for (i, (filter_name, params)) in chain.iter().enumerate() {
        current = std::borrow::Cow::Owned(if normalize_filter_name(filter_name)? == "LZWDecode" {
            lzw::decode_lzw(&current, early_change.get(i).copied().unwrap_or(true))?
        } else {
            create_decoder(filter_name)?.decode(&current)?
        });
        if let Some(params) = params.as_ref().filter(|p| p.predictor != 1) {
            if matches!(normalize_filter_name(filter_name)?, "FlateDecode" | "LZWDecode") {
                current = std::borrow::Cow::Owned(decode_predictor(&current, params)?);
            }
        }
        crate::budget::spend(current.len().saturating_mul(BUDGET_UNITS_PER_BYTE));
        if i + 1 == chain.len() {
            break;
        }
        produced = produced.saturating_add(current.len() as u64);
        if produced > limit {
            return Err(Error::Decode(format!(
                "filter chain of {} filters produced {produced} bytes of intermediate layers by \
                 filter {} ({filter_name}), over its decompression budget of {limit} bytes",
                chain.len(),
                i + 1
            )));
        }
    }
    Ok(current.into_owned())
}

#[cfg(test)]
#[path = "_tests/mod__tests.rs"]
mod tests;
