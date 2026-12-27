use std::path::{Path, PathBuf};
use std::process::Command;
use uast_core::NullProgress;
use uast_translate::{
    BuildLoaderRegistry, FrontendRegistry, LoweringPolicy, TranslateOptions, TranslateRequest,
    UastSource, translate,
};

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("workspace root")
        .to_path_buf()
}

fn target_dir() -> PathBuf {
    std::env::var("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| workspace_root().join("target"))
}

fn temp_dir(name: &str) -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("wave1-js-ts")
        .join(format!("{name}-{}", std::process::id()))
}

fn write(root: &Path, relative: &str, contents: &str) {
    let path = root.join(relative);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, contents).unwrap();
}

fn options(root: &Path) -> TranslateOptions {
    TranslateOptions::default()
        .with_whole_tree(true)
        .with_uast_source(UastSource::Path(root.to_path_buf()))
}

fn translate_tree(
    root: &Path,
    output: &Path,
    package: &str,
    options: TranslateOptions,
) -> Result<uast_translate::TranslationOutcome, uast_translate::TranslateError> {
    let request = TranslateRequest::new(root, output, package).with_options(options);
    translate(
        &request,
        &FrontendRegistry::builtin(),
        &BuildLoaderRegistry::empty(),
        &NullProgress,
    )
}

fn cargo(manifest: &Path, args: &[&str]) -> std::process::Output {
    let text = std::fs::read_to_string(manifest).unwrap();
    if !text.contains("[workspace]") {
        std::fs::write(manifest, format!("{text}\n[workspace]\n")).unwrap();
    }
    Command::new(env!("CARGO"))
        .arg(args[0])
        .args(&args[1..])
        .arg("--offline")
        .arg("--manifest-path")
        .arg(manifest)
        .env("CARGO_TARGET_DIR", target_dir())
        .env("CARGO_NET_OFFLINE", "true")
        .output()
        .expect("run cargo")
}

#[test]
fn typescript_annotated_project_emits_zero_runtime_rust() {
    let base = temp_dir("ts-static");
    let root = base.join("src");
    let output = base.join("out");
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&root).unwrap();

    write(
        &root,
        "shape.ts",
        r#"export interface Shape {
  area(): number;
}

export type Figure =
  | { kind: "circle"; radius: number }
  | { kind: "square"; side: number };

export function area(fig: Figure): number {
  switch (fig.kind) {
    default:
      return 0.0;
    case "circle":
      return 3.0 * fig.radius * fig.radius;
    case "square":
      return fig.side * fig.side;
  }
}

export function totalArea(): number {
  return area({ kind: "circle", radius: 2.0 }) + area({ kind: "square", side: 3.0 });
}

export function identity<T>(value: T): number {
  return 1.0;
}
"#,
    );
    write(
        &root,
        "math.ts",
        r#"export function add(a: number, b: number): number {
  return a + b;
}

function maybe(flag: boolean): number | null {
  if (flag) {
    return 5.0;
  }
  return null;
}

export function hasValue(flag: boolean): boolean {
  const value = maybe(flag);
  if (value !== null) {
    return true;
  }
  return false;
}

export async function fetchValue(): Promise<number> {
  return 7.0;
}

export async function awaitValue(p: Promise<number>): Promise<number> {
  return await p;
}
"#,
    );
    write(
        &root,
        "main.ts",
        r#"import { totalArea } from "./shape";
import { add, hasValue } from "./math";

function main(): number {
  const twice = (x: number): number => x * 2.0;
  const xs: number[] = [1.0, 2.0, 3.0];
  xs.push(4.0);
  const scores = new Map<string, number>();
  scores.set("alice", 10.0);
  scores.set("bob", 20.0);
  const seen = new Set<string>();
  seen.add("a");
  seen.add("b");
  console.log(add(twice(4.0), totalArea()));
  console.log(xs.length);
  console.log(scores.size);
  console.log(scores.has("alice"));
  console.log(seen.has("a"));
  console.log(hasValue(true));
  console.log(hasValue(false));
  return 0.0;
}
"#,
    );

    let package = "ts_annotated_demo";
    let outcome = translate_tree(&root, &output, package, options(&workspace_root()))
        .expect("annotated TypeScript translates statically");
    let manifest = outcome.contents("Cargo.toml").expect("Cargo.toml emitted");
    assert!(
        !manifest.contains("uast-eval"),
        "static TypeScript crate must not depend on uast-eval:\n{manifest}"
    );
    assert!(
        outcome.contents("src/main.rs").is_some(),
        "entry binary emitted"
    );

    let expected = "29\n4\n2\ntrue\ntrue\ntrue\nfalse\n";
    let test_source = format!(
        r#"#[test]
fn printed_output_matches() {{
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_{package}"))
        .output()
        .expect("run translated binary");
    assert!(output.status.success(), "binary failed: {{output:?}}");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        {expected:?}
    );
}}
"#
    );
    write(&output, "tests/printed_output.rs", &test_source);

    let result = cargo(&output.join("Cargo.toml"), &["test"]);
    assert!(
        result.status.success(),
        "cargo test failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
fn javascript_core_ecmascript_translates_and_matches_oracle() {
    let base = temp_dir("js-dynamic");
    let root = base.join("src");
    let output = base.join("out");
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&root).unwrap();
    write(
        &root,
        "math.mjs",
        r#"export function add(a, b) {
  return a + b;
}

export function makeAdder(base) {
  return function (x) {
    return base + x;
  };
}
"#,
    );
    write(
        &root,
        "main.mjs",
        r#"import { add, makeAdder } from "./math.mjs";

function Counter(start) {
  this.count = start;
}

Counter.prototype.inc = function (by) {
  this.count = this.count + by;
  return this.count;
};

function double(x) {
  return x * 2;
}

async function doubled() {
  const value = await Promise.resolve(21);
  console.log(value * 2);
}

function main() {
  const adder = makeAdder(10);
  console.log(adder(5));
  const counter = new Counter(3);
  console.log(counter.inc(4));
  const xs = [1, 2, 3];
  xs.push(4);
  console.log(xs.map((x) => x * 2).join(","));
  console.log(add(2, 3));
  const map = new Map();
  map.set("a", 1);
  map.set("b", 2);
  console.log(map.get("a"));
  console.log(map.size);
  const set = new Set();
  set.add("x");
  set.add("y");
  set.add("x");
  console.log(set.size);
  console.log(JSON.stringify({ name: "uast", ok: true }));
  const parsed = JSON.parse("{\"n\": 42}");
  console.log(parsed.n);
  const pattern = new RegExp("^ab+$");
  console.log(pattern.test("abbb"));
  console.log(pattern.test("ac"));
  try {
    throw new Error("boom");
  } catch (error) {
    console.log(error.message);
  } finally {
    console.log("done");
  }
  Promise.resolve(21).then((value) => double(value)).then((value) => console.log(value));
  return 0;
}

main();
doubled();
"#,
    );

    let oracle = Command::new("node")
        .arg("main.mjs")
        .current_dir(&root)
        .output()
        .expect("node runs the JavaScript oracle");
    assert!(
        oracle.status.success(),
        "node oracle failed: {}",
        String::from_utf8_lossy(&oracle.stderr)
    );

    let package = "js_core_demo";
    let outcome = translate_tree(&root, &output, package, options(&workspace_root()))
        .expect("Core ECMAScript translates to the dynamic runtime");
    let manifest = outcome.contents("Cargo.toml").expect("Cargo.toml emitted");
    assert!(
        manifest.contains("uast-javascript"),
        "dynamic crate depends on the JavaScript host:\n{manifest}"
    );
    let result = cargo(&output.join("Cargo.toml"), &["run", "--quiet"]);
    assert!(
        result.status.success(),
        "translated program failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&oracle.stdout),
        "translated output must match the node oracle"
    );
}

#[test]
fn javascript_core_regressions_match_oracle() {
    let base = temp_dir("js-regressions");
    let output = base.join("out");
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    write(
        &base,
        "src/math.mjs",
        r#"export function add(a, b) {
  return a + b;
}
"#,
    );
    write(
        &base,
        "src/main.mjs",
        r#"import { add } from "./math.mjs";

let zero;
const map = new Map();
const chained = map.set("a", 1).set("b", 2).get("a");
const text = JSON.parse("\"caf\u00e9 \\uD83D\\uDE00\"");

async function main() {
  console.log(1 + "a");
  console.log(add(2, 3));
  console.log(0 ?? 5);
  console.log(zero ?? "x");
  console.log(chained);
  console.log(new Map().set("k", 7).get("k"));
  console.log(text);
  const promise = new Promise((resolve) => resolve(9));
  console.log(await promise);
  console.log(await promise.then(() => 10));
  const rejected = new Promise((resolve, reject) => reject("boom"));
  console.log(await rejected.catch((reason) => reason + "!"));
}

main();
"#,
    );

    let oracle = Command::new("node")
        .arg("main.mjs")
        .current_dir(base.join("src"))
        .output()
        .expect("node runs the JavaScript oracle");
    assert!(
        oracle.status.success(),
        "node oracle failed: {}",
        String::from_utf8_lossy(&oracle.stderr)
    );

    let package = "js_core_regressions";
    translate_tree(&base, &output, package, options(&workspace_root()))
        .expect("Core ECMAScript translates to the dynamic runtime");
    let result = cargo(&output.join("Cargo.toml"), &["run", "--quiet"]);
    assert!(
        result.status.success(),
        "translated program failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&oracle.stdout),
        "translated output must match the node oracle"
    );
}

#[test]
fn typescript_strict_static_refuses_exported_declaration_with_location() {
    let base = temp_dir("ts-export");
    let root = base.join("src");
    let output = base.join("out");
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&root).unwrap();
    write(&root, "main.ts", "export const answer: number = 1.0;\n");

    let error = translate_tree(
        &root,
        &output,
        "ts_export_demo",
        options(&workspace_root()).with_policy(LoweringPolicy::StrictStatic),
    )
    .expect_err("an exported const is refused under StrictStatic");
    let text = error.to_string();
    assert!(text.contains("main.ts:1:"), "location missing: {text}");
    assert!(
        text.contains("export declaration"),
        "construct missing: {text}"
    );
    assert!(!output.exists(), "no crate is emitted on refusal");
}

#[test]
fn typescript_strict_static_refuses_conditional_type_with_location() {
    let base = temp_dir("ts-strict");
    let root = base.join("src");
    let output = base.join("out");
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&root).unwrap();
    write(
        &root,
        "main.ts",
        "// strict static refusal\ntype Value = string extends number ? 1 : 2;\nexport function run(): number {\n  return 0.0;\n}\n",
    );

    let error = translate_tree(
        &root,
        &output,
        "ts_strict_demo",
        options(&workspace_root()).with_policy(LoweringPolicy::StrictStatic),
    )
    .expect_err("a conditional type is refused under StrictStatic");
    let text = error.to_string();
    assert!(text.contains("main.ts:2:"), "location missing: {text}");
    assert!(
        text.contains("conditional type"),
        "construct missing: {text}"
    );
    assert!(!output.exists(), "no crate is emitted on refusal");
}
