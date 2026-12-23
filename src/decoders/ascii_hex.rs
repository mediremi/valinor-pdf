//! ASCIIHexDecode implementation.
//!
//! Decodes hexadecimal-encoded data (e.g., "48656C6C6F" -> "Hello").
//! Whitespace is ignored, and odd-length input is padded with implicit '0'.

use crate::decoders::StreamDecoder;
use crate::error::{Error, Result};

/// ASCIIHexDecode filter implementation.
///
/// Decodes data encoded as pairs of hexadecimal digits.
pub struct AsciiHexDecoder;

impl StreamDecoder for AsciiHexDecoder {
    fn decode(&self, input: &[u8]) -> Result<Vec<u8>> {
        let mut output = Vec::new();
        // §7.4.2: white space is ignored, and `>` is the end-of-data marker:
        // nothing after it is data.
        let data = input
            .iter()
            .position(|&c| c == b'>')
            .map_or(input, |eod| &input[..eod]);
        // What's neither a digit nor white space is a digit that was damaged:
        // it's read as 0, which costs one byte of what's encoded. Leaving it
        // out would pair every digit after it with the wrong one.
        if !data.iter().any(|&c| hex_digit_to_value(c).is_some())
            && data.iter().any(|&c| !crate::lexer::is_pdf_whitespace(c))
        {
            return Err(Error::Decode("ASCIIHexDecode: no hex digits".to_string()));
        }
        let mut digits = data
            .iter()
            .filter(|&&c| !crate::lexer::is_pdf_whitespace(c))
            .map(|&c| hex_digit_to_value(c).unwrap_or(0));
        while let Some(high) = digits.next() {
            // If odd length, pad with '0'
            output.push((high << 4) | digits.next().unwrap_or(0));
        }
        Ok(output)
    }
}

/// Convert a hexadecimal ASCII character to its numeric value.
fn hex_digit_to_value(digit: u8) -> Option<u8> {
    match digit {
        b'0'..=b'9' => Some(digit - b'0'),
        b'A'..=b'F' => Some(digit - b'A' + 10),
        b'a'..=b'f' => Some(digit - b'a' + 10),
        _ => None,
    }
}

#[cfg(test)]
#[path = "_tests/ascii_hex__tests.rs"]
mod tests;
