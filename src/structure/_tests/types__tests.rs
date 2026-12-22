/// A marked document's tree is reliable under `/Suspects true`, which
/// doubts the page content order, not the tree; an unmarked one's is not.
#[test]
fn test_suspects_do_not_make_the_tree_unreliable() {
    let marked = MarkInfo {
        marked: true,
        suspects: true,
    };
    assert!(marked.is_structure_reliable());
    assert!(!MarkInfo::default().is_structure_reliable());
}

use super::*;

#[test]
fn test_object_reference_mcid_is_in_the_upper_half_and_keyed_by_object() {
    let a = object_reference_mcid(ObjectRef { id: 12, gen: 0 });
    let b = object_reference_mcid(ObjectRef { id: 13, gen: 0 });
    assert!(a >= 0x8000_0000 && b >= 0x8000_0000);
    assert_ne!(a, b);
    assert_eq!(a, object_reference_mcid(ObjectRef { id: 12, gen: 3 }));
}

#[test]
fn test_struct_object_kind_knows_annotations() {
    assert!(StructObjectKind::Widget.is_annotation());
    assert!(StructObjectKind::Link.is_annotation());
    assert!(!StructObjectKind::ImageXObject.is_annotation());
}

#[test]
fn test_struct_type_parsing() {
    assert_eq!(StructType::from_str("P"), StructType::P);
    assert_eq!(StructType::from_str("H1"), StructType::H1);
    assert_eq!(StructType::from_str("Document"), StructType::Document);

    // Custom types
    match StructType::from_str("CustomType") {
        StructType::Custom(s) => assert_eq!(s, "CustomType"),
        _ => panic!("Expected Custom type"),
    }
}

#[test]
fn test_the_further_standard_types_are_known() {
    // Table 334, Table 338 and ISO 32000-2: these were read as Custom, so
    // a block quotation, caption or index entry was not a block.
    for (name, block) in [
        ("BlockQuote", true),
        ("Caption", true),
        ("TOC", true),
        ("TOCI", true),
        ("Index", true),
        ("Aside", true),
        ("Title", true),
        ("FENote", true),
        ("DocumentFragment", true),
        ("NonStruct", false),
        ("Private", false),
        ("Ruby", false),
        ("RB", false),
        ("RT", false),
        ("RP", false),
        ("Warichu", false),
        ("WT", false),
        ("WP", false),
        ("Sub", false),
        ("Em", false),
        ("Strong", false),
    ] {
        let t = StructType::from_str(name);
        assert!(!matches!(t, StructType::Custom(_)), "{name} is standard");
        assert_eq!(t.is_block(), block, "{name}");
    }
}

#[test]
fn test_is_block() {
    assert!(StructType::P.is_block());
    assert!(StructType::H1.is_block());
    assert!(StructType::Document.is_block());
    assert!(!StructType::Span.is_block());
    assert!(!StructType::Link.is_block());
}
