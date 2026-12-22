use super::*;

/// A one-page document whose object stream 7 holds object 10, an array of
/// `count` nulls, and object 11, a short string.
fn document(count: usize) -> Vec<u8> {
    let mut pdf = b"%PDF-1.7\n".to_vec();
    let mut offsets = std::collections::BTreeMap::new();
    let mut put = |pdf: &mut Vec<u8>, id: u32, body: &[u8]| {
        offsets.insert(id, pdf.len());
        pdf.extend_from_slice(format!("{id} 0 obj\n").as_bytes());
        pdf.extend_from_slice(body);
        pdf.extend_from_slice(b"\nendobj\n");
    };
    put(&mut pdf, 1, b"<< /Type /Catalog /Pages 2 0 R >>");
    put(&mut pdf, 2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>");
    put(&mut pdf, 3, b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] >>");
    let array = format!("[{}]", "null ".repeat(count));
    let header = format!("10 0 11 {} ", array.len());
    let body = [header.as_bytes(), array.as_bytes(), b"(small)"].concat();
    put(
        &mut pdf,
        7,
        &[
            format!(
                "<< /Type /ObjStm /N 2 /First {} /Length {} >>\nstream\n",
                header.len(),
                body.len()
            )
            .into_bytes(),
            body,
            b"\nendstream".to_vec(),
        ]
        .concat(),
    );
    let xref_offset = pdf.len();
    let mut rows = Vec::new();
    for id in 0..=12u32 {
        let (t, f2, f3): (u8, u64, u16) = match id {
            10 => (2, 7, 0),
            11 => (2, 7, 1),
            12 => (1, xref_offset as u64, 0),
            _ => match offsets.get(&id) {
                Some(&off) => (1, off as u64, 0),
                None => (0, 0, if id == 0 { 65535 } else { 0 }),
            },
        };
        rows.push(t);
        rows.extend_from_slice(&f2.to_be_bytes());
        rows.extend_from_slice(&f3.to_be_bytes());
    }
    pdf.extend_from_slice(
        format!(
            "12 0 obj\n<< /Type /XRef /Size 13 /W [1 8 2] /Root 1 0 R /Length {} >>\nstream\n",
            rows.len()
        )
        .as_bytes(),
    );
    pdf.extend_from_slice(&rows);
    pdf.extend_from_slice(
        format!("\nendstream\nendobj\nstartxref\n{xref_offset}\n%%EOF\n").as_bytes(),
    );
    pdf
}

/// Loading a short object from a large object stream does not parse the
/// stream's other objects; each still loads as the whole stream gives it.
#[test]
fn test_one_object_of_a_large_object_stream_is_read_alone() {
    let doc = PdfDocument::from_bytes(document(300_000)).unwrap();
    let small = doc.load_object(ObjectRef::new(11, 0)).unwrap();
    assert_eq!(small.as_string().map(|s| s.to_vec()), Some(b"small".to_vec()));
    assert!(
        doc.object_cache
            .lock_or_recover()
            .get(&ObjectRef::new(10, 0))
            .is_none(),
        "the large array was parsed to read the short string"
    );
    let array = doc.load_object(ObjectRef::new(10, 0)).unwrap();
    assert_eq!(array.as_array().map(|a| a.len()), Some(300_000));
}

/// A small object stream is still parsed whole and its objects cached.
#[test]
fn test_a_small_object_stream_is_parsed_whole() {
    let doc = PdfDocument::from_bytes(document(10)).unwrap();
    doc.load_object(ObjectRef::new(11, 0)).unwrap();
    assert!(doc
        .object_cache
        .lock_or_recover()
        .get(&ObjectRef::new(10, 0))
        .is_some());
}
