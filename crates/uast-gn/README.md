# GN

GN is the build language of Chromium and the projects around it. This crate
reads it as a language of its own and evaluates a build from its files.

```rust,no_run
use uast_gn::{FileSystem, Settings, evaluate, parse};

let tree = parse("executable(\"app\") {\n  sources = [ \"main.cc\" ]\n}\n", "//BUILD.gn")?;
let graph = evaluate(Settings::new("/path/to/src", "out/Default"), &mut FileSystem)?;
for (label, target) in &graph.targets {
    println!("{label}: {} sources", target.sources.len());
}
# Ok::<(), uast_gn::Error>(())
```

`parse` gives a lossless tree (language `code:gn`): every token, comments
included, is a leaf at its span, under the node of its construct. Each node
has its `syntax_kind` (`file`, `assignment`, `call`, `condition`, `list`,
...) and the nearest core node type.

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

Files are read, directories listed and `exec_script` answered through a
`Host`. `FileSystem` reads the disk and refuses `exec_script`, naming the
script. With the `python` feature, `PythonScripts` reads the disk too and
runs each script in-process through `uast-python`, in the build directory,
with modules found beside the script; its standard output is the result, and
a nonzero exit or Python the frontend cannot run is an error naming the
script. No `python3` is started.

Not done yet: GN's `check`-time rules (visibility, `assert_no_deps`, header
checking), `metadata` collection, and pools.
