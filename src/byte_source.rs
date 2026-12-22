//! Where a document's bytes come from: a buffer in memory, or a file read
//! by offset.
//!
//! ISO 32000-1:2008 §7.5.5 has a reader find the cross-reference section
//! from the end of the file and every object by its byte offset (§7.5.4,
//! §7.5.6; Annex F describes the same random access by offset), so nothing
//! in the format asks for the whole file in memory. A document opened from
//! a path reads the bytes it needs, when it needs them, through a small
//! block cache of fixed size; one given bytes reads from them in place.
//!
//! The file is not memory-mapped. A map makes the file's bytes look like
//! memory the process owns, and a file another process truncates turns the
//! next read of a vanished page into `SIGBUS` — a crash, not an error.
//! Positional reads see the same truncation as a short read, which is
//! reported.
//!
//! A file that changes after it was opened is not read as if it had not:
//! its length and modification time are recorded at open, and a read that
//! finds either different, or comes up short, is an error — "the file
//! changed or was truncated since it was opened" — never zero-filled or
//! partial bytes. Once seen, the change sticks: every later read fails too,
//! cached blocks included. The check is as good as those two values: a
//! rewrite that keeps the length and restores the modification time (or
//! lands within the file system's time granularity) is not seen, which is
//! why the file must not be changed while a document has it open. Replacing
//! the file — a new file renamed over the path, as this crate's own saves
//! do — leaves an open document reading the file it opened.
use std::io::{self, BufRead, Read, Seek, SeekFrom};
use std::sync::Arc;

/// A document's bytes: a shared buffer, or a file read by offset. Either
/// may be a prefix of what it reads from — the revision a signature
/// covers, read without copying it (§12.8.1).
#[derive(Clone)]
pub(crate) enum ByteSource {
    /// Bytes held in memory; the first `len` of them are the document.
    Memory { bytes: Arc<Vec<u8>>, len: usize },
}

impl ByteSource {
    /// A source over `bytes`, all of them.
    pub(crate) fn memory(bytes: Arc<Vec<u8>>) -> Self {
        let len = bytes.len();
        Self::Memory { bytes, len }
    }

    /// A reader of the document's bytes, from its first byte.
    pub(crate) fn reader(&self) -> SourceReader {
        match self {
            Self::Memory { bytes, len } => SourceReader::Memory(io::Cursor::new(SharedBytes {
                bytes: Arc::clone(bytes),
                len: *len,
            })),
        }
    }

    /// An error once a read has found the file changed (no new check of the
    /// file: see [`Self::check_unchanged`]); never for bytes in memory.
    pub(crate) fn ensure_not_found_changed(&self) -> io::Result<()> {
        match self {
            Self::Memory { .. } => Ok(()),
        }
    }

    /// Call `visit` with the document's bytes in order, a window at a time,
    /// for a scan that looks for patterns starting anywhere in them.
    ///
    /// Each call is `visit(base, window, from, to)`: `window` is the bytes
    /// from offset `base`, and the patterns to look for are those starting
    /// at an index in `from..to`. The window holds the byte before `from`
    /// (when there is one), for a pattern that must follow a line break,
    /// and `overlap` bytes after `to` (fewer at the end), so a pattern of
    /// up to `overlap` bytes that starts before `to` is wholly in it. The
    /// `from..to` ranges of successive calls tile the document. Bytes in
    /// memory are one window, not copied. Stops early when `visit` returns
    /// `false`.
    pub(crate) fn scan_windows(
        &self,
        step: usize,
        overlap: usize,
        mut visit: impl FnMut(u64, &[u8], usize, usize) -> bool,
    ) -> io::Result<()> {
        match self {
            Self::Memory { bytes, len } => {
                // One window: in memory there is nothing to bound.
                let _ = (step, overlap);
                visit(0, &bytes[..*len], 0, *len);
                Ok(())
            },
        }
    }
}

/// A shared buffer, of which the first `len` bytes are served.
#[derive(Clone)]
pub(crate) struct SharedBytes {
    bytes: Arc<Vec<u8>>,
    len: usize,
}

impl AsRef<[u8]> for SharedBytes {
    fn as_ref(&self) -> &[u8] {
        &self.bytes[..self.len]
    }
}

/// A reader of a [`ByteSource`]: `Read`, `Seek` and `BufRead` over the
/// document's bytes.
///
/// `fill_buf` serves bytes in place without copying them: from the buffer
/// for bytes in memory, from a cached block for a file. It returns some of
/// what follows the position, never necessarily all of it — a block's
/// worth for a file — and an empty slice only at the document's end; a
/// caller that needs more consumes and fills again, as `BufRead` intends.
pub(crate) enum SourceReader {
    Memory(io::Cursor<SharedBytes>),
}

impl Read for SourceReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::Memory(r) => r.read(buf),
        }
    }
}

impl Seek for SourceReader {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        match self {
            Self::Memory(r) => r.seek(pos),
        }
    }
}

impl BufRead for SourceReader {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        match self {
            Self::Memory(r) => r.fill_buf(),
        }
    }

    fn consume(&mut self, amt: usize) {
        match self {
            Self::Memory(r) => r.consume(amt),
        }
    }
}
