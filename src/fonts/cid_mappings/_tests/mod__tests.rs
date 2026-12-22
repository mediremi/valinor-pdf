use super::*;

/// Sample values, as the Adobe CMaps give them.
#[test]
fn test_values_follow_the_adobe_cmaps() {
    use CharacterCollection::*;
    let one = |c, cid| lookup(c, cid);
    assert_eq!(one(AdobeJapan1, 93), Some(CidUnicode::One(0xA6))); // brokenbar
    assert_eq!(one(AdobeJapan1, 115), Some(CidUnicode::One(0x2020))); // dagger
    assert_eq!(one(AdobeJapan1, 231), Some(CidUnicode::One(0x2002)));
    assert_eq!(one(AdobeJapan1, 23059), Some(CidUnicode::One(0x32FF)));
    assert_eq!(one(AdobeGB1, 99), Some(CidUnicode::One(0xB7)));
    assert_eq!(one(AdobeGB1, 22048), Some(CidUnicode::One(0x20087)));
    assert_eq!(one(AdobeGB1, 30571), Some(CidUnicode::One(0x2CE93)));
    assert_eq!(one(AdobeCNS1, 548), Some(CidUnicode::One(0x590A)));
    assert_eq!(one(AdobeCNS1, 19178), Some(CidUnicode::One(0x9C47)));
    assert_eq!(one(AdobeKorea1, 176), Some(CidUnicode::One(0x226A)));
    assert_eq!(one(AdobeKorea1, 8637), Some(CidUnicode::One(0x2756)));
    assert_eq!(one(AdobeKR, 221), Some(CidUnicode::One(0xAC00)));
    assert_eq!(one(AdobeKR, 22896), Some(CidUnicode::One(0x30FC)));
}
