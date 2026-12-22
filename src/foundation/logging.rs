//! What upstream logs while it reads a page. These say what the page has in it,
//! so here they are nothing.

/// Nothing, in place of a message at the level DEBUG.
macro_rules! extract_log_debug {
    ($fmt:literal $(, $($arg:tt)*)?) => {};
    ($msg:expr) => {};
}

/// Nothing, in place of a message at the level TRACE.
macro_rules! extract_log_trace {
    ($fmt:literal $(, $($arg:tt)*)?) => {};
    ($msg:expr) => {};
}
