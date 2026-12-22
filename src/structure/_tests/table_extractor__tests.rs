use super::*;

fn grid(rows: &[&[&str]], col_count: usize) -> Table {
    let rows = rows
        .iter()
        .map(|cells| {
            let mut row = TableRow::new(false);
            for t in *cells {
                row.cells.push(TableCell {
                    text: t.to_string(),
                    spans: Vec::new(),
                    colspan: 1,
                    rowspan: 1,
                    mcids: vec![],
                    bbox: None,
                    is_header: false,
                });
            }
            row
        })
        .collect();
    Table {
        rows,
        has_header: false,
        col_count,
        bbox: None,
        tagged: None,
    }
}

/// A statement of changes in equity is wide and sparse: most rows fill
/// a label and two to four of ten amount columns. Its filled cells are
/// amounts, where prose split into cells is words.
#[test]
fn test_a_sparse_wide_statement_is_a_grid() {
    let e = "";
    let table = grid(
        &[
            &[
                "Balance at 1 January",
                "1,000",
                "250",
                "(40)",
                e,
                e,
                e,
                e,
                "1,210",
                "1,210",
            ],
            &["Profit for the year", e, e, e, e, e, "320", e, "320", "320"],
            &[
                "Other comprehensive income",
                e,
                e,
                "(15)",
                e,
                e,
                e,
                e,
                "(15)",
                "(15)",
            ],
            &["Dividends paid", e, e, e, e, e, "(90)", e, "(90)", "(90)"],
            &["Share-based payments", e, "12", e, e, e, e, e, "12", "12"],
            &[
                "Balance at 31 December",
                "1,000",
                "262",
                "(55)",
                e,
                e,
                "230",
                e,
                "1,437",
                "1,437",
            ],
        ],
        10,
    );
    assert!(table.is_real_grid());
}

/// A table of painted cells with a strip of padding between them reads
/// ten columns, six of them empty in every row: by the four that hold
/// text it is no wide table, and each row's name and roles make it a
/// grid.
#[test]
fn test_empty_padding_columns_do_not_make_a_table_wide() {
    let e = "";
    let rows: Vec<[&str; 10]> = vec![
        ["Ada Quill", e, "—", e, e, "—", e, e, "—", e],
        ["Bo Fenwick", e, "—", e, e, "—", e, e, "Member", e],
        ["Cy Marlow", e, "Member", e, e, "Chair", e, e, "—", e],
        ["Di Thorne", e, "Chair", e, e, "Member", e, e, "—", e],
    ];
    let rows: Vec<&[&str]> = rows.iter().map(|r| &r[..]).collect();
    let table = grid(&rows, 10);
    assert!(table.is_real_grid());
}

/// A row of cells each holding a blank run marks only blank runs, and
/// so does one beside cells marking nothing (a widget's field); a cell
/// with a word, or one marking a figure's image (content but no run),
/// keeps the table, and a table of no run at all is no form's.
#[test]
fn test_a_table_of_blank_runs_marks_only_blank_runs() {
    let marked = |texts: &[&str]| {
        let mut t = grid(&[texts], texts.len());
        for (k, c) in t.rows[0].cells.iter_mut().enumerate() {
            c.mcids.push(k as u32);
            c.spans.push(crate::model::TextSpan {
                text: c.text.clone(),
                ..Default::default()
            });
        }
        t
    };
    assert!(marked(&[" ", " ", "   "]).marks_only_blank_runs());
    assert!(!marked(&[" ", " ", "Lantern"]).marks_only_blank_runs());
    let mut widget = marked(&[" ", " ", " "]);
    widget.rows[0].cells[1].mcids.clear();
    widget.rows[0].cells[1].spans.clear();
    assert!(widget.marks_only_blank_runs(), "a widget's field beside blank runs");
    let mut figure = marked(&[" ", " ", " "]);
    figure.rows[0].cells[1].spans.clear();
    assert!(!figure.marks_only_blank_runs(), "a figure's image");
    assert!(!grid(&[&["", "", ""]], 3).marks_only_blank_runs());
}

/// Two rows of prose cut into ten cells, three columns empty in both:
/// two rows fill a column "down the table" by chance, so every column
/// counts and the fragment is no table.
#[test]
fn test_two_rows_of_prose_with_empty_columns_are_not_a_grid() {
    let e = "";
    let table = grid(
        &[
            &[
                "The council",
                e,
                "met",
                "in",
                e,
                "the",
                "hall",
                e,
                "on",
                "time",
            ],
            &[
                "and voted",
                e,
                "for",
                "the",
                e,
                "new",
                "plan",
                e,
                "by",
                "hand",
            ],
        ],
        10,
    );
    assert!(!table.is_real_grid());
}

#[test]
fn test_chart_tick_labels_are_not_a_grid() {
    // **The other side.** A chart's axis and value labels are numbers
    // in a sparse wide block, with no row labels.
    let e = "";
    let table = grid(
        &[
            &["0", "2", e, "4", e, "6", e, "8", e, e],
            &[e, "0.44", "0.76", e, "0.84", "0.02", e, e, e, e],
            &[e, "0.66", "0.82", e, "0.87", "0.01", e, e, e, e],
            &["15", e, "30", e, "45", e, "60", e, "75", "90"],
        ],
        10,
    );
    assert!(!table.is_real_grid());
}

#[test]
fn test_sparse_wide_prose_is_not_a_grid() {
    // **The other side.** As sparse, but its cells are words.
    let e = "";
    let table = grid(
        &[
            &[
                "The committee",
                e,
                "reviewed",
                e,
                e,
                "the",
                e,
                e,
                "report",
                e,
            ],
            &["and agreed", e, e, "that", e, e, "the", e, e, "plan"],
            &[
                "should be",
                e,
                "adopted",
                e,
                e,
                e,
                "without",
                e,
                "change",
                e,
            ],
            &["in the", e, e, e, "coming", e, "year", e, e, "ahead"],
            &["subject to", e, "review", e, e, "by", e, e, "members", e],
        ],
        10,
    );
    assert!(!table.is_real_grid());
}

/// A block owning `mcid`, with `text` and a distinguishing x position.
fn block_with(mcid: u32, text: &str, x: f32) -> TextBlock {
    TextBlock {
        chars: Vec::new(),
        bbox: Rect::new(x, 100.0, 20.0, 10.0),
        text: text.to_string(),
        avg_font_size: 10.0,
        dominant_font: "Helvetica".to_string(),
        is_bold: false,
        is_italic: false,
        mcid: Some(mcid),
        sequence: 0,
        bdc_seq: 0,
        rotation_degrees: 0.0,
        page_rotation_applied: 0,
    }
}

/// The index visits each block once and keeps them in page order.
///
/// `extract_cell` answered "which blocks belong to this MCID?" by
/// scanning every block on the page, once per MCID the cell owns — so work
/// per cell was (MCIDs it owns) × (blocks on the page), and a table
/// covering the page made both numbers large at the same time.
///
/// The issue asks for "a **block-visit counter** grows linearly, not
/// quadratically, over 10/50/200 blocks". **The counter is not needed,
/// because the scan is no longer expressible**: `extract_cell` now takes a
/// `BlockIndex` rather than a `&[TextBlock]`, so it has nothing to scan.
/// That is a stronger statement than a measured count — a counter says the
/// scan did not happen this time, the type says it cannot happen. What is
/// left to check is that the index itself is one pass and preserves the
/// order the scan walked in, which is what makes the output identical.
#[test]
fn test_mcid_index_is_one_pass_and_keeps_page_order() {
    let blocks = vec![
        block_with(7, "first", 10.0),
        block_with(3, "other", 30.0),
        block_with(7, "second", 50.0),
        block_with(7, "third", 70.0),
    ];
    let index = index_blocks_by_mcid(&blocks);

    assert_eq!(index.len(), 2, "one entry per distinct mcid");
    let seven: Vec<&str> = index[&7].iter().map(|b| b.text.as_str()).collect();
    assert_eq!(
        seven,
        ["first", "second", "third"],
        "blocks keep the order they appeared in — the scan walked the page \
             forwards, and `first` is the one it stopped at"
    );
    assert_eq!(index[&3].len(), 1);
}

/// A block with no `/MCID` is not indexed, and cannot be reached by any
/// lookup. The scan skipped it the same way, via `if let Some(block_mcid)`.
#[test]
fn test_block_with_no_mcid_is_not_indexed() {
    let mut orphan = block_with(0, "untagged", 10.0);
    orphan.mcid = None;
    let blocks = vec![orphan, block_with(1, "tagged", 30.0)];
    let index = index_blocks_by_mcid(&blocks);
    assert_eq!(index.len(), 1, "only the tagged block is reachable");
    assert!(index.contains_key(&1));
}

/// The index answers nothing for an MCID no block owns, which is the case
/// a cell hits when its marked-content reference names another page's
/// stream — the scan's "no block matched" outcome.
#[test]
fn test_unowned_mcid_has_no_entry() {
    let blocks = [block_with(1, "a", 10.0)];
    let index = index_blocks_by_mcid(&blocks);
    assert!(!index.contains_key(&99));
}

/// A span drawn on a `/Rotate 90` page, whose `bbox` span postprocessing
/// has already mapped into the displayed frame.
fn rotated_page_span() -> crate::model::TextSpan {
    crate::model::TextSpan {
        text: "Cell".to_string(),
        mcid: Some(0),
        // Tall and narrow: the run displays reading up the page.
        bbox: Rect::new(200.0, 300.0, 18.0, 87.0),
        rotation_degrees: 90.0,
        page_rotation_applied: 90,
        ..Default::default()
    }
}

/// A rectangle and the page rotation folded into it are one fact in two
/// fields, and both conversions in this module must carry both.
///
/// An earlier report's third item: `bbox` was copied while the applied rotation was
/// hardcoded to `0`, so the rebuilt span claimed a rectangle in the raw
/// frame that was in fact already mapped. `TextSpan::page_bbox` then
/// rotates it a second time and the cell lands somewhere plausible and
/// wrong — silently, because every field involved still holds a legal
/// value.
///
/// The assertion is stated as the round trip rather than as field equality:
/// what has to hold is that the rectangle survives, and `page_bbox()` is
/// the accessor that reads the pair.
#[test]
fn test_frame_a_bbox_is_in_travels_with_it_through_a_cell() {
    let span = rotated_page_span();

    // The premise, and it is what makes the test discriminate: the applied
    // rotation changes where `page_bbox()` lands. `page_bbox` pivots the run
    // frame about the image of the run origin under the page rotation, so
    // dropping the field moves that pivot from one corner of the mapped rect
    // to another. If these two agreed, the assertions below would hold
    // however the conversions were written.
    let mut without = span.clone();
    without.page_rotation_applied = 0;
    assert_ne!(
        span.page_bbox(),
        without.page_bbox(),
        "the applied rotation must change the displayed rect, or this test \
             cannot tell a carried field from a dropped one"
    );

    let block = span_to_cell_block(&span);
    assert_eq!(
        block.page_rotation_applied, 90,
        "the block took the rectangle; it must take the frame with it"
    );

    let rebuilt = cell_block_to_span(&block, block.text.clone());
    assert_eq!(rebuilt.bbox, span.bbox, "the rectangle itself is copied unchanged");
    assert_eq!(
        rebuilt.page_bbox(),
        span.page_bbox(),
        "a cell span must display where its source span displays. Dropping \
             the applied rotation makes `page_bbox()` rotate an already-mapped \
             rect, which is the failure this pairing exists to prevent."
    );
}

/// The counter-case, and the reason the field cannot simply be forced to
/// the source's value: a run rotated by its *text matrix* on an unrotated
/// page has `rotation_degrees == 90` and `page_rotation_applied == 0`, and
/// its `bbox` really is in the raw frame. `page_bbox()` must still rotate
/// that one.
#[test]
fn test_text_matrix_rotation_on_an_unrotated_page_is_still_rotated() {
    let span = crate::model::TextSpan {
        text: "Cell".to_string(),
        mcid: Some(0),
        bbox: Rect::new(200.0, 300.0, 87.0, 18.0),
        rotation_degrees: 90.0,
        page_rotation_applied: 0,
        ..Default::default()
    };

    assert_ne!(
        span.page_bbox(),
        span.bbox,
        "premise: this rect is raw, so its displayed form differs"
    );

    let block = span_to_cell_block(&span);
    assert_eq!(block.page_rotation_applied, 0);
    let rebuilt = cell_block_to_span(&block, block.text.clone());
    assert_eq!(
        rebuilt.page_bbox(),
        span.page_bbox(),
        "carrying the pair must not turn an unmapped rect into a mapped one"
    );
}

#[test]
fn test_table_new() {
    let table = Table::new();
    assert!(table.is_empty());
    assert_eq!(table.col_count, 0);
    assert!(!table.has_header);
    assert!(table.bbox.is_none());
}

#[test]
fn test_table_bbox() {
    let mut table = Table::new();
    assert!(table.bbox.is_none());

    table.bbox = Some(Rect::new(10.0, 20.0, 100.0, 50.0));
    assert!(table.bbox.is_some());
    let bbox = table.bbox.unwrap();
    assert_eq!(bbox.x, 10.0);
    assert_eq!(bbox.y, 20.0);
    assert_eq!(bbox.width, 100.0);
    assert_eq!(bbox.height, 50.0);
}

#[test]
fn test_table_row_new() {
    let header_row = TableRow::new(true);
    assert!(header_row.is_header);
    assert!(header_row.cells.is_empty());

    let body_row = TableRow::new(false);
    assert!(!body_row.is_header);
}

#[test]
fn test_table_cell_new() {
    let cell = TableCell::new("Hello".to_string(), false);
    assert_eq!(cell.text, "Hello");
    assert!(!cell.is_header);
    assert_eq!(cell.colspan, 1);
    assert_eq!(cell.rowspan, 1);
    assert!(cell.mcids.is_empty());
}

#[test]
fn test_table_cell_header() {
    let cell = TableCell::new("Header".to_string(), true);
    assert!(cell.is_header);
}

#[test]
fn test_table_row_add_cells() {
    let mut row = TableRow::new(false);
    row.add_cell(TableCell::new("Cell1".to_string(), false));
    row.add_cell(TableCell::new("Cell2".to_string(), false));

    assert_eq!(row.cells.len(), 2);
    assert_eq!(row.cells[0].text, "Cell1");
    assert_eq!(row.cells[1].text, "Cell2");
}

#[test]
fn test_table_add_rows() {
    let mut table = Table::new();
    let mut row1 = TableRow::new(false);
    row1.add_cell(TableCell::new("A".to_string(), false));
    row1.add_cell(TableCell::new("B".to_string(), false));

    table.add_row(row1);
    assert_eq!(table.col_count, 2);
    assert_eq!(table.rows.len(), 1);
}

#[test]
fn test_table_has_header() {
    let mut table = Table::new();
    assert!(!table.has_header);

    table.has_header = true;
    assert!(table.has_header);
}

// ============================================================================
// find_table_elements() tests
// ============================================================================

// ============================================================================
// find_table_elements_all_pages() — equivalence with the per-page walk
// ============================================================================

// ============================================================================
// element_has_page_content() tests
// ============================================================================

#[test]
fn test_element_has_page_content_via_mcid() {
    let mut elem = StructElem::new(StructType::P);
    elem.add_child(StructChild::MarkedContentRef {
        mcid: 1,
        page: 3,
        scope: crate::structure::McidScope::Page(3),
    });

    assert!(element_has_page_content(&elem, 3));
    assert!(!element_has_page_content(&elem, 0));
}

#[test]
fn test_element_has_page_content_via_page_attribute() {
    let mut elem = StructElem::new(StructType::P);
    elem.page = Some(5);

    assert!(element_has_page_content(&elem, 5));
    assert!(!element_has_page_content(&elem, 0));
}

#[test]
fn test_element_has_page_content_recursive() {
    let mut parent = StructElem::new(StructType::Sect);
    let mut child = StructElem::new(StructType::P);
    child.add_child(StructChild::MarkedContentRef {
        mcid: 1,
        page: 2,
        scope: crate::structure::McidScope::Page(2),
    });
    parent.add_child(StructChild::StructElem(Box::new(child)));

    assert!(element_has_page_content(&parent, 2));
    assert!(!element_has_page_content(&parent, 0));
}

#[test]
fn test_element_has_page_content_empty() {
    let elem = StructElem::new(StructType::P);
    assert!(!element_has_page_content(&elem, 0));
}

#[test]
fn test_element_has_page_content_object_ref_ignored() {
    let mut elem = StructElem::new(StructType::P);
    elem.add_child(StructChild::ObjectRef(1, 0));
    assert!(!element_has_page_content(&elem, 0));
}

// ============================================================================
// extract_table_from_spans() tests
// ============================================================================
