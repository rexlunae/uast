//! The names of processors: the levels, profiles, models and generations that change
//! what an instruction set means.

use super::processor_table::PROCESSORS;
use super::{InstructionSet, MachineError, ProcessorFeature, ProcessorKind, ProcessorRecord};
use serde::{Deserialize, Deserializer, Serialize};
use std::{fmt, str::FromStr};

/// A processor: a level or profile of an instruction set (`x86-64-v3`, `armv8.2-a`)
/// or a model or GPU generation that implements one (`znver4`, `sm_90a`, `gfx1100`).
///
/// An instruction set says which language machine code is written in; a processor
/// says which part of it a program may use, so a tree can say not just "x86-64" but
/// "x86-64, znver4", and a reader can ask whether an instruction's feature is there.
/// The set is registered, as [`InstructionSet`]'s is, and its properties live in its
/// [`ProcessorRecord`]: the instruction set it executes, and the processor it builds
/// on with the features it adds. RISC-V names its processors by an extension string
/// rather than a registry; that is [`RiscvIsaString`](crate::RiscvIsaString).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(into = "String")]
pub struct Processor(&'static str);

impl Processor {
    /// Every registered processor, in registry order.
    pub fn all() -> impl Iterator<Item = Self> {
        PROCESSORS.iter().map(|record| Self(record.name))
    }

    /// The canonical name (`x86-64-v3`, `sm_90a`).
    pub const fn as_str(self) -> &'static str {
        self.0
    }

    /// The registry row.
    pub fn record(self) -> &'static ProcessorRecord {
        PROCESSORS
            .iter()
            .find(|record| record.name == self.0)
            .expect("a Processor is always registered")
    }

    /// What the name names.
    pub fn kind(self) -> ProcessorKind {
        self.record().kind
    }

    /// The instruction set it executes.
    pub fn isa(self) -> InstructionSet {
        self.record()
            .isa
            .parse()
            .expect("the registry names registered instruction sets")
    }

    /// The processor it has every feature of, if the registry records one.
    pub fn base(self) -> Option<Self> {
        self.record().base.map(|base| {
            base.parse()
                .expect("the registry's bases are registered processors")
        })
    }

    /// Its features: its own and its bases', each once, the base's first.
    pub fn features(self) -> Vec<ProcessorFeature> {
        let mut chain = vec![self];
        while let Some(base) = chain.last().and_then(|last| last.base()) {
            chain.push(base);
        }
        let mut features: Vec<ProcessorFeature> = Vec::new();
        for processor in chain.into_iter().rev() {
            for &feature in processor.record().features {
                if !features.contains(&feature) {
                    features.push(feature);
                }
            }
        }
        features
    }

    /// Whether it has `feature` (as LLVM names it: `avx2`, `lse`, `sve2`).
    pub fn has(self, feature: ProcessorFeature) -> bool {
        self.features().contains(&feature)
    }

    /// Whether it is known to lack `feature`: it does not have it, and some registered
    /// processor of its instruction set does. A feature no processor of its set names
    /// is not known to be lacking, so a reader refuses nothing the registry does not
    /// record.
    pub fn lacks(self, feature: ProcessorFeature) -> bool {
        let isa = self.record().isa;
        !self.has(feature)
            && PROCESSORS
                .iter()
                .any(|record| record.isa == isa && record.features.contains(&feature))
    }

    /// Whether a program for `other` runs on it: `other` is itself or one it builds
    /// on, or `other` is known by features and it has every one. A GPU generation,
    /// known by no features, includes only itself and what it builds on. Processors
    /// of different instruction sets never include one another.
    pub fn includes(self, other: Self) -> bool {
        if self.isa() != other.isa() {
            return false;
        }
        let mut chain = Some(self);
        while let Some(processor) = chain {
            if processor == other {
                return true;
            }
            chain = processor.base();
        }
        let theirs = other.features();
        let ours = self.features();
        !theirs.is_empty() && theirs.iter().all(|feature| ours.contains(feature))
    }

    /// The highest x86-64 level whose bit is set in `needed`, a GNU property note's
    /// `GNU_PROPERTY_X86_ISA_1_NEEDED` mask (baseline, then v2, v3 and v4 from bit 0).
    pub fn x86_64_level(needed: u32) -> Option<Self> {
        const LEVELS: [&str; 4] = ["x86-64", "x86-64-v2", "x86-64-v3", "x86-64-v4"];
        LEVELS
            .iter()
            .enumerate()
            .rev()
            .find(|&(bit, _)| needed & (1 << bit) != 0)
            .map(|(_, &level)| Self(level))
    }
}

impl FromStr for Processor {
    type Err = MachineError;

    /// Reads a registered name, as the toolchains spell it.
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        PROCESSORS
            .iter()
            .find(|record| record.name == value)
            .map(|record| Self(record.name))
            .ok_or_else(|| MachineError(format!("{value:?} is not a registered processor")))
    }
}

// Written by hand for the reason `InstructionSet`'s is: a name read from a file is
// never `'static`.
impl<'de> Deserialize<'de> for Processor {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let name = String::deserialize(deserializer)?;
        name.parse().map_err(serde::de::Error::custom)
    }
}

impl From<Processor> for String {
    fn from(value: Processor) -> Self {
        value.0.to_string()
    }
}

impl fmt::Display for Processor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::{PROCESSORS, Processor};
    use crate::{InstructionSet, ProcessorFeature, ProcessorKind};

    fn processor(name: &str) -> Processor {
        name.parse().unwrap()
    }

    #[test]
    fn every_row_is_named_once_and_builds_on_a_processor_of_its_own_set() {
        for (index, record) in PROCESSORS.iter().enumerate() {
            assert!(
                PROCESSORS[..index]
                    .iter()
                    .all(|other| other.name != record.name),
                "{} twice",
                record.name
            );
            let named = processor(record.name);
            assert_eq!(named.as_str(), record.name);
            let isa: InstructionSet = record.isa.parse().unwrap();
            assert_eq!(named.isa(), isa);
            if let Some(base) = named.base() {
                assert_eq!(base.isa(), isa, "{}", record.name);
            }
            // No row lists a feature its bases already have.
            let inherited = named.base().map(Processor::features).unwrap_or_default();
            for feature in record.features {
                assert!(!inherited.contains(feature), "{} {feature}", record.name);
            }
        }
        assert_eq!(Processor::all().count(), PROCESSORS.len());
        assert!("x86-64-v5".parse::<Processor>().is_err());
        assert!("".parse::<Processor>().is_err());
    }

    #[test]
    fn features_accumulate_along_the_bases() {
        let v3 = processor("x86-64-v3");
        assert_eq!(v3.kind(), ProcessorKind::Level);
        assert!(
            v3.has(ProcessorFeature::Avx2)
                && v3.has(ProcessorFeature::Sse42)
                && v3.has(ProcessorFeature::Sse2)
        );
        assert!(!v3.has(ProcessorFeature::Avx512f));
        let zen4 = processor("znver4");
        assert_eq!(zen4.kind(), ProcessorKind::Model);
        assert!(
            zen4.has(ProcessorFeature::Avx512f)
                && zen4.has(ProcessorFeature::Sha)
                && zen4.has(ProcessorFeature::Avx2)
        );
        // Armv9.0 builds on Armv8.5, not on Armv8.9.
        let v9 = processor("armv9-a");
        assert!(
            v9.has(ProcessorFeature::Sve2)
                && v9.has(ProcessorFeature::Bti)
                && v9.has(ProcessorFeature::Lse)
        );
        assert!(!v9.has(ProcessorFeature::Bf16) && !v9.has(ProcessorFeature::Mops));
        assert!(processor("armv9.1-a").has(ProcessorFeature::Bf16));
        // A feature is listed once, the base's first.
        let features = processor("x86-64-v2").features();
        assert_eq!(
            features[..2],
            [ProcessorFeature::Cmov, ProcessorFeature::Cx8]
        );
        assert_eq!(features.len(), 13);
    }

    #[test]
    fn a_processor_includes_what_it_builds_on_or_has_every_feature_of() {
        let (v3, v4) = (processor("x86-64-v3"), processor("x86-64-v4"));
        assert!(v4.includes(v3) && v4.includes(v4));
        assert!(!v3.includes(v4));
        // Zen 4 is not built on x86-64-v4 but has its features.
        assert!(processor("znver4").includes(v4));
        assert!(!processor("znver3").includes(v4));
        assert!(processor("haswell").includes(v3));
        // An `a` target builds on its generation, not the other way.
        assert!(processor("sm_90a").includes(processor("sm_90")));
        assert!(!processor("sm_90").includes(processor("sm_90a")));
        // Other instruction sets never.
        assert!(!processor("armv8-a").includes(processor("x86-64")));
        assert!(!processor("x86-64").includes(processor("armv8-a")));
    }

    #[test]
    fn a_processor_lacks_only_what_another_of_its_set_has() {
        let v3 = processor("x86-64-v3");
        assert!(v3.lacks(ProcessorFeature::Avx512f) && v3.lacks(ProcessorFeature::Sha));
        assert!(!v3.lacks(ProcessorFeature::Avx2));
        // No x86-64 row names SSE4a, so nothing is known to lack it.
        assert!(!v3.lacks(ProcessorFeature::Sse4a));
        // Nor do features of another set count: SVE is Arm's.
        assert!(!v3.lacks(ProcessorFeature::Sve));
        assert!(processor("armv8.5-a").lacks(ProcessorFeature::Sve));
        assert!(!processor("armv9-a").lacks(ProcessorFeature::Sve));
        // A GPU generation is known by no features, so lacks none.
        assert!(!processor("sm_90").lacks(ProcessorFeature::Avx2));
    }

    #[test]
    fn the_x86_64_level_is_the_highest_needed() {
        assert_eq!(
            Processor::x86_64_level(0b0111),
            Some(processor("x86-64-v3"))
        );
        assert_eq!(
            Processor::x86_64_level(0b1000),
            Some(processor("x86-64-v4"))
        );
        assert_eq!(Processor::x86_64_level(0b0001), Some(processor("x86-64")));
        assert_eq!(
            Processor::x86_64_level(0b0010),
            Some(processor("x86-64-v2"))
        );
        assert_eq!(Processor::x86_64_level(0), None);
        assert_eq!(Processor::x86_64_level(0b1_0000), None);
    }

    #[test]
    fn processors_serialize_by_name() {
        let gpu = processor("gfx1100");
        assert_eq!(gpu.kind(), ProcessorKind::Generation);
        assert_eq!(gpu.isa().as_str(), "amdgcn");
        assert_eq!(processor("r600").isa().as_str(), "r600");
        assert_eq!(processor("sm_90a").isa().as_str(), "sass");
        let json = serde_json::to_string(&gpu).unwrap();
        assert_eq!(json, "\"gfx1100\"");
        assert_eq!(serde_json::from_str::<Processor>(&json).unwrap(), gpu);
        assert!(serde_json::from_str::<Processor>("\"gfx0\"").is_err());
        assert_eq!(gpu.to_string(), "gfx1100");
    }
}
