use super::*;

#[test]
fn test_adaptive_threshold_config_defaults() {
    let config = AdaptiveThresholdConfig::default();
    assert_eq!(config.median_multiplier, 1.5);
    assert_eq!(config.min_threshold_pt, 0.05);
    // Phase 7 FIX: max_threshold_pt was increased from 1.0 to 100.0
    // to allow computed thresholds for documents with larger word spacing
    assert_eq!(config.max_threshold_pt, 100.0);
    assert!(!config.use_iqr);
    assert_eq!(config.min_samples, 10);
}
