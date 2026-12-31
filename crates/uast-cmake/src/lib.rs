//! CMake as a build language: reads a CMake build into a
//! [`uast_build::BuildGraph`].
//!
//! [`CMakeLoader`] reads the CMake File API `codemodel-v2` reply under the
//! build directory when the build wrote one, otherwise declarative
//! `CMakeLists.txt` commands (`add_library`, `add_executable`,
//! `target_sources`, `target_include_directories`,
//! `target_compile_definitions`, `target_compile_options`,
//! `target_link_libraries` and `add_subdirectory`), and merges the flags,
//! defines and include directories of `compile_commands.json` when it is
//! present. Nothing is run: no `cmake`, no compiler and no generator.

mod cmake_argument;
mod cmake_command;
mod cmake_conditional;
mod cmake_extractor;
mod cmake_library_kind;
mod cmake_loader;
mod cmake_parser;
mod cmake_paths;
mod cmake_target_type;
mod cmake_visibility;
mod codemodel;
mod compile_commands_enrich;
mod declared_target;

pub use cmake_loader::CMakeLoader;
