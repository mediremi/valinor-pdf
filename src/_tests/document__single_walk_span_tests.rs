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

const HELVETICA: &str = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica \
                             /Encoding /WinAnsiEncoding >>";

/// A document with a layer hidden by default (ISO 32000-1:2008 §8.11.4.3)
/// reads every page under that layer filter. A form drawn by three pages
/// at one place is replayed from the form-span cache as on a document
/// without layers (the cache keeps spans apart for each filter set), and
/// each page's spans are the spans a fresh document reads for it.
#[test]
fn test_a_form_is_replayed_on_the_pages_of_a_document_with_a_hidden_layer() {
    let page_content = "q 1 0 0 1 0 0 cm /Fm1 Do Q BT /F1 11 Tf 72 700 Td (Page line) Tj ET";
    let form = "BT /F2 10 Tf 72 500 Td (Form line) Tj (, drawn on every page) Tj ET";
    let page = "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 6 0 R \
             /Resources << /Font << /F1 7 0 R >> /XObject << /Fm1 8 0 R >> >> >>"
        .to_string();
    let pdf = build_pdf(&[
        "<< /Type /Catalog /Pages 2 0 R \
             /OCProperties << /OCGs [9 0 R] /D << /OFF [9 0 R] >> >> >>"
            .to_string(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R] /Count 3 >>".to_string(),
        page.clone(),
        page.clone(),
        page,
        stream(page_content),
        HELVETICA.to_string(),
        format!(
            "<< /Type /XObject /Subtype /Form /BBox [0 0 612 792] \
                 /Resources << /Font << /F2 7 0 R >> >> /Length {} >>\nstream\n{form}\nendstream",
            form.len()
        ),
        "<< /Type /OCG /Name (Hidden notes) >>".to_string(),
    ]);
    let of = |spans: &[crate::layout::TextSpan]| -> Vec<(String, [u32; 4])> {
        spans
            .iter()
            .map(|s| {
                let b = s.bbox;
                (s.text.clone(), [b.x, b.y, b.width, b.height].map(f32::to_bits))
            })
            .collect()
    };
    crate::extractors::text::form_replay_probe::take();
    let doc = PdfDocument::from_bytes(pdf.clone()).expect("parse");
    let mut read = Vec::new();
    for page in [0, 0, 1, 2] {
        read.push((
            page,
            of(&doc
                .extract_spans_raw_with_default_layers(page)
                .expect("spans")),
        ));
    }
    assert!(
        crate::extractors::text::form_replay_probe::take() >= 1,
        "the form is replayed under the document's layer filter"
    );
    for (page, spans) in read {
        let fresh = PdfDocument::from_bytes(pdf.clone()).expect("parse");
        let fresh = of(&fresh
            .extract_spans_raw_with_default_layers(page)
            .expect("spans"));
        assert_eq!(spans, fresh, "page {page}");
        assert!(spans.iter().any(|(t, _)| t.contains("Form line")), "page {page}: {spans:?}");
    }
}

/// A form's EMC closes no sequence that the page opened around it (§14.6.1), so
/// the form reads the same wherever it's drawn, and is replayed as it's read.
#[test]
fn test_a_form_with_an_emc_of_its_callers_is_replayed_as_it_is_read_under_a_layer_filter() {
    let page_content = "/P <</MCID 0>> BDC q /Fm1 Do Q BT /F1 11 Tf 72 700 Td (Page line) Tj ET";
    let form = "EMC BT /F2 10 Tf 72 500 Td (Form line) Tj ET";
    let page = "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 6 0 R \
             /Resources << /Font << /F1 7 0 R >> /XObject << /Fm1 8 0 R >> >> >>"
        .to_string();
    let pdf = build_pdf(&[
        "<< /Type /Catalog /Pages 2 0 R \
             /OCProperties << /OCGs [9 0 R] /D << /OFF [9 0 R] >> >> >>"
            .to_string(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R] /Count 3 >>".to_string(),
        page.clone(),
        page.clone(),
        page,
        stream(page_content),
        HELVETICA.to_string(),
        format!(
            "<< /Type /XObject /Subtype /Form /BBox [0 0 612 792] \
                 /Resources << /Font << /F2 7 0 R >> >> /Length {} >>\nstream\n{form}\nendstream",
            form.len()
        ),
        "<< /Type /OCG /Name (Hidden notes) >>".to_string(),
    ]);
    crate::extractors::text::form_replay_probe::take();
    let read = |doc: &PdfDocument, page| -> Vec<(String, Option<u32>)> {
        doc.extract_spans_raw_with_default_layers(page)
            .expect("spans")
            .iter()
            .map(|s| (s.text.clone(), s.mcid))
            .collect()
    };
    let doc = PdfDocument::from_bytes(pdf.clone()).expect("parse");
    let pages: Vec<_> = [0, 0, 1, 2].map(|page| (page, read(&doc, page))).to_vec();
    assert!(crate::extractors::text::form_replay_probe::take() > 0);
    for (page, spans) in pages {
        let fresh = PdfDocument::from_bytes(pdf.clone()).expect("parse");
        assert_eq!(spans, read(&fresh, page), "page {page}");
        assert!(spans.iter().any(|(text, _)| text.contains("Form line")), "page {page}");
    }
}

/// The pages of a document with a hidden layer, each drawing `contents`
/// (page `i` draws `contents[i]`) and a form `Fm1` of `form` with its own
/// font and the hidden layer as its property `/MC0`, `bbox` its box.
fn layered_form_pages(contents: &[&str], form: &str, bbox: &str) -> Vec<u8> {
    let n = contents.len();
    let mut bodies = vec![
        "<< /Type /Catalog /Pages 2 0 R \
             /OCProperties << /OCGs [5 0 R] /D << /OFF [5 0 R] >> >> >>"
            .to_string(),
        format!(
            "<< /Type /Pages /Kids [{}] /Count {n} >>",
            (0..n)
                .map(|i| format!("{} 0 R", 6 + 2 * i))
                .collect::<Vec<_>>()
                .join(" ")
        ),
        HELVETICA.to_string(),
        format!(
            "<< /Type /XObject /Subtype /Form /BBox [{bbox}] \
                 /Resources << /Font << /F2 3 0 R >> /Properties << /MC0 5 0 R >> >> \
                 /Length {} >>\nstream\n{form}\nendstream",
            form.len()
        ),
        "<< /Type /OCG /Name (Hidden notes) >>".to_string(),
    ];
    for (i, c) in contents.iter().enumerate() {
        bodies.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents {} 0 R \
                 /Resources << /Font << /F1 3 0 R >> /XObject << /Fm1 4 0 R >> >> >>",
            7 + 2 * i
        ));
        bodies.push(stream(c));
    }
    build_pdf(&bodies)
}

/// A form that opens the hidden layer's sequence and leaves it open hides
/// what its page draws after it; a page drawing it under the layer filter
/// reads as a fresh document reads it, not from a replay that reopens
/// nothing.
#[test]
fn test_a_form_leaving_a_hidden_layer_open_reads_as_a_fresh_walk_under_a_layer_filter() {
    let page = "q 1 0 0 1 0 0 cm /Fm1 Do Q BT /F1 11 Tf 72 700 Td (Page line) Tj ET";
    let pdf = layered_form_pages(
        &[page, page, page],
        "/OC /MC0 BDC BT /F2 10 Tf 72 500 Td (Form line) Tj ET",
        "0 0 612 792",
    );
    let texts = |doc: &PdfDocument, page: usize| -> Vec<String> {
        doc.extract_spans_raw_with_default_layers(page)
            .expect("spans")
            .iter()
            .map(|s| s.text.clone())
            .collect()
    };
    let doc = PdfDocument::from_bytes(pdf.clone()).expect("parse");
    for page in [0, 0, 1, 2] {
        let fresh = PdfDocument::from_bytes(pdf.clone()).expect("parse");
        assert_eq!(texts(&doc, page), texts(&fresh, page), "page {page}");
    }
}

/// Three pages each draw one form with its own resources at the same
/// place. The first draw is only noted, the second records the form, and
/// the third replays it: a form drawn once is never copied for a replay
/// that cannot come.
#[test]
fn test_a_form_is_recorded_on_its_second_draw_and_replayed_from_the_third() {
    let page = "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 6 0 R \
             /Resources << /Font << /F1 7 0 R >> /XObject << /Fm1 8 0 R >> >> >>"
        .to_string();
    let form = "BT /F2 10 Tf 72 500 Td (Form line) Tj ET";
    let pdf = build_pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R] /Count 3 >>".to_string(),
        page.clone(),
        page.clone(),
        page,
        stream("q 1 0 0 1 0 0 cm /Fm1 Do Q"),
        HELVETICA.to_string(),
        format!(
            "<< /Type /XObject /Subtype /Form /BBox [0 0 612 792] \
                 /Resources << /Font << /F2 7 0 R >> >> /Length {} >>\nstream\n{form}\nendstream",
            form.len()
        ),
    ]);
    let doc = PdfDocument::from_bytes(pdf).expect("parse");
    crate::extractors::text::form_replay_probe::take();
    let replays: Vec<usize> = (0..3)
        .map(|page| {
            let raw = doc
                .extract_spans_raw_with_default_layers(page)
                .expect("walk");
            assert!(raw.iter().any(|s| s.text.contains("Form line")), "page {page}: {raw:?}");
            crate::extractors::text::form_replay_probe::take()
        })
        .collect();
    assert_eq!(replays, vec![0, 0, 1]);
}

/// The shared read of a page's spans is the cache's own list, not a copy.
#[test]
fn test_the_shared_read_of_a_page_s_spans_is_the_cached_list() {
    let pdf = build_pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R \
             /Resources << /Font << /F1 5 0 R >> >> >>"
            .to_string(),
        stream("BT /F1 12 Tf 72 700 Td (One line) Tj ET"),
        HELVETICA.to_string(),
    ]);
    let doc = PdfDocument::from_bytes(pdf).expect("parse");
    let cached = doc.page_spans(0).expect("spans");
    let shared = doc.visible_spans_shared(0).expect("spans");
    assert!(std::sync::Arc::ptr_eq(&cached, &shared));
}

/// Assembling a page from the spans the cache shares gives the text an
/// owned copy of them gives, with tables off (the layout tables then read
/// the shared list) and with a region filter (which makes its own list).
#[test]
fn test_assembling_from_shared_spans_reads_as_assembling_from_a_copy() {
    let content = "BT /F1 12 Tf 72 700 Td (A first line of text) Tj ET \
             BT /F1 12 Tf 72 680 Td (and a second one) Tj ET \
             BT /F1 12 Tf 320 700 Td (Col 2 row 1) Tj ET BT /F1 12 Tf 320 680 Td (Col 2 row 2) Tj ET \
             BT /F1 12 Tf 72 100 Td (excluded foot) Tj ET";
    let pdf = build_pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R \
             /Resources << /Font << /F1 5 0 R >> >> >>"
            .to_string(),
        stream(content),
        HELVETICA.to_string(),
    ]);
    let doc = PdfDocument::from_bytes(pdf).expect("parse");
    let spans = doc.page_spans(0).expect("spans");
    let plain = crate::converters::ConversionOptions {
        extract_tables: false,
        ..Default::default()
    };
    let filtered = crate::converters::ConversionOptions {
        exclude_regions: vec![crate::geometry::Rect::new(0.0, 0.0, 612.0, 150.0)],
        ..plain.clone()
    };
    for options in [plain, filtered] {
        let shared = doc
            .assemble_text_from_shared_spans(0, std::sync::Arc::clone(&spans), &options)
            .expect("shared");
        let owned = doc
            .assemble_text_from_spans(0, (*spans).clone(), &options)
            .expect("owned");
        assert_eq!(shared, owned);
        assert!(shared.contains("second one"), "{shared:?}");
        assert_eq!(
            shared.contains("excluded foot"),
            options.exclude_regions.is_empty(),
            "{shared:?}"
        );
    }
}
