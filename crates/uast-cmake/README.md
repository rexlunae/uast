# uast-cmake

CMake as a build language: reads a CMake build into a `uast_build::BuildGraph`.

`CMakeLoader` reads a tree from three sources, preferring the most exact
information a checkout has:

1. CMake's File API `codemodel-v2-*.json` targets under the build directory,
   for target types, sources, compile groups, usage requirements, outputs and
   target dependencies.
2. `compile_commands.json`, for the exact compiler flags, defines and include
   directories each source is compiled with. The compiler each command names
   is checked with `uast_build::probe_may_run` and refused if it lies inside
   the tree being translated.
3. Declarative extraction from `CMakeLists.txt`: `add_library`,
   `add_executable`, `target_sources`, `target_include_directories`,
   `target_compile_definitions`, `target_compile_options`,
   `target_link_libraries`, `add_subdirectory` and simple variables.

Nothing is run: no `cmake`, no compiler and no generator.
