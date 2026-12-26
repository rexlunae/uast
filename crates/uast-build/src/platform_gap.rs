use crate::Platform;
use std::fmt;

/// A platform the build files name that is not translated, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlatformGap {
    /// The platform that is not translated for.
    pub platform: Platform,
    /// Why the build cannot be translated for it.
    pub reason: String,
}

impl PlatformGap {
    /// The gap for `platform`, because `reason`.
    pub fn new(platform: Platform, reason: impl Into<String>) -> Self {
        Self {
            platform,
            reason: reason.into(),
        }
    }
}

impl fmt::Display for PlatformGap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.platform, self.reason)
    }
}

#[cfg(test)]
mod tests {
    use super::PlatformGap;
    use crate::Platform;

    #[test]
    fn display_names_the_platform_and_reason() {
        let gap = PlatformGap::new(
            Platform {
                os: "android".into(),
                cpu: "arm64".into(),
            },
            "no toolchain",
        );
        assert_eq!(gap.platform.to_string(), "android/arm64");
        assert_eq!(gap.to_string(), "android/arm64: no toolchain");
    }
}
