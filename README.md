# valinor-pdf

Reads the text of each page of a PDF, and takes pages out of one. We publish it
for our own use.

This is a fork of [PDFOxide](https://github.com/yfedoseev/pdf_oxide) 0.3.80, and
not the official project. It's made for our own needs, and may change with them:
there's no promise of support or of stability, and it doesn't take outside
contributions. For anything else, PDFOxide does much more, and for more people.

If you find a security problem, please report it privately, through the Security
tab of this repository ("Report a vulnerability").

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
has what draws them, copied by a list of what each thing can have, so that what
isn't known to draw is left out:

- Their content, and the fonts, images and other resources that it uses. A name in
  the content is enough to keep what has that name in the page's list, so
  something that isn't drawn can stay.
- Notes, stamps and the borders of links, as they look. Where links go and what
  isn't a drawing, such as an attached file or the comment beside a stamp, are
  left out. The comment stays if it's what's shown, as in a box of text that has
  no drawing.
- Form fields, as they look. What was filled in is there apart from that only if
  a field has no drawing of it, or the form asks readers to make new ones. A
  password is stars, a list that drops down has only the option that was chosen,
  and names, scripts and signatures are left out.
- Which layers are hidden, but not what they're called. Pictures, forms and notes
  in a hidden layer are left out. Text or lines that a page itself draws in one
  are still in the file, and don't show.

The outline, attached files, scripts, description, tags and the rest of the
document aren't in it.

Where readers disagree on what's shown, `pages` and `range` do the same as each
other, and mostly what Poppler does. The text of a page can come in another order
from its range, as the document's tags, which can say the order, aren't in it. Nor
are the pages that show that a line of it is a running head, as three have it.

`range` refuses the whole range if one of its pages has lost what draws it, as it
would pass for a blank one: the page is missing, none of its content can be read,
or it draws nothing but images and forms of which none is left. A page that was
made blank isn't lost, nor is one that still draws anything else, whatever else
it has lost: a font, a logo, or a part of its content. `pages` gives a lost page
no text, and refuses the document if they're all lost.

Both refuse a damaged document if nothing says which of its pages are left, or in
which order they go, as in a file that was cut short before its list of pages.

It writes nothing else, not even an error's message, which could quote the
document. Its exit status says what happened:

| Status | |
|---|---|
| 0 | It did it |
| 2 | It was started with the wrong arguments |
| 3 | The PDF needs a password or a certificate, or is encrypted in a way that isn't known |
| 4 | The PDF is damaged, isn't one, or doesn't have those pages, or they have lost what draws them |
| 5 | It's over a limit: it took more than 1 GB of memory, or more work than any real document should |

Anything else, such as being stopped by a signal, is a bug.

### The processor it needs

The released programs are for recent processors:

| Program | |
|---|---|
| `x86_64-unknown-linux-musl` | One with AVX2 (`x86-64-v3`): Intel's since Haswell, and AMD's since Zen |
| `aarch64-unknown-linux-musl` | A server's, Neoverse N1 or later, such as Ampere Altra or Graviton2. Not a Raspberry Pi 4 |
| `aarch64-apple-darwin` | Any Apple M |

An older one ends the program with an illegal instruction (`SIGILL`). For those,
build it with another `target-cpu` in `.cargo/config.toml`, which is where the
releases and CI have theirs.

## How it's safe

It's made to be safe with a damaged or malicious PDF: it opens no files, starts
no programs and uses no network, and `src/lib.rs` forbids `unsafe`, so its own
code can't corrupt memory while it reads one. The program has some, in
`src/memory.rs`, to count the memory it has. What it can't promise is that
its libraries have no bugs, as some have `unsafe` code, nor is it kept from files
or the network from outside. Whoever runs it on strangers' PDFs should do that,
and limit its time and memory.

- Of the libraries that read a PDF's own data, `miniz_oxide` (Flate) and
  `ttf-parser` (fonts) have no `unsafe`, `brotli-decompressor` has it only in
  options that are off, and what `flate2` has runs only when a range is written.
  `ttf-parser` isn't maintained any more, which is
  [RUSTSEC-2026-0192](https://rustsec.org/advisories/RUSTSEC-2026-0192).
- Those that have some mostly search bytes (`memchr`, `aho-corasick`,
  `regex-automata`), hold short lists (`smallvec`, `bytes`), add checksums
  (`simd-adler32`), or read text (`encoding_rs`, `simdutf8`,
  `unicode-normalization`). The ciphers and hashes (`aes`, `sha2` and what they're
  built on) are the ones that are only Rust, rather than each processor's own
  instructions, and have little of it left.
- What a stream decompresses to is limited to 64 MB, and the memory that it asks
  for to 1 GB, the document's own included. That doesn't count its stack, of which
  it reserves 256 MB and uses what the document's nesting takes, so a limit from
  outside has to leave room for both.
- The work that a document takes has a limit, which ends the ones made to take
  long after three to five seconds on a fast computer. Of 1,900 documents, the one
  that takes most takes 21% of it, and 8,768 pages of text take 60%. By that, one
  of some 15,000 pages of text would be refused, though none has been tried. One
  of more than 20,000 pages is always refused.
- Within that, some things have limits of their own, and what's past one is left
  out without a word: the text after the first million instructions of a page,
  that of a page whose content is over 64 MB, that of forms more than 100 deep in
  each other, and that of a font which says more of its characters than any has.
  The rest is read.
- A bug that makes it panic on a strange page loses that page, not the document.
- Images aren't decoded.

macOS keeps the memory that a program frees for a while, so there the program can
seem to take much more than it has. With `MallocLargeCache=0` in its environment
it gives it back.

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

It fails if valinor-pdf crashes, hangs, takes too much memory, or numbers pages
otherwise than both of the others do. It also fails if several pages are other
ones than Poppler's, if a range has other pages than those that were asked for or
more than what draws them, or if a PDF that it made up is misread. It has Poppler
draw half of those, and fails if a range doesn't look the same as its pages. The
rest it counts, as they aren't always right, and it doesn't draw the PDFs that
it's given or that it damages.
`--keep folder` saves the files that differ. Those of the PDFs in Mozilla's
[pdf.js](https://github.com/mozilla/pdf.js/tree/master/test/pdfs) and
[qpdf](https://github.com/qpdf/qpdf/tree/main/qpdf/qtest/qpdf) are good ones to
try. CI runs it for a minute.

Never commit a PDF that isn't made for a test, nor quote one.

### Fuzzing

`fuzz/` has targets for [cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz),
with AddressSanitizer, in a crate of its own that changes nothing in the
programs:

    cargo install --locked cargo-fuzz --version 0.13.2
    fuzz/run same 300

runs one for five minutes, and `fuzz/run all 60` all of them for one each:

| Target | |
|---|---|
| `pages` | Every page of any PDF, read again in another order |
| `range` | Ranges of any PDF, which must have the pages that were asked for |
| `same` | A page says what its range says |
| `content` | What draws a page |
| `fonts` | Fonts, their programs and their character maps |
| `decoders` | Compressed data, with any filters |
| `encryption` | Any encryption, and that no other password opens a document |

What it finds is saved in `fuzz/artifacts`. To make a test of it:

1. `cd fuzz && cargo fuzz run same artifacts/same/crash-...` does it again, and
   `cargo fuzz tmin same artifacts/same/crash-...` makes it smaller.
2. Most inputs are the objects of a PDF. `cargo run --example pdf < input > x.pdf`,
   in `fuzz`, writes the PDF that one describes.
3. Write a test in `tests/` that makes a PDF with the same mistake, by hand, and
   fix it. Never commit an input that came from someone's PDF.

`fuzz/seeds` has only what our own code and tests make. CI runs all targets for
some seconds on each push, and for longer each week.

### Workflows

They name actions by version, and `.github/workflows/actions.lock` has the commit
of each, which is what GitHub runs. After adding a workflow or changing a `uses:`,
run `gh actions-lock` (`gh extension install github/gh-actions-lock`) and commit
the lockfile too. [zizmor](https://docs.zizmor.sh) checks them in CI.

### Releasing

Change the version in `Cargo.toml`, commit it, and push a tag of it (`v0.1.0`).
A workflow builds the program for macOS and Linux, and makes a release of them
once that commit has passed its checks.

The release also has the licences of what's in the programs, in
`THIRD-PARTY-LICENSES.txt`, which `cargo about` makes from `about.toml`, and
`RUST-LICENSES.html`, for Rust's own library. `SHA256SUMS` has the checksums. To
check a program that you downloaded with it:

    shasum -a 256 --check --ignore-missing SHA256SUMS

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
[LICENSE-APACHE](LICENSE-APACHE) and [NOTICE](NOTICE). "PDFOxide" is a trademark
of Yury Fedoseev, and is used here only to say what this is a fork of, as
[TRADEMARKS.md](TRADEMARKS.md) asks.
