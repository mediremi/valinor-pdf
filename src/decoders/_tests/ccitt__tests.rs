use super::*;

#[test]
fn test_ccitt_decode_passthrough() {
    let decoder = CcittFaxDecoder;
    let ccitt_data = b"\x00\x01\x02\x03";
    assert_eq!(decoder.decode(ccitt_data).unwrap(), ccitt_data);
}

// -- Group 3 (T.4) --------------------------------------------------------
