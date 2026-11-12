use super::*;

/// What a fragment variable matched: one match, or (inside a repetition)
/// a match for each time round.
#[derive(Debug, Clone)]
pub(super) enum Bound {
    One(Vec<Tree>),
    Many(Vec<Bound>),
}
