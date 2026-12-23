//! Reads any bytes as what draws a page, on their own and on a page that has
//! fonts, a form and layers for them to use.
#![no_main]

use libfuzzer_sys::fuzz_target;
use valinor_pdf_fuzz::{objects_in, stream, with_stack, with_table};

const OBJECTS: &[u8] = include_bytes!("content.objects");

fuzz_target!(|input: &[u8]| {
    with_stack(input, |input| {
        valinor_pdf::fuzzing::read_content(input);
        let mut objects = objects_in(OBJECTS);
        // The page's content is the last object
        objects.push(stream(b"<<", input));
        let _ = valinor_pdf::pages(with_table(&objects));
    });
});
