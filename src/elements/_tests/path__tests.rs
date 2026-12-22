/// Rules drawn as one path of several `m … l` subpaths come apart into
/// one line each; a single subpath and a curved path stay whole.
#[test]
fn test_a_path_of_several_straight_subpaths_comes_apart_into_its_pieces() {
    let mut grid = PathContent::line(0.0, 0.0, 100.0, 0.0);
    grid.operations = vec![
        PathOperation::MoveTo(0.0, 0.0),
        PathOperation::LineTo(100.0, 0.0),
        PathOperation::MoveTo(0.0, 20.0),
        PathOperation::LineTo(100.0, 20.0),
        PathOperation::MoveTo(50.0, 0.0),
        PathOperation::LineTo(50.0, 20.0),
    ];
    grid.bbox = Rect::new(0.0, 0.0, 100.0, 20.0);
    let pieces = grid.straight_pieces().expect("three rules");
    assert_eq!(pieces.len(), 3);
    assert!(pieces[0].is_horizontal_line(1.0) && pieces[1].is_horizontal_line(1.0));
    assert!(pieces[2].is_vertical_line(1.0));
    assert_eq!(pieces[2].bbox, Rect::new(50.0, 0.0, 0.0, 20.0));
    assert!(PathContent::line(0.0, 0.0, 10.0, 0.0)
        .straight_pieces()
        .is_none());
    let mut curved = grid.clone();
    curved
        .operations
        .push(PathOperation::CurveTo(0.0, 0.0, 1.0, 1.0, 2.0, 2.0));
    assert!(curved.straight_pieces().is_none());
    // Diagonal segments are no rules; filled quads are boxes.
    let mut hatch = grid.clone();
    hatch.operations = vec![
        PathOperation::MoveTo(0.0, 0.0),
        PathOperation::LineTo(10.0, 10.0),
        PathOperation::MoveTo(10.0, 0.0),
        PathOperation::LineTo(20.0, 10.0),
        PathOperation::MoveTo(0.0, 30.0),
        PathOperation::LineTo(40.0, 30.0),
    ];
    let rules = hatch.straight_pieces();
    assert!(rules.is_none(), "one rule is not several pieces: {rules:?}");
    let mut shading = grid.clone();
    shading.stroke_color = None;
    shading.fill_color = Some(crate::model::Color::black());
    shading.operations = vec![
        PathOperation::MoveTo(0.0, 0.0),
        PathOperation::LineTo(50.0, 0.0),
        PathOperation::LineTo(50.0, 12.0),
        PathOperation::LineTo(0.0, 12.0),
        PathOperation::ClosePath,
        PathOperation::MoveTo(60.0, 0.0),
        PathOperation::LineTo(90.0, 0.0),
        PathOperation::LineTo(90.0, 12.0),
        PathOperation::LineTo(60.0, 12.0),
        PathOperation::ClosePath,
    ];
    let boxes = shading.straight_pieces().expect("two boxes");
    assert_eq!(boxes.len(), 2);
    assert!(boxes.iter().all(|b| b.is_rectangle()));
    assert_eq!(boxes[1].bbox, Rect::new(60.0, 0.0, 30.0, 12.0));
    // A path of more segments than any table draws stays whole.
    let mut drawing = grid.clone();
    drawing.operations = (0..=MAX_STRAIGHT_PIECES)
        .map(|i| {
            if i % 2 == 0 {
                PathOperation::MoveTo(i as f32, 0.0)
            } else {
                PathOperation::LineTo(i as f32, 5.0)
            }
        })
        .collect();
    assert!(drawing.straight_pieces().is_none());
}

use super::*;

#[test]
fn test_path_from_operations() {
    let ops = vec![
        PathOperation::MoveTo(10.0, 10.0),
        PathOperation::LineTo(50.0, 10.0),
        PathOperation::LineTo(50.0, 50.0),
        PathOperation::LineTo(10.0, 50.0),
        PathOperation::ClosePath,
    ];

    let path = PathContent::from_operations(ops);

    assert_eq!(path.bbox.x, 10.0);
    assert_eq!(path.bbox.y, 10.0);
    assert_eq!(path.bbox.width, 40.0);
    assert_eq!(path.bbox.height, 40.0);
}

#[test]
fn test_compute_bbox_from_rectangle() {
    let ops = vec![PathOperation::Rectangle(20.0, 30.0, 100.0, 50.0)];
    let path = PathContent::from_operations(ops);

    assert_eq!(path.bbox.x, 20.0);
    assert_eq!(path.bbox.y, 30.0);
    assert_eq!(path.bbox.width, 100.0);
    assert_eq!(path.bbox.height, 50.0);
}

// === to_points ===
