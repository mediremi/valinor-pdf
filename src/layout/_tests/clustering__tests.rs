use super::*;

#[test]
fn test_cluster_chars_empty() {
    let chars = vec![];
    let clusters = cluster_chars_into_words(&chars, 8.0);
    assert_eq!(clusters.len(), 0);
}
