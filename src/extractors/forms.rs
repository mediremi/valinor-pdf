//! AcroForm field extraction.
//!
//! Extracts form fields from PDF documents that use AcroForms (Interactive Forms).
//! See ISO 32000-1:2008, Section 12.7 - Interactive Forms.

/// The cells of a text field with flags `flags` and `/MaxLen` `max_len`
/// (Table 228), see [`FormField::comb_cells`].
pub(crate) fn comb_cells(flags: u32, max_len: Option<u32>) -> Option<u32> {
    use field_flags::{COMB, MULTILINE, PASSWORD};
    const FILE_SELECT: u32 = 1 << 20;
    if flags & COMB == 0 || flags & (MULTILINE | PASSWORD | FILE_SELECT) != 0 {
        return None;
    }
    max_len.filter(|&n| n > 0)
}

/// Field flag constants from PDF Table 221.
pub mod field_flags {

    // Text field flags (PDF Table 228)
    /// Text field allows multiple lines (bit 13)
    pub const MULTILINE: u32 = 1 << 12;
    /// Text field is a password field (bit 14)
    pub const PASSWORD: u32 = 1 << 13;
    /// Text field allows comb formatting (bit 25)
    pub const COMB: u32 = 1 << 24;

    // Button field flags (PDF Table 226)
    /// Button is a push button (bit 17)
    pub const PUSH_BUTTON: u32 = 1 << 16;

    // Choice field flags (PDF Table 230)
    /// Choice is a combo box (bit 18)
    pub const COMBO: u32 = 1 << 17;
}

#[cfg(test)]
#[path = "_tests/forms__tests.rs"]
mod tests;
