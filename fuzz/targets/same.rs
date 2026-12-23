//! What a page says must be what it says in a range that has it, as one is what
//! people search and the other is what they're shown.
#![no_main]

use libfuzzer_sys::fuzz_target;
use valinor_pdf_fuzz::{pdf, with_stack};

/// What gives an order to a page's text, or other words for it, and isn't in a
/// range, as it doesn't draw.
const LEFT_OUT: [&[u8]; 2] = [b"Struct", b"MCID"];

fuzz_target!(|input: &[u8]| {
    let has = |word: &[u8]| input.windows(word.len()).any(|part| part == word);
    if LEFT_OUT.into_iter().any(has) {
        return;
    }
    with_stack(input, |input| {
        let pdf = pdf(input);
        let Ok(pages) = valinor_pdf::pages(pdf.clone()) else {
            return;
        };
        let letters = |text: &str| text.split_whitespace().collect::<String>();
        for (i, page) in pages.iter().enumerate().take(4) {
            let Ok(range) = valinor_pdf::range(pdf.clone(), i + 1, i + 1) else {
                continue;
            };
            let again = valinor_pdf::pages(range).expect("the range can be read");
            assert_eq!(again.len(), 1);
            assert_eq!(letters(&again[0]), letters(page), "page {}", i + 1);
        }
    });
});
