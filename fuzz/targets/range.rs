//! Makes a PDF of some pages of any PDF, which must have as many as were asked
//! for and be readable.
#![no_main]

use libfuzzer_sys::fuzz_target;
use valinor_pdf_fuzz::{pdf, with_stack};

fuzz_target!(|input: &[u8]| {
    with_stack(input, |input| {
        let pdf = pdf(input);
        // It can't be asked how many pages there are, so the range starts at
        // each of the first ones and has from one page to three
        for first in 1..=4 {
            let last = first + (input.len() + first) % 3;
            let Ok(range) = valinor_pdf::range(pdf.clone(), first, last) else {
                continue;
            };
            let count = last - first + 1;
            match valinor_pdf::pages(range.clone()) {
                Ok(pages) => assert_eq!(pages.len(), count, "pages in the range"),
                Err(refusal) => panic!("a range can't be read: {refusal:?}"),
            }
            assert!(valinor_pdf::range(range, 1, count).is_ok(), "a range of the range");
        }
    });
});
