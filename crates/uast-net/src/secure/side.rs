/// Which hello a TLS extension block is in, since some extensions —
/// supported versions, key shares — are written differently in each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Side {
    /// A ClientHello.
    Client,
    /// A ServerHello or HelloRetryRequest.
    Server,
}
