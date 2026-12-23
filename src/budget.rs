//! Limits the work that a document takes.
//!
//! Each stream, page and font has limits of its own, but a small file can use
//! the same one thousands of times, or have what takes the square of its size.
//! What can be repeated spends some of this, and the document is refused when
//! there's none left: a part of its text would pass for all of it.

use std::cell::Cell;
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};

/// How much a document can take, in units that are about a nanosecond on a fast
/// computer. Of 1,900 documents, the one that takes most takes 21% of it, and
/// 8,768 pages of text take 60%.
pub(crate) const MOST: u64 = if cfg!(fuzzing) {
    // As it takes ten times as long there
    500_000_000
} else {
    5_000_000_000
};

thread_local! {
    /// What's left for the document that this thread reads, if it's limited.
    static LEFT: Cell<Option<u64>> = const { Cell::new(None) };
}

/// What a read that spent it all unwinds with.
struct Spent;

/// Reads a document with `most` units, or gives `None` if they aren't enough.
pub(crate) fn within<T>(most: u64, read: impl FnOnce() -> T) -> Option<T> {
    /// Takes the limit away, however reading ends.
    struct Limit;
    impl Drop for Limit {
        fn drop(&mut self) {
            LEFT.set(None);
        }
    }
    LEFT.set(Some(most));
    let _limit = Limit;
    let result = catch_unwind(AssertUnwindSafe(read));
    if LEFT.get() == Some(0) {
        return None;
    }
    Some(result.unwrap_or_else(|bug| resume_unwind(bug)))
}

/// Takes `units` of what's left. When there's none it unwinds, as a panic does
/// but without its message, up to where a page's bugs are caught, or to
/// [`within`].
#[inline]
pub(crate) fn spend(units: usize) {
    if let Some(left) = LEFT.get() {
        let left = left.saturating_sub(units as u64);
        LEFT.set(Some(left));
        if left == 0 {
            resume_unwind(Box::new(Spent));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_takes_too_much_is_stopped() {
        assert_eq!(within(10, || spend(9)), Some(()));
        assert_eq!(within(10, || spend(10)), None);
        // Whoever catches it can go on, but not for long
        let goes_on = || (0..3).filter(|_| std::panic::catch_unwind(|| spend(9)).is_ok());
        assert_eq!(within(28, || goes_on().count()), Some(3));
        assert_eq!(within(10, || goes_on().count()), None);
        spend(usize::MAX);
    }

    /// Damage that goes deep is read once, not once for each of its levels.
    #[test]
    fn damaged_dictionaries_take_what_their_length_does() {
        for level in ["<</K[<<]>>/K ", "<</A", "<</K[", "[<<", "<</K(\\)<<"] {
            let content = format!("/P {}<</K ) ", level.repeat(20_000));
            let read = || crate::content::parser::parse_content_stream(content.as_bytes()).is_ok();
            let units = 100 * content.len() as u64;
            assert_eq!(within(units, read), Some(true), "{level}");
        }
    }
}
