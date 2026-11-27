use super::{Orthography, Spacing};

#[test]
fn spacing_is_a_policy_and_the_default_is_the_spaced_one() {
    assert!(Orthography::default().separates());
    assert!(!Orthography::unspaced().separates());
    assert_eq!(Orthography::spaced().spacing, Spacing::Space);
}
