use super::{ProcessorFeature, ProcessorKind};

/// One row of the processor registry: a processor's name, the instruction set it
/// executes, and what it adds to the processor it builds on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ProcessorRecord {
    /// The canonical name, as the toolchains spell it (`x86-64-v3`, `armv8.2-a`,
    /// `sm_90a`, `gfx1100`).
    pub name: &'static str,
    /// What it is or what the vendor calls it.
    pub title: &'static str,
    /// The instruction set it executes, by its registered name.
    pub isa: &'static str,
    /// What the name names.
    pub kind: ProcessorKind,
    /// The processor this one has every feature of, if the registry records one.
    pub base: Option<&'static str>,
    /// The features it adds to its base, as LLVM names them (`avx2`, `lse`, `sve2`).
    pub features: &'static [ProcessorFeature],
}

impl ProcessorRecord {
    /// A row with no base and no features of its own; the builder methods add them.
    pub(crate) const fn new(
        name: &'static str,
        title: &'static str,
        isa: &'static str,
        kind: ProcessorKind,
    ) -> Self {
        Self {
            name,
            title,
            isa,
            kind,
            base: None,
            features: &[],
        }
    }

    pub(crate) const fn base(mut self, base: &'static str) -> Self {
        self.base = Some(base);
        self
    }

    pub(crate) const fn features(mut self, features: &'static [ProcessorFeature]) -> Self {
        self.features = features;
        self
    }
}
