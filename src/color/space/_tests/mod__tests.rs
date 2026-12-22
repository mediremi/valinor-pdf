thread_local! {
    /// How many embedded profiles this thread has decoded and parsed.
    pub(super) static PROFILE_PARSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}
