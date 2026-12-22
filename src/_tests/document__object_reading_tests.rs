use super::*;

/// An offset that lands on a byte no token begins with, inside an
/// object's body a few bytes past its header, is recovered by the header
/// nearby, the one the body belongs to, not another definition of the
/// same number elsewhere in the file.
#[test]
fn test_an_unreadable_offset_is_recovered_by_the_header_just_before_it() {
    let mut pdf = b"%PDF-1.4\n".to_vec();
    let catalog = pdf.len();
    pdf.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");
    let pages = pdf.len();
    pdf.extend_from_slice(b"2 0 obj\n<< /Type /Pages /Kids [] /Count 0 >>\nendobj\n");
    pdf.extend_from_slice(b"4 0 obj\n(elsewhere)\nendobj\n");
    let near = pdf.len();
    pdf.extend_from_slice(b"4 0 obj\n(near)\nendobj\n");
    // The closing parenthesis of `(near)`: no token begins there.
    let listed = near + b"4 0 obj\n(near".len();
    let xref = pdf.len();
    pdf.extend_from_slice(
        format!(
            "xref\n0 5\n0000000000 65535 f \n{catalog:010} 00000 n \n{pages:010} 00000 n \n\
                 0000000000 65535 f \n{listed:010} 00000 n \n\
                 trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n"
        )
        .as_bytes(),
    );
    let doc = PdfDocument::from_bytes(pdf).unwrap();
    let four = doc.load_object(ObjectRef::new(4, 0)).unwrap();
    assert_eq!(four, Object::String(b"near".to_vec()));
}

/// A reader that counts the bytes read through it.
struct Counting<R> {
    inner: R,
    read: usize,
}

impl<R: Read> Read for Counting<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.read += n;
        Ok(n)
    }
}

/// The trailer after a cross-reference table is read by reading as far
/// as it, not to the end of the file: a linearized file's first table
/// is at its start (Annex F).
#[test]
fn test_the_trailer_is_read_without_reading_the_rest_of_the_file() {
    let mut data = b"xref\n0 1\n0000000000 65535 f \ntrailer\n<< /Size 1 /Root 1 0 R >>\n\
                         startxref\n0\n%%EOF\n"
        .to_vec();
    data.resize(16 << 20, b' ');
    let mut reader = Counting {
        inner: std::io::Cursor::new(&data),
        read: 0,
    };
    let trailer = parse_trailer(&mut reader).unwrap();
    assert!(trailer.as_dict().unwrap().contains_key("Root"));
    assert!(reader.read < 1 << 20, "read {} bytes", reader.read);
    // A trailer past the first read, after a long table, is still found.
    let mut long = b"xref\n0 1\n".to_vec();
    long.resize(300_000, b'\n');
    long.extend_from_slice(b"trailer\n<< /Size 1 /Root 1 0 R /Info 2 0 R >>\nstartxref\n0\n");
    let trailer = parse_trailer(&mut std::io::Cursor::new(&long)).unwrap();
    assert!(trailer.as_dict().unwrap().contains_key("Info"));
    // And a dictionary cut by the end of the file is still an error.
    let cut = b"xref\n0 1\ntrailer\n<< /Size 1 /Root 1 0".to_vec();
    assert!(parse_trailer(&mut std::io::Cursor::new(&cut)).is_err());
}

/// A catalog, an empty page tree, a stream (object 3), and objects 4
/// and 5, two strings. `listed` gives the offset the cross-reference
/// table records for object 4 from its real header offset and object
/// 5's.
fn with_object_4_listed_at(listed: impl Fn(usize, usize) -> usize) -> Vec<u8> {
    let mut pdf = b"%PDF-1.4\n".to_vec();
    let mut off = Vec::new();
    off.push(pdf.len());
    pdf.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");
    off.push(pdf.len());
    pdf.extend_from_slice(b"2 0 obj\n<< /Type /Pages /Kids [] /Count 0 >>\nendobj\n");
    off.push(pdf.len());
    let data = b"line one of the stream\nline two\nline three\nline four\n";
    let head = format!("3 0 obj\n<< /Length {} >>\nstream\n", data.len());
    pdf.extend_from_slice(head.as_bytes());
    pdf.extend_from_slice(data);
    pdf.extend_from_slice(b"\nendstream\nendobj\n");
    off.push(pdf.len());
    pdf.extend_from_slice(b"4 0 obj\n(four)\nendobj\n");
    off.push(pdf.len());
    pdf.extend_from_slice(b"5 0 obj\n(five)\nendobj\n");
    off[3] = listed(off[3], off[4]);
    let xref = pdf.len();
    pdf.extend_from_slice(b"xref\n0 6\n0000000000 65535 f \n");
    for o in &off {
        pdf.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!("trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
    );
    pdf
}

/// An offset that lands in the tail of the object before, further from
/// the header than a nearby search reaches, is recovered by the header
/// the object carries.
#[test]
fn test_an_offset_inside_the_previous_object_reads_the_object_from_its_header() {
    let doc = PdfDocument::from_bytes(with_object_4_listed_at(|own, _| own - 40)).unwrap();
    let four = doc.load_object(ObjectRef::new(4, 0)).unwrap();
    assert_eq!(four, Object::String(b"four".to_vec()));
}

/// An offset that holds another object's header reads the object
/// listed, from its own header, not the other object.
#[test]
fn test_an_offset_holding_another_object_reads_the_listed_object() {
    let doc = PdfDocument::from_bytes(with_object_4_listed_at(|_, next| next)).unwrap();
    let four = doc.load_object(ObjectRef::new(4, 0)).unwrap();
    assert_eq!(four, Object::String(b"four".to_vec()));
    let five = doc.load_object(ObjectRef::new(5, 0)).unwrap();
    assert_eq!(five, Object::String(b"five".to_vec()));
}

/// A catalog, an empty page tree, and object 4 written `bodies.len()`
/// times as `(body)` under the header `4 {gen} obj`, one after another as
/// incremental updates append them; the table lists object 4 (generation
/// 0) inside the catalog, where no header stands.
fn with_object_4_written(bodies: &[(&str, u16)]) -> Vec<u8> {
    let mut pdf = b"%PDF-1.4\n".to_vec();
    let catalog = pdf.len();
    pdf.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");
    let pages = pdf.len();
    pdf.extend_from_slice(b"2 0 obj\n<< /Type /Pages /Kids [] /Count 0 >>\nendobj\n");
    for (body, gen) in bodies {
        pdf.extend_from_slice(format!("4 {gen} obj\n({body})\nendobj\n").as_bytes());
    }
    let stale = catalog + 12;
    let xref = pdf.len();
    pdf.extend_from_slice(
        format!(
            "xref\n0 5\n0000000000 65535 f \n{catalog:010} 00000 n \n{pages:010} 00000 n \n\
                 0000000000 65535 f \n{stale:010} 00000 n \n\
                 trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n"
        )
        .as_bytes(),
    );
    pdf
}

/// An object written twice, the second time by an incremental update, is
/// recovered from a stale offset as its second body: the last definition
/// is the one in force.
#[test]
fn test_a_stale_offset_recovers_the_last_definition_of_an_object() {
    let pdf = with_object_4_written(&[("superseded", 0), ("current", 0)]);
    let doc = PdfDocument::from_bytes(pdf).unwrap();
    let four = doc.load_object(ObjectRef::new(4, 0)).unwrap();
    assert_eq!(four, Object::String(b"current".to_vec()));
}

/// A stale offset whose object the file holds only under another
/// generation finds no object: that header is another object's.
#[test]
fn test_a_stale_offset_does_not_recover_an_object_of_another_generation() {
    let pdf = with_object_4_written(&[("other generation", 1)]);
    let doc = PdfDocument::from_bytes(pdf).unwrap();
    let four = doc.load_object(ObjectRef::new(4, 0));
    assert_ne!(four.ok(), Some(Object::String(b"other generation".to_vec())));
}
