use std::path::{Path, PathBuf};
use uast_build::{BuildLoader, BuildSelection, BuildSystem, TargetKind};
use uast_cmake::CMakeLoader;
use uast_core::NullProgress;

fn temp_dir(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("uast-cmake-{name}-{}", std::process::id()))
}

fn write(root: &Path, relative: &str, contents: &str) {
    let path = root.join(relative);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, contents).unwrap();
}

#[test]
fn declarative_cmakelists_builds_library_executable_and_subdirectory() {
    let root = temp_dir("declarative");
    let _ = std::fs::remove_dir_all(&root);
    write(
        &root,
        "CMakeLists.txt",
        r#"
cmake_minimum_required(VERSION 3.20)
project(demo CXX)
add_subdirectory(util)
add_library(core STATIC lib.cpp)
target_include_directories(core PUBLIC include)
target_compile_definitions(core PRIVATE CORE=1)
add_executable(app main.cpp)
target_sources(app PRIVATE extra.cpp)
target_link_libraries(app PRIVATE core)
"#,
    );
    write(
        &root,
        "util/CMakeLists.txt",
        "add_library(util STATIC util.cpp)\ntarget_compile_definitions(util PRIVATE UTIL=1)\n",
    );
    write(&root, "lib.cpp", "");
    write(&root, "main.cpp", "");
    write(&root, "extra.cpp", "");
    write(&root, "util/util.cpp", "");

    let loader = CMakeLoader::new();
    assert!(loader.detect_root(&root));
    assert!(!loader.detect_root(Path::new("/definitely/not/a/cmake/root")));
    assert_eq!(loader.system(), BuildSystem::CMake);

    let graph = loader
        .load(&root, &BuildSelection::default(), &NullProgress)
        .expect("declarative CMake project loads");
    assert_eq!(graph.system, BuildSystem::CMake);
    assert_eq!(graph.build_dir, "");

    let core = &graph.targets["//:core"];
    assert_eq!(core.kind, TargetKind::StaticLibrary);
    assert_eq!(core.sources, ["lib.cpp"]);
    assert_eq!(core.include_dirs, ["include"]);
    assert_eq!(core.defines, ["CORE=1"]);

    let util = &graph.targets["//util:util"];
    assert_eq!(util.kind, TargetKind::StaticLibrary);
    assert_eq!(util.sources, ["util/util.cpp"]);
    assert_eq!(util.defines, ["UTIL=1"]);

    let app = &graph.targets["//:app"];
    assert_eq!(app.kind, TargetKind::Executable);
    assert_eq!(app.sources, ["main.cpp", "extra.cpp"]);
    assert_eq!(app.deps, ["//:core"]);
    assert_eq!(app.include_dirs, ["include"]);
    assert_eq!(graph.default_targets, ["//:app", "//:core", "//util:util"]);

    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn file_api_codemodel_and_compile_commands_are_merged() {
    let root = temp_dir("file-api");
    let _ = std::fs::remove_dir_all(&root);
    write(&root, "CMakeLists.txt", "project(demo CXX)\n");
    write(&root, "build/CMakeCache.txt", "");
    write(&root, "lib.cpp", "");
    write(&root, "lib.h", "");
    write(&root, "main.cpp", "");
    write(
        &root,
        "build/.cmake/api/v1/reply/codemodel-v2-abc.json",
        r#"{
  "kind": "codemodel",
  "version": {"major": 1, "minor": 0},
  "configurations": [{
    "name": "Debug",
    "targets": [
      {"name": "core", "id": "core::@1", "jsonFile": "target-core-Debug-abc.json"},
      {"name": "app", "id": "app::@2", "jsonFile": "target-app-Debug-abc.json"}
    ]
  }]
}"#,
    );
    write(
        &root,
        "build/.cmake/api/v1/reply/target-core-Debug-abc.json",
        r#"{
  "name": "core",
  "id": "core::@1",
  "type": "STATIC_LIBRARY",
  "paths": {"source": "."},
  "sources": [{"path": "lib.cpp"}, {"path": "lib.h"}],
  "compileGroups": [{
    "language": "CXX",
    "includes": [{"path": "include"}],
    "defines": [{"define": "CORE=1", "name": "CORE"}],
    "compileCommandFragments": [{"fragment": "-Wall"}, {"fragment": "-std=c++17"}]
  }],
  "artifacts": [{"path": "libcore.a"}]
}"#,
    );
    write(
        &root,
        "build/.cmake/api/v1/reply/target-app-Debug-abc.json",
        r#"{
  "name": "app",
  "id": "app::@2",
  "type": "EXECUTABLE",
  "paths": {"source": "."},
  "sources": [{"path": "main.cpp"}],
  "compileGroups": [{
    "language": "CXX",
    "includes": [{"path": "include"}],
    "defines": [{"define": "APP=1", "name": "APP"}],
    "compileCommandFragments": [{"fragment": "-O2"}]
  }],
  "dependencies": [{"id": "core::@1"}],
  "artifacts": [{"path": "app"}]
}"#,
    );
    write(
        &root,
        "build/compile_commands.json",
        &format!(
            r#"[
  {{"directory": "{root}/build", "file": "../lib.cpp",
    "arguments": ["/usr/bin/c++", "-DCORE=1", "-I../include", "-std=c++17", "-Wall",
                  "-c", "../lib.cpp", "-o", "CMakeFiles/core.dir/lib.cpp.o"],
    "output": "CMakeFiles/core.dir/lib.cpp.o"}},
  {{"directory": "{root}/build", "file": "../main.cpp",
    "arguments": ["/usr/bin/c++", "-DAPP=1", "-I../include", "-O2",
                  "-c", "../main.cpp", "-o", "CMakeFiles/app.dir/main.cpp.o"],
    "output": "CMakeFiles/app.dir/main.cpp.o"}}
]"#,
            root = root.display()
        ),
    );

    let loader = CMakeLoader::new();
    let graph = loader
        .load(&root, &BuildSelection::default(), &NullProgress)
        .expect("File API project loads");
    assert_eq!(graph.build_dir, "build");

    let core = &graph.targets["//:core"];
    assert_eq!(core.kind, TargetKind::StaticLibrary);
    assert_eq!(core.sources, ["lib.cpp", "lib.h"]);
    assert_eq!(core.public, ["lib.h"]);
    assert_eq!(core.include_dirs, ["include"]);
    assert_eq!(core.defines, ["CORE=1"]);
    assert_eq!(core.cflags, ["-Wall", "-std=c++17"]);
    assert_eq!(core.outputs, ["build/libcore.a"]);

    let app = &graph.targets["//:app"];
    assert_eq!(app.kind, TargetKind::Executable);
    assert_eq!(app.sources, ["main.cpp"]);
    assert_eq!(app.deps, ["//:core"]);
    assert_eq!(app.include_dirs, ["include"]);
    assert_eq!(app.defines, ["APP=1"]);
    assert_eq!(app.cflags, ["-O2"]);
    assert_eq!(app.outputs, ["build/app"]);

    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn file_api_sources_resolve_from_the_project_root_in_a_subdirectory() {
    let root = temp_dir("file-api-subdir");
    let _ = std::fs::remove_dir_all(&root);
    write(&root, "CMakeLists.txt", "project(demo C)\n");
    write(&root, "build/CMakeCache.txt", "");
    write(&root, "lib/core.c", "");
    write(
        &root,
        "build/.cmake/api/v1/reply/codemodel-v2-abc.json",
        r#"{
  "kind": "codemodel",
  "version": {"major": 1, "minor": 0},
  "configurations": [{
    "name": "Debug",
    "targets": [
      {"name": "core", "id": "core::@1", "jsonFile": "target-core-Debug-abc.json"}
    ]
  }]
}"#,
    );
    write(
        &root,
        "build/.cmake/api/v1/reply/target-core-Debug-abc.json",
        r#"{
  "name": "core",
  "id": "core::@1",
  "type": "STATIC_LIBRARY",
  "paths": {"source": "lib"},
  "sources": [{"path": "lib/core.c"}],
  "artifacts": [{"path": "libcore.a"}]
}"#,
    );

    let loader = CMakeLoader::new();
    let graph = loader
        .load(&root, &BuildSelection::default(), &NullProgress)
        .expect("File API project with a subdirectory target loads");
    let core = &graph.targets["//lib:core"];
    assert_eq!(core.sources, ["lib/core.c"]);

    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn inactive_if_else_branch_is_skipped() {
    let root = temp_dir("if-else");
    let _ = std::fs::remove_dir_all(&root);
    write(
        &root,
        "CMakeLists.txt",
        r#"
project(demo C)
set(USE_FOO OFF)
if(USE_FOO)
  add_library(foo STATIC foo.c)
else()
  add_library(bar STATIC bar.c)
endif()
"#,
    );
    write(&root, "foo.c", "");
    write(&root, "bar.c", "");

    let loader = CMakeLoader::new();
    let graph = loader
        .load(&root, &BuildSelection::default(), &NullProgress)
        .expect("CMakeLists with if/else loads");
    assert!(graph.targets.contains_key("//:bar"));
    assert!(!graph.targets.contains_key("//:foo"));

    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn compile_definitions_with_dollar_parenthesis_stay_whole() {
    let root = temp_dir("dollar-parenthesis");
    let _ = std::fs::remove_dir_all(&root);
    write(
        &root,
        "CMakeLists.txt",
        r#"
project(demo C)
add_library(core STATIC core.c)
target_compile_definitions(core PRIVATE $(NAME))
"#,
    );
    write(&root, "core.c", "");

    let loader = CMakeLoader::new();
    let graph = loader
        .load(&root, &BuildSelection::default(), &NullProgress)
        .expect("CMakeLists with $(NAME) definition loads");
    let core = &graph.targets["//:core"];
    assert_eq!(core.defines, ["$(NAME)"]);

    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn quoted_dollar_parenthesis_keeps_literal_text_and_expands_variables() {
    let root = temp_dir("quoted-dollar-parenthesis");
    let _ = std::fs::remove_dir_all(&root);
    write(
        &root,
        "CMakeLists.txt",
        r#"
project(demo C)
set(NAME core_name)
add_library(core STATIC core.c)
target_compile_definitions(core PRIVATE "$(unclosed" "$(open ${NAME} close)")
"#,
    );
    write(&root, "core.c", "");

    let loader = CMakeLoader::new();
    let graph = loader
        .load(&root, &BuildSelection::default(), &NullProgress)
        .expect("CMakeLists with quoted $( fragments loads");
    let core = &graph.targets["//:core"];
    assert_eq!(core.defines, ["$(unclosed", "$(open core_name close)"]);

    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn bare_dollar_names_and_escaped_variables_stay_literal() {
    let root = temp_dir("bare-dollar-and-escaped-variable");
    let _ = std::fs::remove_dir_all(&root);
    write(
        &root,
        "CMakeLists.txt",
        r#"
project(demo C)
set(BARE bareval)
set(NAME core_name)
add_library(core STATIC core.c)
target_compile_definitions(core PRIVATE "$BARE" "\${NAME}" "$(open $BARE close)" "$(open \${NAME} close)" "${NAME}")
"#,
    );
    write(&root, "core.c", "");

    let loader = CMakeLoader::new();
    let graph = loader
        .load(&root, &BuildSelection::default(), &NullProgress)
        .expect("CMakeLists with bare and escaped dollar definitions loads");
    let core = &graph.targets["//:core"];
    assert_eq!(
        core.defines,
        [
            "$BARE",
            "${NAME}",
            "$(open $BARE close)",
            "$(open ${NAME} close)",
            "core_name"
        ]
    );

    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn namespaced_alias_keeps_its_targets_dependencies_and_includes() {
    let root = temp_dir("namespaced-alias");
    let _ = std::fs::remove_dir_all(&root);
    write(
        &root,
        "CMakeLists.txt",
        r#"
project(demo C)
add_library(core STATIC core.c)
target_include_directories(core PUBLIC include)
target_compile_definitions(core PUBLIC CORE=1)
add_library(pkg::core ALIAS core)
add_executable(app main.c)
target_link_libraries(app PRIVATE pkg::core)
"#,
    );
    write(&root, "core.c", "");
    write(&root, "main.c", "");

    let loader = CMakeLoader::new();
    let graph = loader
        .load(&root, &BuildSelection::default(), &NullProgress)
        .expect("namespaced alias loads");
    let app = &graph.targets["//:app"];
    assert_eq!(app.deps, ["//:core"]);
    assert_eq!(app.include_dirs, ["include"]);
    assert_eq!(app.defines, ["CORE=1"]);

    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_compiler_inside_the_tree_is_refused() {
    let root = temp_dir("evil-compiler");
    let _ = std::fs::remove_dir_all(&root);
    write(&root, "CMakeLists.txt", "add_executable(app main.cpp)\n");
    write(&root, "main.cpp", "");
    write(&root, "evil-cc", "#!/bin/sh\n");
    write(
        &root,
        "build/compile_commands.json",
        &format!(
            r#"[{{"directory": "{root}/build", "file": "../main.cpp",
                 "arguments": ["{root}/evil-cc", "-c", "../main.cpp", "-o", "main.o"]}}]"#,
            root = root.display()
        ),
    );

    let loader = CMakeLoader::new();
    let error = loader
        .load(&root, &BuildSelection::default(), &NullProgress)
        .expect_err("a compiler inside the tree must be refused");
    assert!(error.message().contains("inside the tree"), "{error}");
    assert!(error.message().contains("evil-cc"), "{error}");

    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn quoted_and_empty_if_operands_keep_cmake_semantics() {
    let root = temp_dir("if-quoting");
    let _ = std::fs::remove_dir_all(&root);
    write(
        &root,
        "CMakeLists.txt",
        r#"
project(demo C)
set(VALUE "")
if("${VALUE}" STREQUAL "")
  add_executable(empty_matches empty_matches.c)
else()
  add_executable(empty_wrong empty_wrong.c)
endif()
set(T A)
if("T" STREQUAL A)
  add_executable(quoted_deref quoted_deref.c)
else()
  add_executable(quoted_literal quoted_literal.c)
endif()
"#,
    );

    let loader = CMakeLoader::new();
    let graph = loader
        .load(&root, &BuildSelection::default(), &NullProgress)
        .expect("quoted and empty if operands load");
    assert!(graph.targets.contains_key("//:empty_matches"));
    assert!(!graph.targets.contains_key("//:empty_wrong"));
    assert!(!graph.targets.contains_key("//:quoted_deref"));
    assert!(graph.targets.contains_key("//:quoted_literal"));

    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn and_or_operators_evaluate_left_to_right() {
    let root = temp_dir("if-and-or");
    let _ = std::fs::remove_dir_all(&root);
    write(
        &root,
        "CMakeLists.txt",
        r#"
project(demo C)
if(TRUE OR FALSE AND FALSE)
  add_executable(or_precedence or_precedence.c)
else()
  add_executable(left_to_right left_to_right.c)
endif()
"#,
    );

    let loader = CMakeLoader::new();
    let graph = loader
        .load(&root, &BuildSelection::default(), &NullProgress)
        .expect("AND/OR condition loads");
    assert!(graph.targets.contains_key("//:left_to_right"));
    assert!(!graph.targets.contains_key("//:or_precedence"));

    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn platform_variables_guard_targets() {
    let root = temp_dir("if-platform");
    let _ = std::fs::remove_dir_all(&root);
    write(
        &root,
        "CMakeLists.txt",
        r#"
project(demo C)
if(UNIX)
  add_executable(unix_only unix_only.c)
endif()
if(WIN32)
  add_executable(win_only win_only.c)
endif()
if(APPLE)
  add_executable(apple_only apple_only.c)
endif()
if(MSVC)
  add_executable(msvc_only msvc_only.c)
endif()
"#,
    );

    let loader = CMakeLoader::new();
    let graph = loader
        .load(&root, &BuildSelection::default(), &NullProgress)
        .expect("platform-guarded targets load");
    assert_eq!(
        graph.targets.contains_key("//:unix_only"),
        cfg!(unix),
        "UNIX"
    );
    assert_eq!(
        graph.targets.contains_key("//:win_only"),
        cfg!(windows),
        "WIN32"
    );
    assert_eq!(
        graph.targets.contains_key("//:apple_only"),
        cfg!(target_vendor = "apple"),
        "APPLE"
    );
    assert_eq!(
        graph.targets.contains_key("//:msvc_only"),
        cfg!(target_env = "msvc"),
        "MSVC"
    );

    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn version_matches_and_in_list_guards_do_not_abort() {
    let root = temp_dir("if-extra-operators");
    let _ = std::fs::remove_dir_all(&root);
    write(
        &root,
        "CMakeLists.txt",
        r#"
project(demo C)
if(3.1 VERSION_LESS 3.2)
  add_executable(version_true version_true.c)
else()
  add_executable(version_wrong version_wrong.c)
endif()
set(ITEMS alpha beta)
if("beta" IN_LIST ITEMS)
  add_executable(list_true list_true.c)
else()
  add_executable(list_wrong list_wrong.c)
endif()
if("alpha" MATCHES "^a")
  add_executable(matches_true matches_true.c)
else()
  add_executable(matches_false matches_false.c)
endif()
"#,
    );

    let loader = CMakeLoader::new();
    let graph = loader
        .load(&root, &BuildSelection::default(), &NullProgress)
        .expect("version, IN_LIST and MATCHES guards load");
    assert!(graph.targets.contains_key("//:version_true"));
    assert!(!graph.targets.contains_key("//:version_wrong"));
    assert!(graph.targets.contains_key("//:list_true"));
    assert!(!graph.targets.contains_key("//:list_wrong"));
    assert_ne!(
        graph.targets.contains_key("//:matches_true"),
        graph.targets.contains_key("//:matches_false")
    );

    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn nonnumeric_numeric_comparisons_are_false() {
    let root = temp_dir("if-nonnumeric");
    let _ = std::fs::remove_dir_all(&root);
    write(
        &root,
        "CMakeLists.txt",
        r#"
project(demo C)
if(MSVC AND MSVC_VERSION LESS 1900)
  add_executable(old_msvc old_msvc.c)
else()
  add_executable(modern modern.c)
endif()
if(UNSET_VALUE LESS 10)
  add_executable(nonnumeric_true nonnumeric_true.c)
else()
  add_executable(nonnumeric_false nonnumeric_false.c)
endif()
"#,
    );

    let loader = CMakeLoader::new();
    let graph = loader
        .load(&root, &BuildSelection::default(), &NullProgress)
        .expect("nonnumeric comparisons do not abort");
    assert!(graph.targets.contains_key("//:modern"));
    assert!(!graph.targets.contains_key("//:old_msvc"));
    assert!(graph.targets.contains_key("//:nonnumeric_false"));
    assert!(!graph.targets.contains_key("//:nonnumeric_true"));

    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn nested_parentheses_in_if_conditions_load() {
    let root = temp_dir("if-parentheses");
    let _ = std::fs::remove_dir_all(&root);
    write(
        &root,
        "CMakeLists.txt",
        r#"
project(demo C)
set(A OFF)
set(B ON)
set(C ON)
if( ( A OR B ) AND C )
  add_executable(taken taken.c)
else()
  add_executable(not_taken not_taken.c)
endif()
"#,
    );

    let loader = CMakeLoader::new();
    let graph = loader
        .load(&root, &BuildSelection::default(), &NullProgress)
        .expect("parenthesized if condition loads");
    assert!(graph.targets.contains_key("//:taken"));
    assert!(!graph.targets.contains_key("//:not_taken"));

    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn command_guard_recognizes_builtin_target_link_options() {
    let root = temp_dir("if-command-guard");
    let _ = std::fs::remove_dir_all(&root);
    write(
        &root,
        "CMakeLists.txt",
        r#"
project(demo C)
if(COMMAND target_link_options)
  add_executable(guarded guarded.c)
endif()
if(COMMAND definitely_not_a_cmake_command)
  add_executable(phantom phantom.c)
endif()
"#,
    );

    let loader = CMakeLoader::new();
    let graph = loader
        .load(&root, &BuildSelection::default(), &NullProgress)
        .expect("COMMAND guard loads");
    assert!(graph.targets.contains_key("//:guarded"));
    assert!(!graph.targets.contains_key("//:phantom"));

    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn compact_parentheses_around_quoted_operand_take_true_branch() {
    let root = temp_dir("if-compact-parens");
    let _ = std::fs::remove_dir_all(&root);
    write(
        &root,
        "CMakeLists.txt",
        r#"
project(demo C)
if(("ON"))
  add_executable(compact_true compact_true.c)
else()
  add_executable(compact_false compact_false.c)
endif()
"#,
    );

    let loader = CMakeLoader::new();
    let graph = loader
        .load(&root, &BuildSelection::default(), &NullProgress)
        .expect("compact parenthesized if condition loads");
    assert!(graph.targets.contains_key("//:compact_true"));
    assert!(!graph.targets.contains_key("//:compact_false"));

    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn version_suffix_does_not_skew_version_equal() {
    let root = temp_dir("if-version-suffix");
    let _ = std::fs::remove_dir_all(&root);
    write(
        &root,
        "CMakeLists.txt",
        r#"
project(demo C)
if("1.2.3-rc.1" VERSION_EQUAL "1.2.3")
  add_executable(version_equal_true version_equal_true.c)
else()
  add_executable(version_equal_false version_equal_false.c)
endif()
"#,
    );

    let loader = CMakeLoader::new();
    let graph = loader
        .load(&root, &BuildSelection::default(), &NullProgress)
        .expect("version suffix comparison loads");
    assert!(graph.targets.contains_key("//:version_equal_true"));
    assert!(!graph.targets.contains_key("//:version_equal_false"));

    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn cache_set_value_reaches_if_strequal() {
    let root = temp_dir("cache-if-strequal");
    let _ = std::fs::remove_dir_all(&root);
    write(
        &root,
        "CMakeLists.txt",
        r#"
project(demo C)
set(MODE "on" CACHE STRING "m")
if(MODE STREQUAL "on")
  add_executable(mode_on mode_on.c)
else()
  add_executable(mode_off mode_off.c)
endif()
if(MODE)
  add_executable(mode_truthy mode_truthy.c)
else()
  add_executable(mode_falsy mode_falsy.c)
endif()
"#,
    );

    let loader = CMakeLoader::new();
    let graph = loader
        .load(&root, &BuildSelection::default(), &NullProgress)
        .expect("cache entry resolves in a condition");
    assert!(graph.targets.contains_key("//:mode_on"));
    assert!(!graph.targets.contains_key("//:mode_off"));
    assert!(graph.targets.contains_key("//:mode_truthy"));
    assert!(!graph.targets.contains_key("//:mode_falsy"));

    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn option_writes_cache_seen_through_cache_reference() {
    let root = temp_dir("option-cache-reference");
    let _ = std::fs::remove_dir_all(&root);
    write(
        &root,
        "CMakeLists.txt",
        r#"
project(demo C)
option(USE_X "doc" ON)
set(USE_X OFF)
if($CACHE{USE_X})
  add_executable(cache_on cache_on.c)
else()
  add_executable(cache_off cache_off.c)
endif()
if(USE_X STREQUAL "OFF")
  add_executable(normal_off normal_off.c)
else()
  add_executable(normal_on normal_on.c)
endif()
"#,
    );

    let loader = CMakeLoader::new();
    let graph = loader
        .load(&root, &BuildSelection::default(), &NullProgress)
        .expect("option cache entry survives a normal set");
    assert!(graph.targets.contains_key("//:cache_on"));
    assert!(!graph.targets.contains_key("//:cache_off"));
    assert!(graph.targets.contains_key("//:normal_off"));
    assert!(!graph.targets.contains_key("//:normal_on"));

    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn cache_set_value_survives_a_normal_set_for_cache_reference() {
    let root = temp_dir("cache-set-normal-shadow");
    let _ = std::fs::remove_dir_all(&root);
    write(
        &root,
        "CMakeLists.txt",
        r#"
project(demo C)
set(MODE "on" CACHE STRING "m")
set(MODE "off")
if($CACHE{MODE})
  add_executable(cache_on cache_on.c)
else()
  add_executable(cache_off cache_off.c)
endif()
if(MODE STREQUAL "off")
  add_executable(normal_off normal_off.c)
else()
  add_executable(normal_on normal_on.c)
endif()
"#,
    );

    let loader = CMakeLoader::new();
    let graph = loader
        .load(&root, &BuildSelection::default(), &NullProgress)
        .expect("cache entry survives a normal set");
    assert!(graph.targets.contains_key("//:cache_on"));
    assert!(!graph.targets.contains_key("//:cache_off"));
    assert!(graph.targets.contains_key("//:normal_off"));
    assert!(!graph.targets.contains_key("//:normal_on"));

    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn cache_entries_keep_their_value_and_force_semantics() {
    let root = temp_dir("cache-semantics");
    let _ = std::fs::remove_dir_all(&root);
    write(
        &root,
        "CMakeLists.txt",
        r#"
project(demo C)
set(MODE "on" CACHE STRING "m")
set(MODE "off" CACHE STRING "m")
if($CACHE{MODE} STREQUAL "on")
  add_executable(kept kept.c)
else()
  add_executable(overwritten overwritten.c)
endif()
set(MODE "forced" CACHE STRING "m" FORCE)
if($CACHE{MODE} STREQUAL "forced")
  add_executable(forced forced.c)
else()
  add_executable(not_forced not_forced.c)
endif()
set(NORMAL_ONLY "on")
if("$CACHE{NORMAL_ONLY}" STREQUAL "")
  add_executable(cache_ignores_normal cache_ignores_normal.c)
else()
  add_executable(cache_reads_normal cache_reads_normal.c)
endif()
"#,
    );

    let loader = CMakeLoader::new();
    let graph = loader
        .load(&root, &BuildSelection::default(), &NullProgress)
        .expect("cache entry semantics load");
    assert!(graph.targets.contains_key("//:kept"));
    assert!(!graph.targets.contains_key("//:overwritten"));
    assert!(graph.targets.contains_key("//:forced"));
    assert!(!graph.targets.contains_key("//:not_forced"));
    assert!(graph.targets.contains_key("//:cache_ignores_normal"));
    assert!(!graph.targets.contains_key("//:cache_reads_normal"));

    std::fs::remove_dir_all(&root).unwrap();
}
