use super::{deep_size, ResolveScope};

/// The allowance the amplification tests run under.
const TEST_BUDGET: usize = 512 * 1024;
use crate::document::PdfDocument;
use crate::object::Object;

/// What the entries resolve to under one fresh budget, with the page's
/// warning raised when it ran out.
fn resolve(
    doc: &PdfDocument,
    dict: &std::collections::HashMap<String, Object>,
) -> std::collections::HashMap<String, Object> {
    let scope = ResolveScope::enter(TEST_BUDGET);
    let resolved = doc.resolve_annotation_entries(dict);
    doc.report_resolve_refused(None, &scope.finish());
    resolved
}

/// A document of one page and the given extra objects, numbered from 4.
fn document_from(extra: &[(usize, &str)]) -> PdfDocument {
    let mut objects: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] >>".to_string(),
    ];
    for (id, body) in extra {
        while objects.len() < id - 1 {
            objects.push("null".to_string());
        }
        objects.push((*body).to_string());
    }
    let mut pdf = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let xref = pdf.len();
    let n = objects.len() + 1;
    pdf.extend_from_slice(format!("xref\n0 {n}\n0000000000 65535 f \n").as_bytes());
    for off in &offsets {
        pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!("trailer\n<< /Size {n} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
    );
    PdfDocument::from_bytes(pdf).unwrap()
}

/// Each of /D and /W fits the budget alone but not both: the one that
/// resolves is the first in key order, on every run and however the map
/// was built.
#[test]
fn test_budget_exhaustion_over_border_style_entries_is_deterministic() {
    // About 60% of the budget each.
    let each = (TEST_BUDGET * 6 / 10) / std::mem::size_of::<Object>();
    let numbers: Vec<String> = (0..each - 1).map(|i| (i % 10).to_string()).collect();
    let array = format!("[{}]", numbers.join(" "));
    let doc = document_from(&[(4, &array), (5, &array)]);
    let reference = |n| Object::Reference(crate::object::ObjectRef::new(n, 0));
    assert!(
        deep_size(
            &doc.load_object(crate::object::ObjectRef::new(4, 0))
                .unwrap()
        ) < TEST_BUDGET
    );
    for run in 0..20 {
        // A fresh map every time: its iteration order differs between them.
        let mut bs = std::collections::HashMap::new();
        let mut entries = vec![("W", 5), ("D", 4)];
        if run % 2 == 1 {
            entries.reverse();
        }
        for (key, id) in entries {
            bs.insert(key.to_string(), reference(id));
        }
        let dict = [("BS".to_string(), Object::Dictionary(bs))]
            .into_iter()
            .collect();
        let resolved = resolve(&doc, &dict);
        let bs = resolved["BS"].as_dict().unwrap();
        assert!(matches!(bs["D"], Object::Array(_)), "run {run}: D resolves");
        assert!(matches!(bs["W"], Object::Reference(_)), "run {run}: W is left");
    }
}

/// With the allowance used up, an indirect /Subtype or /F (a name or a
/// number that says how to read the annotation) still resolves, and an
/// entry that is not one of them is refused.
#[test]
fn test_subtype_and_flags_are_resolved_when_the_allowance_is_used_up() {
    let node = std::mem::size_of::<Object>();
    // Leaves less than one node: not even a small entry is affordable.
    let text = format!("({})", "a".repeat(TEST_BUDGET - node - node / 2));
    let doc = document_from(&[(4, &text), (5, "/Highlight"), (6, "2"), (7, "3")]);
    let reference = |n| Object::Reference(crate::object::ObjectRef::new(n, 0));
    let first = [("Contents".to_string(), reference(4))]
        .into_iter()
        .collect();
    let second = [
        ("Subtype".to_string(), reference(5)),
        ("F".to_string(), reference(6)),
        ("Q".to_string(), reference(7)),
    ]
    .into_iter()
    .collect();
    // One page: the first annotation uses the allowance up.
    let _scope = ResolveScope::enter(TEST_BUDGET);
    let drained = doc.resolve_annotation_entries(&first);
    let resolved = doc.resolve_annotation_entries(&second);
    assert!(matches!(drained["Contents"], Object::String(_)), "the text fits");
    assert_eq!(resolved["Subtype"], Object::Name("Highlight".into()));
    assert_eq!(resolved["F"], Object::Integer(2));
    assert!(matches!(resolved["Q"], Object::Reference(_)), "no room for the rest");
}
