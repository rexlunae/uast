//! The C frontend also compiles the C-like part of C++: these programs are
//! parsed with the C++ grammar and checked against the C++ compiler's build
//! of the same source.
use std::{fs, path::Path, path::PathBuf, process::Command};
use uast_core::{Emitted, MappingError, NodeType, SourceLanguage, Tree, structural};
use uast_rustgen::CSource;
use uast_treesitter::{KindMapper, group, parse_with};

/// Keeps every grammar kind, as the C frontend expects.
struct Lossless;
impl KindMapper for Lossless {
    fn map(&self, node: tree_sitter::Node<'_>, _: &str) -> Result<Emitted, MappingError> {
        if node.parent().is_none() {
            structural(NodeType::MODULE, vec![])
        } else {
            group(node.kind())
        }
    }
}

fn parse(source: &str) -> Tree {
    parse_as("code:c++", source)
}

fn parse_as(language: &str, source: &str) -> Tree {
    let dialect: SourceLanguage = language.parse().expect("dialect");
    parse_with(
        tree_sitter_cpp::LANGUAGE.into(),
        &dialect,
        &Lossless,
        source,
    )
    .expect("parses")
}

fn compile(sources: &[(&str, &str)], name: &str) -> Result<Vec<(String, String)>, String> {
    let trees: Vec<Tree> = sources.iter().map(|(_, s)| parse(s)).collect();
    let files: Vec<CSource<'_>> = sources
        .iter()
        .zip(&trees)
        .map(|((path, source), tree)| CSource {
            path,
            source,
            tree,
            constants: &[],
        })
        .collect();
    uast_rustgen::compile_c_files(&files, name).map_err(|e| e.to_string())
}

fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("uast-rustgen-cpp")
        .join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// Compiles a C++ program and its translation, and compares exit statuses.
fn same_exit_status(name: &str, source: &str) {
    let dir = scratch(name);
    let files = compile(&[(&format!("{name}.cc"), source)], name).unwrap();
    let rs = dir.join("rs");
    for (path, contents) in &files {
        let target = rs.join(path);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        let contents = if path == "Cargo.toml" {
            format!("{contents}\n[workspace]\n")
        } else {
            contents.clone()
        };
        fs::write(target, contents).unwrap();
    }
    let cc_source = dir.join(format!("{name}.cc"));
    fs::write(&cc_source, source).unwrap();
    let program = dir.join("cc-program");
    assert!(
        Command::new("c++")
            .args(["-std=c++17", "-O1", "-o"])
            .arg(&program)
            .arg(&cc_source)
            .status()
            .unwrap()
            .success()
    );
    let expected = Command::new(&program)
        .output()
        .unwrap()
        .status
        .code()
        .unwrap();
    let output = Command::new(env!("CARGO"))
        .args(["run", "--quiet", "--offline", "--manifest-path"])
        .arg(rs.join("Cargo.toml"))
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(expected),
        "exit status differs for {name}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn namespaces_match_the_cpp_compiler() {
    same_exit_status("namespaces", include_str!("cpp/namespaces.cc"));
}

#[test]
fn forward_declarations_name_their_own_namespace() {
    same_exit_status("forward", include_str!("cpp/forward.cc"));
}

/// Each file's unnamed namespace is its own: two files may both have a
/// `helper` there.
#[test]
fn unnamed_namespaces_are_private_to_their_file() {
    let files = compile(
        &[
            (
                "a.cc",
                "namespace { int helper() { return 1; } }\nint a() { return helper(); }\n",
            ),
            (
                "b.cc",
                "namespace { int helper() { return 2; } }\nint b() { return helper(); }\n",
            ),
        ],
        "unnamed",
    )
    .unwrap();
    let lib = &files
        .iter()
        .find(|(path, _)| path == "src/lib.rs")
        .unwrap()
        .1;
    assert!(lib.contains("fn unnamed__0__helper"), "{lib}");
    assert!(lib.contains("fn unnamed__1__helper"), "{lib}");
}

/// A header included inside a C++ namespace keeps its `static` prototype in
/// that namespace: it does not hide an unrelated global function, and it
/// still keeps a definition of the same namespaced name private.
#[test]
fn a_namespaced_include_scopes_its_static_prototypes() {
    let files = compile(
        &[
            ("impl.h", "static int answer();\n"),
            (
                "lib.cc",
                "namespace detail {\n#include \"impl.h\"\n}\nint answer() { return 42; }\n",
            ),
        ],
        "namespaced-include-global",
    )
    .unwrap();
    let lib = &files
        .iter()
        .find(|(path, _)| path == "src/lib.rs")
        .unwrap()
        .1;
    assert!(lib.contains("pub fn answer"), "{lib}");

    let files = compile(
        &[
            ("impl.h", "static int answer();\n"),
            (
                "lib.cc",
                "namespace detail {\n#include \"impl.h\"\nint answer() { return 42; }\n}\nint other() { return 1; }\n",
            ),
        ],
        "namespaced-include-scoped",
    )
    .unwrap();
    let lib = &files
        .iter()
        .find(|(path, _)| path == "src/lib.rs")
        .unwrap()
        .1;
    assert!(!lib.contains("pub fn detail__answer"), "{lib}");
    assert!(lib.contains("pub fn other"), "{lib}");

    // The namespace scope carries through transitive includes.
    let files = compile(
        &[
            ("inner.h", "static int answer();\n"),
            ("outer.h", "namespace wrap {\n#include \"inner.h\"\n}\n"),
            (
                "lib.cc",
                "namespace detail {\n#include \"outer.h\"\n}\nint answer() { return 42; }\n",
            ),
        ],
        "namespaced-include-transitive",
    )
    .unwrap();
    let lib = &files
        .iter()
        .find(|(path, _)| path == "src/lib.rs")
        .unwrap()
        .1;
    assert!(lib.contains("pub fn answer"), "{lib}");
}

/// A guarded header expands only on its first include in a translation unit.
/// A second include inside a namespace is skipped, so its `static`
/// prototype does not hide the namespaced function. The same holds in either
/// include order.
#[test]
fn a_guarded_header_included_twice_applies_static_only_to_its_first_expansion() {
    let header = "#ifndef IMPL_H\n#define IMPL_H\nstatic int answer();\n#endif\n";
    let files = compile(
        &[
            ("impl.h", header),
            (
                "lib.cc",
                "#include \"impl.h\"\nnamespace detail {\n#include \"impl.h\"\nint answer() { return 42; }\n}\n",
            ),
        ],
        "guarded-include-global-first",
    )
    .unwrap();
    let lib = &files
        .iter()
        .find(|(path, _)| path == "src/lib.rs")
        .unwrap()
        .1;
    assert!(lib.contains("pub fn detail__answer"), "{lib}");

    let files = compile(
        &[
            ("impl.h", header),
            (
                "lib.cc",
                "namespace detail {\n#include \"impl.h\"\nint answer() { return 42; }\n}\n#include \"impl.h\"\nint answer() { return 7; }\n",
            ),
        ],
        "guarded-include-detail-first",
    )
    .unwrap();
    let lib = &files
        .iter()
        .find(|(path, _)| path == "src/lib.rs")
        .unwrap()
        .1;
    assert!(!lib.contains("pub fn detail__answer"), "{lib}");
    assert!(lib.contains("pub fn answer"), "{lib}");
}

/// A namespaced include's `static` declaration only hides the definition
/// with the same signature; a same-named overload with other parameters
/// keeps external linkage.
#[test]
fn a_namespaced_static_overload_does_not_hide_a_public_overload() {
    let header = "static int answer(int);\n";
    let files = compile(
        &[
            ("impl.h", header),
            (
                "lib.cc",
                "namespace detail {\n#include \"impl.h\"\nint answer() { return 42; }\n}\n",
            ),
        ],
        "namespaced-include-overload",
    )
    .unwrap();
    let lib = &files
        .iter()
        .find(|(path, _)| path == "src/lib.rs")
        .unwrap()
        .1;
    assert!(lib.contains("pub fn detail__answer"), "{lib}");

    let files = compile(
        &[
            ("impl.h", header),
            (
                "lib.cc",
                "namespace detail {\n#include \"impl.h\"\nint answer(int value) { return value + 1; }\n}\n",
            ),
        ],
        "namespaced-include-matching-signature",
    )
    .unwrap();
    let lib = &files
        .iter()
        .find(|(path, _)| path == "src/lib.rs")
        .unwrap()
        .1;
    assert!(!lib.contains("pub fn detail__answer"), "{lib}");
}

/// A namespaced include resolves its `static` prototype's types in the
/// including namespace too: a tag that binds to the namespace's own type
/// matches the definition there, so the definition keeps internal linkage.
#[test]
fn a_namespaced_include_resolves_static_prototype_types_in_its_namespace() {
    let files = compile(
        &[
            ("impl.h", "struct T;\nstatic int answer(T*);\n"),
            (
                "lib.cc",
                "namespace detail {\nstruct T { int x; };\n#include \"impl.h\"\nint answer(T* p) { return p->x; }\n}\n",
            ),
        ],
        "namespaced-include-type-scope",
    )
    .unwrap();
    let lib = &files
        .iter()
        .find(|(path, _)| path == "src/lib.rs")
        .unwrap()
        .1;
    assert!(lib.contains("fn detail__answer"), "{lib}");
    assert!(!lib.contains("pub fn detail__answer"), "{lib}");
}

/// A `::T*` in a static prototype keeps the global tag even when included in
/// a namespace with its own `T`, so the overload taking the namespace's `T*`
/// keeps external linkage.
#[test]
fn a_global_qualified_static_prototype_keeps_the_global_type() {
    let files = compile(
        &[
            ("base.h", "struct T { int x; };\n"),
            ("impl.h", "static int answer(::T*);\n"),
            (
                "lib.cc",
                "namespace detail {\nstruct T { int y; };\n#include \"impl.h\"\nint answer(T* p) { return p->y; }\n}\n",
            ),
        ],
        "namespaced-include-global-qualified",
    )
    .unwrap();
    let lib = &files
        .iter()
        .find(|(path, _)| path == "src/lib.rs")
        .unwrap()
        .1;
    assert!(lib.contains("pub fn detail__answer"), "{lib}");
}

/// A namespace that includes a static prototype using an outer `T` and then
/// declares its own `T` resolves the prototype to the outer `T` visible at
/// the include, so the overload taking the namespace's `T*` stays public.
#[test]
fn a_later_namespace_record_does_not_capture_an_earlier_static_prototype() {
    let files = compile(
        &[
            ("base.h", "struct T { int x; };\n"),
            ("impl.h", "static int answer(T*);\n"),
            (
                "lib.cc",
                "namespace detail {\n#include \"impl.h\"\nstruct T { int y; };\nint answer(T* p) { return p->y; }\n}\n",
            ),
        ],
        "namespaced-include-later-record",
    )
    .unwrap();
    let lib = &files
        .iter()
        .find(|(path, _)| path == "src/lib.rs")
        .unwrap()
        .1;
    assert!(lib.contains("pub fn detail__answer"), "{lib}");
}

/// A header that declares `::T*` before `T*` keeps both static prototypes:
/// they bind to the same tag in the header's own pass, but inside a
/// namespace with its own `T` the second prototype names the local tag and
/// keeps the matching definition private.
#[test]
fn a_global_qualified_static_prototype_before_local_keeps_the_local_overload_private() {
    let files = compile(
        &[
            ("base.h", "struct T { int x; };\n"),
            (
                "impl.h",
                "static int answer(::T*);\nstatic int answer(T*);\n",
            ),
            (
                "lib.cc",
                "namespace detail {\nstruct T { int y; };\n#include \"impl.h\"\nint answer(T* p) { return p->y; }\n}\n",
            ),
        ],
        "namespaced-include-global-before-local",
    )
    .unwrap();
    let lib = &files
        .iter()
        .find(|(path, _)| path == "src/lib.rs")
        .unwrap()
        .1;
    assert!(!lib.contains("pub fn detail__answer"), "{lib}");
}

/// An unguarded header included again after a namespace declares its own `T`
/// expands again: its prototype now names the local tag, so the matching
/// definition keeps internal linkage.
#[test]
fn a_repeated_unguarded_include_after_a_local_tag_keeps_the_definition_private() {
    let files = compile(
        &[
            ("base.h", "struct T { int x; };\n"),
            ("impl.h", "static int answer(T*);\n"),
            (
                "lib.cc",
                "#include \"base.h\"\nnamespace detail {\n#include \"impl.h\"\nstruct T { int y; };\n#include \"impl.h\"\nint answer(T* p) { return p->y; }\n}\n",
            ),
        ],
        "unguarded-repeated-include-local-tag",
    )
    .unwrap();
    let lib = &files
        .iter()
        .find(|(path, _)| path == "src/lib.rs")
        .unwrap()
        .1;
    assert!(!lib.contains("pub fn detail__answer"), "{lib}");
}

/// A typedef binds its underlying record where the typedef is declared: an
/// include inside a namespace with its own `T` keeps a typedef parameter on
/// the global record, so the static overload written through the typedef
/// does not hide the namespace's public overload.
#[test]
fn a_typedef_static_prototype_keeps_the_record_bound_at_its_declaration() {
    let files = compile(
        &[
            ("base.h", "struct T { int x; };\ntypedef T Alias;\n"),
            (
                "impl.h",
                "static int answer(::T*);\nstatic int answer(Alias*);\n",
            ),
            (
                "lib.cc",
                "#include \"base.h\"\nnamespace detail {\nstruct T { int y; };\n#include \"impl.h\"\nint answer(T* p) { return p->y; }\n}\n",
            ),
        ],
        "namespaced-include-typedef",
    )
    .unwrap();
    let lib = &files
        .iter()
        .find(|(path, _)| path == "src/lib.rs")
        .unwrap()
        .1;
    assert!(lib.contains("pub fn detail__answer"), "{lib}");
}

/// A typedef a header declares itself moves with the header when the header
/// is included in a namespace that shadows the record's tag: the header's
/// static prototype binds to the namespace's record, so the matching
/// definition keeps internal linkage, while a public function in the same
/// header taking that same record stays exported.
#[test]
fn a_header_typedef_static_prototype_rebinds_with_its_header() {
    let sources = [
        ("base.h", "struct T { int x; };\n"),
        (
            "impl.h",
            "typedef T Alias;\nstatic int answer(Alias*);\nint kept(Alias*);\n",
        ),
        (
            "lib.cc",
            "#include \"base.h\"\nnamespace detail {\nstruct T { int y; };\n#include \"impl.h\"\nint answer(T* p) { return p->y; }\nint kept(T* p) { return p->y; }\n}\n",
        ),
    ];
    let files = compile(&sources, "namespaced-include-header-typedef").unwrap();
    let lib = &files
        .iter()
        .find(|(path, _)| path == "src/lib.rs")
        .unwrap()
        .1;
    assert!(!lib.contains("pub fn detail__answer"), "{lib}");
    assert!(lib.contains("fn detail__answer"), "{lib}");
    assert!(lib.contains("pub fn detail__kept"), "{lib}");

    // The C++ compiler keeps the static definition local and the public one
    // exported; `nm` reports local text as lowercase and global text as upper.
    let dir = scratch("namespaced-include-header-typedef");
    for (path, source) in sources {
        fs::write(dir.join(path), source).unwrap();
    }
    let object = dir.join("lib.o");
    assert!(
        Command::new("c++")
            .args(["-std=c++17", "-O0", "-c", "lib.cc", "-o"])
            .arg(&object)
            .current_dir(&dir)
            .status()
            .unwrap()
            .success()
    );
    let symbols = Command::new("nm")
        .args(["--defined-only", "-C"])
        .arg(&object)
        .output()
        .unwrap();
    assert!(symbols.status.success());
    let symbols = String::from_utf8_lossy(&symbols.stdout);
    let kind = |symbol: &str| {
        symbols
            .lines()
            .find(|line| line.contains(symbol))
            .unwrap_or_else(|| panic!("{symbol} not in `{symbols}`"))
            .split_whitespace()
            .nth(1)
            .unwrap()
            .to_string()
    };
    assert_eq!(kind("detail::answer("), "t", "{symbols}");
    assert_eq!(kind("detail::kept("), "T", "{symbols}");
}

/// `typedef struct ::T Alias` binds the global tag even when the header is
/// included in a namespace with its own `T`: the static prototype keeps the
/// global tag, so the overload taking the namespace's `T` stays exported.
#[test]
fn a_global_struct_typedef_keeps_the_global_tag() {
    let files = compile(
        &[
            ("base.h", "struct T { int x; };\n"),
            (
                "impl.h",
                "typedef struct ::T Alias;\nstatic int answer(Alias*);\n",
            ),
            (
                "lib.cc",
                "#include \"base.h\"\nnamespace detail {\nstruct T { int y; };\n#include \"impl.h\"\nint answer(T* p) { return p->y; }\n}\n",
            ),
        ],
        "namespaced-include-global-struct-typedef",
    )
    .unwrap();
    let lib = &files
        .iter()
        .find(|(path, _)| path == "src/lib.rs")
        .unwrap()
        .1;
    assert!(lib.contains("pub fn detail__answer"), "{lib}");
}

/// A typedef declared in an enclosing namespace binds its underlying tag name
/// from that namespace, not from a nested prototype's namespace: a shadowing
/// tag in the nested namespace cannot capture the static prototype and hide
/// the unrelated overload taking it.
#[test]
fn a_nested_typedef_prototype_binds_from_the_typedefs_namespace() {
    let files = compile(
        &[
            ("base.h", "struct T { int x; };\n"),
            (
                "impl.h",
                "namespace outer {\ntypedef T Alias;\nnamespace inner {\nstatic int answer(Alias*);\n}\n}\n",
            ),
            (
                "lib.cc",
                "#include \"base.h\"\nnamespace detail {\nnamespace outer { namespace inner { struct T { int z; }; } }\n#include \"impl.h\"\nnamespace outer { namespace inner {\nint answer(T* p) { return p->z; }\n} }\n}\n",
            ),
        ],
        "namespaced-include-nested-typedef",
    )
    .unwrap();
    let lib = &files
        .iter()
        .find(|(path, _)| path == "src/lib.rs")
        .unwrap()
        .1;
    assert!(lib.contains("pub fn detail__outer__inner__answer"), "{lib}");
}

/// A chained typedef across namespaces retains the tag its first alias
/// resolved: a tag shadowing only the last alias's namespace cannot make the
/// static prototype match the wrong overload and hide the public one, and the
/// definition matching the static prototype keeps internal linkage.
#[test]
fn chained_typedefs_across_namespaces_keep_the_tag_scope() {
    const BASE: &str = "struct T { int x; };\n";
    const IMPL: &str = "namespace outer {\ntypedef T Alias;\nnamespace inner {\ntypedef Alias Second;\nstatic int answer(Second*);\n}\n}\n";
    let prefix = "#include \"base.h\"\nnamespace detail {\nnamespace outer {\nstruct T { int y; };\nnamespace inner {\nstruct T { int z; };\n}\n}\n#include \"impl.h\"\n";
    // The definition takes the inner shadow tag, a different overload from
    // the static prototype (which binds the outer tag): it stays public.
    let public = format!(
        "{prefix}namespace outer {{ namespace inner {{\nint answer(T* p) {{ return p->z; }}\n}} }}\n}}\n"
    );
    let files = compile(
        &[
            ("base.h", BASE),
            ("impl.h", IMPL),
            ("lib.cc", public.as_str()),
        ],
        "chained-typedef-public-overload",
    )
    .unwrap();
    let lib = &files
        .iter()
        .find(|(path, _)| path == "src/lib.rs")
        .unwrap()
        .1;
    assert!(lib.contains("pub fn detail__outer__inner__answer"), "{lib}");

    // The definition takes the outer tag the static prototype binds: it
    // keeps internal linkage, matching the C++ compiler.
    let private = format!(
        "{prefix}namespace outer {{ namespace inner {{\nint answer(outer::T* p) {{ return p->y; }}\n}} }}\n}}\n"
    );
    let files = compile(
        &[
            ("base.h", BASE),
            ("impl.h", IMPL),
            ("lib.cc", private.as_str()),
        ],
        "chained-typedef-static-overload",
    )
    .unwrap();
    let lib = &files
        .iter()
        .find(|(path, _)| path == "src/lib.rs")
        .unwrap()
        .1;
    assert!(
        !lib.contains("pub fn detail__outer__inner__answer"),
        "{lib}"
    );
    assert!(lib.contains("fn detail__outer__inner__answer"), "{lib}");
}

/// An anonymous struct typedef's emitted name is not a C++ tag: an enclosing
/// namespace tag with the same spelling cannot capture the static prototype
/// and hide the unrelated overload taking that tag.
#[test]
fn an_anonymous_struct_typedef_does_not_bind_an_outer_tag() {
    let files = compile(
        &[
            (
                "impl.h",
                "typedef struct { int v; } Alias;\nstatic int answer(Alias*);\n",
            ),
            (
                "lib.cc",
                "namespace detail {\nstruct Alias { int z; };\nnamespace inner {\n#include \"impl.h\"\nint answer(detail::Alias* p) { return p->z; }\n}\n}\n",
            ),
        ],
        "namespaced-include-anonymous-typedef",
    )
    .unwrap();
    let lib = &files
        .iter()
        .find(|(path, _)| path == "src/lib.rs")
        .unwrap()
        .1;
    assert!(lib.contains("pub fn detail__inner__answer"), "{lib}");
}

#[test]
fn names_outside_the_supported_subset_are_refused() {
    let undeclared = compile(
        &[(
            "a.cc",
            "namespace n { int f() { return 1; } }\nint main() { return m::f(); }\n",
        )],
        "undeclared",
    )
    .unwrap_err();
    assert!(undeclared.contains("calls `m::f`"), "{undeclared}");
    let undeclared_definition = compile(
        &[(
            "a.cc",
            "namespace n {}\nint n::g() { return 1; }\nint main() { return 0; }\n",
        )],
        "definition",
    )
    .unwrap_err();
    assert!(
        undeclared_definition.contains("no earlier declaration"),
        "{undeclared_definition}"
    );
    let using = compile(
        &[("a.cc", "namespace n { int f() { return 1; } }\nusing namespace n;\nint main() { return f(); }\n")],
        "using",
    )
    .unwrap_err();
    assert!(using.contains("cannot translate"), "{using}");
    let twice = compile(
        &[(
            "a.cc",
            "namespace n { int x; }\nnamespace n { int x; }\nint main() { return 0; }\n",
        )],
        "twice",
    )
    .unwrap_err();
    assert!(twice.contains("defined more than once"), "{twice}");
    let inline = compile(
        &[(
            "a.cc",
            "inline int counter;\nint main() { return counter; }\n",
        )],
        "inline",
    )
    .unwrap_err();
    assert!(inline.contains("an inline variable"), "{inline}");
}

/// A C++ tree that names its language version is still C++.
#[test]
fn versioned_cpp_is_cpp() {
    let source = "namespace n { int x; }\nnamespace n { int x; }\nint main() { return 0; }\n";
    let tree = parse_as("code:c++@17", source);
    let files = [CSource {
        path: "a.cc",
        source,
        tree: &tree,
        constants: &[],
    }];
    let error = uast_rustgen::compile_c_files(&files, "versioned").unwrap_err();
    assert!(
        error.to_string().contains("defined more than once"),
        "{error}"
    );
}

/// Word-for-word repeats are kept once only within one namespace, and
/// spaces inside a literal make two definitions different.
#[test]
fn only_true_repeats_are_kept_once() {
    let files = compile(
        &[
            (
                "a.cc",
                "namespace a { int f() { return 1; } }\nint main() { return a::f() - b::g(); }\n",
            ),
            (
                "b.cc",
                "namespace b { int f() { return 1; } int g() { return f(); } }\n",
            ),
        ],
        "namespaced",
    );
    assert!(files.is_ok(), "{files:?}");
    let spaced = compile(
        &[
            (
                "a.cc",
                "static inline int f() { return 1; }\nint g();\nint main() { return f() - g(); }\n",
            ),
            (
                "b.cc",
                "static inline int f() {\n    return 1; // one\n}\nint g() { return f(); }\n",
            ),
        ],
        "spaced",
    );
    assert!(spaced.is_ok(), "{spaced:?}");
    let error = compile(
        &[
            (
                "a.cc",
                "static int f() { return \"a b\"[2]; }\nint main() { return f(); }\n",
            ),
            ("b.cc", "static int f() { return \"a  b\"[2]; }\n"),
        ],
        "literal",
    )
    .unwrap_err();
    assert!(error.contains("defined more than once"), "{error}");
}
