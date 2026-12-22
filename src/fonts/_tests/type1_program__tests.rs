use super::*;

/// `/lenIV -1` stores charstrings without encryption; 4 is the default,
/// and a declared count is used as it stands.
#[test]
fn test_len_iv_minus_one_is_charstrings_in_the_clear() {
    assert_eq!(Type1Program::len_iv(b"/Private 8 dict /lenIV -1 def /Subrs 0 array"), None);
    assert_eq!(Type1Program::len_iv(b"/Private 8 dict /lenIV 0 def"), Some(0));
    assert_eq!(Type1Program::len_iv(b"/Private 8 dict /Subrs 0 array"), Some(4));
    assert_eq!(charstring(&[1, 2, 3], None), vec![1, 2, 3]);
}
