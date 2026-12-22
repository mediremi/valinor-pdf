use super::*;

/// An empty document to resolve spaces in.
fn doc() -> PdfDocument {
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [] /Count 0 >>",
    ];
    let mut pdf = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let xref = pdf.len();
    pdf.extend_from_slice(b"xref\n0 3\n0000000000 65535 f \n");
    for off in &offsets {
        pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!("trailer\n<< /Size 3 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
    );
    PdfDocument::from_bytes(pdf).unwrap()
}

fn name(n: &str) -> Object {
    Object::Name(n.to_string())
}

fn rgb(c: Option<ReportedColor>) -> (f32, f32, f32) {
    c.expect("a colour").rgb
}

fn plan(doc: &PdfDocument, space: &Object) -> ColorSpacePlan {
    ColorSpacePlan::build(Some(doc), space).expect("a plan")
}

/// Every plan built for one document compiles into the document's one
/// set of caches, so a profile shared by many pages, passes and threads
/// is compiled once; another document's plans have their own.
#[test]
fn test_every_colour_plan_of_a_document_shares_the_documents_caches() {
    let caches = |p: &ColorSpacePlan| match p {
        ColorSpacePlan::Space(plan) => std::sync::Arc::clone(&plan.caches),
        ColorSpacePlan::NoColour => panic!("a space"),
    };
    let one = doc();
    let other = doc();
    let rgb = plan(&one, &name("DeviceRGB"));
    let cmyk = plan(&one, &name("DeviceCMYK"));
    let elsewhere = plan(&other, &name("DeviceRGB"));
    assert!(std::sync::Arc::ptr_eq(&caches(&rgb), &caches(&cmyk)));
    assert!(!std::sync::Arc::ptr_eq(&caches(&rgb), &caches(&elsewhere)));
}

/// The initial colour a plan keeps is the colour its initial components
/// convert to (§8.6.8: black, `0 0 0 1`, for DeviceCMYK), the same at
/// every asking.
#[test]
fn test_the_initial_colour_kept_is_the_converted_initial_components() {
    let doc = doc();
    let cmyk = plan(&doc, &name("DeviceCMYK"));
    let expected = cmyk.convert(Some(&doc), &[0.0, 0.0, 0.0, 1.0]);
    assert!(expected.is_some());
    assert_eq!(cmyk.initial(Some(&doc)), expected);
    assert_eq!(cmyk.initial(Some(&doc)), expected);
}

#[test]
fn test_a_lab_space_starts_at_the_value_nearest_zero_inside_its_range() {
    let doc = doc();
    let lab = |range: &str| {
        let mut d = std::collections::HashMap::new();
        d.insert(
            "WhitePoint".to_string(),
            Object::Array(vec![Object::Real(0.9505), Object::Real(1.0), Object::Real(1.089)]),
        );
        let nums: Vec<Object> = range
            .split(' ')
            .map(|n| Object::Real(n.parse().unwrap()))
            .collect();
        d.insert("Range".to_string(), Object::Array(nums));
        plan(&doc, &Object::Array(vec![name("Lab"), Object::Dictionary(d)]))
    };
    let d = Some(&doc);
    let narrow = lab("10 100 -100 100");
    assert_eq!(narrow.initial(d), narrow.convert(d, &[0.0, 10.0, 0.0]));
    let below = lab("-100 -20 -100 100");
    assert_eq!(below.initial(d), below.convert(d, &[0.0, -20.0, 0.0]));
    let wide = lab("-100 100 -100 100");
    assert_eq!(wide.initial(d), wide.convert(d, &[0.0, 0.0, 0.0]));
}

#[test]
fn test_device_spaces_and_their_abbreviations() {
    let doc = doc();
    let d = Some(&doc);
    assert_eq!(rgb(plan(&doc, &name("DeviceGray")).convert(d, &[0.25])), (0.25, 0.25, 0.25));
    assert_eq!(rgb(plan(&doc, &name("G")).convert(d, &[0.25])), (0.25, 0.25, 0.25));
    assert_eq!(rgb(plan(&doc, &name("RGB")).convert(d, &[1.0, 0.0, 0.5])), (1.0, 0.0, 0.5));
    let cmyk = plan(&doc, &name("DeviceCMYK"))
        .convert(d, &[0.0, 0.0, 0.0, 1.0])
        .unwrap();
    assert_eq!(cmyk.cmyk, Some((0.0, 0.0, 0.0, 1.0)));
}

#[test]
fn test_indexed_clamps_the_index_into_its_table() {
    let doc = doc();
    let d = Some(&doc);
    let space = Object::Array(vec![
        name("Indexed"),
        name("DeviceRGB"),
        Object::Integer(1),
        Object::String(vec![255, 0, 0, 0, 0, 255]),
    ]);
    let p = plan(&doc, &space);
    assert_eq!(rgb(p.convert(d, &[0.0])), (1.0, 0.0, 0.0));
    assert_eq!(rgb(p.convert(d, &[7.0])), (0.0, 0.0, 1.0));
    assert_eq!(rgb(p.initial(d)), (1.0, 0.0, 0.0));
}

#[test]
fn test_pattern_and_the_none_colorant_have_no_colour() {
    let doc = doc();
    let d = Some(&doc);
    assert!(plan(&doc, &name("Pattern")).convert(d, &[1.0]).is_none());
    let none = Object::Array(vec![
        name("Separation"),
        name("None"),
        name("DeviceGray"),
        Object::Null,
    ]);
    assert!(plan(&doc, &none).convert(d, &[1.0]).is_none());
    let all_none = Object::Array(vec![
        name("DeviceN"),
        Object::Array(vec![name("None"), name("None")]),
        name("DeviceGray"),
        Object::Null,
    ]);
    assert!(matches!(plan(&doc, &all_none), ColorSpacePlan::NoColour));
}

/// A space nested past the engine's bound — one that names itself, in
/// effect — is not resolved without end, and gives no reported colour:
/// the engine could only approximate it.
#[test]
fn test_a_space_nested_past_the_bound_has_no_reported_colour() {
    let doc = doc();
    let mut space = name("DeviceGray");
    for _ in 0..20 {
        space = Object::Array(vec![
            name("Indexed"),
            space,
            Object::Integer(0),
            Object::String(vec![0]),
        ]);
    }
    assert_eq!(plan(&doc, &space).convert(Some(&doc), &[0.0]), None);
    let shallow = Object::Array(vec![
        name("Indexed"),
        name("DeviceGray"),
        Object::Integer(0),
        Object::String(vec![0]),
    ]);
    assert_eq!(rgb(plan(&doc, &shallow).convert(Some(&doc), &[0.0])), (0.0, 0.0, 0.0));
}
