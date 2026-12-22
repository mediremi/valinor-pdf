//! The program: what goes in and out of it, and its limits.

mod made;

use made::with_texts;
use std::io::Write;
use std::process::{Command, Output, Stdio};

fn run(args: &[&str], pdf: &[u8]) -> Output {
    let mut program = Command::new(env!("CARGO_BIN_EXE_valinor-pdf"))
        .args(args)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // It may end without reading it all
    let _ = program.stdin.take().unwrap().write_all(pdf);
    program.wait_with_output().unwrap()
}

/// The next number in `rest`, which is left with what's after it.
fn number(rest: &mut &[u8]) -> usize {
    let (number, after) = rest.split_first_chunk::<4>().unwrap();
    *rest = after;
    u32::from_be_bytes(*number) as usize
}

#[test]
fn pages_are_told_apart_by_their_lengths() {
    let output = run(&["pages"], &with_texts(&["one", "", "three"]));
    assert_eq!(output.status.code(), Some(0));
    let rest = &mut &output.stdout[..];
    let mut pages = Vec::new();
    for _ in 0..number(rest) {
        let length = number(rest);
        let (page, after) = rest.split_at(length);
        pages.push(std::str::from_utf8(page).unwrap().trim());
        *rest = after;
    }
    assert_eq!(pages, ["one", "", "three"]);
    assert!(rest.is_empty());
}

#[test]
fn it_writes_the_pages_asked_for() {
    let output = run(&["range", "2", "3"], &with_texts(&["one", "two", "three"]));
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(valinor_pdf::pages(output.stdout).unwrap().len(), 2);
}

#[test]
fn it_only_says_why_not_by_its_status() {
    let protected = std::fs::read("tests/files/password-aes256.pdf").unwrap();
    let one = with_texts(&["one"]);
    for (args, pdf, status) in [
        (&["pages"][..], &protected[..], 3),
        (&["range", "1", "1"], &protected, 3),
        (&["pages"], b"%PDF-1.4 a secret", 4),
        (&["range", "1", "2"], &one, 4),
        (&["range", "1"], &one, 2),
        (&["range", "one", "1"], &one, 2),
        (&["pages", "file.pdf"], &one, 2),
        (&[], &one, 2),
    ] {
        let output = run(args, pdf);
        assert_eq!(output.status.code(), Some(status), "{args:?}");
        assert!(output.stdout.is_empty() && output.stderr.is_empty(), "{args:?}");
    }
}

#[test]
fn it_ends_when_it_takes_too_much_memory() {
    let output = run(&["pages"], &vec![b' '; 1100 * 1024 * 1024]);
    assert_eq!(output.status.code(), Some(5));
    assert!(output.stdout.is_empty() && output.stderr.is_empty());
}
