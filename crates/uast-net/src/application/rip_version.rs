use uast_core::GrammarName;

/// RIP for IPv4 or RIPng for IPv6, whose route entries differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RipVersion {
    /// RIP versions 1 and 2.
    Rip,
    /// RIPng.
    Ripng,
}

impl RipVersion {
    /// The protocol's grammar.
    pub(crate) fn name(self) -> GrammarName {
        match self {
            Self::Rip => "rip",
            Self::Ripng => "ripng",
        }
        .parse()
        .expect("listed")
    }
}
