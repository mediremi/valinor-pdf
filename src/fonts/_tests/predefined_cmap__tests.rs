use super::*;

fn cid(name: &str, code: u32) -> Option<u16> {
    predefined_cmap(name).unwrap().cid(code)
}

/// Every name of Table 118 but Identity-H and Identity-V is present,
/// with the collection its file declares.
#[test]
fn test_table_118_is_complete() {
    assert_eq!(directory().len(), 59);
    for (name, ordering) in [
        ("GBK2K-V", "GB1"),
        ("UniCNS-UTF16-H", "CNS1"),
        ("83pv-RKSJ-H", "Japan1"),
        ("H", "Japan1"),
        ("KSCpc-EUC-H", "Korea1"),
    ] {
        assert_eq!(collection_of(name).map(|c| c.0), Some(ordering), "{name}");
    }
    assert!(predefined_cmap("Identity-H").is_none());
    assert!(predefined_cmap("UniJIS-UTF32-H").is_none());
    assert_eq!(wmode_of("90ms-RKSJ-V"), Some(1));
    assert_eq!(wmode_of("90ms-RKSJ-H"), Some(0));
}

/// Values read from Adobe's files: GBK-EUC-H `<20>` is CID 7716 and
/// `<21>`–`<7E>` start at 814, so `1` (`<31>`) is 830.
#[test]
fn test_single_byte_codes_of_gbk_euc() {
    assert_eq!(cid("GBK-EUC-H", 0x20), Some(7716));
    assert_eq!(cid("GBK-EUC-H", 0x21), Some(814));
    assert_eq!(cid("GBK-EUC-H", 0x31), Some(830));
    assert_eq!(cid("GBK-EUC-H", 0xB0A1), Some(940));
}

/// Two-byte codes in each family, and the four-byte codes of GBK2K
/// (GB 18030) and CNS-EUC (EUC-TW planes 1–3).
#[test]
fn test_multi_byte_codes() {
    assert_eq!(cid("90ms-RKSJ-H", 0x8140), Some(633)); // ideographic space
    assert_eq!(cid("90ms-RKSJ-H", 0x889F), Some(1125)); // 亜
    assert_eq!(cid("ETen-B5-H", 0xA440), Some(595)); // 一
    assert_eq!(cid("KSCms-UHC-H", 0xB0A1), Some(1086)); // 가
    assert_eq!(cid("CNS-EUC-H", 0xC4A1), Some(595)); // 一, plane 1 in two bytes
    assert_eq!(cid("CNS-EUC-H", 0x8EA1C4A1), Some(595)); // the same, in four
    assert_eq!(cid("GBK2K-H", 0x81308436), Some(22354));
    assert_eq!(cid("GBK2K-H", 0x81308130), None);
}

/// A vertical CMap maps only the codes it changes and reads the rest
/// through the horizontal CMap it uses; it shares that CMap's codespace.
#[test]
fn test_vertical_cmap_over_its_horizontal_base() {
    let v = predefined_cmap("90ms-RKSJ-V").unwrap();
    let h = predefined_cmap("90ms-RKSJ-H").unwrap();
    assert_eq!(h.cid(0x8141), Some(634)); // 、
    assert_eq!(v.cid(0x8141), Some(7887)); // its vertical form
    assert_eq!(v.cid(0x889F), h.cid(0x889F));
    assert_eq!(v.codespaces, h.codespaces);
    assert!(v.has_mixed_codespaces());
}
