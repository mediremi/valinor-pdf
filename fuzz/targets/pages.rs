//! Reads every page of any PDF, and some of them again.
#![no_main]

use libfuzzer_sys::fuzz_target;
use valinor_pdf_fuzz::{pdf, with_stack};

fuzz_target!(|input: &[u8]| {
    with_stack(input, |input| {
        let pdf = pdf(input);
        // It takes three times as long, so only some are read again
        if input.len() % 8 == 0 {
            valinor_pdf::fuzzing::read_again(&pdf);
        }
        let _ = valinor_pdf::pages(pdf);
    });
});
