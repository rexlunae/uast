use std::fmt;

/// What a frontend may do when a construct cannot be lowered statically.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum LoweringPolicy {
    /// Allow component-level dynamic fallback and record it in the
    /// translation's migration notes.
    Default,
    /// Refuse every dynamic construct with its exact source location.
    StrictStatic,
}

impl LoweringPolicy {
    /// Every policy, in declaration order.
    pub const ALL: [Self; 2] = [Self::Default, Self::StrictStatic];

    /// The policy's name.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::StrictStatic => "strict-static",
        }
    }

    /// The policy named `name`.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|policy| policy.name() == name)
    }

    /// Whether a dynamic fallback is permitted.
    pub const fn allows_dynamic(self) -> bool {
        matches!(self, Self::Default)
    }
}

impl fmt::Display for LoweringPolicy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::LoweringPolicy;

    #[test]
    fn policies_round_trip_and_gate_dynamic_fallback() {
        for policy in LoweringPolicy::ALL {
            assert_eq!(LoweringPolicy::from_name(policy.name()), Some(policy));
            assert_eq!(policy.to_string(), policy.name());
        }
        assert!(LoweringPolicy::Default.allows_dynamic());
        assert!(!LoweringPolicy::StrictStatic.allows_dynamic());
        assert_eq!(LoweringPolicy::from_name("unknown"), None);
    }
}
