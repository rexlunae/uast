//! Several translation units lowered together run as the C++ compiler's
//! build of the same files linked together runs: each program's `main`
//! gives the same value under both.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::{fs, process::Command};

use uast_core::Span;
use uast_preprocessor::{Config, Files, preprocess};
use uast_semantic::{Expression, ExpressionKind, Statement};

struct Memory(HashMap<PathBuf, String>);

impl Files for Memory {
    fn read(&mut self, path: &Path) -> std::io::Result<Option<Vec<u8>>> {
        Ok(self.0.get(path).map(|s| s.as_bytes().to_vec()))
    }
}

/// What `main` returns when the evaluator runs the `.cc` files of `files`
/// linked in their order, or why they could not be lowered or run.
fn evaluated(files: &[(&str, &str)]) -> Result<i128, String> {
    let mut memory = Memory(
        files
            .iter()
            .map(|(n, s)| (PathBuf::from(n), s.to_string()))
            .collect(),
    );
    let config = Config {
        cplusplus: true,
        ..Default::default()
    };
    let mut units = vec![];
    for (name, _) in files.iter().filter(|(n, _)| n.ends_with(".cc")) {
        let unit = uast_cxx::parse(&preprocess(Path::new(name), &config, &mut memory).unwrap());
        assert!(unit.errors.is_empty(), "{name}: {:?}", unit.errors);
        units.push(uast_cxx::sema::Sema::new(unit));
    }
    let lowered = uast_cxx::lower::lower_units(&mut units, "main").map_err(|e| {
        let sema = &units[e.unit];
        let at =
            e.at.map(|i| sema.token_text(i..(i + 8).min(sema.tokens.len())))
                .unwrap_or_default();
        format!("unit {}: {e} (at `{at}`)", e.unit)
    })?;
    let mut program = lowered.program;
    if let Err(errors) = program.check() {
        let messages: Vec<String> = errors.iter().map(|d| d.message.clone()).collect();
        return Err(format!("does not check: {}", messages.join("; ")));
    }
    program.body.push(Statement::Let {
        name: "result".into(),
        value_type: None,
        value: Expression::new(
            ExpressionKind::Call {
                function: lowered.entry,
                arguments: vec![],
            },
            Span::EMPTY,
        ),
        span: Span::EMPTY,
    });
    let mut interpreter = uast_eval::Interpreter::new(uast_eval::BareHost);
    let module = interpreter
        .run(program)
        .map_err(|e| format!("runs: {:?}", e.value))?;
    let uast_eval::Value::Map(map) = module else {
        return Err("not a module".into());
    };
    let result = map.borrow().get_str("result");
    match result {
        Some(uast_eval::Value::Int(n)) => Ok(n),
        other => Err(format!("main gave {other:?}")),
    }
}

/// The exit status of `files` built and linked by the C++ compiler.
fn compiled(name: &str, files: &[(&str, &str)]) -> i32 {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("uast-cxx-linking")
        .join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let mut args = vec!["-std=c++20".to_string()];
    for (n, s) in files {
        fs::write(dir.join(n), s).unwrap();
        if n.ends_with(".cc") {
            args.push(n.to_string());
        }
    }
    args.extend(["-o".to_string(), "main".to_string()]);
    let built = Command::new("c++")
        .args(&args)
        .current_dir(&dir)
        .output()
        .expect("c++ runs");
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(dir.join("main")).output().unwrap();
    ran.status.code().expect("an exit status")
}

/// Runs `files` both ways and compares the exit status, which is the low
/// byte of what `main` returns.
fn same(name: &str, files: &[(&str, &str)]) {
    let expected = compiled(name, files);
    let got = evaluated(files).unwrap_or_else(|e| panic!("{name}: {e}"));
    assert_eq!((got & 0xff) as i32, expected, "{name}: main gave {got}");
}

const SHARED: &str = r#"
#pragma once
int twice(int x);
extern int total;
extern "C" int c_square(int x);
struct Counter {
    static int count;
    static int hits;
    int id;
    Counter(int id);
    ~Counter();
    int bump(int by);
    int value() const { return id * 10 + count; }
};
inline int shared_inline() { return 3; }
struct Shape {
    virtual ~Shape() {}
    virtual int area() const = 0;
    virtual int sides() const { return 0; }
};
Shape* make_square(int side);
"#;

const MAIN: &str = r#"
#include "shared.h"
static int helper() { return 1; }
namespace { int hidden() { return 2; } }
int main() {
    int r = twice(5) + helper() * 100 + hidden() * 1000;
    total += 4;
    r += total;
    {
        Counter c(7);
        r += c.bump(2) + c.value();
    }
    r += Counter::hits * 3 + shared_inline() + c_square(3);
    Shape* s = make_square(4);
    r += s->area() * 5 + s->sides();
    delete s;
    r += Counter::hits * 7;
    return r % 251;
}
"#;

const OTHER: &str = r#"
#include "shared.h"
static int helper() { return 40; }
namespace { int hidden() { return 50; } }
int start() { return helper() + hidden() + shared_inline(); }
int total = start();
int Counter::count = 5;
int Counter::hits;
int twice(int x) { return 2 * x + helper(); }
Counter::Counter(int id) : id(id) { ++hits; }
Counter::~Counter() { hits += 10; }
int Counter::bump(int by) { count += by; return count; }
namespace {
struct Square : Shape {
    int side;
    explicit Square(int s) : side(s) {}
    ~Square() override { Counter::hits += 100; }
    int area() const override;
    int sides() const override { return 4; }
};
int Square::area() const { return side * side; }
}
Shape* make_square(int side) { return new Square(side); }
"#;

const C_PART: &str = r#"
extern "C" int c_square(int x) { return x * x; }
"#;

#[test]
fn units_link_functions_globals_members_and_virtuals() {
    same(
        "link",
        &[
            ("shared.h", SHARED),
            ("main.cc", MAIN),
            ("other.cc", OTHER),
            ("c_part.cc", C_PART),
        ],
    );
}

#[test]
fn the_entry_may_be_in_any_unit() {
    same(
        "entry_last",
        &[
            ("shared.h", SHARED),
            ("other.cc", OTHER),
            ("c_part.cc", C_PART),
            ("main.cc", MAIN),
        ],
    );
}

const SHARED2: &str = r#"
#pragma once
extern "C" {
struct A { static int n; };
struct B { static int n; };
int from_c_block();
}
extern const int k;
int sum3(int a[]);
extern int order;
extern "C" { struct xs { int a; }; }
extern int xs;
int other_kk();
namespace N { extern int arr[]; }
"#;

const MAIN2: &str = r#"
#include "shared2.h"
const int kk = 1;
extern const int kk;
extern int N::arr[3];
// Declared here only: the defining unit's first declarations are theirs.
extern const volatile int cv;
extern const int ik;
namespace {
struct Local { virtual int g() { return 3; } virtual ~Local() {} };
}
int main() {
    int a[3] = {1, 2, 3};
    Local l;
    Local* p = &l;
    return (A::n + B::n * 10 + k * 100 + from_c_block() * 1000 + sum3(a) * 7
            + p->g() * 11 + order * 13 + kk * 17 + other_kk() * 19 + xs * 23 + cv * 29 + ik * 31
            + (int)(sizeof(N::arr) / sizeof(int)) * 37 + N::arr[1] * 41) % 251;
}
"#;

const OTHER2: &str = r#"
#include "shared2.h"
struct Poly { virtual int v() { return 1; } virtual ~Poly() {} };
Poly* keep = new Poly;
int A::n = 1;
int B::n = 2;
const int k = 5;
int from_c_block() { return 8; }
int sum3(int* a) { return a[0] + a[1] + a[2]; }
int order = 0;
int step(int d) { order = order * 10 + d; return d; }
int g1 = step(1);
const int kk = 2;
extern const int kk;
int other_kk() { return kk; }
int xs = 3;
const volatile int cv = 2;
extern const volatile int cv;
inline const int ik = 4;
extern const int ik;
namespace N { int arr[3] = {5, 6, 7}; }
struct Registered { static int r; };
int g2 = step(2);
int Registered::r = step(3);
"#;

#[test]
fn linkage_follows_redeclarations_and_unreferenced_members_initialize() {
    same(
        "link_redeclared",
        &[
            ("shared2.h", SHARED2),
            ("main.cc", MAIN2),
            ("other.cc", OTHER2),
        ],
    );
}

/// The units of the `.cc` files of `files`, parsed.
fn units_of(files: &[(&str, &str)]) -> Vec<uast_cxx::sema::Sema> {
    let mut memory = Memory(
        files
            .iter()
            .map(|(n, s)| (PathBuf::from(n), s.to_string()))
            .collect(),
    );
    let config = Config {
        cplusplus: true,
        ..Default::default()
    };
    files
        .iter()
        .filter(|(n, _)| n.ends_with(".cc"))
        .map(|(name, _)| {
            let pre = preprocess(Path::new(name), &config, &mut memory).unwrap();
            uast_cxx::sema::Sema::new(uast_cxx::parse(&pre))
        })
        .collect()
}

#[test]
fn a_friend_function_links_to_another_units_definition() {
    same(
        "friend_across_units",
        &[
            (
                "main.cc",
                "struct A { int x; friend int operator+(A&, int); };\n\
                 int f() { A a{1}; return a + 2; }\n\
                 int main() { return f(); }\n",
            ),
            (
                "other.cc",
                "struct A;\n\
                 int operator+(A& a, int b) { return b + 10; }\n",
            ),
        ],
    );
}

#[test]
fn a_friend_in_an_inline_namespace_links_with_its_own_namespace() {
    const MAIN: &str = r#"
namespace N { inline namespace I {
struct A { int x; friend int operator+(A, int); };
} }
int main() { N::A a{0}; return a + 1; }
"#;
    const BOTH: &str = r#"
namespace N { inline namespace I { struct A { int x; }; } }
namespace N { int operator+(I::A, int) { return 9; } }
namespace N { inline namespace I { int operator+(A, int) { return 3; } } }
"#;
    const OUTER_ONLY: &str = r#"
namespace N { inline namespace I { struct A { int x; }; } }
namespace N { int operator+(I::A, int) { return 9; } }
"#;
    same(
        "friend_inline_namespace_across_units",
        &[("main.cc", MAIN), ("other.cc", BOTH)],
    );
    let only_outer = evaluated(&[("main.cc", MAIN), ("other.cc", OUTER_ONLY)]);
    assert!(
        only_outer.is_err(),
        "a friend in N::I must not link to N::operator+: {only_outer:?}"
    );
}

#[test]
fn an_out_of_line_definition_in_an_inline_namespace_keeps_its_namespace() {
    same(
        "inline_namespace_out_of_line_definition",
        &[
            (
                "main.cc",
                "namespace N { inline namespace I { int f(); } }\n\
                 int main() { return N::f(); }\n",
            ),
            (
                "other.cc",
                "namespace N { inline namespace I { int f(); } }\n\
                 int N::f() { return 3; }\n",
            ),
        ],
    );
}

/// Reopening an inline namespace without `inline` in another unit keeps its
/// inline-ness: a type and a function declared there link under the same
/// names as in the unit that declared it `inline`.
#[test]
fn a_reopened_inline_namespace_keeps_its_inline_linkage() {
    const PT_MAIN: &str = r#"
namespace N { inline namespace I { struct A { int x; }; int f(A); } }
int main() { N::I::A a{0}; return N::f(a); }
"#;
    const PT_OTHER: &str = r#"
namespace N { namespace I { struct A { int x; }; } }
namespace N { namespace I { int f(A a) { return 3; } } }
"#;
    let pt = [("main.cc", PT_MAIN), ("other.cc", PT_OTHER)];
    assert_eq!(compiled("reopened_inline_pt", &pt), 3);
    same("reopened_inline_pt", &pt);

    const VAR_MAIN: &str = r#"
namespace N { inline namespace I { extern int v; } }
int main() { return N::I::v; }
"#;
    const VAR_OTHER: &str = r#"
namespace N { namespace I { int v = 3; } }
"#;
    let var = [("main.cc", VAR_MAIN), ("other.cc", VAR_OTHER)];
    assert_eq!(compiled("reopened_inline_var", &var), 3);
    same("reopened_inline_var", &var);
}

/// A reopened inline namespace, written without `inline` where the
/// definition is, still links with a call through the original inline
/// declaration in another unit: the parameter's type is in the inline
/// namespace, so both units' signatures agree only when its name is kept.
#[test]
fn a_reopened_inline_namespace_definition_links_with_the_original_declaration() {
    same(
        "reopened_inline_definition",
        &[
            (
                "shared.h",
                "#pragma once\nnamespace N { inline namespace I { struct A { int x; }; int f(A); } }\n",
            ),
            (
                "main.cc",
                "#include \"shared.h\"\nint main() { N::A a{5}; return N::f(a); }\n",
            ),
            (
                "other.cc",
                "namespace N { namespace I { struct A { int x; }; int f(A a) { return a.x; } } }\n",
            ),
        ],
    );
}

/// Reopening an inline namespace without `inline` in the unit that saw
/// the original declaration keeps its inline-ness: `N::f()` names the
/// function defined in the reopened block.
#[test]
fn an_inline_namespace_reopened_without_inline_stays_inline() {
    same(
        "reopened_inline_same_unit",
        &[(
            "main.cc",
            r#"
namespace N { inline namespace I { int f(); } }
namespace N { namespace I { int f() { return 4; } } }
int main() { return N::f(); }
"#,
        )],
    );
}

/// An out-of-line definition names its parameter's inline namespace, so
/// `N::f(I::A)` and `N::f(J::A)` stay distinct declarations and the
/// definition attaches to the right overload.
#[test]
fn an_out_of_line_definition_keeps_inline_namespaces_in_its_signature() {
    const MAIN: &str = r#"
namespace N { inline namespace I { struct A { int x; }; int f(A); } }
namespace N { inline namespace J { struct A { int x; }; int f(A); } }
int main() { N::J::A b{0}; return N::f(b); }
"#;
    const OTHER: &str = r#"
namespace N { inline namespace I { struct A { int x; }; int f(A); } }
namespace N { inline namespace J { struct A { int x; }; int f(A); } }
int N::f(J::A a) { return 9; }
"#;
    let files = [("main.cc", MAIN), ("other.cc", OTHER)];
    assert_eq!(compiled("out_of_line_inline_signature", &files), 9);
    same("out_of_line_inline_signature", &files);
}

/// A redeclaration outside `extern "C"` keeps the C language linkage of the
/// declaration it redeclares: an unresolved call is a C symbol with the C
/// calling convention, and a C-linkage definition satisfies it.
#[test]
fn a_redeclaration_inherits_c_linkage_and_calling_convention() {
    let mut units = units_of(&[(
        "main.cc",
        "extern \"C\" int f(int);\nint f(int x = 5);\nint main() { return f(); }\n",
    )]);
    let lowered = uast_cxx::lower::lower_units(&mut units, "main").unwrap();
    let declaration = lowered
        .program
        .declarations
        .iter()
        .find(|d| d.name == "f")
        .unwrap_or_else(|| {
            panic!(
                "no C declaration for f: {:#?}",
                lowered.program.declarations
            )
        });
    let meta = lowered
        .program
        .declaration_meta
        .get(&declaration.name)
        .expect("declaration metadata");
    assert_eq!(
        meta.calling_convention,
        uast_semantic::CallingConvention::C,
        "{meta:?}"
    );
    let files = [
        (
            "main.cc",
            "extern \"C\" int f(int);\nint f(int x = 5);\nint main() { return f(); }\n",
        ),
        ("def.cc", "extern \"C\" int f(int x) { return x + 10; }\n"),
    ];
    assert_eq!(evaluated(&files), Ok(15));
    same("redeclared_c_linkage", &files);
    // A definition that omits `extern "C"` after the C-linkage declaration
    // keeps the C calling convention too.
    let defined = [(
        "main.cc",
        "extern \"C\" int f(int);\nint f(int x = 5) { return x + 20; }\n\
         int main() { return f(); }\n",
    )];
    let mut units = units_of(&defined);
    let lowered = uast_cxx::lower::lower_units(&mut units, "main").unwrap();
    let meta = lowered
        .program
        .function_meta
        .get("f")
        .expect("function metadata");
    assert_eq!(
        meta.calling_convention,
        uast_semantic::CallingConvention::C,
        "{meta:?}"
    );
    assert_eq!(evaluated(&defined), Ok(25));
    same("redeclared_c_definition", &defined);
}

#[test]
fn an_undefined_call_becomes_a_declaration_while_undefined_globals_are_refused() {
    let mut units = units_of(&[
        ("shared.h", "#pragma once\nint twice(int x);\n"),
        (
            "main.cc",
            "#include \"shared.h\"\nint main() { return twice(5); }\n",
        ),
    ]);
    let lowered = uast_cxx::lower::lower_units(&mut units, "main").unwrap();
    assert!(
        lowered
            .program
            .declarations
            .iter()
            .any(|d| d.name == "twice")
    );
    // A global no unit defines still names what a unit must define.
    let mut units = units_of(&[("shared.h", SHARED), ("main.cc", MAIN)]);
    let e = uast_cxx::lower::lower_units(&mut units, "main").unwrap_err();
    assert_eq!(e.undefined.as_deref(), Some("total"), "{e}");
    // Linking in the unit that defines it gets past it; a C function no
    // unit defines is the host's C library's.
    let mut units = units_of(&[("shared.h", SHARED), ("main.cc", MAIN), ("other.cc", OTHER)]);
    let lowered = uast_cxx::lower::lower_units(&mut units, "main").unwrap();
    assert!(
        lowered
            .program
            .declarations
            .iter()
            .any(|d| d.name == "c_square")
    );
}

#[test]
fn virtual_bases_are_found_across_units() {
    // The stream is made in one unit and written to through its base in
    // another, as Chromium's logging makes its `ostringstream`.
    let header = r#"
#pragma once
int note(int k);
struct Ios {
    int state = 0;
    void init(int s) { state = s; }
    virtual ~Ios() { note(3); }
};
struct Ostream : virtual Ios {
    explicit Ostream(int sb) { this->init(sb); }
    virtual int put(int c) { return c + state; }
    ~Ostream() override { note(4); }
};
struct Buf { int n = 3; };
struct Ostringstream : Ostream {
    Buf buf;
    Ostringstream();
    int put(int c) override;
    ~Ostringstream();
};
Ostream* make();
"#;
    let made = r#"
#include "streams.h"
int trace = 0;
int note(int k) { trace = trace * 7 + k; return trace; }
Ostringstream::Ostringstream() : Ostream(5) { note(buf.n); }
int Ostringstream::put(int c) { return Ostream::put(c) * 10 + buf.n; }
Ostringstream::~Ostringstream() { note(6); }
Ostream* make() { return new Ostringstream; }
"#;
    let used = r#"
#include "streams.h"
extern int trace;
int state_of(Ios& i) { return i.state; }
int main() {
    Ostream* o = make();
    int r = o->put(2) + state_of(*o) * 100;
    delete o;
    return (r + trace) % 251;
}
"#;
    same(
        "virtual_bases_across_units",
        &[("streams.h", header), ("made.cc", made), ("main.cc", used)],
    );
}

#[test]
fn special_members_defaulted_outside_their_class_in_another_unit() {
    // Chromium's `FilePath`: its copy and move constructors and
    // assignments and its destructor declared in the class and defined
    // `= default` in its own file.
    let header = r#"
#pragma once
int note(int k);
struct Text {
    int n;
    Text(int k) : n(k) {}
    Text(const Text& o) : n(o.n + 1) { note(1); }
    Text& operator=(const Text& o) { n = o.n + 10; note(2); return *this; }
    ~Text() { note(3); }
};
struct Path {
    Text text;
    int extra;
    explicit Path(int k);
    Path(const Path& that);
    Path(Path&& that) noexcept;
    ~Path();
    Path& operator=(const Path& that);
    Path& operator=(Path&& that) noexcept;
};
Path make(int k);
"#;
    let made = r#"
#include "path.h"
int trace = 0;
int note(int k) { trace = (trace * 7 + k) % 100003; return trace; }
Path::Path(int k) : text(k), extra(k * 2) {}
Path::Path(const Path& that) = default;
Path::Path(Path&& that) noexcept = default;
Path::~Path() = default;
Path& Path::operator=(const Path& that) = default;
Path& Path::operator=(Path&& that) noexcept = default;
Path make(int k) { return Path(k + 1); }
"#;
    let used = r#"
#include "path.h"
extern int trace;
int main() {
    int r = 0;
    {
        Path p(4);
        Path q = p;
        r += q.text.n + q.extra;
        p = make(7);
        r += p.text.n * 3 + p.extra;
        q = p;
        r += q.text.n;
    }
    return (r + trace) % 251;
}
"#;
    same(
        "defaulted_outside",
        &[("path.h", header), ("made.cc", made), ("used.cc", used)],
    );
}

#[test]
fn a_variable_only_declared_names_what_a_unit_must_define() {
    const MAIN_V: &str = "namespace cfg { extern int level; }\n\
                          extern \"C\" { extern int c_level; }\n\
                          int main() { return cfg::level; }\n";
    let mut units = units_of(&[("main.cc", MAIN_V)]);
    let e = uast_cxx::lower::lower_units(&mut units, "main").unwrap_err();
    assert_eq!(e.undefined.as_deref(), Some("cfg::level"), "{e}");
    // The unit that defines it, linked in, gives its value.
    assert_eq!(
        evaluated(&[
            ("main.cc", MAIN_V),
            ("level.cc", "namespace cfg { int level = 7; }\n"),
        ]),
        Ok(7)
    );
    // Named only where it is not evaluated, it needs no definition.
    assert_eq!(
        evaluated(&[(
            "main.cc",
            "extern int n;\nextern long arr[5];\n\
             int main() { decltype((n)) r = *new int(2); \
             return sizeof n + sizeof arr + sizeof(n + 1) + r; }\n"
        )]),
        Ok(4 + 40 + 4 + 2)
    );
    // A redeclaration in the same unit that defines it is its definition.
    assert_eq!(
        evaluated(&[(
            "main.cc",
            "extern int n;\nint n = 3;\nint main() { return n; }\n"
        )]),
        Ok(3)
    );
}

/// A variable template's specialization is one object in every unit when
/// the template has external linkage, and each unit's own when it is
/// `static` or in an anonymous namespace.
#[test]
fn variable_template_specializations_link_by_their_template_s_linkage() {
    const HEADER: &str = r#"
#pragma once
template <class T> int shared_slot = 1;
template <class T> int shared_slot<T*> = 2;
int bump_other();
int read_other();
"#;
    const FIRST: &str = r#"
#include "slots.h"
template <class T> static int own_slot = 0;
namespace { template <class T> int hidden_slot = 0; }
int main() {
    own_slot<int> += 1;
    hidden_slot<int> += 2;
    shared_slot<int> += 4;
    shared_slot<int*> += 8;
    int other = bump_other();
    return own_slot<int> + hidden_slot<int> * 2 + shared_slot<int> * 4 + shared_slot<int*>
        + other * 32 + read_other() * 64;
}
"#;
    const SECOND: &str = r#"
#include "slots.h"
template <class T> static int own_slot = 0;
namespace { template <class T> int hidden_slot = 0; }
int bump_other() {
    shared_slot<int> += 1;
    shared_slot<int*> += 1;
    return own_slot<int> + hidden_slot<int>;
}
int read_other() { return own_slot<int> == 0 && hidden_slot<int> == 0; }
"#;
    same(
        "variable_template_linkage",
        &[
            ("slots.h", HEADER),
            ("first.cc", FIRST),
            ("second.cc", SECOND),
        ],
    );
}

/// An unnamed class a typedef names is the same type in every unit, so a
/// variable template's specialization for it is one object; one in an
/// anonymous namespace, even as a pointer, is each unit's own.
#[test]
fn a_specialization_for_a_typedef_named_class_is_shared() {
    const HEADER: &str = r#"
#pragma once
typedef struct { int unused; } Tag;
template <class T> int slot = 0;
int bump_other();
"#;
    const FIRST: &str = r#"
#include "tags.h"
namespace { struct Local {}; }
int main() {
    slot<Tag> += 1;
    slot<Local*> += 2;
    int other = bump_other();
    return slot<Tag> + slot<Local*> * 4 + other * 16;
}
"#;
    const SECOND: &str = r#"
#include "tags.h"
namespace { struct Local {}; }
int bump_other() {
    slot<Tag> += 2;
    slot<Local*> += 1;
    return slot<Local*>;
}
"#;
    same(
        "typedef_named_specialization",
        &[
            ("tags.h", HEADER),
            ("first.cc", FIRST),
            ("second.cc", SECOND),
        ],
    );
}

/// Each unit's own unnamed class, given to a variable template as a type,
/// makes each unit's own specialization, though the arguments are spelled
/// alike. An enumerator of each unit's own enumeration, given as a value,
/// makes one shared specialization, as GCC and Clang link it.
#[test]
fn a_specialization_for_a_unit_s_own_unnamed_class_is_its_own() {
    const HEADER: &str = r#"
#pragma once
template <auto V> int by_value = 0;
template <class T> int by_type = 0;
int bump_other();
"#;
    const FIRST: &str = r#"
#include "own.h"
namespace { enum class Tag { value }; }
static struct { int unused; } tag;
int main() {
    by_value<Tag::value> = 7;
    by_type<decltype(tag)> = 9;
    int other = bump_other();
    return other + by_value<Tag::value> + by_type<decltype(tag)> * 2;
}
"#;
    const SECOND: &str = r#"
#include "own.h"
namespace { enum class Tag { value }; }
static struct { int unused; } tag;
int bump_other() {
    by_value<Tag::value> += 1;
    by_type<decltype(tag)> += 2;
    return by_value<Tag::value> + by_type<decltype(tag)>;
}
"#;
    same(
        "unit_own_specialization_arguments",
        &[
            ("own.h", HEADER),
            ("first.cc", FIRST),
            ("second.cc", SECOND),
        ],
    );
}

#[test]
fn explicitly_instantiated_function_template_links_across_units() {
    const HEADER: &str = r#"
#pragma once
namespace ns {
struct State { int x; };
struct Policy { int delta; };
template <bool Flag>
void update(State& s, const Policy& p);
extern template void update<true>(State& s, const Policy& p);
extern template void update<false>(State& s, const Policy& p);
}
"#;
    const MAIN: &str = r#"
#include "tpl.h"
int main() {
    ns::State s{10};
    ns::Policy p{3};
    ns::update<true>(s, p);
    ns::update<false>(s, p);
    return s.x;
}
"#;
    const IMPL: &str = r#"
#include "tpl.h"
namespace ns {
template <bool Flag>
void update(State& s, const Policy& __restrict p) {
    if constexpr (Flag) {
        s.x += p.delta * 2;
    } else {
        s.x += p.delta;
    }
}
template void update<true>(State& s, const Policy& p);
template void update<false>(State& s, const Policy& p);
}
"#;
    assert_eq!(
        evaluated(&[("tpl.h", HEADER), ("main.cc", MAIN), ("impl.cc", IMPL)]),
        Ok(19)
    );
}

#[test]
fn verbose_abort_stays_builtin_even_when_defined_elsewhere() {
    const MAIN: &str = r#"
namespace std {
inline namespace __Cr {
[[noreturn]] void __libcpp_verbose_abort(const char*, ...) noexcept;
}
}
int helper();
int main() {
    int x = helper();
    if (x < 0) {
        ::std::__libcpp_verbose_abort("%s", "unreachable");
    }
    return x;
}
"#;
    const OTHER: &str = r#"
namespace std {
inline namespace __Cr {
void __libcpp_verbose_abort(const char*, ...) noexcept {}
}
}
int helper() { return 42; }
"#;
    assert_eq!(evaluated(&[("main.cc", MAIN), ("other.cc", OTHER)]), Ok(42));
}

#[test]
fn function_template_overloads_and_static_linkage_stay_distinct_across_units() {
    // 1. Distinct non-type template parameter types (`int` vs `long`) and
    //    distinct `requires` constraints must not collide across units.
    // 2. A template first declared `static` keeps internal linkage even when
    //    its later definition omits `static`, so it must not satisfy an
    //    external call from another unit.
    const MAIN: &str = r#"
template <long N> int pick();
template <class T> requires (sizeof(T) == 8) int constrained(T v);
template <int N> int shared_fn();
int main() {
    return pick<1L>() + constrained<long long>(3) + shared_fn<2>();
}
"#;
    const FIRST: &str = r#"
template <int N> int pick() { return 100; }
template int pick<1>();
template <class T> requires (sizeof(T) == 4) int constrained(T v) { return 200 + (int)v; }
template int constrained<int>(int);
template <int N> static int shared_fn();
template <int N> int shared_fn() { return 99; }
int local_use() { return shared_fn<2>(); }
"#;
    const SECOND: &str = r#"
template <long M> int pick() { return 20; }
template int pick<1L>();
template <class U> requires (sizeof(U) == 8) int constrained(U v) { return 10 + (int)v; }
template int constrained<long long>(long long);
template <int K> int shared_fn() { return K + 5; }
template int shared_fn<2>();
"#;
    assert_eq!(
        evaluated(&[
            ("main.cc", MAIN),
            ("first.cc", FIRST),
            ("second.cc", SECOND)
        ]),
        Ok(20 + 13 + 7)
    );
}

#[test]
fn template_identity_normalizes_decltype_trailing_requires_and_concept_names() {
    // 1. Renamed parameter in a dependent `decltype(...)` return type links.
    // 2. A `static` overload with a different trailing `requires` clause does
    //    not hide the public overload, whereas a `static` redeclaration with
    //    the same trailing `requires` clause still keeps internal linkage.
    // 3. A concept named the same as its template parameter (`template<C C>`)
    //    links against `template<C T>`.
    const MAIN: &str = r#"
template <class T> concept C = true;
template <class T> auto add(T x) -> decltype(x + x);
template <class T> int pick_trail(T) requires (sizeof(T) == 8);
template <class T> int hidden_trail(T) requires (sizeof(T) == 8);
template <C C> int same_concept();
int main() {
    return add(21) + pick_trail(1LL) + hidden_trail(1LL) + same_concept<int>();
}
"#;
    const FIRST: &str = r#"
template <class T> concept C = true;
template <class U> auto add(U y) -> decltype(y + y) { return y + y; }
template int add<int>(int);
template <class T> static int pick_trail(T) requires (sizeof(T) == 4);
template <class T> int pick_trail(T) requires (sizeof(T) == 8) { return 10; }
template int pick_trail<long long>(long long);
template <class T> static int hidden_trail(T) requires (sizeof(T) == 8);
template <class T> int hidden_trail(T) requires (sizeof(T) == 8) { return 99; }
int local_hidden() { return hidden_trail(1LL); }
template <C T> int same_concept() { return 7; }
template int same_concept<int>();
"#;
    const SECOND: &str = r#"
template <class U> int hidden_trail(U) requires (sizeof(U) == 8) { return 5; }
template int hidden_trail<long long>(long long);
"#;
    assert_eq!(
        evaluated(&[
            ("main.cc", MAIN),
            ("first.cc", FIRST),
            ("second.cc", SECOND)
        ]),
        Ok(42 + 10 + 5 + 7)
    );
}

#[test]
fn template_identity_handles_unicode_decltype_pointer_quals_and_angle_closers() {
    // 1. Unicode parameter names in dependent `decltype(...)` link without panicking.
    // 2. `T* const*` and `const T**` stay distinct overloads across units.
    // 3. `requires C<Box<T>>` and `requires C<Box<T> >` link as identical constraints.
    const MAIN: &str = r#"
template <class T> struct Box {};
template <class T> concept C = true;
template <class T> auto twice(T é) -> decltype(é + é);
template <class T> int ptr_pick(const T**);
template <class T> int spaced(T v) requires C<Box<T>>;
int main() {
    const int x = 1;
    const int* px = &x;
    const int** ppx = &px;
    return twice(3) + ptr_pick<int>(ppx) + spaced(4);
}
"#;
    const IMPL: &str = r#"
template <class T> struct Box {};
template <class T> concept C = true;
template <class U> auto twice(U ö) -> decltype(ö + ö) { return ö + ö; }
template int twice<int>(int);
template <class T> int ptr_pick(T* const*) { return 100; }
template int ptr_pick<int>(int* const*);
template <class T> int ptr_pick(const T**) { return 20; }
template int ptr_pick<int>(const int**);
template <class U> int spaced(U w) requires C<Box<U> > { return w + 5; }
template int spaced<int>(int);
"#;
    assert_eq!(
        evaluated(&[("main.cc", MAIN), ("impl.cc", IMPL)]),
        Ok(6 + 20 + 9)
    );
}

#[test]
fn unused_asm_alias_does_not_rename_library_export() {
    const LIB: &str = r#"
extern int host_api() asm("api");
int api() { return 7; }
"#;
    let mut units = units_of(&[("lib.cc", LIB)]);
    let lowered = uast_cxx::lower::lower_library(&mut units).unwrap();
    assert_eq!(lowered.exported, vec!["api".to_string()]);
}

#[test]
fn raw_string_literals_in_dependent_decltype_stay_distinct() {
    const MAIN: &str = r####"
extern int picked;
template <class T> auto pick_raw(T t) -> decltype(t + &R"q("a<b<c> >")q");
template <class T> auto pick_plain(T t) -> decltype(t + &"ab");
int main() {
    auto p = pick_raw(0);
    auto q = pick_plain(0);
    return (int)sizeof(*p) + (int)sizeof(*q) + picked;
}
"####;
    const IMPL: &str = r####"
int picked = 0;
template <class T> auto pick_raw(T t) -> decltype(t + &R"q("a<b<c>>")q") {
    picked += 100;
    return t + &R"q("a<b<c>>")q";
}
template const char (*pick_raw<int>(int))[10];
template <class U> auto pick_raw(U u) -> decltype(u + &R"q("a<b<c> >")q") {
    picked += 20;
    return u + &R"q("a<b<c> >")q";
}
template const char (*pick_raw<int>(int))[11];
template <class T> auto pick_plain(T t) -> decltype(t + &"a") {
    picked += 1000;
    return t + &"a";
}
template const char (*pick_plain<int>(int))[2];
template <class U> auto pick_plain(U u) -> decltype(u + &"ab") {
    picked += 30;
    return u + &"ab";
}
template const char (*pick_plain<int>(int))[3];
"####;
    assert_eq!(
        evaluated(&[("main.cc", MAIN), ("impl.cc", IMPL)]),
        Ok(11 + 3 + 20 + 30)
    );
}

#[test]
fn alternative_operators_and_nested_angles_across_logical_ops_link() {
    const MAIN: &str = r#"
template <bool> struct A {};
template <class> struct B {};
template <class> struct C {};
template <class T> auto alt_op(T x) -> decltype(sizeof(x bitand 1), x + x);
template <class T> auto nested_angles(T x) -> decltype(sizeof(C<B<A<sizeof(T) && true>>>), x + x);
int main() {
    return alt_op(3) + nested_angles(4);
}
"#;
    const IMPL: &str = r#"
template <bool> struct A {};
template <class> struct B {};
template <class> struct C {};
template <class U> auto alt_op(U y) -> decltype(sizeof(y & 1), y + y) { return y + y; }
template int alt_op<int>(int);
template <class U> auto nested_angles(U y) -> decltype(sizeof(C<B<A<sizeof(U) and true> >>), y + y) { return y + y + 10; }
template int nested_angles<int>(int);
"#;
    assert_eq!(
        evaluated(&[("main.cc", MAIN), ("impl.cc", IMPL)]),
        Ok(6 + 18)
    );
}

#[test]
fn unrelated_namespace_template_and_builtin_templates_keep_angle_matching_accurate() {
    // 1. An unrelated template `unrelated::N` in only one unit must not make
    //    value parameter `N` look like a template opener before `<` and split `>>`.
    // 2. Built-in templates like `__type_pack_element<0, T>` must be recognized
    //    as template openers so `>>` and `> >` match across units.
    const MAIN: &str = r#"
template <class T> concept C = true;
template <int N> requires (N == 4 || N < 8 && N < 9 && N >> 1 == 2) int shift_ok();
template <class T> int pack_el(T) requires C<__type_pack_element<0, T>>;
int main() {
    return shift_ok<4>() + pack_el(1);
}
"#;
    const IMPL: &str = r#"
namespace unrelated { template <class> struct N {}; }
template <class T> concept C = true;
template <int N> requires (N == 4 || N < 8 && N < 9 && N >> 1 == 2) int shift_ok() { return N + 3; }
template int shift_ok<4>();
template <class U> int pack_el(U v) requires C<__type_pack_element<0, U> > { return v + 9; }
template int pack_el<int>(int);
"#;
    assert_eq!(
        evaluated(&[("main.cc", MAIN), ("impl.cc", IMPL)]),
        Ok(7 + 10)
    );
}

#[test]
fn nested_member_templates_alias_qualifiers_and_same_named_constrained_params_link() {
    const MAIN: &str = r#"
template <class T> struct Box {};
template <class T> struct Outer { template <class U> struct Inner {}; };
using OuterInt = Outer<int>;
template <class T> concept Any = true;
template <class T, class U> concept Pair = true;
template <class T> int member_tpl(T) requires Any<Outer<int>::Inner<T>>;
template <class T> int alias_tpl(T) requires Any<OuterInt::Inner<T>>;
template <Pair<Box<int>> Pair> int same_param(Pair);
int main() {
    return member_tpl(1) + alias_tpl(2) + same_param(3);
}
"#;
    const IMPL: &str = r#"
template <class T> struct Box {};
template <class T> struct Outer { template <class U> struct Inner {}; };
using OuterInt = Outer<int>;
template <class T> concept Any = true;
template <class T, class U> concept Pair = true;
template <class U> int member_tpl(U v) requires Any<Outer<int>::Inner<U> > { return v + 10; }
template int member_tpl<int>(int);
template <class U> int alias_tpl(U v) requires Any<OuterInt::Inner<U> > { return v + 20; }
template int alias_tpl<int>(int);
template <Pair<Box<int> > T> int same_param(T v) { return v + 30; }
template int same_param<int>(int);
"#;
    assert_eq!(
        evaluated(&[("main.cc", MAIN), ("impl.cc", IMPL)]),
        Ok(11 + 22 + 33)
    );
}

#[test]
fn qualified_concept_and_specialization_value_member_link() {
    // 1. Qualified `N::Good<U>` and unqualified `Good<T>` concept constraints link.
    // 2. A concrete specialization's value member `M` does not pick up a
    //    same-named member template from its primary template.
    const MAIN: &str = r#"
namespace N {
template <class T> concept Good = true;
template <class T> int with_concept(T v) requires Good<T>;
}
template <class T> struct Box { static constexpr int M = 4; };
using IntBox = Box<int>;
template <int K> requires (K == 4 || IntBox::M < 8 && IntBox::M < 9 && IntBox::M >> 1 == 2) int spec_shift();
int main() {
    return N::with_concept(5) + spec_shift<4>();
}
"#;
    const IMPL: &str = r#"
namespace N {
template <class T> concept Good = true;
template <class U> int with_concept(U v) requires N::Good<U> { return v + 10; }
template int with_concept<int>(int);
}
template <class T> struct Box { template <class> struct M {}; };
template <> struct Box<int> { static constexpr int M = 4; };
using IntBox = Box<int>;
template <int K> requires (K == 4 || IntBox::M < 8 && IntBox::M < 9 && IntBox::M >> 1 == 2) int spec_shift() { return K + 6; }
template int spec_shift<4>();
"#;
    assert_eq!(
        evaluated(&[("main.cc", MAIN), ("impl.cc", IMPL)]),
        Ok(15 + 10)
    );
}
