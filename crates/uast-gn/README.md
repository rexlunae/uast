# uast-gn

GN is the build language of Chromium and the projects around it. This crate,
part of the [uast](https://github.com/rexlunae/uast) workspace, reads it as a
language of its own (`code:gn`) and evaluates a build from its files, the way
`gn gen` does, into a [uast-build](https://crates.io/crates/uast-build)
`BuildGraph`. Nothing is run: neither `gn` nor `ninja`, nor the scripts the
build names.

## Usage

```toml
[dependencies]
uast-gn = "0.1"
```

`parse` gives a lossless tree (language `code:gn`): every token, comments
included, is a leaf at its span, under the node of its construct. Each node
has its `syntax_kind` (`file`, `assignment`, `call`, `condition`, `list`,
...) and the nearest core node type.

```rust
use uast_gn::{NodeKind, kind_of, parse};

let source = "executable(\"app\") {\n  sources = [ \"main.cc\" ]  # the program\n}\n";
let tree = parse(source, "//BUILD.gn")?;
assert_eq!(kind_of(&tree, tree.body().unwrap()), Some(NodeKind::File));

let comment = tree.pre_order_ids().into_iter()
    .find(|&id| kind_of(&tree, id) == Some(NodeKind::Comment))
    .unwrap();
let span = tree.node(comment).span;
assert_eq!(&source[span.start as usize..span.end as usize], "# the program");
# Ok::<(), uast_gn::Error>(())
```

`evaluate` reads a build from its source root. Here the files are written to
a temporary directory first:

```rust
use uast_gn::uast_build::TargetKind;
use uast_gn::{FileSystem, Settings, evaluate};

let root = std::env::temp_dir().join(format!("uast-gn-{}", std::process::id()));
for (path, text) in [
    (".gn", r#"buildconfig = "//build/BUILDCONFIG.gn""#),
    ("build/BUILDCONFIG.gn", r#"set_default_toolchain("//build/toolchain:cc")"#),
    ("build/toolchain/BUILD.gn", r#"toolchain("cc") {
      tool("cxx") { command = "clang++ -c {{source}}" }
    }"#),
    ("BUILD.gn", r#"executable("app") {
      sources = [ "main.cc" ]
      defines = [ "APP" ]
    }"#),
] {
    std::fs::create_dir_all(root.join(path).parent().unwrap())?;
    std::fs::write(root.join(path), text)?;
}

let graph = evaluate(Settings::new(&root, "out/Default"), &mut FileSystem)?;
let app = &graph.targets["//:app"];
assert_eq!(app.kind, TargetKind::Executable);
assert_eq!(app.sources, ["main.cc"]);
assert_eq!(app.defines, ["APP"]);
let cxx = graph.toolchains["//build/toolchain:cc"].cxx.as_deref();
assert_eq!(cxx, Some("clang++ -c {{source}}"));
# std::fs::remove_dir_all(&root)?;
# Ok::<(), Box<dyn std::error::Error>>(())
```

## What `evaluate` does

`evaluate` does what `gn gen` does, without running `gn`, `ninja` or any
script:

- `.gn` (the dotfile) is run first; its `default_args` are build arguments,
  under those of the build directory's `args.gn`.
- `BUILDCONFIG.gn` runs once for each toolchain the build uses, with the
  toolchain's `toolchain_args` over the build arguments; its scope is where
  every file of that toolchain starts.
- Starting from the root `BUILD.gn`, each file a target's dependencies or
  configs name is run in that label's toolchain, falling back to the
  `secondary_source` tree.
- Imports run once per toolchain; their variables (except `_private` ones),
  templates and defaults are copied in. `declare_args`, `set_defaults`,
  templates with `invoker` and `target_name`, `foreach`,
  `forward_variables_from`, conditions and the string, path, label and
  filter functions behave as GN documents them.
- Configurations apply in GN's order: the target's own values, its
  `configs`, its own `all_dependent_configs` and `public_configs`, then those
  its dependencies pass on (`all_dependent_configs` from everything it links,
  `public_configs` from direct dependencies and through `public_deps`).
  Defines and include directories keep their first occurrence.

`evaluate_with_platforms` gives the platforms the files read declare (each
`target_os` and `target_cpu` they compare against) even when the evaluation
stops partway. With `Settings::elsewhere`, a build is evaluated for a platform
other than the machine's: what it asks about the machine and the machine
cannot answer (a toolchain probe that fails, an SDK file that is not there)
is an `Unknown` value, and an assert on one is noted in the graph's `unknown`
instead of stopping the build.

## Hosts

Files are read, directories listed and `exec_script` answered through a
`Host`. `FileSystem` reads the disk and refuses `exec_script`, naming the
script. With the `python` feature, `PythonScripts` reads the disk too and
runs each script in-process through
[uast-python](https://crates.io/crates/uast-python), in the build directory,
with modules found beside the script; its standard output is the result, and
a nonzero exit or Python the frontend cannot run is an error naming the
script. No `python3` is started.

Errors (`uast_gn::Error`) name the file, line and column, and the calls that
led there.

## Limits

Not done yet: GN's `check`-time rules (visibility, `assert_no_deps`, header
checking), `metadata` collection, and pools.

## Through `uast-grammar`

The `gn` feature of [uast-grammar](https://crates.io/crates/uast-grammar),
off by default, re-exports this crate as `uast_grammar::gn`
(`uast_grammar::gn::evaluate`) and turns on the `build` feature
(`uast_grammar::build`). The facade does not turn on this crate's `python`
feature.

## License

MIT. See [LICENSE](LICENSE).
