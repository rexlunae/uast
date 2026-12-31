use crate::cmake_paths::{is_header_source, label, push_unique};
use crate::cmake_visibility::CmakeVisibility;
use std::path::PathBuf;
use uast_build::TargetKind;

/// A target declared by `add_library` or `add_executable` before usage
/// requirements and links are resolved into its build-graph target.
#[derive(Debug, Clone)]
pub(crate) struct DeclaredTarget {
    pub name: String,
    /// Its directory relative to the project root.
    pub dir: PathBuf,
    pub kind: TargetKind,
    pub sources: Vec<String>,
    pub public: Vec<String>,
    pub includes: Vec<(String, CmakeVisibility)>,
    pub defines: Vec<(String, CmakeVisibility)>,
    pub links: Vec<(String, CmakeVisibility)>,
    pub cflags: Vec<String>,
    pub outputs: Vec<String>,
}

impl DeclaredTarget {
    /// A target named `name` declared in directory `dir`.
    pub(crate) fn new(name: impl Into<String>, dir: PathBuf, kind: TargetKind) -> Self {
        Self {
            name: name.into(),
            dir,
            kind,
            sources: Vec::new(),
            public: Vec::new(),
            includes: Vec::new(),
            defines: Vec::new(),
            links: Vec::new(),
            cflags: Vec::new(),
            outputs: Vec::new(),
        }
    }

    /// Its build-graph label.
    pub(crate) fn label(&self) -> String {
        label(&self.dir, &self.name)
    }

    /// Adds a source file, offering headers to dependents as well.
    pub(crate) fn add_source(&mut self, source: String) {
        if is_header_source(&source) {
            push_unique(&mut self.public, source.clone());
        }
        push_unique(&mut self.sources, source);
    }

    /// Adds an include directory with its visibility.
    pub(crate) fn add_include(&mut self, include: String, visibility: CmakeVisibility) {
        if !self.includes.iter().any(|(existing, existing_visibility)| {
            existing == &include && *existing_visibility == visibility
        }) {
            self.includes.push((include, visibility));
        }
    }

    /// Adds a preprocessor definition with its visibility.
    pub(crate) fn add_define(&mut self, define: String, visibility: CmakeVisibility) {
        if !self.defines.iter().any(|(existing, existing_visibility)| {
            existing == &define && *existing_visibility == visibility
        }) {
            self.defines.push((define, visibility));
        }
    }

    /// Adds a linked target name or library with its visibility.
    pub(crate) fn add_link(&mut self, link: String, visibility: CmakeVisibility) {
        if !self.links.iter().any(|(existing, existing_visibility)| {
            existing == &link && *existing_visibility == visibility
        }) {
            self.links.push((link, visibility));
        }
    }
}
