use std::path::{Path, PathBuf};
use std::process::Command;
use uast_core::NullProgress;
use uast_translate::{
    BuildLoaderRegistry, FileContext, FileRole, FrontendRegistry, LanguageId, LoweringPolicy,
    TranslateOptions, TranslateRequest, UastSource, translate,
};

const STATIC_MAIN: &str = r#"from helper import add

def fact(n: int) -> int:
    if n <= 1:
        return 1
    return n * fact(n - 1)

def divmods(a: int, b: int) -> int:
    q = a // b
    r = a % b
    return q * 100 + r

def π(x: int) -> int:
    return x * x

class Point:
    def __init__(self, x: int, y: int):
        self.x = x
        self.y = y

    def total(self) -> int:
        return self.x + self.y

def caught(n: int) -> int:
    try:
        if n < 0:
            raise ValueError("negative")
        return n
    except ValueError as e:
        print("caught", e)
        return 0

def containers() -> int:
    xs: list[int] = [1, 2, 3]
    xs.append(4)
    d: dict[str, int] = {"a": 1, "b": 2}
    s: set[int] = {1, 2, 3}
    t: tuple[int, str] = (7, "x")
    found = "a" in d
    present = 4 in s
    if found and present:
        return len(xs) + len(d) + len(s) + len(t) + xs[3]
    return 0

def area(w: float, h: float) -> float:
    return w * h

p = Point(3, 4)
print(fact(100))
print(divmods(-7, 3), divmods(7, -3))
print(π(9), p.total())
print(add(20, 22))
print(caught(-1), caught(5))
print(containers(), area(1.5, 3.0))
"#;

const STATIC_HELPER: &str = r#"def add(a: int, b: int) -> int:
    return a + b
"#;

const DYNAMIC_MAIN: &str = r#"class Box:
    pass

b = Box()
setattr(b, "value", 41)
b.value += 1
print(b.value)

data = {"a": 1, "b": "two", "c": [3]}
comp = {k: v for k, v in data.items()}
print(comp["a"], comp["b"], comp["c"])
"#;

fn temp_dir(name: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("wave1-python")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    path
}

fn write(root: &Path, relative: &str, contents: &str) {
    let path = root.join(relative);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, contents).unwrap();
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn python3(script: &Path) -> std::process::Output {
    Command::new("python3")
        .arg(script)
        .output()
        .expect("run python3")
}

fn cargo_run(output: &Path, name: &str) -> std::process::Output {
    let scratch = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("wave1-python-run-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    let package = scratch.join("package");
    copy_tree(output, &package);
    let manifest = package.join("Cargo.toml");
    let contents = std::fs::read_to_string(&manifest).unwrap();
    if !contents.contains("[workspace]") {
        std::fs::write(&manifest, format!("{contents}\n[workspace]\n")).unwrap();
    }
    let result = Command::new(env!("CARGO"))
        .args(["run", "--quiet", "--offline", "--manifest-path"])
        .arg(&manifest)
        .env("CARGO_TARGET_DIR", scratch.join("target"))
        .output()
        .expect("run cargo");
    let _ = std::fs::remove_dir_all(&scratch);
    result
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

#[test]
fn python_static_subset_emits_zero_runtime_rust() {
    let root = temp_dir("static-root");
    let output = temp_dir("static-out");
    write(&root, "main.py", STATIC_MAIN);
    write(&root, "helper.py", STATIC_HELPER);
    let request = TranslateRequest::new(&root, &output, "python_static_fixture")
        .with_options(TranslateOptions::default().with_whole_tree(true));
    let outcome = translate(
        &request,
        &FrontendRegistry::builtin(),
        &BuildLoaderRegistry::builtin(),
        &NullProgress,
    )
    .expect("the typed Python subset translates statically");
    let manifest = outcome.contents("Cargo.toml").expect("Cargo.toml emitted");
    assert!(
        !manifest.contains("uast-eval"),
        "the static crate must not depend on the dynamic runtime:\n{manifest}"
    );
    assert!(
        manifest.contains("num-bigint"),
        "the static crate uses unbounded integers:\n{manifest}"
    );

    let expected = python3(&root.join("main.py"));
    let actual = cargo_run(&output, "static");
    assert_eq!(
        actual.status.code(),
        expected.status.code(),
        "exit status mismatch\nstderr:\n{}\nstdout:\n{}",
        String::from_utf8_lossy(&actual.stderr),
        String::from_utf8_lossy(&actual.stdout)
    );
    assert_eq!(
        actual.stdout,
        expected.stdout,
        "stdout mismatch\nstderr:\n{}\noutput Cargo.toml:\n{}",
        String::from_utf8_lossy(&actual.stderr),
        manifest
    );
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&output);
}

#[test]
fn python_dynamic_module_falls_back_by_default_and_notes_migration_md() {
    let root = temp_dir("dynamic-root");
    let output = temp_dir("dynamic-out");
    write(&root, "main.py", DYNAMIC_MAIN);
    let options = TranslateOptions::default()
        .with_whole_tree(true)
        .with_uast_source(UastSource::Path(workspace_root()));
    let request =
        TranslateRequest::new(&root, &output, "python_dynamic_fixture").with_options(options);
    let outcome = translate(
        &request,
        &FrontendRegistry::builtin(),
        &BuildLoaderRegistry::builtin(),
        &NullProgress,
    )
    .expect("a dynamic Python module falls back under the default policy");
    let manifest = outcome.contents("Cargo.toml").expect("Cargo.toml emitted");
    assert!(
        manifest.contains("uast-eval"),
        "the dynamic crate must depend on uast-eval:\n{manifest}"
    );
    assert!(
        manifest.contains("uast-python"),
        "the dynamic crate must depend on the Python host:\n{manifest}"
    );
    let migration = outcome
        .contents("MIGRATION.md")
        .expect("MIGRATION.md emitted");
    assert!(
        migration.contains("dynamic runtime") && migration.contains("uast-eval"),
        "MIGRATION.md must record dynamic runtime usage:\n{migration}"
    );
    assert!(
        outcome
            .notes
            .iter()
            .any(|note| note.message.contains("dynamic runtime")),
        "the translation outcome must record the dynamic note: {:?}",
        outcome.notes
    );

    let expected = python3(&root.join("main.py"));
    let actual = cargo_run(&output, "dynamic");
    assert_eq!(
        actual.status.code(),
        expected.status.code(),
        "exit status mismatch\nstderr:\n{}\nstdout:\n{}",
        String::from_utf8_lossy(&actual.stderr),
        String::from_utf8_lossy(&actual.stdout)
    );
    assert_eq!(
        actual.stdout,
        expected.stdout,
        "stdout mismatch\nstderr:\n{}\noutput Cargo.toml:\n{}",
        String::from_utf8_lossy(&actual.stderr),
        manifest
    );
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&output);
}

#[test]
fn python_strict_static_refuses_dynamic_construct_with_location() {
    let root = temp_dir("strict-root");
    let output = temp_dir("strict-out");
    write(&root, "main.py", DYNAMIC_MAIN);
    let options = TranslateOptions::default()
        .with_whole_tree(true)
        .with_policy(LoweringPolicy::StrictStatic);
    let request =
        TranslateRequest::new(&root, &output, "python_strict_fixture").with_options(options);
    let error = translate(
        &request,
        &FrontendRegistry::builtin(),
        &BuildLoaderRegistry::builtin(),
        &NullProgress,
    )
    .expect_err("StrictStatic refuses a dynamic Python module");
    let messages = error.messages();
    let located = messages.iter().any(|message| {
        message.starts_with("main.py:5:1:")
            || message.contains("main.py:5:1:")
            || (message.contains("main.py:") && message.contains(":5:"))
    });
    assert!(
        located,
        "expected a file:line:col diagnostic for main.py:5:1, got {messages:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&output);
}

#[test]
fn python_frontend_is_registered_in_builtin_registry() {
    let registry = FrontendRegistry::builtin();
    assert!(
        registry.languages().contains(&LanguageId::Python),
        "PythonFrontend must be registered in FrontendRegistry::builtin()"
    );
    let root = Path::new("/src");
    let context = FileContext::whole_tree(root);
    let (frontend, role) = registry
        .resolve(Path::new("main.py"), &context)
        .expect("the built-in registry resolves Python files");
    assert_eq!(frontend.language(), LanguageId::Python);
    assert_eq!(role, FileRole::CompiledUnit);
    assert!(registry.resolve(Path::new("main.rb"), &context).is_none());
}
