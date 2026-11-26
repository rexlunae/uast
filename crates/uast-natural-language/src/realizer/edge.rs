/// What the last piece written wants beside the next one.
pub(crate) enum Edge {
    Start,
    Word,
    /// An opening bracket or quote: a word after it takes no space.
    Opener,
    /// A closing bracket, a comma or a full stop: no space before it, one after.
    Attached,
    /// A hyphen or a slash: no space on either side.
    Connector,
}
