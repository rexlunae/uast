use uast_build::TargetKind;

/// A Make target being assembled from its rules and prerequisites before it
/// becomes a [`uast_build::Target`].
#[derive(Debug, Clone)]
pub(crate) struct MakeTarget {
    pub name: String,
    pub kind: TargetKind,
    pub sources: Vec<String>,
    pub public: Vec<String>,
    pub deps: Vec<String>,
    pub defines: Vec<String>,
    pub include_dirs: Vec<String>,
    pub cflags: Vec<String>,
    pub outputs: Vec<String>,
}

impl MakeTarget {
    /// An empty target named `name` of `kind`.
    pub(crate) fn new(name: impl Into<String>, kind: TargetKind) -> Self {
        Self {
            name: name.into(),
            kind,
            sources: Vec::new(),
            public: Vec::new(),
            deps: Vec::new(),
            defines: Vec::new(),
            include_dirs: Vec::new(),
            cflags: Vec::new(),
            outputs: Vec::new(),
        }
    }

    /// Adds a source file, offering headers to dependents as well.
    pub(crate) fn add_source(&mut self, source: String, is_header: bool) {
        if is_header && !self.public.contains(&source) {
            self.public.push(source.clone());
        }
        if !self.sources.contains(&source) {
            self.sources.push(source);
        }
    }

    /// Adds a dependency target label.
    pub(crate) fn add_dep(&mut self, dependency: String) {
        if !self.deps.contains(&dependency) {
            self.deps.push(dependency);
        }
    }

    /// Adds a definition.
    pub(crate) fn add_define(&mut self, define: String) {
        let define = define.strip_prefix("-D").unwrap_or(&define).to_string();
        if !define.is_empty() && !self.defines.contains(&define) {
            self.defines.push(define);
        }
    }

    /// Adds an include directory.
    pub(crate) fn add_include(&mut self, include: String) {
        if !include.is_empty() && !self.include_dirs.contains(&include) {
            self.include_dirs.push(include);
        }
    }

    /// Adds a compiler flag.
    pub(crate) fn add_flag(&mut self, flag: String) {
        if !flag.is_empty() && !self.cflags.contains(&flag) {
            self.cflags.push(flag);
        }
    }

    /// Adds an output file.
    pub(crate) fn add_output(&mut self, output: String) {
        if !output.is_empty() && !self.outputs.contains(&output) {
            self.outputs.push(output);
        }
    }

    /// Its build-graph label.
    pub(crate) fn label(&self) -> String {
        format!("//:{}", self.name)
    }
}
