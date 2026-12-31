# uast-make

Make as a build language: reads a Make build into a `uast_build::BuildGraph`.

`MakeLoader` reads `compile_commands.json` when the tree has one, and
declarative `GNUmakefile` / `makefile` / `Makefile` rules otherwise:
variables, explicit and pattern rules, automatic variables, include
directives and simple variable functions. A recipe that is not a compiler,
linker or archiver command — a shell script, a generator, a command
substitution or a shell operator — is refused with a diagnosis naming the
file, target and recipe, because an opaque shell generator cannot be read
without running it.

Nothing is run: no `make` and no compiler.
