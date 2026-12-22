use super::*;

fn build_pdf(bodies: &[String]) -> Vec<u8> {
    let mut buf: Vec<u8> = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in bodies.iter().enumerate() {
        offsets.push(buf.len());
        buf.extend_from_slice(format!("{} 0 obj\n{}\nendobj\n", i + 1, body).as_bytes());
    }
    let xref = buf.len();
    buf.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", bodies.len() + 1).as_bytes(),
    );
    for off in &offsets {
        buf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    buf.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            bodies.len() + 1
        )
        .as_bytes(),
    );
    buf
}

fn stream(content: &str) -> String {
    format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len())
}

/// A document of `pages` pages, each with a running head, a numbered foot
/// and a few lines of body text, one font for all of them.
fn book(pages: usize) -> Vec<u8> {
    let font_obj = 3 + 2 * pages;
    let kids: String = (0..pages).map(|i| format!("{} 0 R ", 3 + 2 * i)).collect();
    let mut bodies = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        format!("<< /Type /Pages /Kids [{kids}] /Count {pages} >>"),
    ];
    for i in 0..pages {
        bodies.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents {} 0 R \
                 /Resources << /Font << /F1 {font_obj} 0 R >> >> >>",
            4 + 2 * i
        ));
        let content = format!(
            "BT /F1 9 Tf 72 760 Td (A Running Head Of The Volume) Tj ET \
                 BT /F1 11 Tf 14 TL 72 700 Td (Body line one of page {n} reads on) Tj \
                 (and the second line of the page continues it) ' \
                 (while a third line closes the paragraph here.) ' ET \
                 BT /F1 9 Tf 300 40 Td ({n}) Tj ET",
            n = i + 1
        );
        bodies.push(stream(&content));
    }
    bodies.push(
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
            .to_string(),
    );
    build_pdf(&bodies)
}

/// Read document-wide, the default, the hyphenated vocabulary asked for
/// page after page does not walk the page tree on each ask: the pass may
/// always run, so there is no page count to check.
#[test]
fn test_the_vocabulary_asked_for_each_page_reads_no_page_count_document_wide() {
    let doc = PdfDocument::from_bytes(book(8)).expect("parse");
    doc.hyphenated_vocabulary(Some(0));
    let before = PAGE_COUNT_READS.with(|n| n.get());
    for page in 0..8 {
        for _ in 0..50 {
            doc.hyphenated_vocabulary(Some(page));
        }
    }
    let reads = PAGE_COUNT_READS.with(|n| n.get()) - before;
    assert_eq!(reads, 0, "the page count was read {reads} times");
}

#[test]
fn test_a_content_stream_larger_than_the_document_budget_is_decoded_once() {
    let mut content = String::from("BT /F1 12 Tf 20 100 Td (Text) Tj ET\n");
    let filler = "% a comment line that pads the stream past the cache budget\n";
    while content.len() <= DOCUMENT_CACHE_MAX_BYTES {
        content.push_str(filler);
    }
    let pdf = build_pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 200] /Contents 4 0 R \
             /Resources << /Font << /F1 5 0 R >> >> >>"
            .to_string(),
        stream(&content),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
    ]);
    let doc = PdfDocument::from_bytes(pdf).expect("parse");
    let first = doc.cached_page_content(0).expect("content");
    let second = doc.cached_page_content(0).expect("content");
    assert!(std::sync::Arc::ptr_eq(&first, &second), "the page's stream was decoded again");
}
