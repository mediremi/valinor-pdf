use super::*;

#[test]
fn test_running_artifact_modes_read_back_from_their_names() {
    for mode in [
        RunningArtifacts::Off,
        RunningArtifacts::Lazy,
        RunningArtifacts::Document,
    ] {
        assert_eq!(mode.as_str().parse::<RunningArtifacts>().expect("mode"), mode);
        assert_eq!(mode.to_string(), mode.as_str());
    }
    assert!("Document".parse::<RunningArtifacts>().is_err());
    assert!("".parse::<RunningArtifacts>().is_err());
}

#[test]
fn test_the_default_options_look_for_running_artifacts_document_wide() {
    assert_eq!(PageReadOptions::default().running_artifacts, RunningArtifacts::Document);
}
