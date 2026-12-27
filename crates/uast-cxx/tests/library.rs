//! Translation units with no `main` are lowered as a library: every
//! function they define with external linkage in their own source files is
//! exported, and the Rust crate made of them has those functions `pub`,
//! computing what the C++ computes.
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::{fs, process::Command};

use uast_preprocessor::{Config, Files, preprocess};

struct Memory(HashMap<PathBuf, String>);

impl Files for Memory {
    fn read(&mut self, path: &Path) -> std::io::Result<Option<Vec<u8>>> {
        Ok(self.0.get(path).map(|s| s.as_bytes().to_vec()))
    }
}

fn units(files: &[(&str, &str)]) -> Vec<uast_cxx::sema::Sema> {
    let mut memory = Memory(
        files
            .iter()
            .map(|(n, s)| (PathBuf::from(n), s.to_string()))
            .collect(),
    );
    let config = Config {
        cplusplus: true,
        standard_headers: true,
        ..Default::default()
    };
    files
        .iter()
        .filter(|(n, _)| n.ends_with(".cc"))
        .map(|(name, _)| {
            let unit = uast_cxx::parse(&preprocess(Path::new(name), &config, &mut memory).unwrap());
            assert!(unit.errors.is_empty(), "{name}: {:?}", unit.errors);
            uast_cxx::sema::Sema::new(unit)
        })
        .collect()
}

const HEADER: &str = "#include <cstdint>\n\
    namespace geo {\n\
    int32_t Area(int32_t w, int32_t h);\n\
    inline int32_t Square(int32_t x) { return x * x; }\n\
    }\n\
    int32_t Clamp(int32_t v, int32_t lo, int32_t hi);\n";

const AREA: &str = "#include \"geo.h\"\n\
    namespace {\n\
    int32_t Checked(int32_t v) { return v < 0 ? 0 : v; }\n\
    }\n\
    static int32_t Twice(int32_t v) { return v * 2; }\n\
    namespace geo {\n\
    int32_t Area(int32_t w, int32_t h) { return Checked(w) * Checked(h); }\n\
    int32_t Perimeter(int32_t w, int32_t h) { return Twice(w + h); }\n\
    }\n\
    template <typename T> T Larger(T a, T b) { return a > b ? a : b; }\n\
    int32_t Diagonal2(int32_t w, int32_t h) { return geo::Square(w) + geo::Square(h); }\n";

const CLAMP: &str = "#include \"geo.h\"\n\
    int32_t Clamp(int32_t v, int32_t lo, int32_t hi) {\n\
        return v < lo ? lo : v > hi ? hi : v;\n\
    }\n\
    int32_t ClampedArea(int32_t w, int32_t h) { return Clamp(geo::Area(w, h), 0, 100); }\n";

/// The functions with external linkage that the units define in their own
/// files are exported, and only those: not a `static` one, one in an
/// unnamed namespace, an `inline` one from a header, or a template.
#[test]
fn a_library_exports_its_functions_with_external_linkage() {
    let files = [("geo.h", HEADER), ("area.cc", AREA), ("clamp.cc", CLAMP)];
    let mut units = units(&files);
    let lowered = uast_cxx::lower::lower_library(&mut units).unwrap_or_else(|e| panic!("{e}"));
    assert!(lowered.entry.is_empty());
    let mut exported = lowered.exported.clone();
    exported.sort();
    assert_eq!(
        exported,
        [
            "Clamp",
            "ClampedArea",
            "Diagonal2",
            "geo_Area",
            "geo_Perimeter"
        ]
    );
    lowered
        .program
        .check()
        .unwrap_or_else(|e| panic!("checks: {e:?}"));
}

/// The library's crate has its exported functions `pub`, and calling them
/// from Rust gives what the C++ gives.
#[test]
fn a_library_is_a_crate_whose_exported_functions_compute_as_the_cxx() {
    let files = [("geo.h", HEADER), ("area.cc", AREA), ("clamp.cc", CLAMP)];
    let mut units = units(&files);
    let lowered = uast_cxx::lower::lower_library(&mut units).unwrap_or_else(|e| panic!("{e}"));
    let exported: HashSet<String> = lowered.exported.iter().cloned().collect();
    let tree = uast_rustgen::compile_program(&lowered.program, &exported, None, "geo")
        .unwrap_or_else(|e| panic!("{e}"));
    let rendered = uast_rustgen::render_crate(&tree).unwrap_or_else(|e| panic!("{e}"));
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("uast-cxx-library");
    let _ = fs::remove_dir_all(&dir);
    let mut lib = String::new();
    for (path, contents) in &rendered {
        let target = dir.join(path);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        let contents = if path == "Cargo.toml" {
            format!("{contents}\n[workspace]\n")
        } else {
            contents.clone()
        };
        if path == "src/lib.rs" {
            lib = contents.clone();
        }
        fs::write(target, contents).unwrap();
    }
    let flat = lib.split_whitespace().collect::<Vec<_>>().join(" ");
    for f in [
        "Clamp (",
        "ClampedArea (",
        "geo_Area (",
        "geo_Perimeter (",
        "Diagonal2 (",
    ] {
        assert!(
            flat.contains(&format!("pub fn {f}")) || flat.contains(&format!("pub unsafe fn {f}")),
            "`{f}` is not public in:\n{lib}"
        );
    }
    // What the library uses inside is not.
    for f in ["Checked (", "Twice ("] {
        assert!(
            !flat.contains(&format!("pub fn {f}")) && !flat.contains(&format!("pub unsafe fn {f}")),
            "`{f}` is public in:\n{lib}"
        );
    }
    // The values g++ gives for the same calls.
    fs::create_dir_all(dir.join("tests")).unwrap();
    fs::write(
        dir.join("tests/calls.rs"),
        "#[allow(unused_unsafe)]\n#[test]\nfn calls() {\n\
         unsafe {\n\
         assert_eq!(geo::geo_Area(3, 4), 12);\n\
         assert_eq!(geo::geo_Area(-3, 4), 0);\n\
         assert_eq!(geo::geo_Perimeter(3, 4), 14);\n\
         assert_eq!(geo::Diagonal2(3, 4), 25);\n\
         assert_eq!(geo::Clamp(150, 0, 100), 100);\n\
         assert_eq!(geo::ClampedArea(20, 30), 100);\n\
         assert_eq!(geo::ClampedArea(2, 3), 6);\n\
         }\n}\n",
    )
    .unwrap();
    let output = Command::new(env!("CARGO"))
        .args(["test", "--quiet", "--offline", "--manifest-path"])
        .arg(dir.join("Cargo.toml"))
        .env("CARGO_TARGET_DIR", dir.join("target"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}\n{lib}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn lowered_library(source: &str) -> Result<uast_cxx::lower::Lowered, String> {
    let mut units = units(&[("lib.cc", source)]);
    uast_cxx::lower::lower_library(&mut units).map_err(|e| e.to_string())
}

/// A function declared in its namespace and defined with a qualified name
/// is one function, exported once: its static locals are one object.
#[test]
fn a_qualified_definition_is_exported_once() {
    let lowered = lowered_library(
        "namespace n { int next(); }\n\
         int n::next() { static int calls = 0; return ++calls; }\n",
    )
    .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(lowered.exported, ["n_next"]);
    // Declared in a header, defined with a qualified name in the unit's
    // own file: the unit's.
    let files = [
        ("n.h", "namespace n { int next(); }\n"),
        (
            "n.cc",
            "#include \"n.h\"\nint n::next() { static int calls = 0; return ++calls; }\n",
        ),
    ];
    let mut units = units(&files);
    let lowered = uast_cxx::lower::lower_library(&mut units).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(lowered.exported, ["n_next"]);
}

/// Globals that need no code run at startup are kept: scalars, arrays and
/// classes whose default construction does nothing, zeroed.
#[test]
fn a_library_keeps_globals_initialized_without_code() {
    lowered_library(
        "int counter;\nint table[4];\nstruct P { int x; };\nP p;\nP ps[2];\n\
         extern int elsewhere;\n\
         int get() { return counter + table[0] + p.x + ps[1].x; }\n",
    )
    .unwrap_or_else(|e| panic!("{e}"));
}

/// A global whose default constructor runs code, alone or as an array's
/// elements, is refused: nothing runs it before the library is called,
/// and the library would see state the C++ never has.
#[test]
fn a_library_refuses_globals_a_default_constructor_sets_up() {
    for source in [
        "int ready;\nstruct Startup { Startup() { ready = 1; } };\nStartup startup;\n\
         int status() { return ready; }\n",
        "int ready;\nstruct Startup { Startup() { ready += 1; } };\nStartup startups[3];\n\
         int status() { return ready; }\n",
        "struct Counted { int n = 7; };\nCounted counted;\nint status() { return counted.n; }\n",
    ] {
        let error = lowered_library(source).map(|_| ()).unwrap_err();
        assert!(error.contains("default constructor"), "{error}");
    }
}

/// A global reference is bound when the program starts, by an initializer
/// that may call a function for its effects: refused.
#[test]
fn a_library_refuses_references_bound_at_startup() {
    let error = lowered_library(
        "int ready;\nstatic int& init() { ready = 1; return ready; }\n\
         int& registration = init();\nint status() { return ready; }\n",
    )
    .map(|_| ())
    .unwrap_err();
    assert!(error.contains("reference"), "{error}");
}

/// A global whose `constexpr` default constructor sets it to zeros is
/// constant-initialized: its zeroed storage is its value.
#[test]
fn a_library_keeps_globals_constructed_as_zeros() {
    lowered_library(
        "enum State { Unset, Done };\n\
         struct Flag { State state; constexpr Flag() noexcept : state(Unset) {} };\n\
         struct Raw { int words[2]; };\n\
         struct Mutex { Raw raw = { { 0, 0 } }; void* owner = nullptr; constexpr Mutex() = default; };\n\
         struct Settings { int enabled; Flag flag; Mutex m; constexpr Settings() : enabled(0) {} };\n\
         constinit static Settings settings;\nFlag once;\n\
         int status() { return settings.enabled + (int)once.state; }\n\
         struct Inner { int x; int y = 0; };\nstruct Wrapper { Inner member = {0}; };\n\
         constinit Wrapper wrapper;\nint get() { return wrapper.member.y; }\n",
    )
    .unwrap();
}

/// A default constructor that sets something not zero, or runs a body,
/// still needs code at startup: refused.
#[test]
fn a_library_refuses_globals_constructed_as_other_values() {
    for source in [
        "struct S { int v; constexpr S() : v(1) {} };\nS s;\nint get() { return s.v; }\n",
        "int calls;\nstruct S { int v; S() : v(0) { ++calls; } };\nS s;\nint get() { return s.v; }\n",
        "struct S { int v = 2; S() {} };\nS s;\nint get() { return s.v; }\n",
        // A reference member holds an address.
        "static int backing = 0;\nstruct S { int& ref; S() : ref(backing) {} };\nS s;\n\
         int get() { return s.ref; }\n",
        // A null data member pointer is not zero bytes.
        "struct A { int x; };\nstruct P { int A::*ptr; };\nstruct Outer { P p[1] = {{nullptr}}; };\n\
         constinit Outer o;\nint get() { return *(unsigned char*)&o; }\n",
        // A default argument runs code.
        "int calls;\nint bump() { return ++calls; }\nstruct S { S(int unused = bump()) {} };\n\
         S s;\nint get() { return calls; }\n",
        // A zero given to a class with a constructor of its own runs it.
        "struct Child { int value; constexpr Child() : value(0) {} constexpr Child(int) : value(7) {} };\n\
         struct Payload { Child child; };\nstruct Outer { Payload p = {0}; };\nOuter o;\n\
         int get() { return o.p.child.value; }\n",
        // A computed default is not proved zero: `1.0f / 2 > 0` is 1.
        "struct A { int x; int y = static_cast<float>(1) / 2 > 0; };\nstruct B { A a = {0}; };\n\
         constinit B b;\nint get() { return b.a.y; }\n",
        // Reading a volatile is work done at startup, whatever it holds.
        "volatile int seed = 0;\nstruct A { int x; int y = seed; };\nstruct B { A a = {0}; };\nB b;\n\
         int get() { return b.a.y; }\n",
    ] {
        let error = lowered_library(source).map(|_| ()).unwrap_err();
        assert!(error.contains("default constructor"), "{error}");
    }
}

/// A reference bound through a conversion runs the conversion at
/// startup: refused.
#[test]
fn a_library_refuses_references_bound_through_a_conversion() {
    let error = lowered_library(
        "int calls;\nstruct Source { operator int() const { return ++calls; } };\nSource src;\n\
         static const int& alias = src;\nint get() { return calls; }\n",
    )
    .map(|_| ())
    .unwrap_err();
    assert!(error.contains("reference"), "{error}");
}

/// A reference bound to a variable with static storage needs no code at
/// startup: the library is lowered.
#[test]
fn a_library_keeps_references_bound_to_static_objects() {
    lowered_library(
        "static int value;\nstatic int& alias = value;\nnamespace n { int other; }\n\
         int& other_alias = n::other;\nint get() { return value + n::other; }\n",
    )
    .unwrap();
}
