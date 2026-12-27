use crate::{JsHost, lower_source};
use uast_eval::{Code, Interpreter, Value};

fn run_with_host(host: JsHost, source: &str) -> Value {
    let program = lower_source(source).expect("source lowers");
    let mut interpreter = Interpreter::new(host);
    interpreter.run(program).expect("program runs")
}

fn run(source: &str) -> Value {
    run_with_host(JsHost::new(), source)
}

fn value(module: &Value, name: &str) -> Value {
    let Value::Map(map) = module else {
        panic!("module is not a map: {module:?}");
    };
    map.borrow()
        .get_str(name)
        .unwrap_or_else(|| panic!("module has no binding {name:?}"))
}

fn text(value: &Value) -> String {
    super::values::to_string(value)
}

#[test]
fn add_concatenates_as_javascript_does() {
    let module = run(r#"
let number = 1 + 2;
let text = 1 + "a";
let flag = true + "!";
let flagSum = true + 1;
let suffix = "x";
suffix += 1;
let zero;
let maybe = 0;
let fallback = maybe ?? 5;
let missing = zero ?? "x";
let calls = 0;
function bump() {
  calls = calls + 1;
  return 9;
}
let kept = bump() ?? 7;
let skipped = 5 ?? bump();
"#);
    assert_eq!(text(&value(&module, "number")), "3");
    assert_eq!(text(&value(&module, "text")), "1a");
    assert_eq!(text(&value(&module, "flag")), "true!");
    assert_eq!(text(&value(&module, "flagSum")), "2");
    assert_eq!(text(&value(&module, "suffix")), "x1");
    assert_eq!(text(&value(&module, "fallback")), "0");
    assert_eq!(text(&value(&module, "missing")), "x");
    assert_eq!(text(&value(&module, "calls")), "1");
    assert_eq!(text(&value(&module, "kept")), "9");
    assert_eq!(text(&value(&module, "skipped")), "5");
}

#[test]
fn module_import_resolves_registered_subdirectory_path() {
    let mut host = JsHost::new();
    let math = lower_source("export function add(a, b) { return a + b; }").expect("math lowers");
    host.add_module("src/math.mjs", Code::new(math));
    let utility =
        lower_source("export function twice(value) { return value * 2; }").expect("util lowers");
    host.add_module("src/lib/util.mjs", Code::new(utility));
    let module = run_with_host(
        host,
        r#"
import { add } from "./math.mjs";
import { twice } from "./lib/util.mjs";
let sum = add(2, 3);
let doubled = twice(7);
"#,
    );
    assert_eq!(text(&value(&module, "sum")), "5");
    assert_eq!(text(&value(&module, "doubled")), "14");
}

#[test]
fn constructed_promise_supports_await_then_and_catch() {
    let module = run(r#"
let awaitedValue = 0;
let thenValue = 0;
let catchValue = "none";
const promise = new Promise((resolve) => resolve(41));
async function execute() {
  awaitedValue = await promise;
  thenValue = await promise.then((value) => value + 1);
  const rejected = new Promise((resolve, reject) => reject("boom"));
  catchValue = await rejected.catch((reason) => reason + "!");
}
execute();
"#);
    assert_eq!(text(&value(&module, "awaitedValue")), "41");
    assert_eq!(text(&value(&module, "thenValue")), "42");
    assert_eq!(text(&value(&module, "catchValue")), "boom!");
}

#[test]
fn map_and_set_methods_return_the_original_collection() {
    let module = run(r#"
const map = new Map();
let chained = map.set("a", 1).set("b", 2).get("a");
let after = map.set("a", 3).get("a");
let inline = new Map().set("k", 9).get("k");
let mapSize = map.size;
const set = new Set();
set.add("x").add("y").add("x");
let setSize = set.size;
let found = set.add("z").has("x");
"#);
    assert_eq!(text(&value(&module, "chained")), "1");
    assert_eq!(text(&value(&module, "after")), "3");
    assert_eq!(text(&value(&module, "inline")), "9");
    assert_eq!(text(&value(&module, "mapSize")), "2");
    assert_eq!(text(&value(&module, "setSize")), "2");
    assert_eq!(text(&value(&module, "found")), "true");
}

#[test]
fn json_parse_decodes_utf8_and_json_escapes() {
    let module = run(r#"
let text = JSON.parse("\"h\u00e9llo \\uD83D\\uDE00 \\b\\f\"");
let object = JSON.parse("{\"caf\u00e9\":\"na\u00efve\"}");
let entry = object["caf\u00e9"];
"#);
    assert_eq!(text(&value(&module, "text")), "héllo 😀 \u{0008}\u{000c}");
    assert_eq!(text(&value(&module, "entry")), "naïve");
}
