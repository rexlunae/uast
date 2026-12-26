use serde::{Deserialize, Serialize};
use std::fmt;

/// The stage of a run a progress report belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProgressPhase {
    /// Indexing a source tree.
    Index,
    /// Reading a build.
    Build,
    /// Running generation steps.
    Generate,
    /// Translating sources.
    Translate,
    /// Merging translations.
    Merge,
    /// Validating a translation.
    Validate,
    /// Reporting build steps.
    Steps,
    /// Evaluating a build for its platforms.
    Platforms,
    /// Emitting step packages.
    StepPackages,
    /// Surveying what a tree holds.
    Survey,
    /// Synchronizing inputs.
    Sync,
}

impl ProgressPhase {
    /// Every phase, in declaration order.
    pub const ALL: [Self; 11] = [
        Self::Index,
        Self::Build,
        Self::Generate,
        Self::Translate,
        Self::Merge,
        Self::Validate,
        Self::Steps,
        Self::Platforms,
        Self::StepPackages,
        Self::Survey,
        Self::Sync,
    ];

    /// The phase's name, as progress output prints it.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Index => "index",
            Self::Build => "build",
            Self::Generate => "generate",
            Self::Translate => "translate",
            Self::Merge => "merge",
            Self::Validate => "validate",
            Self::Steps => "steps",
            Self::Platforms => "platforms",
            Self::StepPackages => "step-packages",
            Self::Survey => "survey",
            Self::Sync => "sync",
        }
    }

    /// The phase named `name`, as [`ProgressPhase::as_str`] prints it.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|phase| phase.as_str() == name)
    }
}

impl fmt::Display for ProgressPhase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::ProgressPhase;

    #[test]
    fn names_round_trip() {
        for phase in ProgressPhase::ALL {
            assert_eq!(ProgressPhase::from_name(phase.as_str()), Some(phase));
            assert_eq!(phase.to_string(), phase.as_str());
        }
        assert_eq!(ProgressPhase::from_name("unknown"), None);
    }

    #[test]
    fn every_phase_is_listed_once() {
        let mut seen = Vec::new();
        for phase in ProgressPhase::ALL {
            assert!(!seen.contains(&phase.as_str()), "{} twice", phase.as_str());
            seen.push(phase.as_str());
        }
        assert_eq!(ProgressPhase::ALL.len(), seen.len());
    }

    #[test]
    fn serialized_names_match_printed_names() {
        for phase in ProgressPhase::ALL {
            let json = serde_json::to_string(&phase).unwrap();
            assert_eq!(json, format!("\"{}\"", phase.as_str()));
            assert_eq!(serde_json::from_str::<ProgressPhase>(&json).unwrap(), phase);
        }
    }
}
