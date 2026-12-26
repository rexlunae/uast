use crate::{PlatformGap, PlatformGraph};

/// A build evaluated for its platforms: the graphs that evaluate and the
/// platforms the build names that are not translated, with why.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlatformBuilds {
    /// The build graph of each platform it evaluates for.
    pub graphs: Vec<PlatformGraph>,
    /// The platforms the build names that are not translated, each with why.
    pub not_translated: Vec<PlatformGap>,
}
