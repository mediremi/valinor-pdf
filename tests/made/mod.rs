//! PDFs made for the tests, so that what's in them can be read here.
#![allow(dead_code)] // Each file of tests uses some of it

/// A PDF of `objects`, the first of which is its catalog.
pub fn pdf(objects: &[Vec<u8>]) -> Vec<u8> {
    let mut pdf = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, object) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend(format!("{} 0 obj\n", i + 1).bytes());
        pdf.extend(object);
        pdf.extend(b"\nendobj\n");
    }
    let start = pdf.len();
    pdf.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).bytes());
    for offset in offsets {
        pdf.extend(format!("{offset:010} 00000 n \n").bytes());
    }
    let size = objects.len() + 1;
    pdf.extend(format!("trailer\n<< /Root 1 0 R /Size {size} >>\n").bytes());
    pdf.extend(format!("startxref\n{start}\n%%EOF\n").bytes());
    pdf
}

pub fn stream(entries: &str, data: &[u8]) -> Vec<u8> {
    let mut stream = format!("<< {entries} /Length {} >>\nstream\n", data.len()).into_bytes();
    stream.extend(data);
    stream.extend(b"\nendstream");
    stream
}

/// The objects of a PDF with a page for each of `contents`. Object 3 is the
/// font `/F1`, and a page's content is the object after it.
pub fn objects(contents: &[&str]) -> Vec<Vec<u8>> {
    let kids: String = (0..contents.len())
        .map(|i| format!("{} 0 R ", 4 + 2 * i))
        .collect();
    let mut objects = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        format!(
            "<< /Type /Pages /Kids [{kids}] /Count {} /MediaBox [0 0 612 792] \
             /Resources << /Font << /F1 3 0 R >> >> >>",
            contents.len()
        )
        .into_bytes(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
            .to_vec(),
    ];
    for (i, content) in contents.iter().enumerate() {
        let page = format!("<< /Type /Page /Parent 2 0 R /Contents {} 0 R >>", 5 + 2 * i);
        objects.push(page.into_bytes());
        objects.push(stream("", content.as_bytes()));
    }
    objects
}

/// A page's content that writes `text`, which is escaped as PDF does.
pub fn text(text: &str) -> String {
    format!("BT /F1 12 Tf 72 700 Td ({text}) Tj ET")
}

pub fn with_texts(texts: &[&str]) -> Vec<u8> {
    let contents: Vec<String> = texts.iter().map(|t| text(t)).collect();
    pdf(&objects(&contents.iter().map(String::as_str).collect::<Vec<_>>()))
}

/// `pdf` with every `from` as `to`.
pub fn replaced(pdf: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
    let mut replaced = Vec::new();
    let mut rest = pdf;
    while let Some(at) = rest.windows(from.len()).position(|window| window == from) {
        replaced.extend(&rest[..at]);
        replaced.extend(to);
        rest = &rest[at + from.len()..];
    }
    assert!(rest.len() < pdf.len(), "there's nothing to replace");
    replaced.extend(rest);
    replaced
}

/// Whether a PDF has `needle`, in a string that's written in hexadecimal too.
pub fn has(pdf: &[u8], needle: &str) -> bool {
    let plain = needle.as_bytes();
    let hexadecimal: String = plain.iter().map(|byte| format!("{byte:02X}")).collect();
    [plain, hexadecimal.as_bytes()]
        .iter()
        .any(|needle| pdf.windows(needle.len()).any(|window| window == *needle))
}
