use super::*;

/// A table mode is named exactly: `off`, `ruled-only` or `full`. Any
/// other spelling is an error, as the bindings document.
#[test]
fn test_a_table_mode_is_named_exactly() {
    assert_eq!("off".parse::<TableMode>().unwrap(), TableMode::Off);
    assert_eq!("ruled-only".parse::<TableMode>().unwrap(), TableMode::RuledOnly);
    assert_eq!("full".parse::<TableMode>().unwrap(), TableMode::Full);
    for other in ["Full", " full", "ruled_only", "RULED-ONLY", ""] {
        assert!(other.parse::<TableMode>().is_err(), "{other:?} is no table mode");
    }
}

#[test]
fn test_conversion_options_default() {
    let opts = ConversionOptions::default();
    assert!(!opts.preserve_layout);
    assert!(opts.detect_headings);
    assert!(opts.extract_tables);
    assert!(!opts.include_images);
    assert_eq!(opts.image_output_dir, None);
    assert!(opts.embed_images);
    assert_eq!(
        opts.reading_order_mode,
        ReadingOrderMode::StructureTreeFirst { mcid_order: vec![] }
    );
}

#[test]
fn test_conversion_options_embed_images() {
    // Default: embed_images = true
    let opts = ConversionOptions::default();
    assert!(opts.embed_images);

    // Custom: embed_images = false
    let opts = ConversionOptions {
        embed_images: false,
        image_output_dir: Some("images/".to_string()),
        ..Default::default()
    };
    assert!(!opts.embed_images);
    assert_eq!(opts.image_output_dir, Some("images/".to_string()));
}

#[test]
fn test_conversion_options_custom() {
    let opts = ConversionOptions {
        preserve_layout: true,
        detect_headings: false,
        extract_tables: false,
        include_images: false,
        image_output_dir: Some("output/".to_string()),
        reading_order_mode: ReadingOrderMode::ColumnAware,
        bold_marker_behavior: BoldMarkerBehavior::Aggressive,
        table_detection_config: None,
        ..Default::default()
    };

    assert!(opts.preserve_layout);
    assert!(!opts.detect_headings);
    assert!(!opts.include_images);
    assert_eq!(opts.image_output_dir, Some("output/".to_string()));
    assert_eq!(opts.reading_order_mode, ReadingOrderMode::ColumnAware);
    assert_eq!(opts.bold_marker_behavior, BoldMarkerBehavior::Aggressive);
    assert!(opts.table_detection_config.is_none());
}

#[test]
fn test_reading_order_mode_equality() {
    assert_eq!(
        ReadingOrderMode::TopToBottomLeftToRight,
        ReadingOrderMode::TopToBottomLeftToRight
    );
    assert_ne!(ReadingOrderMode::TopToBottomLeftToRight, ReadingOrderMode::ColumnAware);
}

#[test]
fn test_conversion_options_clone() {
    let opts1 = ConversionOptions::default();
    let opts2 = opts1.clone();
    assert_eq!(opts1, opts2);
}

#[test]
fn test_conversion_options_debug() {
    let opts = ConversionOptions::default();
    let debug_str = format!("{:?}", opts);
    assert!(debug_str.contains("ConversionOptions"));
}

#[test]
fn test_bold_marker_behavior_default() {
    assert_eq!(BoldMarkerBehavior::default(), BoldMarkerBehavior::Conservative);
}

#[test]
fn test_bold_marker_behavior_equality() {
    assert_eq!(BoldMarkerBehavior::Conservative, BoldMarkerBehavior::Conservative);
    assert_eq!(BoldMarkerBehavior::Aggressive, BoldMarkerBehavior::Aggressive);
    assert_ne!(BoldMarkerBehavior::Conservative, BoldMarkerBehavior::Aggressive);
}

#[test]
fn test_bold_marker_behavior_copy_clone() {
    let behavior = BoldMarkerBehavior::Aggressive;
    let copied = behavior;
    assert_eq!(behavior, copied);
}

#[test]
fn test_with_default_table_detection() {
    let opts = ConversionOptions::default().with_default_table_detection();
    assert!(opts.extract_tables);
    assert!(opts.table_detection_config.is_none());
}

#[test]
fn test_with_table_detection() {
    let config = crate::structure::TableDetectionConfig::strict();
    let opts = ConversionOptions::default().with_table_detection(config);
    assert!(opts.extract_tables);
    assert!(opts.table_detection_config.is_some());
    let cfg = opts.table_detection_config.unwrap();
    assert_eq!(cfg.min_table_columns, 3);
    assert_eq!(cfg.column_tolerance, 2.0);
}

#[test]
fn test_conversion_options_default_table_config() {
    let opts = ConversionOptions::default();
    // In v0.3.16, table extraction is enabled by default
    assert!(opts.extract_tables);
    // But detection config remains None (uses internal defaults) unless customized
    assert!(opts.table_detection_config.is_none());
}

#[test]
fn test_include_images_default_false() {
    // Default should NOT include images to avoid output bloat from base64 embedding.
    // Users must explicitly opt in with include_images: true.
    let opts = ConversionOptions::default();
    assert!(
        !opts.include_images,
        "include_images should default to false to prevent bloated output"
    );
}

fn span(text: &str, x: f32, y: f32, w: f32, size: f32) -> crate::layout::text_block::TextSpan {
    crate::layout::text_block::TextSpan {
        text: text.to_string(),
        bbox: crate::geometry::Rect::new(x, y, w, size),
        font_size: size,
        ..Default::default()
    }
}
