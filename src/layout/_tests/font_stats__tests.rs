use super::*;

/// The body size is the size most characters are set in, whatever the
/// count of runs, and a tie goes to the larger size.
#[test]
fn test_the_body_size_is_the_size_most_characters_are_set_in() {
    let mut mass = SizeMass::default();
    for _ in 0..5 {
        mass.add(14.0, 7);
    }
    for _ in 0..3 {
        mass.add(10.0, 40);
    }
    assert_eq!(mass.body_size(), Some(10.0));
    let mut tie = SizeMass::default();
    tie.add(8.0, 6);
    tie.add(10.0, 6);
    assert_eq!(tie.body_size(), Some(10.0));
    assert_eq!(SizeMass::default().body_size(), None);
}
