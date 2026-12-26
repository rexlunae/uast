use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;
use uast_build::{
    BuildError, BuildGraph, BuildLoader, BuildSelection, BuildSystem, Platform, PlatformNames,
    Target, TargetKind,
};
use uast_core::{ProgressMark, ProgressPhase, ProgressSink, Span, TaskGuard};
use uast_semantic::{
    Expression, ExpressionKind, Function, Literal, Program, Signedness, Statement, ValueType,
};
use uast_translate::{
    BuildLoaderRegistry, Disposition, FileContext, FileRole, Frontend, FrontendError,
    FrontendInput, FrontendRegistry, LanguageId, LoweredUnit, TranslateOptions, TranslateRequest,
    translate,
};

const I32: ValueType = ValueType::Fixed {
    bits: 32,
    signedness: Signedness::Signed,
};

fn temp_dir(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("uast-translate-{name}-{}", std::process::id()))
}

fn write(root: &Path, relative: &str, contents: &str) {
    let path = root.join(relative);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, contents).unwrap();
}

fn synthetic_system() -> BuildSystem {
    BuildSystem::Other("synthetic".into())
}

struct SyntheticLoader {
    targets: BTreeMap<String, Target>,
    default_targets: Vec<String>,
}

impl SyntheticLoader {
    fn new(sources: &[&str]) -> Self {
        let mut target = Target::new(TargetKind::Executable, "//build/toolchain:host");
        target.sources = sources.iter().map(|source| (*source).to_string()).collect();
        let mut targets = BTreeMap::new();
        targets.insert("//:app".to_string(), target);
        Self {
            targets,
            default_targets: vec!["//:app".to_string()],
        }
    }

    fn from_targets(targets: &[(&str, &[&str], &[&str])], defaults: &[&str]) -> Self {
        let mut map = BTreeMap::new();
        for (label, sources, deps) in targets {
            let mut target = Target::new(TargetKind::Executable, "//build/toolchain:host");
            target.sources = sources.iter().map(|source| (*source).to_string()).collect();
            target.deps = deps.iter().map(|dep| (*dep).to_string()).collect();
            map.insert((*label).to_string(), target);
        }
        Self {
            targets: map,
            default_targets: defaults.iter().map(|label| (*label).to_string()).collect(),
        }
    }
}

impl BuildLoader for SyntheticLoader {
    fn system(&self) -> BuildSystem {
        synthetic_system()
    }

    fn detect_root(&self, root: &Path) -> bool {
        root.join("synthetic.build").is_file()
    }

    fn load(
        &self,
        _root: &Path,
        selection: &BuildSelection,
        sink: &dyn ProgressSink,
    ) -> Result<BuildGraph, BuildError> {
        sink.phase_start(ProgressPhase::Build, "read the synthetic build");
        Ok(BuildGraph {
            system: self.system(),
            build_dir: selection.build_dir.clone().unwrap_or_default(),
            targets: self.targets.clone(),
            default_targets: self.default_targets.clone(),
            toolchains: BTreeMap::new(),
            platforms: PlatformNames::default(),
            configured: Some(Platform {
                os: "linux".into(),
                cpu: "x86_64".into(),
            }),
            unknown: Vec::new(),
        })
    }
}

struct SyntheticFrontend;

impl Frontend for SyntheticFrontend {
    fn language(&self) -> LanguageId {
        LanguageId::Other("synthetic".into())
    }

    fn handles_file(&self, path: &Path, _context: &FileContext<'_>) -> Option<FileRole> {
        match path.extension().and_then(|extension| extension.to_str()) {
            Some("syn") => Some(FileRole::CompiledUnit),
            Some("rs") => Some(FileRole::PassthroughRust),
            Some("txt") => Some(FileRole::Asset),
            Some("md") => Some(FileRole::Ignored),
            _ => None,
        }
    }

    fn lower(
        &self,
        input: &FrontendInput<'_>,
        _sink: &dyn ProgressSink,
    ) -> Result<LoweredUnit, FrontendError> {
        let trimmed = input.source.trim();
        if trimmed.contains("broken") {
            return Err(FrontendError::new("broken synthetic source"));
        }
        let exit: i32 = trimmed.parse().unwrap_or(0);
        let stem = input
            .path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("run");
        let function_name = if stem == "main" {
            "run".to_string()
        } else {
            format!(
                "fn_{}",
                stem.chars()
                    .map(|character| if character.is_ascii_alphanumeric() {
                        character
                    } else {
                        '_'
                    })
                    .collect::<String>()
            )
        };
        let program = Program {
            functions: vec![Function {
                name: function_name.clone(),
                parameters: vec![],
                return_type: I32,
                body: vec![Statement::Return {
                    value: Expression::new(
                        ExpressionKind::Literal(Literal::Fixed {
                            value: exit.to_string(),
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
        Ok(LoweredUnit::new(self.language(), input.path, program)
            .with_entry(function_name)
            .with_mode(input.mode()))
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Event {
    Phase(ProgressPhase, String),
    TaskStart(ProgressPhase, String),
    TaskEnd(ProgressPhase, String),
    Ready(u64),
    Outcome(ProgressMark, String, Option<Duration>, String),
    Warn(String),
}

#[derive(Default)]
struct Capture {
    events: Mutex<Vec<Event>>,
}

impl ProgressSink for Capture {
    fn phase_start(&self, phase: ProgressPhase, detail: &str) {
        self.events
            .lock()
            .unwrap()
            .push(Event::Phase(phase, detail.to_owned()));
    }

    fn task_start(&self, phase: ProgressPhase, label: &str) -> TaskGuard<'_> {
        self.events
            .lock()
            .unwrap()
            .push(Event::TaskStart(phase, label.to_owned()));
        TaskGuard::new(self, phase, label)
    }

    fn task_end(&self, phase: ProgressPhase, label: &str) {
        self.events
            .lock()
            .unwrap()
            .push(Event::TaskEnd(phase, label.to_owned()));
    }

    fn ready(&self, count: u64) {
        self.events.lock().unwrap().push(Event::Ready(count));
    }

    fn outcome(&self, mark: ProgressMark, label: &str, elapsed: Option<Duration>, detail: &str) {
        self.events.lock().unwrap().push(Event::Outcome(
            mark,
            label.to_owned(),
            elapsed,
            detail.to_owned(),
        ));
    }

    fn warn(&self, message: &str) {
        self.events
            .lock()
            .unwrap()
            .push(Event::Warn(message.to_owned()));
    }
}

#[test]
fn synthetic_frontend_and_build_loader_translate_end_to_end() {
    let root = temp_dir("e2e-root");
    let output = temp_dir("e2e-out");
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&output);
    std::fs::create_dir_all(&root).unwrap();
    write(&root, "synthetic.build", "");
    write(&root, "main.syn", "7\n");

    let mut frontends = FrontendRegistry::empty();
    frontends.register(Box::new(SyntheticFrontend));
    let mut loaders = BuildLoaderRegistry::empty();
    loaders.register(Box::new(SyntheticLoader::new(&["main.syn"])));

    let request = TranslateRequest::new(&root, &output, "synthetic-demo");
    let capture = Capture::default();
    let outcome = translate(&request, &frontends, &loaders, &capture).expect("translates");

    assert_eq!(outcome.package, "synthetic-demo");
    let manifest_file = outcome.file("Cargo.toml").expect("Cargo.toml emitted");
    let manifest: toml::Value =
        toml::from_str(&manifest_file.contents).expect("Cargo.toml is valid TOML");
    assert_eq!(manifest["package"]["name"].as_str(), Some("synthetic-demo"));
    assert_eq!(manifest["package"]["edition"].as_str(), Some("2024"));
    assert_eq!(
        std::fs::read_to_string(output.join("Cargo.toml")).unwrap(),
        manifest_file.contents
    );

    let main_rs = outcome
        .contents("src/main.rs")
        .expect("src/main.rs emitted");
    assert_eq!(
        std::fs::read_to_string(output.join("src/main.rs")).unwrap(),
        main_rs
    );
    assert!(main_rs.contains("fn main"), "{main_rs}");
    assert!(main_rs.contains("run"), "{main_rs}");
    let parsed = uast_treesitter::parse_rust(main_rs).expect("emitted src/main.rs parses");
    assert!(matches!(parsed, uast_core::Uast::Tree(_)));

    assert_eq!(outcome.coverage.translated(), 1);
    assert_eq!(outcome.coverage.total(), 1);
    assert_eq!(outcome.coverage.percent(), 100.0);
    assert!(outcome.coverage.is_complete());

    let events = capture.events.lock().unwrap();
    assert!(events.contains(&Event::Phase(
        ProgressPhase::Build,
        format!("resolve the build in {}", root.display())
    )));
    assert!(
        events
            .iter()
            .any(|event| matches!(event, Event::Phase(ProgressPhase::Translate, _)))
    );
    assert!(events.contains(&Event::Ready(1)));
    assert!(events.contains(&Event::TaskStart(
        ProgressPhase::Translate,
        "main.syn".into()
    )));
    assert!(events.contains(&Event::TaskEnd(ProgressPhase::Translate, "main.syn".into())));
    assert!(events.iter().any(|event| matches!(
        event,
        Event::Outcome(ProgressMark::Done, label, _, detail)
            if label == "main.syn" && detail == "lowered"
    )));
    assert!(
        events
            .iter()
            .any(|event| matches!(event, Event::Phase(ProgressPhase::Generate, _)))
    );
    assert!(events.iter().any(|event| matches!(
        event,
        Event::Outcome(ProgressMark::Done, label, _, _) if label == "synthetic-demo"
    )));
    drop(events);

    std::fs::remove_dir_all(&root).unwrap();
    std::fs::remove_dir_all(&output).unwrap();
}

#[test]
fn refusal_reports_unsupported_language_and_compile_anyway_diagnostics() {
    let root = temp_dir("refusal-root");
    let output = temp_dir("refusal-out");
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&output);
    std::fs::create_dir_all(&root).unwrap();
    write(&root, "synthetic.build", "");
    write(&root, "main.rb", "puts 'hello'\n");
    write(&root, "broken.syn", "broken\n");

    let mut frontends = FrontendRegistry::empty();
    frontends.register(Box::new(SyntheticFrontend));
    let mut loaders = BuildLoaderRegistry::empty();
    loaders.register(Box::new(SyntheticLoader::new(&["broken.syn", "main.rb"])));
    let request = TranslateRequest::new(&root, &output, "refused");
    let capture = Capture::default();

    let error = translate(&request, &frontends, &loaders, &capture).expect_err("must refuse");
    let text = error.to_string();
    assert!(text.contains("1 unsupported language file"), "{text}");
    assert!(text.contains("main.rb"), "{text}");
    assert!(text.contains("broken.syn"), "{text}");
    assert!(text.contains("broken synthetic source"), "{text}");
    assert_eq!(error.unsupported_count(), 1);
    assert_eq!(error.unsupported_files(), [PathBuf::from("main.rb")]);
    assert!(error.messages().iter().any(|message| {
        message.contains("broken.syn") && message.contains("broken synthetic source")
    }));
    assert!(!output.exists(), "a refusal must emit no output");
    drop(capture);

    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn unloaded_build_system_and_buildless_directory_refusals() {
    let unloaded_root = temp_dir("unloaded-root");
    let unloaded_output = temp_dir("unloaded-out");
    let _ = std::fs::remove_dir_all(&unloaded_root);
    let _ = std::fs::remove_dir_all(&unloaded_output);
    std::fs::create_dir_all(&unloaded_root).unwrap();
    write(&unloaded_root, "Makefile", "all:\n\t@true\n");
    write(&unloaded_root, "main.syn", "1\n");

    let mut frontends = FrontendRegistry::empty();
    frontends.register(Box::new(SyntheticFrontend));
    let loaders = BuildLoaderRegistry::empty();
    let capture = Capture::default();
    let request = TranslateRequest::new(&unloaded_root, &unloaded_output, "unloaded");
    let error = translate(&request, &frontends, &loaders, &capture)
        .expect_err("an unregistered build system must refuse");
    let text = error.to_string();
    assert!(text.contains("no loader is registered"), "{text}");
    assert!(text.contains("Make"), "{text}");
    assert!(text.contains("Makefile"), "{text}");
    assert!(!unloaded_output.exists());
    std::fs::remove_dir_all(&unloaded_root).unwrap();

    let buildless_root = temp_dir("buildless-root");
    let buildless_output = temp_dir("buildless-out");
    let _ = std::fs::remove_dir_all(&buildless_root);
    let _ = std::fs::remove_dir_all(&buildless_output);
    std::fs::create_dir_all(&buildless_root).unwrap();
    write(&buildless_root, "main.syn", "5\n");

    let request = TranslateRequest::new(&buildless_root, &buildless_output, "buildless");
    let error = translate(&request, &frontends, &loaders, &capture)
        .expect_err("a buildless directory must refuse without whole_tree");
    let text = error.to_string();
    assert!(text.contains("no build file"), "{text}");
    assert!(text.contains("whole_tree"), "{text}");
    assert!(!buildless_output.exists());

    let request = request.with_options(TranslateOptions::default().with_whole_tree(true));
    let outcome = translate(&request, &frontends, &loaders, &capture)
        .expect("whole_tree translates without a build file");
    assert_eq!(outcome.coverage.percent(), 100.0);
    let main_rs = outcome.file("src/main.rs").expect("src/main.rs emitted");
    assert_eq!(
        std::fs::read_to_string(buildless_output.join("src/main.rs")).unwrap(),
        main_rs.contents
    );
    std::fs::remove_dir_all(&buildless_root).unwrap();
    std::fs::remove_dir_all(&buildless_output).unwrap();
}

#[test]
fn selection_restricts_lowering_to_selected_targets() {
    let root = temp_dir("selection-root");
    let output = temp_dir("selection-out");
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&output);
    std::fs::create_dir_all(&root).unwrap();
    write(&root, "synthetic.build", "");
    write(&root, "one.syn", "1\n");
    write(&root, "two.syn", "2\n");

    let mut frontends = FrontendRegistry::empty();
    frontends.register(Box::new(SyntheticFrontend));
    let mut loaders = BuildLoaderRegistry::empty();
    loaders.register(Box::new(SyntheticLoader::from_targets(
        &[("//:one", &["one.syn"], &[]), ("//:two", &["two.syn"], &[])],
        &["//:one", "//:two"],
    )));
    let selection = BuildSelection {
        targets: vec!["//:one".into()],
        ..BuildSelection::default()
    };
    let request = TranslateRequest::new(&root, &output, "selected").with_selection(selection);
    let capture = Capture::default();
    let outcome = translate(&request, &frontends, &loaders, &capture)
        .expect("the selected target translates");

    let paths: Vec<&Path> = outcome
        .coverage
        .entries()
        .iter()
        .map(|(path, _)| path.as_path())
        .collect();
    assert_eq!(paths, [Path::new("one.syn")]);
    assert_eq!(outcome.coverage.translated(), 1);
    let main_rs = outcome
        .contents("src/main.rs")
        .expect("src/main.rs emitted");
    assert!(main_rs.contains("fn_one"), "{main_rs}");
    assert!(!main_rs.contains("fn_two"), "{main_rs}");

    std::fs::remove_dir_all(&root).unwrap();
    std::fs::remove_dir_all(&output).unwrap();
}

#[test]
fn selection_and_defaults_follow_dependency_closure() {
    let root = temp_dir("closure-root");
    let output = temp_dir("closure-out");
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&output);
    std::fs::create_dir_all(&root).unwrap();
    write(&root, "synthetic.build", "");
    write(&root, "app.syn", "1\n");
    write(&root, "lib.syn", "2\n");
    write(&root, "other.syn", "3\n");

    let mut frontends = FrontendRegistry::empty();
    frontends.register(Box::new(SyntheticFrontend));
    let mut loaders = BuildLoaderRegistry::empty();
    loaders.register(Box::new(SyntheticLoader::from_targets(
        &[
            ("//:app", &["app.syn"], &["//:lib"]),
            ("//:lib", &["lib.syn"], &[]),
            ("//:other", &["other.syn"], &[]),
        ],
        &["//:app"],
    )));
    let request = TranslateRequest::new(&root, &output, "closure");
    let capture = Capture::default();
    let outcome = translate(&request, &frontends, &loaders, &capture)
        .expect("the default target and its dependency translate");

    let paths: Vec<&Path> = outcome
        .coverage
        .entries()
        .iter()
        .map(|(path, _)| path.as_path())
        .collect();
    assert_eq!(paths, [Path::new("app.syn"), Path::new("lib.syn")]);
    let main_rs = outcome
        .contents("src/main.rs")
        .expect("src/main.rs emitted");
    assert!(main_rs.contains("fn_app"), "{main_rs}");
    assert!(main_rs.contains("fn_lib"), "{main_rs}");
    assert!(!main_rs.contains("fn_other"), "{main_rs}");

    std::fs::remove_dir_all(&root).unwrap();
    std::fs::remove_dir_all(&output).unwrap();
}

#[test]
fn ignored_files_are_recorded_and_an_all_ignored_tree_succeeds() {
    let root = temp_dir("ignored-root");
    let output = temp_dir("ignored-out");
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&output);
    std::fs::create_dir_all(&root).unwrap();
    write(&root, "README.md", "# readme\n");
    write(&root, "main.syn", "1\n");

    let mut frontends = FrontendRegistry::empty();
    frontends.register(Box::new(SyntheticFrontend));
    let loaders = BuildLoaderRegistry::empty();
    let capture = Capture::default();
    let request = TranslateRequest::new(&root, &output, "ignored")
        .with_options(TranslateOptions::default().with_whole_tree(true));
    let outcome = translate(&request, &frontends, &loaders, &capture)
        .expect("a mixed tree with an ignored file translates");
    assert_eq!(outcome.coverage.translated(), 1);
    assert_eq!(outcome.coverage.ignored(), 1);
    assert_eq!(outcome.coverage.percent(), 100.0);
    assert!(
        outcome
            .coverage
            .entries()
            .iter()
            .any(|(path, disposition)| {
                path == Path::new("README.md") && *disposition == Disposition::Ignored
            })
    );
    std::fs::remove_dir_all(&root).unwrap();
    std::fs::remove_dir_all(&output).unwrap();

    let only_root = temp_dir("all-ignored-root");
    let only_output = temp_dir("all-ignored-out");
    let _ = std::fs::remove_dir_all(&only_root);
    let _ = std::fs::remove_dir_all(&only_output);
    std::fs::create_dir_all(&only_root).unwrap();
    write(&only_root, "README.md", "# readme\n");
    let request = TranslateRequest::new(&only_root, &only_output, "all-ignored")
        .with_options(TranslateOptions::default().with_whole_tree(true));
    let outcome = translate(&request, &frontends, &loaders, &capture)
        .expect("an all-ignored tree does not refuse");
    assert_eq!(outcome.coverage.total(), 1);
    assert_eq!(outcome.coverage.ignored(), 1);
    assert!(outcome.emitted.is_empty());
    assert!(outcome.copies.is_empty());
    assert!(!only_output.exists());
    std::fs::remove_dir_all(&only_root).unwrap();
}

#[test]
fn copy_colliding_with_an_emitted_path_is_rejected() {
    let root = temp_dir("collision-root");
    let output = temp_dir("collision-out");
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&output);
    std::fs::create_dir_all(&root).unwrap();
    write(&root, "synthetic.build", "");
    write(&root, "main.syn", "1\n");
    write(&root, "src/main.rs", "// passthrough\n");

    let mut frontends = FrontendRegistry::empty();
    frontends.register(Box::new(SyntheticFrontend));
    let mut loaders = BuildLoaderRegistry::empty();
    loaders.register(Box::new(SyntheticLoader::new(&["main.syn", "src/main.rs"])));
    let request = TranslateRequest::new(&root, &output, "collision");
    let capture = Capture::default();
    let error = translate(&request, &frontends, &loaders, &capture)
        .expect_err("a copy over an emitted file must be refused");
    let text = error.to_string();
    assert!(text.contains("collides"), "{text}");
    assert!(text.contains("src/main.rs"), "{text}");
    assert!(!output.exists());
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn absolute_escaping_and_self_copy_paths_are_rejected() {
    for (name, source, expected) in [
        ("absolute-path", "/absolute/source.syn", "absolute"),
        ("escaping-path", "../escape.syn", "escapes"),
        ("absolute-asset", "/shared/logo.txt", "absolute"),
        ("escaping-passthrough", "../outside/lib.rs", "escapes"),
    ] {
        let root = temp_dir(name);
        let output = temp_dir(&format!("{name}-out"));
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&output);
        std::fs::create_dir_all(&root).unwrap();
        write(&root, "synthetic.build", "");
        let mut frontends = FrontendRegistry::empty();
        frontends.register(Box::new(SyntheticFrontend));
        let mut loaders = BuildLoaderRegistry::empty();
        loaders.register(Box::new(SyntheticLoader::new(&[source])));
        let request = TranslateRequest::new(&root, &output, "bad-path");
        let capture = Capture::default();
        let error = translate(&request, &frontends, &loaders, &capture)
            .expect_err("invalid loader source paths must be refused");
        let text = error.to_string();
        assert!(text.contains(expected), "{text}");
        assert!(!output.exists());
        std::fs::remove_dir_all(&root).unwrap();
    }

    let self_root = temp_dir("self-copy-root");
    let _ = std::fs::remove_dir_all(&self_root);
    std::fs::create_dir_all(&self_root).unwrap();
    write(&self_root, "synthetic.build", "");
    write(&self_root, "asset.txt", "data\n");
    let mut frontends = FrontendRegistry::empty();
    frontends.register(Box::new(SyntheticFrontend));
    let mut loaders = BuildLoaderRegistry::empty();
    loaders.register(Box::new(SyntheticLoader::new(&["asset.txt"])));
    let request = TranslateRequest::new(&self_root, &self_root, "self-copy");
    let capture = Capture::default();
    let error = translate(&request, &frontends, &loaders, &capture)
        .expect_err("copying a file onto itself must be refused");
    let text = error.to_string();
    assert!(text.contains("onto itself"), "{text}");
    assert_eq!(
        std::fs::read_to_string(self_root.join("asset.txt")).unwrap(),
        "data\n"
    );
    std::fs::remove_dir_all(&self_root).unwrap();
}

#[test]
fn whole_tree_rerun_with_output_inside_root_succeeds() {
    let root = temp_dir("rerun-root");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    write(&root, "main.syn", "1\n");
    let output = root.join(".").join("out");

    let mut frontends = FrontendRegistry::empty();
    frontends.register(Box::new(SyntheticFrontend));
    let loaders = BuildLoaderRegistry::empty();
    let capture = Capture::default();
    let request = TranslateRequest::new(&root, &output, "rerun")
        .with_options(TranslateOptions::default().with_whole_tree(true));
    let first = translate(&request, &frontends, &loaders, &capture)
        .expect("the first whole_tree run translates");
    assert!(root.join("out").join("Cargo.toml").is_file());

    let second_capture = Capture::default();
    let second = translate(&request, &frontends, &loaders, &second_capture)
        .expect("the second whole_tree run excludes the emitted output");
    assert_eq!(second.coverage.total(), 1);
    assert_eq!(second.coverage.translated(), 1);
    assert_eq!(second.contents("Cargo.toml"), first.contents("Cargo.toml"));
    std::fs::remove_dir_all(&root).unwrap();
}
