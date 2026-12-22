/// A heading's inline children keep its level; a footnote, figure,
/// table, list or caption nested in it starts content of its own.
#[test]
fn test_blocks_nested_in_a_heading_do_not_inherit_its_level() {
    let mut counter = 0;
    let h1 = InheritedContext::default().descend(&StructType::H1, &mut counter);
    assert_eq!(h1.heading_level, Some(1));
    for inline in [StructType::Span, StructType::Link, StructType::Reference] {
        assert_eq!(h1.descend(&inline, &mut counter).heading_level, Some(1));
    }
    for block in [
        StructType::Note,
        StructType::FENote,
        StructType::Figure,
        StructType::Table,
        StructType::L,
        StructType::Caption,
    ] {
        let ctx = h1.descend(&StructType::Reference, &mut counter);
        assert_eq!(ctx.descend(&block, &mut counter).heading_level, None, "{block:?}");
    }
}

use super::*;
use crate::structure::traversal::ListRole;
use crate::structure::types::{StructChild, StructElem, StructType};

/// The layout context each run of a small tagged tree takes, by MCID.
fn layouts(root: StructElem) -> std::collections::HashMap<u32, InlineLayout> {
    let mut tree = StructTreeRoot::new();
    tree.add_root_element(root);
    traverse_structure_tree_all_pages(&tree)[&0]
        .iter()
        .filter_map(|c| Some((c.mcid?, c.layout)))
        .collect()
}

fn mcr(mcid: u32) -> StructChild {
    StructChild::MarkedContentRef {
        mcid,
        page: 0,
        scope: McidScope::Page(0),
    }
}

fn elem(t: StructType, kids: Vec<StructChild>) -> StructChild {
    let mut e = StructElem::new(t);
    for k in kids {
        e.add_child(k);
    }
    StructChild::StructElem(Box::new(e))
}

fn root(kids: Vec<StructChild>) -> StructElem {
    let mut r = StructElem::new(StructType::Document);
    for k in kids {
        r.add_child(k);
    }
    r
}

#[test]
fn test_a_cells_own_border_and_padding_supersede_the_tables() {
    use crate::object::Object;
    let name = |n: &str| Object::Name(n.into());
    let mut td = StructElem::new(StructType::TD);
    td.attributes.insert("BorderStyle".into(), name("Hidden"));
    td.attributes.insert(
        "BackgroundColor".into(),
        Object::Array(vec![Object::Real(1.0), Object::Real(1.0), Object::Integer(0)]),
    );
    td.add_child(mcr(0));
    let mut other = StructElem::new(StructType::TD);
    other.add_child(mcr(1));
    let mut tr = StructElem::new(StructType::TR);
    tr.add_child(StructChild::StructElem(Box::new(td)));
    tr.add_child(StructChild::StructElem(Box::new(other)));
    let mut table = StructElem::new(StructType::Table);
    table
        .attributes
        .insert("TBorderStyle".into(), name("Solid"));
    table
        .attributes
        .insert("TPadding".into(), Object::Integer(3));
    table.add_child(StructChild::StructElem(Box::new(tr)));
    let l = layouts(root(vec![StructChild::StructElem(Box::new(table))]));
    let own = l[&0].cell_box.expect("a cell");
    assert_eq!(own.border, [Some(TableBorder::None); 4]);
    assert_eq!(own.padding, [Some(3.0); 4]);
    assert_eq!(own.background, Some([1.0, 1.0, 0.0]));
    assert_eq!(l[&1].cell_box.expect("a cell").border, [Some(TableBorder::Solid); 4]);
}

#[test]
fn test_only_an_inline_element_in_a_paragraph_is_inline_content() {
    let l = layouts(root(vec![
        elem(
            StructType::Sect,
            vec![
                elem(StructType::NonStruct, vec![mcr(0)]),
                elem(StructType::Span, vec![mcr(1)]),
            ],
        ),
        elem(StructType::P, vec![mcr(2), elem(StructType::Span, vec![mcr(3)])]),
    ]));
    assert!(!l[&0].inline_element, "a NonStruct is no inline element");
    assert!(!l[&1].inline_element, "a Span directly in a Sect is in no paragraph");
    assert!(!l[&2].inline_element && l[&3].inline_element);
}

#[test]
fn test_a_placed_element_is_a_region_and_decoration_and_quotes_are_scoped() {
    let mut span = StructElem::new(StructType::Span);
    span.attributes
        .insert("Placement".into(), crate::object::Object::Name("Block".into()));
    span.add_child(mcr(1));
    let mut div = StructElem::new(StructType::Div);
    div.attributes
        .insert("TextDecorationType".into(), crate::object::Object::Name("Underline".into()));
    div.add_child(mcr(4));
    div.add_child(elem(StructType::P, vec![mcr(5)]));
    let l = layouts(root(vec![
        elem(StructType::P, vec![mcr(0), StructChild::StructElem(Box::new(span))]),
        elem(
            StructType::P,
            vec![
                elem(StructType::Quote, vec![mcr(2)]),
                elem(StructType::Quote, vec![mcr(3)]),
            ],
        ),
        StructChild::StructElem(Box::new(div)),
        elem(
            StructType::Note,
            vec![
                elem(StructType::Lbl, vec![mcr(6)]),
                elem(
                    StructType::L,
                    vec![elem(
                        StructType::LI,
                        vec![elem(StructType::Lbl, vec![mcr(7)])],
                    )],
                ),
            ],
        ),
    ]));
    assert!(l[&0].placed_block.is_none() && l[&1].placed_block.is_some());
    assert!(l[&2].quote.is_some() && l[&3].quote.is_some() && l[&2].quote != l[&3].quote);
    use super::super::layout_attributes::TextDecoration;
    assert_eq!(l[&4].decoration, TextDecoration::Underline, "the Div's own content");
    assert_eq!(l[&5].decoration, TextDecoration::None, "a nested paragraph");
    assert!(l[&6].note_label, "the note's own label");
    assert!(!l[&7].note_label, "a list bullet inside the note");
}

/// Only an `LI`'s own `Lbl` is a list label: one inside the item's body
/// (a note's number, a contents entry's page) labels its own element.
#[test]
fn test_only_an_items_own_label_is_a_list_label() {
    let mut counter = 0;
    let item = InheritedContext::default()
        .descend(&StructType::L, &mut counter)
        .descend(&StructType::LI, &mut counter);
    assert_eq!(item.descend(&StructType::Lbl, &mut counter).list_role, Some(ListRole::Lbl));
    let body = item.descend(&StructType::LBody, &mut counter);
    let note_label = body
        .descend(&StructType::Note, &mut counter)
        .descend(&StructType::Lbl, &mut counter);
    assert_eq!(note_label.list_role, Some(ListRole::LBody), "a note's label in the body");
    // A list nested in the body stays body text; its items' labels are
    // labels again.
    let nested = body
        .descend(&StructType::L, &mut counter)
        .descend(&StructType::LI, &mut counter)
        .descend(&StructType::Lbl, &mut counter);
    assert_eq!(nested.list_role, Some(ListRole::Lbl));
    // A list whose producer left out the `LI`: its labels are labels.
    let bare = InheritedContext::default()
        .descend(&StructType::L, &mut counter)
        .descend(&StructType::Lbl, &mut counter);
    assert_eq!(bare.list_role, Some(ListRole::Lbl));
}

/// A list's `/ListNumbering` reaches its items; a list nested in it
/// declares its own or none.
#[test]
fn test_a_list_passes_its_numbering_to_its_items_only() {
    let mut counter = 0;
    let mut list = StructElem::new(StructType::L);
    list.attributes
        .insert("ListNumbering".into(), crate::object::Object::Name("UpperRoman".into()));
    let in_list = InheritedContext::default().descend_into(&list, &mut counter);
    let item = in_list.descend(&StructType::LI, &mut counter);
    assert_eq!(item.list_numbering, Some(ListNumbering::UpperRoman));
    let nested = item.descend_into(&StructElem::new(StructType::L), &mut counter);
    assert_eq!(nested.list_numbering, None, "the nested list declares none");
}

#[test]
fn test_traverse_all_pages() {
    let mut root = StructElem::new(StructType::Document);

    let mut p1 = StructElem::new(StructType::P);
    p1.add_child(StructChild::MarkedContentRef {
        mcid: 0,
        page: 0,
        scope: crate::structure::McidScope::Page(0),
    });

    let mut p2 = StructElem::new(StructType::P);
    p2.add_child(StructChild::MarkedContentRef {
        mcid: 1,
        page: 1,
        scope: crate::structure::McidScope::Page(1),
    });

    let mut p3 = StructElem::new(StructType::P);
    p3.add_child(StructChild::MarkedContentRef {
        mcid: 2,
        page: 0,
        scope: crate::structure::McidScope::Page(0),
    });

    root.add_child(StructChild::StructElem(Box::new(p1)));
    root.add_child(StructChild::StructElem(Box::new(p2)));
    root.add_child(StructChild::StructElem(Box::new(p3)));

    let mut struct_tree = StructTreeRoot::new();
    struct_tree.add_root_element(root);

    let all_pages = traverse_structure_tree_all_pages(&struct_tree);
    assert_eq!(all_pages.len(), 2); // pages 0 and 1
    assert_eq!(all_pages[&0].len(), 2); // MCIDs 0 and 2
    assert_eq!(all_pages[&1].len(), 1); // MCID 1
}

#[test]
fn test_collect_pages() {
    let mut elem = StructElem::new(StructType::Document);
    elem.page = Some(0);

    let mut child = StructElem::new(StructType::P);
    child.add_child(StructChild::MarkedContentRef {
        mcid: 0,
        page: 1,
        scope: crate::structure::McidScope::Page(1),
    });
    child.add_child(StructChild::MarkedContentRef {
        mcid: 1,
        page: 2,
        scope: crate::structure::McidScope::Page(2),
    });

    elem.add_child(StructChild::StructElem(Box::new(child)));

    let pages = collect_pages(&elem);
    assert_eq!(pages, vec![0, 1, 2]);
}

#[test]
fn test_traverse_all_pages_word_break_with_children() {
    let mut root = StructElem::new(StructType::P);

    let mut wb = StructElem::new(StructType::WB);
    let mut child = StructElem::new(StructType::Span);
    child.add_child(StructChild::MarkedContentRef {
        mcid: 0,
        page: 0,
        scope: crate::structure::McidScope::Page(0),
    });
    wb.add_child(StructChild::StructElem(Box::new(child)));

    root.add_child(StructChild::StructElem(Box::new(wb)));

    let mut struct_tree = StructTreeRoot::new();
    struct_tree.add_root_element(root);

    let all_pages = traverse_structure_tree_all_pages(&struct_tree);
    let page0 = &all_pages[&0];
    // Should have word break marker and the child's MCID
    assert!(page0.iter().any(|c| c.is_word_break));
    assert!(page0.iter().any(|c| c.mcid == Some(0)));
}

#[test]
fn test_traverse_all_pages_object_ref() {
    let mut root = StructElem::new(StructType::Document);
    root.add_child(StructChild::ObjectRef(99, 0));
    root.add_child(StructChild::MarkedContentRef {
        mcid: 0,
        page: 0,
        scope: crate::structure::McidScope::Page(0),
    });

    let mut struct_tree = StructTreeRoot::new();
    struct_tree.add_root_element(root);

    let all_pages = traverse_structure_tree_all_pages(&struct_tree);
    assert_eq!(all_pages[&0].len(), 1);
    assert_eq!(all_pages[&0][0].mcid, Some(0));
}

#[test]
fn test_has_content_on_page_deep() {
    let mut root = StructElem::new(StructType::Document);
    let mut sect = StructElem::new(StructType::Sect);
    let mut p = StructElem::new(StructType::P);
    p.add_child(StructChild::MarkedContentRef {
        mcid: 0,
        page: 3,
        scope: crate::structure::McidScope::Page(3),
    });
    sect.add_child(StructChild::StructElem(Box::new(p)));
    root.add_child(StructChild::StructElem(Box::new(sect)));

    assert!(has_content_on_page(&root, 3));
    assert!(!has_content_on_page(&root, 0));
}

// === ActualTextIndex builder tests ===
//
// The builder satisfies these invariants per ISO 32000-1:2008 §14.9.4:
//   - Every (page, MCID) under an ActualText-bearing element is recorded
//     in `covered_mcids`.
//   - The bearing element's first page (min pre-order page of any
//     descendant MCR) is the emission page; that page's (page, mcid)
//     pairs land in `mcid_to_actual_text` with the innermost active
//     replacement.
//   - Pairs on non-first pages land in `suppress_only` to suppress
//     raw glyphs without re-emitting (emit-once across pages).
//   - When ActualText scopes nest, the inner replacement wins for
//     `(page, mcid)` keys the inner scope covers (recorded under
//     the inner scope's text in `mcid_to_actual_text`).

#[test]
fn test_actualtext_index_simple_single_mcid() {
    // Span /ActualText "fi" /K 0 on page 0.
    let mut span = StructElem::new(StructType::Span);
    span.actual_text = Some("fi".to_string());
    span.add_child(StructChild::MarkedContentRef {
        mcid: 0,
        page: 0,
        scope: crate::structure::McidScope::Page(0),
    });

    let mut tree = StructTreeRoot::new();
    tree.add_root_element(span);

    let idx = build_actualtext_index(&tree);
    assert!(idx
        .covered_mcids
        .contains(&(crate::structure::McidScope::Page(0), 0)));
    assert_eq!(
        idx.mcid_to_actual_text
            .get(&(crate::structure::McidScope::Page(0), 0))
            .map(|s| &**s),
        Some("fi")
    );
    assert!(idx.suppress_only.is_empty());
}

#[test]
fn test_actualtext_index_nested_inner_wins() {
    // Outer Span /ActualText "outer" wrapping inner Span /ActualText
    // "inner" wrapping MCID 5. Inner replacement must win for MCID 5.
    let mut inner = StructElem::new(StructType::Span);
    inner.actual_text = Some("inner".to_string());
    inner.add_child(StructChild::MarkedContentRef {
        mcid: 5,
        page: 0,
        scope: crate::structure::McidScope::Page(0),
    });

    let mut outer = StructElem::new(StructType::Span);
    outer.actual_text = Some("outer".to_string());
    outer.add_child(StructChild::StructElem(Box::new(inner)));

    let mut tree = StructTreeRoot::new();
    tree.add_root_element(outer);

    let idx = build_actualtext_index(&tree);
    // The leaf MCID is covered by the INNER text (inner-wins).
    assert_eq!(
        idx.mcid_to_actual_text
            .get(&(crate::structure::McidScope::Page(0), 5))
            .map(|s| &**s),
        Some("inner")
    );
    assert!(idx
        .covered_mcids
        .contains(&(crate::structure::McidScope::Page(0), 5)));
}

#[test]
fn test_actualtext_index_nested_outer_sibling_with_inner_subtree() {
    // CRITICAL-1 shape:
    //   Outer Span /ActualText "O" /K [Inner /K 0, MCID 1]
    //   Inner Span /ActualText "I" /K 0
    // Expected: (page 0, MCID 0) → "I"; (page 0, MCID 1) → "O".
    // Both are covered; both must emit (the outer is NOT shadowed
    // even though the inner exists, because MCID 1 belongs to the
    // outer scope only).
    let mut inner = StructElem::new(StructType::Span);
    inner.actual_text = Some("I".to_string());
    inner.add_child(StructChild::MarkedContentRef {
        mcid: 0,
        page: 0,
        scope: crate::structure::McidScope::Page(0),
    });

    let mut outer = StructElem::new(StructType::Span);
    outer.actual_text = Some("O".to_string());
    outer.add_child(StructChild::StructElem(Box::new(inner)));
    outer.add_child(StructChild::MarkedContentRef {
        mcid: 1,
        page: 0,
        scope: crate::structure::McidScope::Page(0),
    });

    let mut tree = StructTreeRoot::new();
    tree.add_root_element(outer);
    let idx = build_actualtext_index(&tree);

    assert_eq!(
        idx.mcid_to_actual_text
            .get(&(crate::structure::McidScope::Page(0), 0))
            .map(|s| &**s),
        Some("I")
    );
    assert_eq!(
        idx.mcid_to_actual_text
            .get(&(crate::structure::McidScope::Page(0), 1))
            .map(|s| &**s),
        Some("O")
    );
    assert!(idx
        .covered_mcids
        .contains(&(crate::structure::McidScope::Page(0), 0)));
    assert!(idx
        .covered_mcids
        .contains(&(crate::structure::McidScope::Page(0), 1)));
}

#[test]
fn test_actualtext_index_multi_page_first_page_emits_others_suppress() {
    // /H1 /ActualText "Heading X" covering MCIDs on pages 0 AND 1.
    // The bearing element's first descendant in pre-order sits on
    // page 1 first, then page 0 — the first descendant wins (page 1).
    let mut h1 = StructElem::new(StructType::H1);
    h1.actual_text = Some("Heading X".to_string());
    h1.add_child(StructChild::MarkedContentRef {
        mcid: 0,
        page: 1,
        scope: crate::structure::McidScope::Page(1),
    });
    h1.add_child(StructChild::MarkedContentRef {
        mcid: 1,
        page: 0,
        scope: crate::structure::McidScope::Page(0),
    });
    let mut tree = StructTreeRoot::new();
    tree.add_root_element(h1);
    let idx = build_actualtext_index(&tree);
    // Both descendant pairs are covered.
    assert!(idx
        .covered_mcids
        .contains(&(crate::structure::McidScope::Page(1), 0)));
    assert!(idx
        .covered_mcids
        .contains(&(crate::structure::McidScope::Page(0), 1)));
    // The first MCR in pre-order is (page 1, MCID 0): that page
    // wins for emission.
    assert_eq!(
        idx.mcid_to_actual_text
            .get(&(crate::structure::McidScope::Page(1), 0))
            .map(|s| &**s),
        Some("Heading X")
    );
    // The other-page MCR is suppress-only.
    assert!(idx
        .suppress_only
        .contains(&(crate::structure::McidScope::Page(0), 1)));
    assert!(!idx
        .mcid_to_actual_text
        .contains_key(&(crate::structure::McidScope::Page(0), 1)));
}

#[test]
fn test_actualtext_index_multi_mcid_subtree() {
    // Span /ActualText "expanded" /K [7 8 9]. All three MCIDs
    // suppressed; all three share the same replacement on page 0.
    let mut span = StructElem::new(StructType::Span);
    span.actual_text = Some("expanded".to_string());
    for m in [7, 8, 9] {
        span.add_child(StructChild::MarkedContentRef {
            mcid: m,
            page: 0,
            scope: crate::structure::McidScope::Page(0),
        });
    }
    let mut tree = StructTreeRoot::new();
    tree.add_root_element(span);
    let idx = build_actualtext_index(&tree);
    for m in [7, 8, 9] {
        assert!(idx
            .covered_mcids
            .contains(&(crate::structure::McidScope::Page(0), m)));
        assert_eq!(
            idx.mcid_to_actual_text
                .get(&(crate::structure::McidScope::Page(0), m))
                .map(|s| &**s),
            Some("expanded")
        );
    }
}

#[test]
fn test_actualtext_index_no_actualtext_yields_empty() {
    // A plain tree with no /ActualText anywhere builds an empty index.
    let mut p = StructElem::new(StructType::P);
    p.add_child(StructChild::MarkedContentRef {
        mcid: 0,
        page: 0,
        scope: crate::structure::McidScope::Page(0),
    });
    let mut tree = StructTreeRoot::new();
    tree.add_root_element(p);
    let idx = build_actualtext_index(&tree);
    assert!(idx.is_empty());
    assert!(idx.mcid_to_actual_text.is_empty());
    assert!(idx.covered_mcids.is_empty());
}

#[test]
fn test_actualtext_index_empty_actualtext_is_ignored() {
    // An empty /ActualText string MUST be ignored: a producer that
    // wrote it likely means "no replacement".
    let mut span = StructElem::new(StructType::Span);
    span.actual_text = Some(String::new());
    span.add_child(StructChild::MarkedContentRef {
        mcid: 0,
        page: 0,
        scope: crate::structure::McidScope::Page(0),
    });
    let mut tree = StructTreeRoot::new();
    tree.add_root_element(span);
    let idx = build_actualtext_index(&tree);
    assert!(idx.is_empty());
}

#[test]
fn test_actualtext_index_no_descendant_mcid_drops_scope() {
    // /ActualText with no descendant MCID has nothing to attach
    // to and contributes no entries.
    let mut span = StructElem::new(StructType::Span);
    span.actual_text = Some("ghost".to_string());
    let mut tree = StructTreeRoot::new();
    tree.add_root_element(span);
    let idx = build_actualtext_index(&tree);
    assert!(idx.is_empty());
}

#[test]
fn test_actualtext_index_figure_with_actualtext() {
    // Figure /ActualText "logo text". Same shape as a Span.
    let mut fig = StructElem::new(StructType::Figure);
    fig.actual_text = Some("logo text".to_string());
    fig.add_child(StructChild::MarkedContentRef {
        mcid: 4,
        page: 2,
        scope: crate::structure::McidScope::Page(2),
    });
    let mut tree = StructTreeRoot::new();
    tree.add_root_element(fig);
    let idx = build_actualtext_index(&tree);
    assert_eq!(
        idx.mcid_to_actual_text
            .get(&(crate::structure::McidScope::Page(2), 4))
            .map(|s| &**s),
        Some("logo text")
    );
}

#[test]
fn test_actualtext_index_cross_page_mcid_collision() {
    // CRITICAL-2 shape: page 0 has /H1 /ActualText "Heading" /K MCID 0
    // (covered); page 1 has a plain /P /K MCID 0 (NOT covered).
    // The (page, mcid) keying must keep them independent.
    let mut h1 = StructElem::new(StructType::H1);
    h1.actual_text = Some("Heading".to_string());
    h1.add_child(StructChild::MarkedContentRef {
        mcid: 0,
        page: 0,
        scope: crate::structure::McidScope::Page(0),
    });
    let mut p = StructElem::new(StructType::P);
    p.add_child(StructChild::MarkedContentRef {
        mcid: 0,
        page: 1,
        scope: crate::structure::McidScope::Page(1),
    });

    let mut doc = StructElem::new(StructType::Document);
    doc.add_child(StructChild::StructElem(Box::new(h1)));
    doc.add_child(StructChild::StructElem(Box::new(p)));
    let mut tree = StructTreeRoot::new();
    tree.add_root_element(doc);

    let idx = build_actualtext_index(&tree);
    assert!(idx
        .covered_mcids
        .contains(&(crate::structure::McidScope::Page(0), 0)));
    // Page-1 MCID 0 is NOT covered: it belongs to a plain /P with
    // no /ActualText.
    assert!(!idx
        .covered_mcids
        .contains(&(crate::structure::McidScope::Page(1), 0)));
    assert!(!idx
        .suppress_only
        .contains(&(crate::structure::McidScope::Page(1), 0)));
    assert_eq!(
        idx.mcid_to_actual_text
            .get(&(crate::structure::McidScope::Page(0), 0))
            .map(|s| &**s),
        Some("Heading")
    );
}

// ============================================================================
// McidScope (ISO 32000-1:2008 §14.7.4.3) — per-content-stream MCID namespaces.
//
// The earlier `(page, mcid)` keying silently merged MCIDs that
// came from distinct content streams on the same page. Per spec,
// page content / Form XObject content / Tiling Pattern content
// each define their own MCID namespace. These tests lock in that
// the builder keeps them apart.
// ============================================================================

/// The canonical bug shape: two Form XObjects on the same page,
/// both emitting MCID 0, each wrapped by an ActualText-bearing
/// StructElem. The pre-fix `(page, mcid)` keying would have
/// collapsed them onto `(0, 0) → "Y"` (last-writer-wins). The
/// fix keys by `(McidScope::Form(form_ref), mcid)` and keeps
/// both replacements distinct.
#[test]
fn two_forms_with_same_mcid_on_same_page_do_not_collide() {
    let form_a = crate::object::ObjectRef::new(100, 0);
    let form_b = crate::object::ObjectRef::new(101, 0);

    let mut span_a = StructElem::new(StructType::Span);
    span_a.actual_text = Some("X".to_string());
    span_a.add_child(StructChild::MarkedContentRef {
        mcid: 0,
        page: 0,
        scope: crate::structure::McidScope::Form(form_a),
    });

    let mut span_b = StructElem::new(StructType::Span);
    span_b.actual_text = Some("Y".to_string());
    span_b.add_child(StructChild::MarkedContentRef {
        mcid: 0,
        page: 0,
        scope: crate::structure::McidScope::Form(form_b),
    });

    let mut doc = StructElem::new(StructType::Document);
    doc.add_child(StructChild::StructElem(Box::new(span_a)));
    doc.add_child(StructChild::StructElem(Box::new(span_b)));
    let mut tree = StructTreeRoot::new();
    tree.add_root_element(doc);

    let idx = build_actualtext_index(&tree);

    // Both keys present.
    let key_a = (crate::structure::McidScope::Form(form_a), 0);
    let key_b = (crate::structure::McidScope::Form(form_b), 0);
    assert!(idx.covered_mcids.contains(&key_a));
    assert!(idx.covered_mcids.contains(&key_b));

    // Each form's replacement preserved — pre-fix, the second
    // overwrote the first.
    assert_eq!(idx.mcid_to_actual_text.get(&key_a).map(|s| &**s), Some("X"));
    assert_eq!(idx.mcid_to_actual_text.get(&key_b).map(|s| &**s), Some("Y"));
}

/// Form-scoped MCID lookup uses `McidScope::Form` regardless of
/// the page number recorded on the MCR (`/Pg`) — the form's
/// content stream is the namespace.
#[test]
fn actualtext_with_stm_form_resolves_to_form_scope() {
    let form_ref = crate::object::ObjectRef::new(42, 0);
    let mut span = StructElem::new(StructType::Span);
    span.actual_text = Some("alt".to_string());
    span.add_child(StructChild::MarkedContentRef {
        mcid: 3,
        page: 0,
        scope: crate::structure::McidScope::Form(form_ref),
    });
    let mut tree = StructTreeRoot::new();
    tree.add_root_element(span);

    let idx = build_actualtext_index(&tree);
    let key = (crate::structure::McidScope::Form(form_ref), 3);
    assert!(idx.covered_mcids.contains(&key));
    assert_eq!(idx.mcid_to_actual_text.get(&key).map(|s| &**s), Some("alt"));
    // Page-scoped lookup with the same MCID MUST miss — the keys
    // are different namespaces.
    assert!(!idx
        .covered_mcids
        .contains(&(crate::structure::McidScope::Page(0), 3)));
}

/// Same as above but for Tiling Patterns (§8.7.3.3 + §14.7.4.3).
#[test]
fn actualtext_with_stm_pattern_resolves_to_pattern_scope() {
    let pattern_ref = crate::object::ObjectRef::new(7, 0);
    let mut span = StructElem::new(StructType::Span);
    span.actual_text = Some("dec".to_string());
    span.add_child(StructChild::MarkedContentRef {
        mcid: 1,
        page: 0,
        scope: crate::structure::McidScope::Pattern(pattern_ref),
    });
    let mut tree = StructTreeRoot::new();
    tree.add_root_element(span);

    let idx = build_actualtext_index(&tree);
    let key = (crate::structure::McidScope::Pattern(pattern_ref), 1);
    assert!(idx.covered_mcids.contains(&key));
    assert_eq!(idx.mcid_to_actual_text.get(&key).map(|s| &**s), Some("dec"));
}

/// Two Tiling Patterns on the same page emit MCID 0 in their
/// own streams — the index keeps them distinct.
#[test]
fn pattern_with_actualtext_keys_under_pattern_scope() {
    let pat_a = crate::object::ObjectRef::new(70, 0);
    let pat_b = crate::object::ObjectRef::new(71, 0);

    let mut span_a = StructElem::new(StructType::Span);
    span_a.actual_text = Some("alpha".to_string());
    span_a.add_child(StructChild::MarkedContentRef {
        mcid: 0,
        page: 0,
        scope: crate::structure::McidScope::Pattern(pat_a),
    });

    let mut span_b = StructElem::new(StructType::Span);
    span_b.actual_text = Some("beta".to_string());
    span_b.add_child(StructChild::MarkedContentRef {
        mcid: 0,
        page: 0,
        scope: crate::structure::McidScope::Pattern(pat_b),
    });

    let mut doc = StructElem::new(StructType::Document);
    doc.add_child(StructChild::StructElem(Box::new(span_a)));
    doc.add_child(StructChild::StructElem(Box::new(span_b)));
    let mut tree = StructTreeRoot::new();
    tree.add_root_element(doc);

    let idx = build_actualtext_index(&tree);
    let ka = (crate::structure::McidScope::Pattern(pat_a), 0);
    let kb = (crate::structure::McidScope::Pattern(pat_b), 0);
    assert_eq!(idx.mcid_to_actual_text.get(&ka).map(|s| &**s), Some("alpha"));
    assert_eq!(idx.mcid_to_actual_text.get(&kb).map(|s| &**s), Some("beta"));
}

/// When the MCR omits `/Stm` (the parser hands the builder a
/// `McidScope::Page(p)`), the page namespace is used.
#[test]
fn actualtext_without_stm_falls_back_to_page_scope() {
    let mut span = StructElem::new(StructType::Span);
    span.actual_text = Some("plain".to_string());
    span.add_child(StructChild::MarkedContentRef {
        mcid: 5,
        page: 2,
        scope: crate::structure::McidScope::Page(2),
    });
    let mut tree = StructTreeRoot::new();
    tree.add_root_element(span);

    let idx = build_actualtext_index(&tree);
    let key = (crate::structure::McidScope::Page(2), 5);
    assert!(idx.covered_mcids.contains(&key));
    assert_eq!(idx.mcid_to_actual_text.get(&key).map(|s| &**s), Some("plain"));
}

/// Robustness: a malformed parent_tree / cycle should not panic
/// the builder. Tests the no-MCR case (the rest of the builder
/// is exercised by other tests).
#[test]
fn malformed_mcr_dict_does_not_panic_in_builder() {
    // No descendants at all — drops the scope, returns empty index.
    let mut span = StructElem::new(StructType::Span);
    span.actual_text = Some("ghost".to_string());
    let mut tree = StructTreeRoot::new();
    tree.add_root_element(span);
    let idx = build_actualtext_index(&tree);
    assert!(idx.is_empty());
}

/// Mixed scopes under one ActualText: Page-scoped descendants
/// follow the cross-page first-page rule; Form-scoped descendants
/// emit at every covered key (each form is its own namespace).
#[test]
fn mixed_scopes_under_one_actualtext_use_per_namespace_rules() {
    let form_ref = crate::object::ObjectRef::new(50, 0);
    let mut outer = StructElem::new(StructType::Span);
    outer.actual_text = Some("alt".to_string());
    // Page-scoped, page 0: this is the "first page" → emits.
    outer.add_child(StructChild::MarkedContentRef {
        mcid: 0,
        page: 0,
        scope: crate::structure::McidScope::Page(0),
    });
    // Page-scoped, page 1: not the first page → suppress-only.
    outer.add_child(StructChild::MarkedContentRef {
        mcid: 1,
        page: 1,
        scope: crate::structure::McidScope::Page(1),
    });
    // Form-scoped: independent namespace, emits regardless of
    // page-scope first-page logic.
    outer.add_child(StructChild::MarkedContentRef {
        mcid: 0,
        page: 0,
        scope: crate::structure::McidScope::Form(form_ref),
    });
    let mut tree = StructTreeRoot::new();
    tree.add_root_element(outer);

    let idx = build_actualtext_index(&tree);

    let page0 = (crate::structure::McidScope::Page(0), 0);
    let page1 = (crate::structure::McidScope::Page(1), 1);
    let formk = (crate::structure::McidScope::Form(form_ref), 0);

    // Page-scope first-page emits.
    assert_eq!(idx.mcid_to_actual_text.get(&page0).map(|s| &**s), Some("alt"));
    // Page-scope non-first-page is suppress-only.
    assert!(idx.suppress_only.contains(&page1));
    assert!(!idx.mcid_to_actual_text.contains_key(&page1));
    // Form-scope emits independently of the page-first-page rule.
    assert_eq!(idx.mcid_to_actual_text.get(&formk).map(|s| &**s), Some("alt"));
}
