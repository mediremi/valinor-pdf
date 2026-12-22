use super::*;

#[test]
fn test_markup_3d_external_data() {
    use crate::object::ObjectRef;
    use std::collections::HashMap;
    let resolve = |o: &Object| Some(o.clone());
    let ex = |entries: Vec<(&str, Object)>| {
        let mut ex: HashMap<String, Object> = entries
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect();
        ex.insert("Type".into(), Object::Name("ExData".into()));
        let mut annot = HashMap::new();
        annot.insert("ExData".to_string(), Object::Dictionary(ex));
        annot
    };
    let r = |id| Object::Reference(ObjectRef { id, gen: 0 });
    let m = markup_3d(
        &ex(vec![
            ("Subtype", Object::Name("Markup3D".into())),
            ("3DA", r(5)),
            ("3DV", r(9)),
            ("MD5", Object::String(vec![7; 16])),
        ]),
        &resolve,
    )
    .unwrap();
    assert_eq!(m.annotation, Some(ObjectRef { id: 5, gen: 0 }));
    assert_eq!(m.view, Some(ObjectRef { id: 9, gen: 0 }));
    assert_eq!(m.md5, Some(vec![7; 16]));

    let m = markup_3d(
        &ex(vec![
            ("Subtype", Object::Name("Markup3D".into())),
            ("3DA", Object::String(b"model".to_vec())),
        ]),
        &resolve,
    )
    .unwrap();
    assert_eq!((m.annotation, m.annotation_name.as_deref()), (None, Some("model")));

    // Another kind of external data is not a 3D markup.
    let other = ex(vec![("Subtype", Object::Name("Other".into()))]);
    assert_eq!(markup_3d(&other, &resolve), None);
    assert_eq!(markup_3d(&HashMap::new(), &resolve), None);
}

#[test]
fn test_widget_field_type_default() {
    assert_eq!(WidgetFieldType::default(), WidgetFieldType::Text);
}

#[test]
fn test_parse_string_value() {
    assert_eq!(
        PdfDocument::parse_string_value(Some(&Object::String(b"Hello".to_vec()))),
        Some("Hello".to_string())
    );
    assert_eq!(
        PdfDocument::parse_string_value(Some(&Object::Name("MyName".to_string()))),
        Some("MyName".to_string())
    );
    assert_eq!(
        PdfDocument::parse_string_value(Some(&Object::Integer(42))),
        Some("42".to_string())
    );
    assert_eq!(PdfDocument::parse_string_value(None), None);
}

#[test]
fn test_parse_options_array() {
    let arr = vec![
        Object::String(b"Option 1".to_vec()),
        Object::String(b"Option 2".to_vec()),
    ];
    let result = PdfDocument::parse_options_array(Some(&Object::Array(arr)));
    assert!(result.is_some());
    let opts = result.unwrap();
    assert_eq!(opts.len(), 2);
    assert_eq!(opts[0], "Option 1");
    assert_eq!(opts[1], "Option 2");

    // Test empty array
    let empty: Vec<Object> = vec![];
    assert!(PdfDocument::parse_options_array(Some(&Object::Array(empty))).is_none());

    // Test None
    assert!(PdfDocument::parse_options_array(None).is_none());
}
