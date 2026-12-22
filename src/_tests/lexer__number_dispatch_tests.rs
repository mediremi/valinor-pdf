use super::*;

/// Debug text tells `-0.0` from `0.0` and shows the exact remainder.
fn same<T: std::fmt::Debug>(a: &T, b: &T, input: &[u8]) {
    assert_eq!(format!("{a:?}"), format!("{b:?}"), "{:?}", String::from_utf8_lossy(input));
}

fn corpus() -> Vec<Vec<u8>> {
    let mut out: Vec<Vec<u8>> = Vec::new();
    let alphabet: &[u8] = b"0159+-. e/R(<>[%\n\x00\xe9";
    for &a in alphabet {
        out.push(vec![a]);
        for &b in alphabet {
            out.push(vec![a, b]);
            for &c in alphabet {
                out.push(vec![a, b, c]);
            }
        }
    }
    let long_nines = "9".repeat(400);
    for s in [
        "",
        ".",
        "-",
        "+",
        "-.",
        "+.",
        "--1",
        "-+1",
        "1.2.3",
        "1e5",
        "1E-5",
        "inf",
        "NaN",
        "-0",
        "-0.0",
        "-.0",
        "0.",
        "00.00",
        "007",
        "1x",
        "12 34",
        "5.R",
        "3 0 R",
        ".5.5",
        "0.1",
        "0.1000000000000000055511151231257827",
        "123456789012345",
        "1234567890123456",
        "123456789012345.5",
        "12345678901234.56",
        "0.000000000000001",
        "0.0000000000000001",
        "123456789012345678901234567890",
        "-123456789012345678901234567890",
        "9223372036854775807",
        "9223372036854775808",
        "-9223372036854775808",
        "-9223372036854775809",
        "99999999999999999999.5",
        "340282350000000000000000000000000000000.0",
        "1.5 2.5",
        "-3.25]",
        "4.5/Name",
        "2.0(str)",
        "+7",
        "+7.25",
        "- 5",
    ] {
        out.push(s.as_bytes().to_vec());
    }
    out.push(format!("{long_nines}.0").into_bytes());
    out.push(format!("-{long_nines}.0").into_bytes());
    out.push(format!("0.{long_nines}").into_bytes());
    out.push(long_nines.clone().into_bytes());
    // Pseudo-random numbers of every shape, with trailing text.
    let mut r: u64 = 0x2545_F491_4F6C_DD1D;
    let mut next = move || {
        r ^= r << 13;
        r ^= r >> 7;
        r ^= r << 17;
        r
    };
    for _ in 0..20_000 {
        let v = next();
        let mut s = String::new();
        match v % 4 {
            0 => s.push('-'),
            1 => s.push('+'),
            _ => {},
        }
        let int_digits = (v >> 8) % 22;
        let frac_digits = (v >> 16) % 25;
        for _ in 0..int_digits {
            s.push(char::from(b'0' + u8::try_from(next() % 10).unwrap()));
        }
        if (v >> 24) % 5 != 0 {
            s.push('.');
            for _ in 0..frac_digits {
                s.push(char::from(b'0' + u8::try_from(next() % 10).unwrap()));
            }
        }
        match (v >> 32) % 6 {
            0 => s.push_str(" 7"),
            1 => s.push(']'),
            2 => s.push('x'),
            3 => s.push_str("e3"),
            _ => {},
        }
        out.push(s.into_bytes());
    }
    out
}

#[test]
fn test_number_reading_agrees_with_the_string_reader_on_every_shape() {
    for input in corpus() {
        same(&parse_number(&input), &reference::parse_number(&input), &input);
    }
}

#[test]
fn test_token_dispatch_agrees_with_trying_every_reader_in_turn() {
    for input in corpus() {
        same(&token(&input), &reference::token(&input), &input);
        same(&token_lenient(&input), &reference::token_lenient(&input), &input);
        let mut spaced = b"  % c\n\t".to_vec();
        spaced.extend_from_slice(&input);
        same(&token(&spaced), &reference::token(&spaced), &spaced);
        same(&token_lenient(&spaced), &reference::token_lenient(&spaced), &spaced);
    }
}
