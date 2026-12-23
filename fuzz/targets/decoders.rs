//! Decodes a stream that has any filters. The input is a byte, the stream's
//! dictionary, a line with `stream`, and its data. If the byte is odd, the data
//! is compressed first, so that a predictor gets what the fuzzer wrote.
#![no_main]

use libfuzzer_sys::fuzz_target;
use valinor_pdf_fuzz::{deflated, split_at, with_stack};

/// What a filter gives at most, and what a predictor or the last one of a
/// chain can add to it.
const MAX_DECODED_BYTES: usize = 2 * 64 * 1024 * 1024;

fuzz_target!(|input: &[u8]| {
    with_stack(input, |input| {
        let Some((way, input)) = input.split_first() else {
            return;
        };
        let Some((dictionary, data)) = split_at(input, b"\nstream\n") else {
            return;
        };
        let data = if way % 2 == 1 {
            deflated(data)
        } else {
            data.to_vec()
        };
        if let Some(decoded) = valinor_pdf::fuzzing::decode(dictionary, data) {
            assert!(decoded.len() <= MAX_DECODED_BYTES, "it's over the limit");
        }
    });
});
