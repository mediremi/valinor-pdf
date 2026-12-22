use super::*;
use crate::object::Object;
use crate::structure::StructType;
use std::collections::HashMap;

fn elem(attrs: &[(&str, Object)]) -> StructElem {
    let mut e = StructElem::new(StructType::P);
    e.attributes = attrs
        .iter()
        .map(|(k, v)| (k.to_string(), v.clone()))
        .collect::<HashMap<_, _>>();
    e
}
fn name(s: &str) -> Object {
    Object::Name(s.to_string())
}

#[test]
fn test_print_field_attributes() {
    let f = PrintField::of(&elem(&[
        ("Role", name("cb")),
        ("checked", name("on")),
        ("Desc", Object::String(b"Agree".to_vec())),
    ]))
    .unwrap();
    assert_eq!(f.role, Some(PrintFieldRole::CheckBox));
    assert_eq!(f.checked, CheckedState::On);
    assert_eq!(f.description.as_deref(), Some("Agree"));
    let g = PrintField::of(&elem(&[("Role", name("tv"))])).unwrap();
    assert_eq!(g.checked, CheckedState::Off);
    assert!(PrintField::of(&elem(&[])).is_none());
}
