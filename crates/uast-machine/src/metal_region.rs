/// One of the four regions a Metal library's header places.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum MetalRegion {
    Functions,
    PublicMetadata,
    PrivateMetadata,
    Bitcode,
}

impl MetalRegion {
    /// The regions in the order the header lists them.
    pub(crate) const ALL: [MetalRegion; 4] = [
        MetalRegion::Functions,
        MetalRegion::PublicMetadata,
        MetalRegion::PrivateMetadata,
        MetalRegion::Bitcode,
    ];

    /// The region's name, which the `name` attribute of its section carries.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            MetalRegion::Functions => "functions",
            MetalRegion::PublicMetadata => "public_metadata",
            MetalRegion::PrivateMetadata => "private_metadata",
            MetalRegion::Bitcode => "bitcode",
        }
    }

    /// Where the header gives the region's offset, then its size.
    pub(crate) const fn header_offset(self) -> usize {
        match self {
            MetalRegion::Functions => 0x18,
            MetalRegion::PublicMetadata => 0x28,
            MetalRegion::PrivateMetadata => 0x38,
            MetalRegion::Bitcode => 0x48,
        }
    }
}
