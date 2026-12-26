use crate::{LoweringMode, LoweringPolicy, UastSource};

/// How a translation is carried out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TranslateOptions {
    /// How frontends lower source files.
    pub mode: LoweringMode,
    /// Whether dynamic fallback is allowed.
    pub policy: LoweringPolicy,
    /// Translate every source file under the root when no build loader
    /// recognizes it.
    pub whole_tree: bool,
    /// Where emitted crates that need `uast` get it from.
    pub uast_source: UastSource,
}

impl Default for TranslateOptions {
    fn default() -> Self {
        Self {
            mode: LoweringMode::Static,
            policy: LoweringPolicy::Default,
            whole_tree: false,
            uast_source: UastSource::default(),
        }
    }
}

impl TranslateOptions {
    /// Default options with `mode` set.
    pub fn with_mode(mut self, mode: LoweringMode) -> Self {
        self.mode = mode;
        self
    }

    /// These options with `policy` set.
    pub fn with_policy(mut self, policy: LoweringPolicy) -> Self {
        self.policy = policy;
        self
    }

    /// These options with `whole_tree` set.
    pub fn with_whole_tree(mut self, whole_tree: bool) -> Self {
        self.whole_tree = whole_tree;
        self
    }

    /// These options with `uast_source` set.
    pub fn with_uast_source(mut self, uast_source: UastSource) -> Self {
        self.uast_source = uast_source;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::TranslateOptions;
    use crate::{LoweringMode, LoweringPolicy, UastSource};

    #[test]
    fn default_options_are_static_and_build_driven() {
        let options = TranslateOptions::default();
        assert_eq!(options.mode, LoweringMode::Static);
        assert_eq!(options.policy, LoweringPolicy::Default);
        assert!(!options.whole_tree);
        assert_eq!(options.uast_source, UastSource::default());
        let tuned = options
            .with_mode(LoweringMode::Hybrid)
            .with_policy(LoweringPolicy::StrictStatic)
            .with_whole_tree(true)
            .with_uast_source(UastSource::Version("9.9.9".into()));
        assert_eq!(tuned.mode, LoweringMode::Hybrid);
        assert_eq!(tuned.policy, LoweringPolicy::StrictStatic);
        assert!(tuned.whole_tree);
        assert_eq!(tuned.uast_source, UastSource::Version("9.9.9".into()));
    }
}
