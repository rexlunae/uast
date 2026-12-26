# uast-translate

Translates source trees into Rust crates through pluggable language frontends
and build loaders.

`uast-translate` is the pipeline crate of the UAST workspace. Its [`translate`]
function reads a tree's build graph (or walks the whole tree), classifies every
source file, asks a registered [`Frontend`] to lower compiled units into
`uast-semantic` programs, merges those per-file programs into one checked
program, and emits a Rust crate with `uast-rustgen`. Files the frontend keeps
verbatim are copied into the output crate.

All progress is reported through `uast_core::ProgressSink`; the crate never
writes to a terminal itself.

## Pipeline

1. **Build discovery.** `BuildLoaderRegistry` selects the first
   `uast_build::BuildLoader` that recognizes the tree. Without one, the tree is
   refused with the build systems found unless `TranslateOptions::whole_tree`
   is set.
2. **File classification.** Each file is resolved through `FrontendRegistry` to
   the first frontend that handles it. `Frontend::handles_file` returns
   `Option<FileRole>`: `None` means the language is unhandled and the
   translation is refused as unsupported; `Some(FileRole::Ignored)` explicitly
   excludes the file and is recorded as `Disposition::Ignored`.
3. **Lowering.** `CompiledUnit` and `IncludedHeader` files are lowered through
   `Frontend::lower` into `LoweredUnit`s holding a `uast_semantic::Program`.
   `PassthroughRust` and `Asset` files become `CopyEntry` copies.
4. **Merge.** Per-file programs are merged into one program: `TypeId`s are
   remapped into the merged type table, `ModuleId`s are shifted so they cannot
   collide, file-local globals are given unit-qualified names, functions and
   declarations are reconciled by name (with signature, kind and linkage
   mismatches reported), and conflicting claims or target layouts are reported
   as errors instead of overwritten.
5. **Generate.** The merged program is checked and lowered by
   `uast_rustgen::compile_program`, rendered by `uast_rustgen::render_crate`, and
   written with any copied files under `TranslateRequest::output`. Copy
   destinations that collide with emitted files, escape the output root, or
   copy a file onto itself are rejected.

Target selection follows `TranslateRequest::selection`: the selected targets
(or the build graph's `default_targets` when none are selected) and their
dependency closure determine which sources are lowered. The normalized output
directory is excluded from build discovery and whole-tree walks, so rerunning a
translation with its output inside the source tree does not pick up its own
emitted files.

## Public API

- `translate(&TranslateRequest, &FrontendRegistry, &BuildLoaderRegistry, &dyn ProgressSink) -> Result<TranslationOutcome, TranslateError>`
  runs a translation and returns the emitted files, copied files, per-file
  `FileCoverage`, and `MigrationNote`s.
- `Frontend` (`language`, `handles_file`, `lower`), `FrontendInput`, and
  `FileContext` describe how a language frontend plugs into the pipeline;
  `FrontendError` reports lowering failures.
- `FrontendRegistry` and `BuildLoaderRegistry` hold registered frontends and
  build loaders, with `builtin()`, `empty()`, `register()`, and lookup helpers.
- `BuildLoaderRegistry::loader_for` selects a loader by root; `FrontendRegistry::resolve`
  returns the first frontend's role for a path.
- `TranslateRequest` (root, output, package, selection, options) and
  `TranslateOptions` (lowering `mode`, `policy`, `whole_tree`, `uast_source`)
  configure a translation.
- `TranslationOutcome`, `EmittedFile`, `CopyEntry`, `FileCoverage`,
  `Disposition`, `FileRole`, `LanguageId`, `LoweredUnit`, `LoweringMode`,
  `LoweringPolicy`, `MigrationNote`, `UastSource`, and `TranslateError` are the
  value types the pipeline passes between stages.

## Example

```rust,ignore
use uast_translate::{BuildLoaderRegistry, FrontendRegistry, TranslateRequest, translate};

let request = TranslateRequest::new("path/to/source", "path/to/out", "translated");
let frontends = FrontendRegistry::builtin();
let loaders = BuildLoaderRegistry::builtin();
let sink = uast_core::ProgressSink::silent();
let outcome = translate(&request, &frontends, &loaders, &sink)?;
println!("{} files emitted", outcome.emitted.len());
```

[`translate`]: https://docs.rs/uast-translate/latest/uast_translate/fn.translate.html
[`Frontend`]: https://docs.rs/uast-translate/latest/uast_translate/trait.Frontend.html
