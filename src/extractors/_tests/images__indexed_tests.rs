use super::*;

#[test]
fn cmyk_pixel_uses_process_inks_not_additive() {
    // DeviceCMYK images convert via the process-ink corners (matching the
    // text/vector paths), NOT the naive additive `1 - min(1, C+K)`. 100% K is
    // the K ink #231F20 (not #000000); process cyan is #00ADEF (not #00FFFF).
    assert_eq!(cmyk_pixel_to_rgb(0, 0, 0, 255), [0x23, 0x1F, 0x20]);
    assert_eq!(cmyk_pixel_to_rgb(255, 0, 0, 0), [0x00, 0xAD, 0xEF]);
    // No ink at all is the paper.
    assert_eq!(cmyk_pixel_to_rgb(0, 0, 0, 0), [255, 255, 255]);
}

// ---- DoS / hardening guards for an earlier report ----

// ---- an earlier report: bpc validation per ISO 32000-2 §8.9.5.1 ----

// Lab→XYZ→sRGB conversion tests
