//! `valinor-pdf pages` reads a PDF from its input and writes the text of each
//! page: how many there are, then for each its length in bytes and its text,
//! the numbers in 32 bits, the highest first. `valinor-pdf range 3 5` writes
//! a PDF of the pages from 3 to 5.
//!
//! It opens no files and says nothing but its result. Why it has none is its
//! exit status.

mod memory;

use std::io::{Read, Write};
use std::process::ExitCode;
use valinor_pdf::Refusal;

const WRONG_USAGE: u8 = 2;
const PROTECTED: u8 = 3;
const UNREADABLE: u8 = 4;
const OVER_A_LIMIT: u8 = 5;

/// A page's boxes, forms and tables go inside each other, and reading them
/// goes as deep. It's reserved, not used.
const STACK_BYTES: usize = 256 * 1024 * 1024;

fn main() -> ExitCode {
    // Its buffer is made here, as it can't be while the program ends for having
    // too much memory
    let mut stdout = std::io::stdout();
    // A panic's message could quote the document
    std::panic::set_hook(Box::new(|_| {}));

    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let work: Box<dyn FnOnce(Vec<u8>) -> Result<Vec<u8>, Refusal> + Send> = match args[..] {
        ["pages"] => Box::new(|pdf| valinor_pdf::pages(pdf).map(|pages| framed(&pages))),
        ["range", first, last] => match (first.parse(), last.parse()) {
            (Ok(first), Ok(last)) => Box::new(move |pdf| valinor_pdf::range(pdf, first, last)),
            _ => return ExitCode::from(WRONG_USAGE),
        },
        _ => return ExitCode::from(WRONG_USAGE),
    };

    let mut pdf = Vec::new();
    if std::io::stdin().read_to_end(&mut pdf).is_err() {
        return ExitCode::from(UNREADABLE);
    }
    let result = std::thread::Builder::new()
        .stack_size(STACK_BYTES)
        .spawn(move || work(pdf))
        .map(|thread| thread.join());
    match result {
        Ok(Ok(Ok(output))) => match stdout.write_all(&output) {
            Ok(()) => ExitCode::SUCCESS,
            Err(_) => ExitCode::from(UNREADABLE),
        },
        Ok(Ok(Err(Refusal::Protected))) => ExitCode::from(PROTECTED),
        Ok(Ok(Err(Refusal::TooMuch))) => ExitCode::from(OVER_A_LIMIT),
        _ => ExitCode::from(UNREADABLE),
    }
}

fn framed(pages: &[String]) -> Vec<u8> {
    let mut out = (pages.len() as u32).to_be_bytes().to_vec();
    for page in pages {
        out.extend_from_slice(&(page.len() as u32).to_be_bytes());
        out.extend_from_slice(page.as_bytes());
    }
    out
}
