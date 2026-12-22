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
empty. There's one for each page that the document lists, whatever number it says
it has.

`range` writes a PDF of the pages from one number to another, counting from 1. It
has what draws them, and nothing that's known to do something else:

- Their content, and the fonts, images and other resources that it uses. A name in
  the content, or in that of anything it draws, is enough to keep the font and the
  image with that name in the page's list, so one that isn't drawn can stay.
- Notes, stamps and the borders of links, as they look. Hidden ones are left out,
  and so are where links go and what isn't a drawing, such as an attached file.
- Form fields, with what was filled in, but not their names, scripts or
  signatures, of which only the look stays.
- Layers, with their names and which are hidden. What's in a hidden layer is still
  in the file, and doesn't show.

The outline, attached files, scripts, description, tags and the rest of the
document aren't in it.

It refuses the whole range if one of its pages has lost what draws it, as it
would pass for a blank one: the page is missing, none of its content can be read,
or it draws nothing but images and forms of which none is left. A page that was
made blank isn't lost, nor is one that still draws anything else, whatever else
it has lost: a font, a logo, or a part of its content.

It writes nothing else, not even an error's message, which could quote the
document. Its exit status says what happened:

| Status | |
|---|---|
| 0 | It did it |
| 2 | It was started with the wrong arguments |
| 3 | The PDF needs a password or a certificate, or is encrypted in a way that isn't known |
| 4 | The PDF is damaged, isn't one, or doesn't have those pages, or one of them has lost what draws it |
| 5 | It took more than 1 GB of memory |

Anything else, such as being stopped by a signal, is a bug. It doesn't limit how
long it takes, which whoever starts it must.

## How it's safe

- `src/lib.rs` forbids `unsafe`, so reading a PDF can't corrupt memory here. The
  program has some, in `src/memory.rs`, to count the memory it has.
- The libraries that decompress data and read fonts have next to none in what's
  used of them: `miniz_oxide`, `weezl`, `fax` and `ttf-parser` have none,
  `flate2` has a little to add to a buffer, and `brotli-decompressor` has it only
  in options that are off. Those that do have some are for searching bytes
  (`memchr`, `aho-corasick`, `regex-automata`, `nom`), short lists (`smallvec`,
  `bytes`), checksums (`simd-adler32`, `crc32fast`), text encodings (`encoding_rs`,
  `simdutf8`, `unicode-normalization`) and ciphers (`aes`, `sha2` and what they're
  built on), none of which knows about PDFs.
- What a stream decompresses to is limited to 64 MB, and the memory that it asks
  for to 1 GB, the document's own included. That doesn't count its stack, of which
  it reserves 256 MB and uses what the document's nesting takes, so a limit from
  outside has to leave room for both.
- What's past a limit is left out without a word: the text after the first million
  instructions of a page, that of a page whose content is over 64 MB, and that of
  a font which says more of its characters than any has. The rest is read.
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
