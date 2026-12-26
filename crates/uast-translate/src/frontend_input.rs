use crate::{FileContext, LoweringMode, LoweringPolicy, TranslateOptions};
use std::path::Path;

/// One source file handed to a frontend to lower.
#[derive(Debug, Clone, Copy)]
pub struct FrontendInput<'a> {
    /// The file, relative to the source root.
    pub path: &'a Path,
    /// The file's complete text.
    pub source: &'a str,
    /// The build context the file was found in.
    pub context: &'a FileContext<'a>,
    /// The options the translation runs with.
    pub options: &'a TranslateOptions,
}

impl<'a> FrontendInput<'a> {
    /// An input for `path` with its `source`, `context` and `options`.
    pub fn new(
        path: &'a Path,
        source: &'a str,
        context: &'a FileContext<'a>,
        options: &'a TranslateOptions,
    ) -> Self {
        Self {
            path,
            source,
            context,
            options,
        }
    }

    /// The lowering mode the translation runs in.
    pub fn mode(&self) -> LoweringMode {
        self.options.mode
    }

    /// The lowering policy the translation runs under.
    pub fn policy(&self) -> LoweringPolicy {
        self.options.policy
    }
}

#[cfg(test)]
mod tests {
    use super::FrontendInput;
    use crate::{FileContext, LoweringMode, LoweringPolicy, TranslateOptions};
    use std::path::Path;

    #[test]
    fn input_exposes_the_options_mode_and_policy() {
        let root = Path::new("/src");
        let context = FileContext::whole_tree(root);
        let options = TranslateOptions::default()
            .with_mode(LoweringMode::Hybrid)
            .with_policy(LoweringPolicy::StrictStatic);
        let input = FrontendInput::new(Path::new("main.syn"), "source", &context, &options);
        assert_eq!(input.path, Path::new("main.syn"));
        assert_eq!(input.source, "source");
        assert_eq!(input.mode(), LoweringMode::Hybrid);
        assert_eq!(input.policy(), LoweringPolicy::StrictStatic);
    }
}
