//! Decrypts with any `/Encrypt` dictionary. The input is the document's `/ID`
//! in 16 bytes, the dictionary, a line with `stream`, and the data. One without
//! that line is a password, which is tried on documents that open without one.
//!
//! That a password gets the same answer twice is from PDFOxide's own target.
#![no_main]

use libfuzzer_sys::fuzz_target;
use valinor_pdf::fuzzing;
use valinor_pdf_fuzz::{split_at, with_stack};

/// Inputs of this target, of RC4, AES-128 and AES-256.
const OPEN: [&[u8]; 3] = [
    include_bytes!("../seeds/encryption/empty-password-rc4"),
    include_bytes!("../seeds/encryption/empty-password-aes128"),
    include_bytes!("../seeds/encryption/empty-password-aes256"),
];

type Parts<'a> = (&'a [u8], &'a [u8], &'a [u8]);

fn parts(input: &[u8]) -> Option<Parts<'_>> {
    let (id, input) = input.split_at_checked(16)?;
    let (dictionary, data) = split_at(input, b"\nstream\n")?;
    Some((id, dictionary, data))
}

fuzz_target!(|input: &[u8]| {
    with_stack(input, |input| {
        if let Some((id, dictionary, data)) = parts(input) {
            let read = fuzzing::decrypt(dictionary, id, data);
            assert!(read == fuzzing::decrypt(dictionary, id, data), "it decrypts otherwise again");
            return;
        }
        let which = input.len() % OPEN.len();
        let (id, dictionary, _) = parts(OPEN[which]).unwrap();
        assert!(fuzzing::opens(dictionary, id, b""), "it needs a password");
        let opens = fuzzing::opens(dictionary, id, input);
        assert_eq!(opens, fuzzing::opens(dictionary, id, input), "it opens only sometimes");
        // Others can be read as none, such as one of characters that aren't seen
        if !input.is_empty() && input.iter().all(u8::is_ascii_alphanumeric) {
            assert!(!opens, "it opens with any password");
        }
    });
});
