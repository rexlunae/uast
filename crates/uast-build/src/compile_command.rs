use crate::compiler_invocation::CompilerInvocation;
use crate::paths::{absolute_from, graph_path, lexical_absolute};
use crate::probe::{compiler_path, probe_may_run};
use crate::{BuildError, CompiledLanguage};
use std::path::{Path, PathBuf};

/// One entry of a `compile_commands.json` compilation database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompileCommand {
    /// The directory the command runs in, as the database writes it.
    pub directory: PathBuf,
    /// The source file the command compiles, as written.
    pub file: String,
    /// The command words: the compiler first, then its arguments.
    pub arguments: Vec<String>,
    /// The object file the database says the command writes.
    pub output: Option<String>,
    /// The directory of the compilation database file, when it was read
    /// from a build tree other than the source root.
    pub database_directory: Option<PathBuf>,
}

impl CompileCommand {
    /// A command with its working directory, source, arguments and output.
    pub fn new(
        directory: impl Into<PathBuf>,
        file: impl Into<String>,
        arguments: Vec<String>,
        output: Option<String>,
    ) -> Self {
        Self {
            directory: directory.into(),
            file: file.into(),
            arguments,
            output,
            database_directory: None,
        }
    }

    /// The invocation the arguments describe.
    pub fn invocation(&self) -> Result<CompilerInvocation, BuildError> {
        CompilerInvocation::parse(&self.arguments)
    }

    /// The directory the command runs in, resolved against `root`.
    pub fn working_directory(&self, root: &Path) -> PathBuf {
        let root = lexical_absolute(root);
        if self.directory.as_os_str().is_empty() {
            root
        } else if self.directory.is_absolute() {
            absolute_from(&root, &self.directory)
        } else {
            let base = self
                .database_directory
                .as_ref()
                .map(|directory| absolute_from(&root, directory))
                .unwrap_or_else(|| root.clone());
            absolute_from(&base, &self.directory)
        }
    }

    /// The source file's absolute path.
    pub fn source_path(&self, root: &Path) -> PathBuf {
        let directory = self.working_directory(root);
        let file = Path::new(&self.file);
        absolute_from(&directory, file)
    }

    /// The source file as a build-graph path relative to `root`, or
    /// absolute when it leaves the tree.
    pub fn source_path_in_graph(&self, root: &Path) -> String {
        graph_path(root, self.source_path(root))
    }

    /// The compiler path the command names, when it is not a bare name
    /// looked up on `PATH`.
    pub fn compiler_path(&self, root: &Path) -> Result<Option<PathBuf>, BuildError> {
        let invocation = self.invocation()?;
        let directory = self.working_directory(root);
        Ok(compiler_path(&invocation.compiler, &directory))
    }

    /// The language of the command's source.
    pub fn language(&self) -> Option<CompiledLanguage> {
        CompiledLanguage::of_path(Path::new(&self.file))
    }

    /// Enforces that the compiler the command names is not supplied by the
    /// tree being translated.
    pub fn validate_compiler(&self, root: &Path) -> Result<(), BuildError> {
        let invocation = self.invocation()?;
        let directory = self.working_directory(root);
        if let Some(compiler) = compiler_path(&invocation.compiler, &directory) {
            probe_may_run(&compiler, root)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::CompileCommand;
    use crate::CompiledLanguage;

    #[test]
    fn a_command_resolves_its_source_relative_to_its_directory() {
        let root =
            std::env::temp_dir().join(format!("uast-build-compile-command-{}", std::process::id()));
        let command = CompileCommand::new(
            root.join("build"),
            "../src/main.c",
            vec!["cc".into(), "-c".into(), "../src/main.c".into()],
            Some("main.o".into()),
        );
        assert_eq!(command.source_path_in_graph(&root), "src/main.c");
        assert_eq!(command.language(), Some(CompiledLanguage::C));
    }
}
