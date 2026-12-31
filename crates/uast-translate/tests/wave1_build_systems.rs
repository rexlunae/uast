use std::path::{Path, PathBuf};
use uast_build::BuildSystem;
use uast_core::{NullProgress, Span};
use uast_semantic::{
    Expression, ExpressionKind, Function, Literal, Program, Signedness, Statement, ValueType,
};
use uast_translate::{
    BuildLoaderRegistry, FileContext, FileRole, Frontend, FrontendError, FrontendInput,
    FrontendRegistry, LanguageId, LoweredUnit, TranslateRequest, translate,
};

fn temp_dir(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "uast-translate-wave1-{name}-{}",
        std::process::id()
    ))
}

fn write(root: &Path, relative: &str, contents: &str) {
    let path = root.join(relative);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, contents).unwrap();
}

const I32: ValueType = ValueType::Fixed {
    bits: 32,
    signedness: Signedness::Signed,
};

struct FixtureCFrontend;

impl Frontend for FixtureCFrontend {
    fn language(&self) -> LanguageId {
        LanguageId::Cpp
    }

    fn handles_file(&self, path: &Path, _context: &FileContext<'_>) -> Option<FileRole> {
        match path.extension().and_then(|extension| extension.to_str()) {
            Some("c" | "cc" | "cpp" | "cxx") => Some(FileRole::CompiledUnit),
            Some("h" | "hh" | "hpp" | "hxx") => Some(FileRole::IncludedHeader),
            _ => None,
        }
    }

    fn lower(
        &self,
        input: &FrontendInput<'_>,
        _sink: &dyn uast_core::ProgressSink,
    ) -> Result<LoweredUnit, FrontendError> {
        if matches!(
            input.path.extension().and_then(|e| e.to_str()),
            Some("h" | "hh" | "hpp" | "hxx")
        ) {
            return Ok(LoweredUnit::new(
                self.language(),
                input.path,
                Program::default(),
            ));
        }
        let stem = input
            .path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("unit")
            .to_string();
        let function = if stem == "main" {
            "run".to_string()
        } else {
            format!("fn_{stem}")
        };
        let program = Program {
            functions: vec![Function {
                name: function.clone(),
                parameters: vec![],
                return_type: I32,
                body: vec![Statement::Return {
                    value: Expression::new(
                        ExpressionKind::Literal(Literal::Fixed {
                            value: "0".into(),
                            bits: 32,
                            signedness: Signedness::Signed,
                        }),
                        Span::EMPTY,
                    ),
                }],
                span: Span::EMPTY,
            }],
            ..Program::default()
        };
        let unit = LoweredUnit::new(self.language(), input.path, program);
        Ok(if stem == "main" {
            unit.with_entry(function)
        } else {
            unit
        })
    }
}

#[test]
fn builtin_registry_registers_cmake_and_make_and_detects_roots() {
    let loaders = BuildLoaderRegistry::builtin();
    assert_eq!(
        loaders.systems(),
        [BuildSystem::Mozilla, BuildSystem::CMake, BuildSystem::Make,]
    );

    let cmake_root = temp_dir("detect-cmake");
    let make_root = temp_dir("detect-make");
    let _ = std::fs::remove_dir_all(&cmake_root);
    let _ = std::fs::remove_dir_all(&make_root);
    write(&cmake_root, "CMakeLists.txt", "project(demo C)\n");
    write(&make_root, "Makefile", "all:\n");

    let cmake = loaders.loader_for(&cmake_root).expect("CMake loader");
    assert_eq!(cmake.system(), BuildSystem::CMake);
    let make = loaders.loader_for(&make_root).expect("Make loader");
    assert_eq!(make.system(), BuildSystem::Make);

    std::fs::remove_dir_all(&cmake_root).unwrap();
    std::fs::remove_dir_all(&make_root).unwrap();
}

#[test]
fn cmake_project_translates_end_to_end() {
    let root = temp_dir("cmake-root");
    let output = temp_dir("cmake-out");
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&output);
    write(
        &root,
        "CMakeLists.txt",
        "cmake_minimum_required(VERSION 3.20)\n\
project(demo C)\n\
add_library(core STATIC lib.c)\n\
target_include_directories(core PUBLIC include)\n\
add_executable(app main.c)\n\
target_link_libraries(app PRIVATE core)\n",
    );
    write(&root, "main.c", "int main(void) { return 0; }\n");
    write(&root, "lib.c", "int lib(void) { return 1; }\n");
    write(&root, "include/core.h", "int lib(void);\n");

    let mut frontends = FrontendRegistry::empty();
    frontends.register(Box::new(FixtureCFrontend));
    let loaders = BuildLoaderRegistry::builtin();
    let request = TranslateRequest::new(&root, &output, "cmake-fixture");
    let outcome = translate(&request, &frontends, &loaders, &NullProgress)
        .expect("the CMake project translates");

    let mut paths: Vec<&Path> = outcome
        .coverage
        .entries()
        .iter()
        .map(|(path, _)| path.as_path())
        .collect();
    paths.sort();
    assert_eq!(paths, [Path::new("lib.c"), Path::new("main.c")]);
    let manifest = outcome
        .contents("Cargo.toml")
        .expect("the workspace Cargo.toml is emitted");
    assert!(manifest.contains("[workspace]"), "{manifest}");
    let main_rs = outcome
        .contents("app/src/main.rs")
        .expect("app/src/main.rs is emitted");
    assert!(main_rs.contains("fn main"), "{main_rs}");
    let lib_rs = outcome
        .contents("core/src/lib.rs")
        .expect("core/src/lib.rs is emitted");
    assert!(lib_rs.contains("fn fn_lib"), "{lib_rs}");
    assert!(output.join("Cargo.toml").is_file());
    assert!(output.join("app/src/main.rs").is_file());
    assert!(output.join("core/src/lib.rs").is_file());

    std::fs::remove_dir_all(&root).unwrap();
    std::fs::remove_dir_all(&output).unwrap();
}

#[test]
fn make_project_translates_end_to_end() {
    let root = temp_dir("make-root");
    let output = temp_dir("make-out");
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&output);
    write(
        &root,
        "Makefile",
        "CC ?= cc\n\
CFLAGS = -Wall -Iinclude -DAPP=1\n\
SOURCES = main.c lib.c\n\
OBJECTS = $(SOURCES:.c=.o)\n\
app: $(OBJECTS)\n\
\t$(CC) $(CFLAGS) -o $@ $^\n\
%.o: %.c\n\
\t$(CC) $(CFLAGS) -c $< -o $@\n",
    );
    write(&root, "main.c", "int main(void) { return 0; }\n");
    write(&root, "lib.c", "int lib(void) { return 1; }\n");

    let mut frontends = FrontendRegistry::empty();
    frontends.register(Box::new(FixtureCFrontend));
    let loaders = BuildLoaderRegistry::builtin();
    let request = TranslateRequest::new(&root, &output, "make-fixture");
    let outcome = translate(&request, &frontends, &loaders, &NullProgress)
        .expect("the Make project translates");

    let mut paths: Vec<&Path> = outcome
        .coverage
        .entries()
        .iter()
        .map(|(path, _)| path.as_path())
        .collect();
    paths.sort();
    assert_eq!(paths, [Path::new("lib.c"), Path::new("main.c")]);
    let main_rs = outcome
        .contents("src/main.rs")
        .expect("src/main.rs is emitted");
    assert!(main_rs.contains("fn main"), "{main_rs}");
    assert!(output.join("Cargo.toml").is_file());
    assert!(output.join("src/main.rs").is_file());

    std::fs::remove_dir_all(&root).unwrap();
    std::fs::remove_dir_all(&output).unwrap();
}

#[test]
fn opaque_make_project_is_refused_by_translate() {
    let root = temp_dir("opaque-root");
    let output = temp_dir("opaque-out");
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&output);
    write(&root, "Makefile", "all:\n\t./generate.sh > generated.c\n");
    write(&root, "main.c", "int main(void) { return 0; }\n");

    let mut frontends = FrontendRegistry::empty();
    frontends.register(Box::new(FixtureCFrontend));
    let loaders = BuildLoaderRegistry::builtin();
    let request = TranslateRequest::new(&root, &output, "opaque-fixture");
    let error = translate(&request, &frontends, &loaders, &NullProgress)
        .expect_err("an opaque Make shell recipe must be refused");
    let text = error.to_string();
    assert!(text.contains("opaque shell recipe"), "{text}");
    assert!(!output.exists());

    std::fs::remove_dir_all(&root).unwrap();
}
