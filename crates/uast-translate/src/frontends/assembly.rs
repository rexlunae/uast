use crate::frontends::assembly_sorted::sort;
use crate::frontends::preprocess::units_for;
use crate::{
    FileContext, FileRole, Frontend, FrontendError, FrontendInput, LanguageId, LoweredUnit,
    MigrationNote,
};
use std::path::Path;
use uast_core::{ProgressPhase, ProgressSink};
use uast_semantic::Program;

/// Classifies assembly sources the build compiles (`.S` and `.sx`).
///
/// Files that hold nothing for the build's processor are kept as
/// other-platform sources. Lifting code for a supported instruction set is
/// wired in the assembly-lifting task; until then code is refused with its
/// instruction set named.
#[derive(Debug, Clone, Copy, Default)]
pub struct AssemblyFrontend;

impl AssemblyFrontend {
    /// An assembly frontend.
    pub fn new() -> Self {
        Self
    }
}

impl Frontend for AssemblyFrontend {
    fn language(&self) -> LanguageId {
        LanguageId::Assembly
    }

    fn handles_file(&self, path: &Path, _context: &FileContext<'_>) -> Option<FileRole> {
        match path.extension().and_then(|extension| extension.to_str()) {
            Some("S" | "sx") => Some(FileRole::CompiledUnit),
            _ => None,
        }
    }

    fn lower(
        &self,
        input: &FrontendInput<'_>,
        sink: &dyn ProgressSink,
    ) -> Result<LoweredUnit, FrontendError> {
        let path = input.path.to_string_lossy().into_owned();
        let _task = sink.task_start(ProgressPhase::Translate, &format!("classify {path}"));
        let mut units = units_for(input);
        let sorted = sort(&mut units, &[path.as_str()])
            .map_err(|error| FrontendError::new(format!("{error:#}")).with_path(input.path))?;
        if !sorted.other_platforms.is_empty() {
            return Ok(
                LoweredUnit::new(LanguageId::Assembly, input.path, Program::default())
                    .with_mode(input.mode())
                    .with_notes(vec![MigrationNote::at(
                        path,
                        "assembly holds nothing for the build's processor; kept for its platform",
                    )]),
            );
        }
        let (isa, _) = sorted
            .code
            .first()
            .ok_or_else(|| FrontendError::new("assembly classification produced no result"))?;
        let named = isa.unwrap_or("an unknown instruction set");
        Err(FrontendError::located(
            input.path,
            1,
            1,
            "assembly",
            format!("lifting {named} assembly to Rust is not implemented yet"),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::AssemblyFrontend;
    use crate::{FileContext, Frontend, FrontendInput, LanguageId, TranslateOptions};
    use std::collections::BTreeMap;
    use std::path::Path;
    use std::sync::Arc;
    use uast_build::{BuildGraph, BuildSystem, PlatformNames, Target, TargetKind, Toolchain};
    use uast_core::NullProgress;

    fn graph(unit: &str) -> BuildGraph {
        let mut target = Target::new(TargetKind::SourceSet, "//tc:host");
        target.sources = vec![unit.to_string()];
        target.asmflags = vec!["--target=x86_64-linux-gnu".into()];
        let mut targets = BTreeMap::new();
        targets.insert("//:asm".to_string(), target);
        let mut toolchains = BTreeMap::new();
        toolchains.insert(
            "//tc:host".to_string(),
            Toolchain {
                asm: Some("clang {{defines}} {{asmflags}} -c {{source}}".into()),
                ..Toolchain::default()
            },
        );
        BuildGraph {
            system: BuildSystem::Gn,
            build_dir: String::new(),
            targets,
            default_targets: vec!["//:asm".into()],
            toolchains,
            platforms: PlatformNames::default(),
            configured: None,
            unknown: vec![],
        }
    }

    fn lower(
        root: &Path,
        name: &str,
        source: &str,
    ) -> Result<crate::LoweredUnit, crate::FrontendError> {
        let build = Arc::new(graph(name));
        let target = build.targets.get("//:asm").unwrap();
        let context = FileContext::new(root, Some(&build), Some(target));
        let options = TranslateOptions::default();
        let path = Path::new(name);
        let input = FrontendInput::new(path, source, &context, &options);
        AssemblyFrontend.lower(&input, &NullProgress)
    }

    #[test]
    fn code_for_this_processor_is_refused_with_its_instruction_set() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let source = "#if defined(__x86_64__)\n.globl f\nf:\n  ret\n#endif\n";
        std::fs::write(root.join("x86.S"), source).unwrap();
        let error = lower(root, "x86.S", source).unwrap_err();
        assert_eq!(AssemblyFrontend.language(), LanguageId::Assembly);
        let message = error.to_string();
        assert!(message.contains("x86-64"), "{message}");
        assert!(message.contains("not implemented yet"), "{message}");
    }

    #[test]
    fn assembly_for_another_processor_is_kept_for_its_platform() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let source = "#if defined(__arm__)\nmov r0, r1\n#endif\n";
        std::fs::write(root.join("arm.S"), source).unwrap();
        let unit = lower(root, "arm.S", source).unwrap();
        assert!(unit.program.functions.is_empty());
        assert_eq!(unit.notes.len(), 1);
    }
}
