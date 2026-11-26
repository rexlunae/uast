# uast-build

Build graphs: what a build builds, whatever language describes it. Part of
the [uast](https://github.com/rexlunae/uast) workspace, this crate holds the
build-system-neutral types that each build language's crate evaluates into;
it reads no build files itself, and has no dependencies.

A build language's crate (such as [uast-gn](https://crates.io/crates/uast-gn))
evaluates its files into a `BuildGraph`: targets by label, each with its
`TargetKind`, sources, preprocessor definitions, include directories,
compiler flags (C, C++, assembler and Rust), dependencies (private, public,
data, generation and validation), the files it writes, and for a target that
runs a program, the `Action` it runs. Paths are relative to the tree's root,
or absolute when they leave it. The graph also names the build's default
targets, each toolchain's compile commands, the platforms the build's files
declare, the platform it was evaluated for, and what the evaluation could not
know about the machine and went on without.

`discover` walks a source tree and returns every build file in it, of every
build system it knows (GN, GYP, Make, CMake, autoconf, Meson, Ninja, Bazel,
Buck, SCons, Gradle, Maven, MSBuild, Xcode, Cargo, Go modules, npm and Python
packaging), each tagged with its `BuildSystem`; `BuildSystem::of_file_name`
classifies one file by name. The walk does not follow symbolic links, and
skips version control directories and the directories a build was configured
or run in (those holding `args.gn`, `CMakeCache.txt` or Ninja's logs).

## Usage

```toml
[dependencies]
uast-build = "0.1"
```

```rust
use uast_build::{BuildSystem, Target, TargetKind};

assert_eq!(BuildSystem::of_file_name("BUILD.gn"), Some(BuildSystem::Gn));
assert_eq!(BuildSystem::of_file_name("CMakeLists.txt"), Some(BuildSystem::CMake));
assert_eq!(BuildSystem::of_file_name("BUILD"), Some(BuildSystem::Bazel));
assert_eq!(BuildSystem::of_file_name("main.cc"), None);

// Target kinds are named as GN names its target functions.
let kind = TargetKind::from_name("source_set").unwrap();
assert!(kind.compiles() && !kind.generates());

let mut app = Target::new(TargetKind::Executable, "//build/toolchain:host");
app.sources.push("main.cc".into());
app.deps.push("//base:base".into());
app.public_deps.push("//net:net".into());
// What it links with: public dependencies first, then private ones.
assert_eq!(app.linked().collect::<Vec<_>>(), ["//net:net", "//base:base"]);
```

Finding the build files of a checkout:

```rust,no_run
use std::path::Path;
use uast_build::{build_systems, discover};

let files = discover(Path::new("/path/to/src"))?;
for file in &files {
    println!("{} {}", file.system, file.path.display());
}
println!("{:?}", build_systems(&files));
# Ok::<(), std::io::Error>(())
```

## Key types

- `BuildGraph`: the targets by label, default targets, toolchains, declared
  platforms (`PlatformNames`), the configured `Platform`, and `unknown`.
- `Target`: one target, built with `Target::new(kind, toolchain)`.
- `TargetKind`: executable, shared, static and Rust libraries, source sets,
  loadable modules, proc macros, groups, actions, copies, generated files and
  bundles.
- `Action`: the script a target runs, its arguments, inputs, sources,
  outputs, depfile and response file contents.
- `Toolchain`: the C, C++ and assembler compile commands.
- `BuildSystem`, `BuildFile`: build systems by name, and files found in a
  tree.

## Through `uast-grammar`

The `build` feature of [uast-grammar](https://crates.io/crates/uast-grammar),
off by default (the `gn` feature turns it on), re-exports this crate as
`uast_grammar::build` (`uast_grammar::build::BuildGraph`). uast-gn also
re-exports it as `uast_gn::uast_build`.

## License

MIT. See [LICENSE](LICENSE).
