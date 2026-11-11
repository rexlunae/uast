# Build graphs

What a build builds, whatever language describes it. A build language's
crate (such as `uast-gn`) evaluates its files into a `BuildGraph`: targets
by label, each with its `TargetKind`, sources, preprocessor definitions,
include directories, compiler flags, dependencies (private, public, data,
generation and validation), the files it writes, and for a target that runs
a program, the `Action` it runs. Paths are relative to the tree's root, or
absolute when they leave it. The graph also names the build's default
targets and each toolchain's compile commands.

`discover` walks a source tree and returns every build file in it, of every
build system it knows (GN, GYP, Make, CMake, autoconf, Meson, Ninja, Bazel,
Buck, SCons, Gradle, Maven, MSBuild, Xcode, Cargo, Go modules, npm and Python
packaging), each tagged with its `BuildSystem`; `BuildSystem::of_file_name`
classifies one file by name.
