use crate::TranslateOptions;
use std::path::{Path, PathBuf};
use uast_build::BuildSelection;

/// One translation to run: what tree, where its crate goes and how.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TranslateRequest {
    /// The root of the source tree.
    pub root: PathBuf,
    /// Where the emitted crate and copied files are written.
    pub output: PathBuf,
    /// The Cargo package name of the emitted crate.
    pub package: String,
    /// How the build is read and what it builds.
    pub selection: BuildSelection,
    /// How frontends lower the tree.
    pub options: TranslateOptions,
}

impl TranslateRequest {
    /// A request translating `root` into the crate `package` at `output`,
    /// with default selection and options.
    pub fn new(
        root: impl Into<PathBuf>,
        output: impl Into<PathBuf>,
        package: impl Into<String>,
    ) -> Self {
        Self {
            root: root.into(),
            output: output.into(),
            package: package.into(),
            selection: BuildSelection::default(),
            options: TranslateOptions::default(),
        }
    }

    /// This request reading its build with `selection`.
    pub fn with_selection(mut self, selection: BuildSelection) -> Self {
        self.selection = selection;
        self
    }

    /// This request translating with `options`.
    pub fn with_options(mut self, options: TranslateOptions) -> Self {
        self.options = options;
        self
    }

    /// The source tree's root.
    pub fn root_path(&self) -> &Path {
        &self.root
    }

    /// The output directory.
    pub fn output_path(&self) -> &Path {
        &self.output
    }
}

#[cfg(test)]
mod tests {
    use super::TranslateRequest;
    use crate::{LoweringMode, TranslateOptions};
    use std::path::Path;
    use uast_build::BuildSelection;

    #[test]
    fn builders_set_selection_and_options() {
        let selection = BuildSelection {
            build_dir: Some("out".into()),
            targets: vec!["//:app".into()],
            no_generate: true,
            jobs: Some(4),
            read_only: true,
        };
        let request = TranslateRequest::new("/src", "/out", "demo")
            .with_selection(selection.clone())
            .with_options(TranslateOptions::default().with_mode(LoweringMode::Dynamic));
        assert_eq!(request.root_path(), Path::new("/src"));
        assert_eq!(request.output_path(), Path::new("/out"));
        assert_eq!(request.package, "demo");
        assert_eq!(request.selection, selection);
        assert_eq!(request.options.mode, LoweringMode::Dynamic);
    }
}
