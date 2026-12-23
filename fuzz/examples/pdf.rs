//! Writes the PDF that an input of the target `pages` or `range` describes.

use std::io::{Read, Write};

fn main() -> std::io::Result<()> {
    let mut input = Vec::new();
    std::io::stdin().read_to_end(&mut input)?;
    std::io::stdout().write_all(&valinor_pdf_fuzz::pdf(&input))
}
