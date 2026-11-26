# uast-deps

A non-executing frontend for depot_tools `DEPS` files, part of the
[uast](https://github.com/rexlunae/uast) workspace. `parse_deps` reads a
`DEPS` file into a lossless uast tree, and `evaluate_deps` evaluates its
declarative assignments the way gclient does, without running Python, hooks,
subprocesses or network calls.

DEPS is a convention used by Chromium and the depot_tools ecosystem. Its
semantics come from depot_tools, rather than a cross-ecosystem manifest
standard. It is also distinct from the build graph: GN describes Chromium
build targets (see [uast-gn](https://crates.io/crates/uast-gn)); DEPS
describes checkout dependencies and related configuration.

## Usage

```toml
[dependencies]
uast-deps = "0.1"
```

```rust
use uast_deps::{DepsEnvironment, evaluate_deps, parse_deps};

let source = "vars = {'enabled': True}\ndeps = {}\n";
let syntax = parse_deps(source)?;
syntax.check()?;
let mut evaluated = evaluate_deps(source, &DepsEnvironment::default())?;
assert!(evaluated.condition("enabled")?);
# Ok::<(), Box<dyn std::error::Error>>(())
```

## Syntax and supported semantics

`parse_deps` returns a lossless UAST spine with Python grammar identity, source
spans, comments, trivia and grammar fields. It accepts syntactically valid
Python even if evaluation would reject it. `evaluate_deps` separately accepts
only declarative assignments and a documented subset of expressions:

- Strings (ordinary, raw, Unicode, single/triple quoted, adjacent literals),
  nonnegative decimal integers fitting `i64`, booleans, `None`, lists/tuples
  and string-keyed dictionaries.
- String concatenation, `Var('name')`, `Str('literal')`, and simple `{name}`
  templates, including escaped `{{` and `}}` braces.
- Conditions with boolean `and`, `or`, `not`, parentheses, one `==`, `!=` or
  `in` comparison, and tuple/string membership. Boolean operators require
  boolean operands and evaluate every operand, matching depot_tools.

Variables are strings, literal strings or booleans. They are evaluated in two
passes; context precedence is local DEPS vars < inherited vars < builtins <
custom overrides. Unknown overrides are ignored. Ordinary strings in conditions
are recursively evaluated as expressions; `Str` values remain literal. An
unknown condition identifier becomes its own string, as it does in
depot_tools.
`Str` can be an equality operand or a member searched for in a tuple; it cannot
be the container on the right of `in`, matching depot_tools' `ConstantString`.
`DepsValue::json()` intentionally loses `Str` identity for reporting; retain the
typed value for further evaluation.

Unsupported input returns `DepsError`, including imports, executable statements,
arbitrary function calls, comprehensions, f-strings, byte strings, arithmetic,
percent formatting, format specifications/conversions, named Unicode escapes,
annotated assignments, duplicate assignments/keys, and cyclic references.
Unary operations on data, including negative integers, are rejected just as in
the pinned depot_tools evaluator (Python represents `-1` as a unary operation).
This is a supported subset of gclient evaluation, not an implementation of all
Python or all gclient directive schemas. Tuples and lists share the list data
representation; condition syntax still restricts tuple usage to membership.

Source size, node count, nesting depth and evaluated bytes are not limited.
Deep nesting grows the stack on demand instead of overflowing it, and cyclic
variable references in conditions are rejected as cycles.

Assignments are retained generically: Git/CIPD/GCS specs, hooks, recursive DEPS,
include rules and GN argument declarations remain data. Consumers must validate
directive schemas and checkout paths, verify pins/packages, choose host/target
platforms, and generate build configuration. A parsed document is not
evidence of a dependency-complete checkout.

## Recursive DEPS

`EvaluatedDeps::recursedeps(owner, deps_file)` resolves one level of
`recursedeps` the way gclient does. Each entry, either a name or a
`(name, deps_file)` pair, is looked up in `deps`, and you get back its
checkout-relative directory (prefixed with `owner` under
`use_relative_paths`), the DEPS file to read there, and a `RecursionState`.
An entry is `Active` only when it names a Git dependency whose `condition`
holds. A missing entry, a `None` entry, a false condition and CIPD/GCS content
each have their own state. To evaluate the child file, use
`DepsEnvironment::inheriting(&parent)`, which carries the parent's effective
variables into `inherited` with their `Str()` identity:

```rust
use uast_deps::{DepsEnvironment, evaluate_deps};

let parent_source = "vars = {'pin': Str('abc')}\ndeps = {'src/lib': 'https://example.com/lib.git'}\nrecursedeps = ['src/lib']\n";
let mut parent = evaluate_deps(parent_source, &DepsEnvironment::default())?;
for dep in parent.recursedeps("src", "DEPS")? {
    if dep.state.is_active() {
        let child_source = "deps = {'src/lib/x': 'https://example.com/x@' + Var('pin')}\n";
        let child = evaluate_deps(child_source, &DepsEnvironment::inheriting(&parent))?;
        assert!(child.statements["deps"].dict()?.contains_key("src/lib/x"));
    }
}
# Ok::<(), Box<dyn std::error::Error>>(())
```

`DepsEnvironment` and `DepsValue` serialize with each value's variant intact
(`{"Literal": "abc"}` beside `{"String": "abc"}`), so an environment can be
written out and read back without losing the distinction gclient draws between
`Str('x')` and `'x'`.

## Compatibility evidence

Reference: official depot_tools `gclient_eval.py` at
`96a7c1418eedaa6bea333a8941e8a0078681b4d0`.
Chromium root DEPS at `a6c0e6adf03bd978444f858aad7e0ba2f940149b`
evaluated identically for explicit macOS/ARM64 and Linux/x64 configurations:
10 assignments, 429 dependencies, 159 effective variables and 70 distinct
dependency condition expressions. Hooks were inspected as data and never run.

For a local comparison, generate plain JSON environment maps (`builtins`,
`inherited`, `overrides`; boolean/string values), then run, from a checkout
of the [uast repository](https://github.com/rexlunae/uast):

```sh
cargo run -p uast-deps --example inspect_deps -- /checkout/DEPS environment.json > actual.json
python3 crates/uast-deps/tests/compare_gclient.py --depot-tools /checkout/depot_tools --deps /checkout/DEPS --environment environment.json --actual actual.json
```

The oracle script requires the reference depot_tools commit above. It uses
gclient's declarative evaluator, not Python execution of the DEPS file. Ordinary
workspace tests do not need Python, network access or a Chromium checkout.

## Through `uast-grammar`

The `deps` feature of [uast-grammar](https://crates.io/crates/uast-grammar),
off by default, re-exports this crate as `uast_grammar::deps`
(`uast_grammar::deps::evaluate_deps`).

## License

MIT. See [LICENSE](LICENSE).
