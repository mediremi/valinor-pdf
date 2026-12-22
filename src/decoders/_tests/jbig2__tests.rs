use super::*;

#[test]
fn test_jbig2_decode_passthrough() {
    let decoder = Jbig2Decoder;
    let jbig2_data = b"\x97\x4A\x42\x32\x0D\x0A\x1A\x0A"; // JBIG2 magic header
    let output = decoder.decode(jbig2_data).unwrap();
    assert_eq!(output, jbig2_data);
}

#[test]
fn test_jbig2_decode_empty() {
    let decoder = Jbig2Decoder;
    let input = b"";
    let output = decoder.decode(input).unwrap();
    assert_eq!(output, b"");
}
