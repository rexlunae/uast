use uast_semantic::bridge::BridgeSide;

/// What an `extern` block of a bridge says of everything inside it.
pub(crate) struct BridgeBlock {
    /// The side that defines what the block declares.
    pub side: BridgeSide,
    /// The namespace of its items that name none of their own.
    pub namespace: Vec<String>,
    /// The condition the block is under, with the bridge's.
    pub condition: Option<String>,
    /// The block's type, when it declares exactly one: the type `&self`
    /// stands for in its functions.
    pub sole_type: Option<String>,
}
