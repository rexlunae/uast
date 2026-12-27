use std::path::{Path, PathBuf};
use std::process::Command;
use uast_core::NullProgress;
use uast_translate::{
    BuildLoaderRegistry, FileContext, FileRole, FrontendRegistry, LanguageId, LoweringPolicy,
    TranslateOptions, TranslateRequest, TranslationOutcome, UastSource, translate,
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

fn assert_fixture_matches_python(
    name: &str,
    files: &[(&str, &str)],
    options: TranslateOptions,
    entry: &str,
) -> TranslationOutcome {
    let root = temp_dir(&format!("{name}-root"));
    let output = temp_dir(&format!("{name}-out"));
    for (relative, contents) in files {
        write(&root, relative, contents);
    }
    let request = TranslateRequest::new(&root, &output, name).with_options(options);
    let outcome = translate(
        &request,
        &FrontendRegistry::builtin(),
        &BuildLoaderRegistry::builtin(),
        &NullProgress,
    )
    .unwrap_or_else(|error| panic!("{name} must translate: {error:?}"));
    let expected = python3(&root.join(entry));
    let actual = cargo_run(&output, name);
    assert_eq!(
        actual.status.code(),
        expected.status.code(),
        "{name}: exit status mismatch\nstderr:\n{}\nstdout:\n{}",
        String::from_utf8_lossy(&actual.stderr),
        String::from_utf8_lossy(&actual.stdout)
    );
    assert_eq!(
        actual.stdout,
        expected.stdout,
        "{name}: stdout mismatch\nstderr:\n{}",
        String::from_utf8_lossy(&actual.stderr)
    );
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&output);
    outcome
}

fn strict_static_options() -> TranslateOptions {
    TranslateOptions::default()
        .with_whole_tree(true)
        .with_policy(LoweringPolicy::StrictStatic)
}

#[test]
fn python_static_import_runs_module_initializer_before_main() {
    let main = "from helper import add\nprint(\"main\")\nprint(add(20, 22))\n";
    let helper = "print(\"helper init\")\ndef add(a: int, b: int) -> int:\n    return a + b\n";
    let outcome = assert_fixture_matches_python(
        "import-init",
        &[("main.py", main), ("helper.py", helper)],
        strict_static_options(),
        "main.py",
    );
    let manifest = outcome.contents("Cargo.toml").expect("Cargo.toml emitted");
    assert!(
        !manifest.contains("uast-eval"),
        "the fixture stays static:\n{manifest}"
    );
}

#[test]
fn python_static_relative_import_resolves_from_package_root() {
    let main = "from pkg.worker import value\nprint(value())\n";
    let worker = "from .util import base\n\ndef value() -> int:\n    return base() + 1\n";
    let util = "def base() -> int:\n    return 41\n";
    assert_fixture_matches_python(
        "relative-import",
        &[
            ("main.py", main),
            ("pkg/__init__.py", "\"\"\"pkg\"\"\"\n"),
            ("pkg/worker.py", worker),
            ("pkg/util.py", util),
        ],
        strict_static_options(),
        "main.py",
    );
}

#[test]
fn python_static_same_named_modules_have_distinct_functions() {
    let main = "from pkg_a.util import add as add_a\nfrom pkg_b.util import add as add_b\nprint(add_a(1), add_b(1))\n";
    let util_a = "def add(x: int) -> int:\n    return x + 10\n";
    let util_b = "def add(x: int) -> int:\n    return x + 20\n";
    assert_fixture_matches_python(
        "module-key",
        &[
            ("main.py", main),
            ("pkg_a/__init__.py", "\"\"\"pkg a\"\"\"\n"),
            ("pkg_a/util.py", util_a),
            ("pkg_b/__init__.py", "\"\"\"pkg b\"\"\"\n"),
            ("pkg_b/util.py", util_b),
        ],
        strict_static_options(),
        "main.py",
    );
}

#[test]
fn python_static_dict_insert_persists() {
    let main = "def count() -> int:\n    d: dict[str, int] = {\"a\": 1}\n    d[\"a\"] = 3\n    d[\"b\"] = 2\n    return len(d)\nprint(count())\n";
    assert_fixture_matches_python(
        "dict-insert",
        &[("main.py", main)],
        strict_static_options(),
        "main.py",
    );
}

#[test]
fn python_static_fstring_statement_falls_back_and_keeps_side_effects() {
    let main =
        "def tick() -> int:\n    print(\"tick\")\n    return 1\n\nf\"{tick()}\"\nprint(\"done\")\n";
    let outcome = assert_fixture_matches_python(
        "fstring-statement",
        &[("main.py", main)],
        TranslateOptions::default().with_whole_tree(true),
        "main.py",
    );
    assert!(
        outcome
            .notes
            .iter()
            .any(|note| note.message.contains("dynamic runtime")),
        "the f-string statement must reach dynamic fallback: {:?}",
        outcome.notes
    );
}

#[test]
fn python_static_user_bindings_shadow_builtins() {
    let main = "from helper import emit\n\ndef len(x: int) -> int:\n    return x + 10\n\ndef str(x: int) -> int:\n    return x + 100\n\ndef print(x: int) -> int:\n    return emit(x + 1000)\n\ndef range(n: int) -> list[int]:\n    return [n, n + 1]\n\nprint(0)\nemit(len(5))\nemit(str(1))\nfor x in range(5):\n    print(x)\n";
    let helper = "def emit(x: int) -> int:\n    print(x)\n    return x\n";
    assert_fixture_matches_python(
        "builtins-shadowed",
        &[("main.py", main), ("helper.py", helper)],
        strict_static_options(),
        "main.py",
    );
}

#[test]
fn python_strict_static_refuses_exception_base_class_handler() {
    let root = temp_dir("exception-base-root");
    let output = temp_dir("exception-base-out");
    let main = "def f(n: int) -> int:\n    try:\n        if n < 0:\n            raise ValueError(\"negative\")\n        return n\n    except Exception as e:\n        return -1\n\nprint(f(-1))\n";
    write(&root, "main.py", main);
    let request = TranslateRequest::new(&root, &output, "exception_base_fixture")
        .with_options(strict_static_options());
    let error = translate(
        &request,
        &FrontendRegistry::builtin(),
        &BuildLoaderRegistry::builtin(),
        &NullProgress,
    )
    .expect_err("StrictStatic refuses catching Exception");
    let messages = error.messages();
    assert!(
        messages
            .iter()
            .any(|message| message.contains("catching Exception")),
        "expected a refusal naming the unmodeled exception hierarchy, got {messages:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&output);
}

#[test]
fn python_static_print_formats_floats_like_python() {
    let main = "print(3.0)\nprint(1.0)\nprint(0.25)\n";
    assert_fixture_matches_python(
        "float-print",
        &[("main.py", main)],
        strict_static_options(),
        "main.py",
    );
}

#[test]
fn python_static_nested_script_import_resolves_from_script_directory() {
    let main = "from helper import value\nprint(value())\n";
    let root_helper = "def value() -> int:\n    return 111\n";
    let scripts_helper = "def value() -> int:\n    return 222\n";
    let outcome = assert_fixture_matches_python(
        "nested-script-import",
        &[
            ("scripts/main.py", main),
            ("helper.py", root_helper),
            ("scripts/helper.py", scripts_helper),
        ],
        strict_static_options(),
        "scripts/main.py",
    );
    let manifest = outcome.contents("Cargo.toml").expect("Cargo.toml emitted");
    assert!(
        !manifest.contains("uast-eval"),
        "the fixture stays static:\n{manifest}"
    );
}

#[test]
fn python_static_builtin_use_before_later_definition_keeps_builtin() {
    let main = "print(1)\n\ndef print(x: int) -> int:\n    return 0\n\nprint(2)\n";
    let outcome = assert_fixture_matches_python(
        "binding-order",
        &[("main.py", main)],
        strict_static_options(),
        "main.py",
    );
    let manifest = outcome.contents("Cargo.toml").expect("Cargo.toml emitted");
    assert!(
        !manifest.contains("uast-eval"),
        "the fixture stays static:\n{manifest}"
    );
}

#[test]
fn python_static_diamond_import_runs_shared_initializer_once() {
    let main = "import a\nimport b\nprint(\"main\")\n";
    let a = "import c\nprint(\"a\")\n";
    let b = "import c\nprint(\"b\")\n";
    let c = "print(\"c\")\n";
    assert_fixture_matches_python(
        "diamond-init",
        &[("main.py", main), ("a.py", a), ("b.py", b), ("c.py", c)],
        strict_static_options(),
        "main.py",
    );
}

#[test]
fn python_static_repeated_import_alias_uses_binding_before_use() {
    let main_print =
        "from a import emit as print\nprint(1)\nfrom b import emit as print\nprint(2)\n";
    let a_print = "def emit(x: int) -> int:\n    print(\"a\", x)\n    return x\n";
    let b_print = "def emit(x: int) -> int:\n    print(\"b\", x)\n    return x\n";
    let outcome = assert_fixture_matches_python(
        "repeated-alias-print",
        &[
            ("main.py", main_print),
            ("a.py", a_print),
            ("b.py", b_print),
        ],
        strict_static_options(),
        "main.py",
    );
    let manifest = outcome.contents("Cargo.toml").expect("Cargo.toml emitted");
    assert!(
        !manifest.contains("uast-eval"),
        "the fixture stays static:\n{manifest}"
    );

    let main_f = "from a import emit as f\nprint(f(1))\nfrom b import emit as f\nprint(f(2))\n";
    let a_f = "def emit(x: int) -> int:\n    return x + 10\n";
    let b_f = "def emit(x: int) -> int:\n    return x + 20\n";
    assert_fixture_matches_python(
        "repeated-alias-f",
        &[("main.py", main_f), ("a.py", a_f), ("b.py", b_f)],
        strict_static_options(),
        "main.py",
    );
}

#[test]
fn python_static_package_main_relative_import_resolves_from_package_root() {
    let root = temp_dir("package-main-relative-root");
    let output = temp_dir("package-main-relative-out");
    write(&root, "pkg/__init__.py", "");
    write(
        &root,
        "pkg/__main__.py",
        "from .util import value\nprint(value())\n",
    );
    write(&root, "pkg/util.py", "def value() -> int:\n    return 7\n");
    let request = TranslateRequest::new(&root, &output, "package_main_relative")
        .with_options(strict_static_options());
    let outcome = translate(
        &request,
        &FrontendRegistry::builtin(),
        &BuildLoaderRegistry::builtin(),
        &NullProgress,
    )
    .expect("pkg/__main__.py relative import must translate statically");
    let expected = Command::new("python3")
        .args(["-m", "pkg"])
        .current_dir(&root)
        .output()
        .expect("run python3 -m pkg");
    let actual = cargo_run(&output, "package-main-relative");
    assert_eq!(
        actual.status.code(),
        expected.status.code(),
        "package-main-relative: exit status mismatch\nstderr:\n{}\nstdout:\n{}",
        String::from_utf8_lossy(&actual.stderr),
        String::from_utf8_lossy(&actual.stdout)
    );
    assert_eq!(
        actual.stdout,
        expected.stdout,
        "package-main-relative: stdout mismatch\nstderr:\n{}",
        String::from_utf8_lossy(&actual.stderr)
    );
    let manifest = outcome.contents("Cargo.toml").expect("Cargo.toml emitted");
    assert!(
        !manifest.contains("uast-eval"),
        "the fixture stays static:\n{manifest}"
    );
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&output);
}

#[test]
fn python_static_nested_module_name_uses_imported_name() {
    let main = "from helper import modname\nprint(modname())\n";
    let helper = "def modname() -> str:\n    return __name__\n";
    assert_fixture_matches_python(
        "nested-module-name",
        &[("scripts/main.py", main), ("scripts/helper.py", helper)],
        strict_static_options(),
        "scripts/main.py",
    );
}

#[test]
fn python_static_user_defined_exception_suffixed_function_is_not_builtin() {
    let main = "def ValidationError(msg: str) -> str:\n    return msg\n\ndef f() -> str:\n    return ValidationError(\"bad\")\n\nprint(f())\n";
    assert_fixture_matches_python(
        "user-validation-error",
        &[("main.py", main)],
        strict_static_options(),
        "main.py",
    );
}

#[test]
fn python_static_standalone_script_is_entry() {
    let hello = "print(\"hello\")\nif __name__ == \"__main__\":\n    print(\"main\")\n";
    let outcome = assert_fixture_matches_python(
        "standalone-script",
        &[("hello.py", hello)],
        strict_static_options(),
        "hello.py",
    );
    assert!(
        outcome.contents("src/main.rs").is_some(),
        "a standalone script emits a binary entry: {:?}",
        outcome
            .emitted
            .iter()
            .map(|file| file.path.as_str())
            .collect::<Vec<_>>()
    );
    let manifest = outcome.contents("Cargo.toml").expect("Cargo.toml emitted");
    assert!(
        !manifest.contains("uast-eval"),
        "the fixture stays static:\n{manifest}"
    );
}

#[test]
fn python_static_module_rebinding_before_wrapper_call_is_refused() {
    let root = temp_dir("rebind-refusal-root");
    let output = temp_dir("rebind-refusal-out");
    write(
        &root,
        "main.py",
        "from helper import value\n\ndef report() -> int:\n    return value()\n\nprint(report())\n\ndef value() -> int:\n    return 2\n",
    );
    write(&root, "helper.py", "def value() -> int:\n    return 1\n");
    let request = TranslateRequest::new(&root, &output, "rebind_refusal_fixture")
        .with_options(strict_static_options());
    let error = translate(
        &request,
        &FrontendRegistry::builtin(),
        &BuildLoaderRegistry::builtin(),
        &NullProgress,
    )
    .expect_err("StrictStatic refuses a function that can observe a later rebinding");
    let messages = error.messages();
    assert!(
        messages
            .iter()
            .any(|message| message.contains("bound after")),
        "expected a refusal naming the later binding, got {messages:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&output);
}

#[test]
fn python_static_function_calls_helper_defined_later_is_refused() {
    let root = temp_dir("later-helper-root");
    let output = temp_dir("later-helper-out");
    write(
        &root,
        "main.py",
        "def report() -> int:\n    return value()\n\ndef value() -> int:\n    return 2\n\nprint(report())\n",
    );
    let request = TranslateRequest::new(&root, &output, "later_helper_fixture")
        .with_options(strict_static_options());
    let error = translate(
        &request,
        &FrontendRegistry::builtin(),
        &BuildLoaderRegistry::builtin(),
        &NullProgress,
    )
    .expect_err("StrictStatic refuses a function body that references a helper defined later");
    let messages = error.messages();
    assert!(
        messages
            .iter()
            .any(|message| message.contains("bound after")),
        "expected a refusal naming the later binding, got {messages:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&output);
}

#[test]
fn python_static_forward_call_before_helper_definition_matches_python() {
    let main = "def report() -> int:\n    return value()\n\nprint(report())\n\ndef value() -> int:\n    return 2\n";
    let outcome = assert_fixture_matches_python(
        "forward-before-def",
        &[("main.py", main)],
        TranslateOptions::default().with_whole_tree(true),
        "main.py",
    );
    let manifest = outcome.contents("Cargo.toml").expect("Cargo.toml emitted");
    assert!(
        manifest.contains("uast-eval"),
        "a function body referencing a name bound after its definition must fall back to the dynamic runtime:\n{manifest}"
    );
}

#[test]
fn python_static_alias_reassigned_inside_top_level_if_is_refused() {
    let root = temp_dir("alias-if-root");
    let output = temp_dir("alias-if-out");
    write(
        &root,
        "main.py",
        "import a as target\n\nclass Widget:\n    def __init__(self, x: int):\n        self.x = x\n\n    def value(self) -> int:\n        return 2\n\nif True:\n    target = Widget(0)\nprint(target.value())\n\nimport b as target\n",
    );
    write(&root, "a.py", "def value() -> int:\n    return 1\n");
    write(&root, "b.py", "def value() -> int:\n    return 3\n");
    let request = TranslateRequest::new(&root, &output, "alias_if_fixture")
        .with_options(strict_static_options());
    let error = translate(
        &request,
        &FrontendRegistry::builtin(),
        &BuildLoaderRegistry::builtin(),
        &NullProgress,
    )
    .expect_err(
        "StrictStatic refuses a module alias rebound inside a top-level compound statement",
    );
    let messages = error.messages();
    assert!(
        messages
            .iter()
            .any(|message| message.contains("not defined here")),
        "expected a refusal for the nested rebinding, got {messages:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&output);
}

#[test]
fn python_static_nested_top_level_rebinding_matches_python() {
    let main = "def target() -> int:\n    return 1\n\ndef value() -> int:\n    return 2\n\nif True:\n    target = value()\n\nprint(target())\n";
    let outcome = assert_fixture_matches_python(
        "nested-top-level-binding",
        &[("main.py", main)],
        TranslateOptions::default().with_whole_tree(true),
        "main.py",
    );
    let manifest = outcome.contents("Cargo.toml").expect("Cargo.toml emitted");
    assert!(
        manifest.contains("uast-eval"),
        "a nested top-level rebinding must fall back to the dynamic runtime:\n{manifest}"
    );
}

#[test]
fn python_static_shadowed_builtin_bound_after_function_matches_python() {
    let main = "def report() -> str:\n    return str(41)\n\nprint(report())\n\ndef str(x: int) -> str:\n    return \"late\"\n";
    let outcome = assert_fixture_matches_python(
        "shadowed-builtin-order",
        &[("main.py", main)],
        TranslateOptions::default().with_whole_tree(true),
        "main.py",
    );
    let manifest = outcome.contents("Cargo.toml").expect("Cargo.toml emitted");
    assert!(
        manifest.contains("uast-eval"),
        "the rebinding fixture falls back to the dynamic runtime:\n{manifest}"
    );
}

#[test]
fn python_static_reassigned_module_alias_calls_assigned_object() {
    let main = "import a as target\n\nclass Widget:\n    def __init__(self, x: int):\n        self.x = x\n\n    def value(self) -> int:\n        return 2\n\ntarget = Widget(0)\nprint(target.value())\n\nimport b as target\n";
    let a = "def value() -> int:\n    return 1\n";
    let b = "def value() -> int:\n    return 3\n";
    let outcome = assert_fixture_matches_python(
        "reassigned-module-alias-call",
        &[("main.py", main), ("a.py", a), ("b.py", b)],
        strict_static_options(),
        "main.py",
    );
    let manifest = outcome.contents("Cargo.toml").expect("Cargo.toml emitted");
    assert!(
        !manifest.contains("uast-eval"),
        "the fixture stays static:\n{manifest}"
    );
}

#[test]
fn python_static_reassigned_module_alias_reads_assigned_object_attribute() {
    let main = "import a as target\n\nclass Widget:\n    def __init__(self, value: int):\n        self.value = value\n\ntarget = Widget(2)\nprint(target.value)\n\nimport b as target\n";
    let a = "def value() -> int:\n    return 1\n";
    let b = "def value() -> int:\n    return 3\n";
    let outcome = assert_fixture_matches_python(
        "reassigned-module-alias-attr",
        &[("main.py", main), ("a.py", a), ("b.py", b)],
        strict_static_options(),
        "main.py",
    );
    let manifest = outcome.contents("Cargo.toml").expect("Cargo.toml emitted");
    assert!(
        !manifest.contains("uast-eval"),
        "the fixture stays static:\n{manifest}"
    );
}

#[test]
fn python_static_alias_rebound_by_later_import_calls_new_module() {
    let full = "import a as target\n\nclass Widget:\n    def __init__(self, x: int):\n        self.x = x\n\n    def value(self) -> int:\n        return 2\n\ntarget = Widget(0)\n\nimport b as target\nprint(target.value())\n";
    let a = "def value() -> int:\n    return 1\n";
    let b = "def value() -> int:\n    return 3\n";
    let outcome = assert_fixture_matches_python(
        "alias-rebound-after-assignment",
        &[("main.py", full), ("a.py", a), ("b.py", b)],
        strict_static_options(),
        "main.py",
    );
    let manifest = outcome.contents("Cargo.toml").expect("Cargo.toml emitted");
    assert!(
        !manifest.contains("uast-eval"),
        "the fixture stays static:\n{manifest}"
    );

    let short = "class Widget:\n    def __init__(self, x: int):\n        self.x = x\n\n    def value(self) -> int:\n        return 2\n\ntarget = Widget(0)\n\nimport b as target\nprint(target.value())\n";
    let outcome = assert_fixture_matches_python(
        "alias-rebound-after-assignment-short",
        &[("main.py", short), ("b.py", b)],
        strict_static_options(),
        "main.py",
    );
    let manifest = outcome.contents("Cargo.toml").expect("Cargo.toml emitted");
    assert!(
        !manifest.contains("uast-eval"),
        "the fixture stays static:\n{manifest}"
    );
}

#[test]
fn python_strict_static_refuses_system_exit() {
    let root = temp_dir("system-exit-root");
    let output = temp_dir("system-exit-out");
    write(&root, "main.py", "print(\"before\")\nraise SystemExit()\n");
    let request = TranslateRequest::new(&root, &output, "system_exit_fixture")
        .with_options(strict_static_options());
    let error = translate(
        &request,
        &FrontendRegistry::builtin(),
        &BuildLoaderRegistry::builtin(),
        &NullProgress,
    )
    .expect_err("StrictStatic refuses SystemExit instead of exiting with status 1");
    let messages = error.messages();
    assert!(
        messages
            .iter()
            .any(|message| message.contains("SystemExit is not defined in the static subset")),
        "expected a refusal naming SystemExit, got {messages:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&output);
}
