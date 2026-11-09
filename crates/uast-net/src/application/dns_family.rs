use uast_core::GrammarName;

/// The protocols written in DNS's message format, which differ in their
/// flags, their class's top bit and their names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DnsFamily {
    /// DNS itself.
    Dns,
    /// Multicast DNS, whose class's top bit asks for a unicast reply or
    /// flushes a cache.
    Mdns,
    /// Link-Local Multicast Name Resolution, with flags of its own.
    Llmnr,
    /// The NetBIOS name service, with its own flags and encoded names.
    NetbiosNames,
}

impl DnsFamily {
    /// The protocol's grammar.
    pub(crate) fn name(self) -> GrammarName {
        match self {
            Self::Dns => "dns",
            Self::Mdns => "mdns",
            Self::Llmnr => "llmnr",
            Self::NetbiosNames => "netbios",
        }
        .parse()
        .expect("listed")
    }
}
