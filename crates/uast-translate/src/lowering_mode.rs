use std::fmt;

/// How a frontend lowers a source file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum LoweringMode {
    /// Every construct is lowered to Rust with no runtime fallback.
    Static,
    /// The module runs on the dynamic runtime.
    Dynamic,
    /// Statically provable modules are lowered to Rust and the rest may use
    /// the dynamic runtime, module by module.
    Hybrid,
}

impl LoweringMode {
    /// Every mode, in declaration order.
    pub const ALL: [Self; 3] = [Self::Static, Self::Dynamic, Self::Hybrid];

    /// The mode's name.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Static => "static",
            Self::Dynamic => "dynamic",
            Self::Hybrid => "hybrid",
        }
    }

    /// The mode named `name`.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.name() == name)
    }
}

impl fmt::Display for LoweringMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::LoweringMode;

    #[test]
    fn modes_round_trip() {
        for mode in LoweringMode::ALL {
            assert_eq!(LoweringMode::from_name(mode.name()), Some(mode));
            assert_eq!(mode.to_string(), mode.name());
        }
        assert_eq!(LoweringMode::from_name("unknown"), None);
    }
}
