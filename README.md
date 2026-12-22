# valinor-pdf

Reads the text of each page of a PDF, and takes pages out of one. We publish it
for our own use. The PDFs come from outside, so
it's made to be safe with a damaged or malicious one: it's written in safe Rust,
and opens no files, starts no programs and uses no network.

This is a fork of [PDFOxide](https://github.com/yfedoseev/pdf_oxide) 0.3.80, and
not the official project. It's made for our own needs: PDFOxide does much
more, and for more people.

## Using it

The PDF goes in by standard input:

    valinor-pdf pages < document.pdf
    valinor-pdf range 3 5 < document.pdf > pages.pdf

`pages` writes how many pages there are, then for each its text's length in bytes
and its text in UTF-8. The numbers have 32 bits, the highest first. The text of a
page that has none, such as a scanned one, or that is too damaged to read, is
empty.

`range` writes a PDF of the pages from one number to another, counting from 1. It
has what draws them, form fields and visible notes included, and nothing else: no
outline, attached files, scripts, links or description.

It writes nothing else, not even an error's message, which could quote the
document. Its exit status says what happened:

| Status | |
|---|---|
| 0 | It did it |
| 2 | It was started with the wrong arguments |
| 3 | The PDF needs a password |
| 4 | The PDF is damaged, isn't one, or doesn't have those pages |
| 5 | It took more than 1 GB of memory |

Anything else, such as being stopped by a signal, is a bug. It doesn't limit how
long it takes, which whoever starts it must.

## How it's safe

- `src/lib.rs` forbids `unsafe`, so reading a PDF can't corrupt memory here. The
  program has some, in `src/memory.rs`, to count the memory it has.
- The libraries that decompress data and read fonts, `miniz_oxide`,
  `brotli-decompressor` and `ttf-parser`, have none either in what they're
  used for. Those that do are for searching bytes (`memchr`,
  `aho-corasick`, `regex-automata`, `nom`), short lists (`smallvec`, `bytes`), checksums
  (`simd-adler32`), text encodings (`encoding_rs`) and ciphers (`aes`, `sha2`
  and what they're built on), none of which knows about PDFs.
- What a stream decompresses to is limited to 64 MB, and all the memory to 1 GB.
- A bug that makes it panic on a strange page loses that page, not the document.
- Images aren't decoded.

## Working on it

    cargo test
    cargo clippy --all-targets -- -D warnings
    cargo fmt

The tests in `tests/` are ours, with PDFs made by the tests. Those in `src/` are
PDFOxide's, for the code that's left.

`compare/compare.py` compares it with Poppler and qpdf, on PDFs that it makes up
and damages, and on any others that you have. They have to be installed (`brew
install poppler qpdf`, or `apt install poppler-utils qpdf`):

    cargo build --release
    python3 -I compare/compare.py --seconds 60 --seed 1 ~/some/pdfs

It fails if valinor-pdf crashes, hangs, takes too much memory or misreads a PDF
that it made up. The rest it counts, as they aren't always right.
`--keep folder` saves the files that differ. Those of the PDFs in Mozilla's
[pdf.js](https://github.com/mozilla/pdf.js/tree/master/test/pdfs) and
[qpdf](https://github.com/qpdf/qpdf/tree/main/qpdf/qtest/qpdf) are good ones to
try. CI runs it for a minute.

Never commit a PDF that isn't made for a test, nor quote one.

### Releasing

Change the version in `Cargo.toml`, commit it, and push a tag of it (`v0.1.0`).
A workflow builds the program for macOS and Linux, and makes a release of them
with their checksums.

### Bringing in PDFOxide's fixes

The history has PDFOxide's, up to 0.3.80 (`f3fb3bac`). Much of the code is gone,
so take a fix by itself rather than merging a release:

    git remote add upstream https://github.com/yfedoseev/pdf_oxide
    git fetch upstream
    git log f3fb3bac..upstream/main -- src/document.rs src/extractors src/fonts
    git cherry-pick -n <commit>

Compare the text of many PDFs before and after.

## Licence

MIT or Apache 2.0, as you like, as PDFOxide is: see [LICENSE-MIT](LICENSE-MIT),
[LICENSE-APACHE](LICENSE-APACHE) and [NOTICE](NOTICE). `NOTICE`, `CLA.md`,
`FORKS.md` and `TRADEMARKS.md` are PDFOxide's own. "PDFOxide" is a trademark of
Yury Fedoseev.
