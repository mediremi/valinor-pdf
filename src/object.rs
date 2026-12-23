//! PDF object types.

// Values read from the file enter here: a cast that truncates, wraps or drops
// a sign turns an out-of-range value into a plausible wrong one.
#![deny(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap
)]
use crate::error::{Error, Result};

/// PDF object representation.
#[derive(Debug, Clone, PartialEq)]
pub enum Object {
    /// Null object
    Null,
    /// Boolean value
    Boolean(bool),
    /// Integer value
    Integer(i64),
    /// Real (floating-point) value
    Real(f64),
    /// String (byte array)
    String(Vec<u8>),
    /// Name (starting with /)
    Name(String),
    /// Array of objects
    Array(Vec<Object>),
    /// Dictionary (key-value pairs)
    Dictionary(std::collections::HashMap<String, Object>),
    /// Stream (dictionary + data)
    Stream {
        /// Stream dictionary
        dict: std::collections::HashMap<String, Object>,
        /// Stream data
        data: bytes::Bytes,
    },
    /// Indirect object reference
    Reference(ObjectRef),
}

/// Reference to an indirect object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ObjectRef {
    /// Object number
    pub id: u32,
    /// Generation number
    pub gen: u16,
}

impl ObjectRef {
    /// Create a new object reference.
    pub fn new(id: u32, gen: u16) -> Self {
        Self { id, gen }
    }
}

impl std::fmt::Display for ObjectRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {} R", self.id, self.gen)
    }
}

impl Object {
    /// Get the type name of this object (without data).
    ///
    /// Returns a human-readable type name like "String", "Array", "Dictionary", etc.
    /// without including the actual data content.
    pub fn type_name(&self) -> &'static str {
        match self {
            Object::Null => "Null",
            Object::Boolean(_) => "Boolean",
            Object::Integer(_) => "Integer",
            Object::Real(_) => "Real",
            Object::String(_) => "String",
            Object::Name(_) => "Name",
            Object::Array(_) => "Array",
            Object::Dictionary(_) => "Dictionary",
            Object::Stream { .. } => "Stream",
            Object::Reference(_) => "Reference",
        }
    }

    /// Try to cast to integer.
    pub fn as_integer(&self) -> Option<i64> {
        match self {
            Object::Integer(i) => Some(*i),
            _ => None,
        }
    }

    /// Try to cast to name.
    pub fn as_name(&self) -> Option<&str> {
        match self {
            Object::Name(s) => Some(s),
            _ => None,
        }
    }

    /// About how many objects it has in it, for what copying it costs: those of
    /// what's in its own lists aren't counted.
    pub(crate) fn entries(&self) -> usize {
        fn len(object: &Object) -> usize {
            match object {
                Object::Array(items) => 1 + items.len(),
                Object::Dictionary(dict) | Object::Stream { dict, .. } => 1 + dict.len(),
                _ => 1,
            }
        }
        match self {
            Object::Array(items) => items.iter().map(len).sum(),
            Object::Dictionary(dict) | Object::Stream { dict, .. } => dict.values().map(len).sum(),
            _ => 1,
        }
    }

    /// Try to cast to dictionary. Works for both Dictionary and Stream objects.
    pub fn as_dict(&self) -> Option<&std::collections::HashMap<String, Object>> {
        match self {
            Object::Dictionary(d) => Some(d),
            Object::Stream { dict, .. } => Some(dict),
            _ => None,
        }
    }

    /// Try to cast to array.
    pub fn as_array(&self) -> Option<&Vec<Object>> {
        match self {
            Object::Array(arr) => Some(arr),
            _ => None,
        }
    }

    /// Try to cast to reference.
    pub fn as_reference(&self) -> Option<ObjectRef> {
        match self {
            Object::Reference(r) => Some(*r),
            _ => None,
        }
    }

    /// Try to cast to boolean.
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Object::Boolean(b) => Some(*b),
            _ => None,
        }
    }

    /// Try to cast to real number.
    pub fn as_real(&self) -> Option<f64> {
        match self {
            Object::Real(r) => Some(*r),
            _ => None,
        }
    }

    /// Try to cast to string (bytes).
    pub fn as_string(&self) -> Option<&[u8]> {
        match self {
            Object::String(s) => Some(s),
            _ => None,
        }
    }

    /// Decode stream data using filters specified in the stream dictionary.
    ///
    /// This is a convenience method that calls `decode_stream_data_with_decryption`
    /// with no encryption parameters.
    ///
    /// # Returns
    ///
    /// The decoded stream data, or an error if this is not a stream object
    /// or if decoding fails. A stream whose last filter is an image codec
    /// (`DCTDecode`, `JBIG2Decode`, `JPXDecode`, `CCITTFaxDecode`) comes back
    /// as that codec's still-encoded bytes, which the image path decodes
    /// (ISO 32000-1:2008 §7.4.1, Table 6): they are not samples. The functions
    /// of [`crate::decoders`] that take the bytes and the filter names refuse
    /// such a chain instead.
    ///
    /// # Examples
    ///
    /// ```rust,no_run
    /// use crate::object::Object;
    ///
    /// # fn example(stream_obj: Object) -> Result<(), Box<dyn std::error::Error>> {
    /// let decoded_data = stream_obj.decode_stream_data()?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn decode_stream_data(&self) -> Result<Vec<u8>> {
        self.decode_stream_data_with_decryption(None, 0, 0)
    }

    /// Decode stream data with optional decryption.
    ///
    /// PDF Spec: Section 7.6.2 - General Encryption Algorithm states that streams
    /// must be decrypted BEFORE applying filters (decompression).
    ///
    /// # Arguments
    ///
    /// * `decryption_fn` - Optional decryption function (from EncryptionHandler)
    /// * `obj_num` - Object number (for encryption key derivation)
    /// * `gen_num` - Generation number (for encryption key derivation)
    ///
    /// # Returns
    ///
    /// The decoded stream data, or an error if decoding/decryption fails.
    pub fn decode_stream_data_with_decryption(
        &self,
        decryption_fn: Option<&dyn Fn(&[u8]) -> Result<Vec<u8>>>,
        obj_num: u32,
        gen_num: u32,
    ) -> Result<Vec<u8>> {
        match self {
            // Table 5: with /F the stream's data is in an external file, and
            // "the bytes between stream and endstream shall be ignored".
            // Loading another file is not done (it would read local paths or
            // URLs a document names); decoding the in-file bytes instead would
            // present them as the stream.
            Object::Stream { dict, .. } if dict.contains_key("F") => {
                Err(Error::Unsupported(format!(
                    "stream {obj_num} {gen_num} keeps its data in an external file (/F), \
                     which is not loaded"
                )))
            },
            Object::Stream { dict, data } => {
                // Step 1: Decrypt stream data BEFORE applying filters
                // PDF Spec: Section 7.6.2 - Encryption must be applied before compression
                //
                // IMPORTANT: For encrypted streams, we must NOT trim whitespace before decryption
                // because encrypted data is binary and trimming might corrupt it (especially for AES
                // where the first 16 bytes are the IV). We only trim for unencrypted streams.
                let decrypted_data = if let Some(decrypt) = decryption_fn {
                    log::debug!(
                        "Decrypting stream for object {} {} (length: {} bytes)",
                        obj_num,
                        gen_num,
                        data.len()
                    );
                    // For encrypted streams, pass raw data without trimming
                    match decrypt(data) {
                        Ok(data) => {
                            log::debug!("Decryption successful: {} bytes", data.len());
                            std::borrow::Cow::Owned(data)
                        },
                        Err(e) => {
                            log::error!(
                                "Decryption failed for object {} {}: {}",
                                obj_num,
                                gen_num,
                                e
                            );
                            return Err(e);
                        },
                    }
                } else {
                    // `parse_stream_data` in the parser already consumes
                    // exactly one EOL after the `stream` keyword per
                    // ISO 32000-1:2008 §7.3.8.1, so `data` begins with the
                    // first byte of actual stream content. Re-trimming
                    // CR/LF here would corrupt binary streams that
                    // legitimately start with 0x0A or 0x0D — e.g. an
                    // Indexed palette whose first CMYK byte is 0x0D.
                    // Borrowed: the filters read the stream's own bytes, and
                    // only a stream with no filter is copied, as its result.
                    std::borrow::Cow::Borrowed(&data[..])
                };

                // Step 2: Apply filters (decompression), each with the
                // parameters paired with it (§7.3.8.2, Table 5).
                let chain = filter_chain(dict)?;
                if chain.is_empty() {
                    Ok(decrypted_data.into_owned())
                } else {
                    let decoded = crate::decoders::decode_stream_chain_with_early_change(
                        &decrypted_data,
                        &chain,
                        &lzw_early_changes(dict),
                    )?;
                    finish_image_filter(dict, &chain, decoded)
                }
            },
            Object::Dictionary(dict) => {
                // Per ISO 32000, every stream is a dictionary. Some PDFs (e.g.,
                // SafeDocs Dialect-StreamIsDict.pdf) store objects as plain
                // dictionaries where a stream is expected. Treat as empty stream.
                // Reported where a caller reads warnings, not only logged: the
                // stream's content is missing from whatever reads it.
                // Object 0 is never a real object: a caller that does not
                // know the number passes it.
                let which = if obj_num == 0 {
                    "an object".to_string()
                } else {
                    format!("object {obj_num} {gen_num}")
                };
                let message = format!(
                    "{which} is a dictionary where a stream is expected; read as an empty stream"
                );
                log::warn!("{message}");
                crate::extractors::warnings::push_global_warning(
                    crate::extractors::warnings::Warning {
                        category: crate::extractors::warnings::WarningCategory::SpecViolation,
                        page: None,
                        message,
                    },
                );
                let chain = filter_chain(dict)?;
                if chain.is_empty() {
                    Ok(Vec::new())
                } else {
                    crate::decoders::decode_stream_chain_with_early_change(&[], &chain, &[])
                }
            },
            _ => Err(Error::InvalidObjectType {
                expected: "Stream".to_string(),
                found: self.type_name().to_string(),
            }),
        }
    }
}

/// Whether a stream dictionary describes an image: an image XObject or
/// soft mask, a thumbnail, or an inline image's expanded dictionary.
fn is_image_stream(dict: &std::collections::HashMap<String, Object>) -> bool {
    dict.get("Subtype").and_then(Object::as_name) == Some("Image")
        || dict.contains_key("ImageMask")
        || (dict.contains_key("Width") && dict.contains_key("Height"))
        || (dict.contains_key("W") && dict.contains_key("H"))
}

/// The image filters (§7.4.1, Table 6) don't decode here: an image's data
/// passes through, as no text is in it, and nothing else that has text uses one.
fn finish_image_filter(
    dict: &std::collections::HashMap<String, Object>,
    chain: &[(String, Option<crate::decoders::DecodeParams>)],
    decoded: Vec<u8>,
) -> Result<Vec<u8>> {
    let Some((last, _)) = chain.last() else {
        return Ok(decoded);
    };
    let of_an_image = matches!(
        last.as_str(),
        "DCT" | "DCTDecode" | "CCF" | "CCITTFaxDecode" | "JPXDecode" | "JBIG2Decode"
    );
    if of_an_image && !is_image_stream(dict) {
        return Err(Error::UnsupportedFilter(last.clone()));
    }
    Ok(decoded)
}

/// The filters of a stream dictionary, in order, each with the decode
/// parameters that belong to it.
///
/// ISO 32000-1:2008 Table 5: `/Filter` is a name or an array of names;
/// `/DecodeParms` is the parameter dictionary of a single filter, or an
/// array of them, one per filter, `null` where a filter takes none. The
/// values are taken as they stand — the document resolves indirect ones
/// before decoding. A `/Filter` entry that is neither a name nor an array of
/// names is an error, not an empty pipeline.
pub(crate) fn filter_chain(
    dict: &std::collections::HashMap<String, Object>,
) -> Result<Vec<(String, Option<crate::decoders::DecodeParams>)>> {
    let names: Vec<String> = match dict.get("Filter") {
        None | Some(Object::Null) => return Ok(Vec::new()),
        Some(Object::Name(name)) => vec![name.clone()],
        Some(Object::Array(arr)) => arr
            .iter()
            .map(|f| {
                f.as_name().map(str::to_string).ok_or_else(|| {
                    Error::InvalidPdf(format!("/Filter array entry {f:?} is not a name"))
                })
            })
            .collect::<Result<_>>()?,
        Some(other) => {
            return Err(Error::InvalidPdf(format!("/Filter {other:?} is not a name or an array")))
        },
    };
    let names_ref: Vec<&str> = names.iter().map(String::as_str).collect();
    Ok(names
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let params = decode_parms_at(dict, &names_ref, i).and_then(predictor_params);
            (name.clone(), params)
        })
        .collect())
}

/// The `/EarlyChange` of each filter of a stream dictionary, in order
/// (ISO 32000-1:2008 Table 8: 0 or 1, default 1; only LZW reads it). A
/// value other than 0 is taken as the default.
fn lzw_early_changes(dict: &std::collections::HashMap<String, Object>) -> Vec<bool> {
    let names: Vec<&str> = match dict.get("Filter") {
        Some(Object::Name(name)) => vec![name.as_str()],
        Some(Object::Array(arr)) => arr.iter().filter_map(Object::as_name).collect(),
        _ => return Vec::new(),
    };
    (0..names.len())
        .map(|i| {
            decode_parms_at(dict, &names, i)
                .and_then(|p| p.get("EarlyChange"))
                .and_then(Object::as_integer)
                != Some(0)
        })
        .collect()
}

/// The `/DecodeParms` dictionary of the filter at `index` of `filters`.
///
/// An array pairs by position. A single dictionary belongs to the single
/// filter; when there are several filters (which Table 5 does not allow),
/// it is taken to belong to the filter that takes parameters of that kind —
/// the Flate or LZW filter for predictor parameters, else the last filter.
pub(crate) fn decode_parms_at<'a>(
    dict: &'a std::collections::HashMap<String, Object>,
    filters: &[&str],
    index: usize,
) -> Option<&'a std::collections::HashMap<String, Object>> {
    match dict.get("DecodeParms")? {
        Object::Array(entries) => entries.get(index)?.as_dict(),
        Object::Dictionary(params) => {
            let owner = if filters.len() <= 1 {
                0
            } else {
                filters
                    .iter()
                    .position(|f| matches!(*f, "FlateDecode" | "Fl" | "LZWDecode" | "LZW"))
                    .unwrap_or(filters.len() - 1)
            };
            (owner == index).then_some(params)
        },
        _ => None,
    }
}

/// The predictor parameters (Table 8) of one filter's parameter dictionary.
fn predictor_params(
    dict: &std::collections::HashMap<String, Object>,
) -> Option<crate::decoders::DecodeParams> {
    // ISO 32000-1:2008 Table 8, "Optional parameters for LZWDecode and
    // FlateDecode filters" (`docs/spec/pdf.md:2465`), which is where these four
    // keys and their defaults are defined. (This cited `Table 3.7`, that
    // table's number in PDF Reference 1.7 — ISO 32000-1 numbers its tables
    // 1..370 with no dot, and its Table 10 is the *Predictor values*
    // enumeration, not this parameter dictionary.)
    let predictor = dict
        .get("Predictor")
        .and_then(|obj| obj.as_integer())
        .unwrap_or(1); // Default: no prediction

    // Table 8: positive integers. One out of range is kept as the largest
    // value, which the predictor refuses, rather than wrapped onto a small
    // one it would decode wrongly.
    let param = |key: &str, default: i64| {
        usize::try_from(
            dict.get(key)
                .and_then(|obj| obj.as_integer())
                .unwrap_or(default),
        )
        .unwrap_or(usize::MAX)
    };
    let columns = param("Columns", 1);
    let colors = param("Colors", 1);
    let bits_per_component = param("BitsPerComponent", 8);

    Some(crate::decoders::DecodeParams {
        predictor,
        columns,
        colors,
        bits_per_component,
    })
}

#[cfg(test)]
#[path = "_tests/object__tests.rs"]
mod tests;
