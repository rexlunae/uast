use super::{CargoFeature, TargetArch, TargetOs};

/// A platform a crate is built for, as Rust's `cfg` names it: its
/// `target_os` and `target_arch`, and, for a platform Rust names like
/// another (ChromeOS is `target_os = "linux"`), the Cargo feature that
/// selects it. A platform without a feature is chosen when none of the
/// features of the platforms sharing its `target_os` is on.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct Target {
    pub os: TargetOs,
    pub arch: TargetArch,
    pub feature: Option<CargoFeature>,
}

impl Target {
    /// The platform Rust names `os` and `arch`, with no feature.
    pub fn new(os: TargetOs, arch: TargetArch) -> Self {
        Self {
            os,
            arch,
            feature: None,
        }
    }

    /// The same platform, selected by `feature` as well.
    pub fn with_feature(self, feature: CargoFeature) -> Self {
        Self {
            feature: Some(feature),
            ..self
        }
    }
}

impl std::fmt::Display for Target {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.os)?;
        if let Some(feature) = &self.feature {
            write!(f, "+{feature}")?;
        }
        write!(f, "/{}", self.arch)
    }
}
