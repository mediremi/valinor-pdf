use super::*;

/// A damaged file with two definitions of object 1: an unreadable one first
/// (its dictionary swallows the text of an object stream) and the catalog
/// the table keeps after it. No cross-reference table, so the file is read by
/// reconstruction, and the catalog's `/Fields` names an object that is not in
/// the file, which sends the load of that object to the object-stream sweep.
fn two_definitions_of_the_catalog() -> Vec<u8> {
    let mut pdf = Vec::new();
    pdf.extend_from_slice(b"%PDF-1.5\n");
    pdf.extend_from_slice(
        b"1 0 obj\n<< /Type /Catalog << /Type /ObjStm /N 1 /First 4 >>\nstream\nabcd\nendstream\nendobj\n",
    );
    pdf.extend_from_slice(
        b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R] >> >>\nendobj\n",
    );
    pdf.extend_from_slice(b"2 0 obj\n<< /Type /Pages /Kids [] /Count 0 >>\nendobj\n");
    pdf
}

#[test]
fn test_an_unreadable_second_definition_does_not_null_the_object_the_table_gave() {
    let doc = PdfDocument::from_bytes(two_definitions_of_the_catalog()).unwrap();
    let before = doc.catalog().unwrap();
    assert!(before.as_dict().is_some(), "the catalog is read as a dictionary: {before:?}");

    // An object the file does not hold: its load runs the object-stream
    // sweep, which reads the unreadable definition of object 1 as a candidate.
    let missing = doc.load_object(ObjectRef::new(4, 0)).unwrap();
    assert!(matches!(missing, Object::Null), "a missing object reads as null: {missing:?}");

    let after = doc.catalog().unwrap();
    assert_eq!(
        format!("{before:?}"),
        format!("{after:?}"),
        "the catalog read before and after the sweep is the same object"
    );
}

/// A file whose cross-reference entry for the page tree points past the end
/// of the file (a table written for a longer file), the objects themselves
/// intact.
fn page_tree_offset_past_the_end() -> Vec<u8> {
    let mut pdf = Vec::new();
    pdf.extend_from_slice(b"%PDF-1.4\n");
    let o1 = pdf.len();
    pdf.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");
    pdf.extend_from_slice(b"2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n");
    let o3 = pdf.len();
    pdf.extend_from_slice(
        b"3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] >>\nendobj\n",
    );
    let xref = pdf.len();
    pdf.extend_from_slice(b"xref\n0 4\n0000000000 65535 f \n");
    pdf.extend_from_slice(format!("{o1:010} 00000 n \n").as_bytes());
    pdf.extend_from_slice(b"0000099999 00000 n \n");
    pdf.extend_from_slice(format!("{o3:010} 00000 n \n").as_bytes());
    pdf.extend_from_slice(
        format!("trailer\n<< /Size 4 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
    );
    pdf
}

#[test]
fn test_an_offset_past_the_end_of_the_file_reads_the_object_from_its_own_header() {
    let doc = PdfDocument::from_bytes(page_tree_offset_past_the_end()).unwrap();
    assert_eq!(doc.page_count().unwrap(), 1, "the page tree is found by its own header");
}

/// An empty page tree (`/Kids []`) next to a page object nothing references,
/// as a file is left by taking its only page out of the tree.
fn empty_page_tree_with_an_orphan_page() -> Vec<u8> {
    let mut pdf = Vec::new();
    pdf.extend_from_slice(b"%PDF-1.4\n");
    pdf.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");
    pdf.extend_from_slice(b"2 0 obj\n<< /Type /Pages /Kids [] /Count 0 >>\nendobj\n");
    pdf.extend_from_slice(
        b"3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] >>\nendobj\n",
    );
    pdf.extend_from_slice(b"trailer\n<< /Size 4 /Root 1 0 R >>\n%%EOF\n");
    pdf
}

#[test]
fn test_a_page_taken_out_of_the_tree_does_not_come_back_as_a_page() {
    let doc = PdfDocument::from_bytes(empty_page_tree_with_an_orphan_page()).unwrap();
    assert_eq!(doc.page_count().unwrap(), 0, "the tree holds no pages");
}

#[test]
fn test_a_named_object_number_is_found_across_a_chunk_edge() {
    let mut data = vec![b' '; (1 << 20) - 6];
    data.extend_from_slice(b"/K 1234 56 R /L 7 0 R (8388608 0 R 4294967295 0 R) >>");
    let mut cursor = std::io::Cursor::new(data);
    let named = crate::xref_reconstruction::referenced_object_numbers_above(&mut cursor, 7);
    assert_eq!(named.into_iter().collect::<Vec<_>>(), [1234]);
}

#[test]
fn test_a_body_tried_during_recovery_does_not_replace_the_answer_already_given() {
    // Three bodies of object 1: an array the object-stream sweep looks at, the
    // catalog, and the one in force, which cannot be read. No table, so the
    // last is the object's; the catalog is what stands in for it.
    let mut pdf = Vec::new();
    pdf.extend_from_slice(b"%PDF-1.5\n");
    pdf.extend_from_slice(b"1 0 obj\n[ /Type /ObjStm ]\nendobj\n");
    pdf.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");
    pdf.extend_from_slice(b"2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n");
    pdf.extend_from_slice(
        b"3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] >>\nendobj\n",
    );
    pdf.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Ann n\nendobj\n");
    pdf.extend_from_slice(b"trailer\n<< /Root 1 0 R >>\n%%EOF\n");

    // Whatever is read first, the catalog is the catalog.
    for missing_first in [false, true] {
        let doc = PdfDocument::from_bytes(pdf.clone()).unwrap();
        if missing_first {
            // An object the file lacks: looking for it runs the sweep.
            doc.load_object(ObjectRef::new(9, 0)).unwrap();
        }
        for read in 0..3 {
            let catalog = doc.catalog().unwrap();
            assert!(
                catalog.as_dict().is_some_and(|c| c.contains_key("Pages")),
                "read {read} (missing object first: {missing_first}): {catalog:?}"
            );
        }
        assert_eq!(doc.page_count().unwrap(), 1);
    }
}
