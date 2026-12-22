//! The crate's lowest layer: helpers every other layer may use, which use
//! none of them.

pub(crate) mod helpers;
#[macro_use]
mod logging;
pub(crate) mod ocr_unavailable;
