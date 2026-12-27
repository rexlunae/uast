//! What the libclang-shaped view answers, checked against libclang 24 on
//! the same sources.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::{Cursor, CursorKind, TranslationUnit};
use uast_preprocessor::Files;

struct Memory(HashMap<PathBuf, String>);

impl Files for Memory {
    fn read(&mut self, path: &Path) -> std::io::Result<Option<Vec<u8>>> {
        Ok(self.0.get(path).map(|s| s.as_bytes().to_vec()))
    }
}

fn unit(source: &str) -> TranslationUnit {
    let mut files = Memory(HashMap::from([(
        PathBuf::from("main.cc"),
        source.to_string(),
    )]));
    let args: Vec<String> = ["-x", "c++", "-std=c++20"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let tu = TranslationUnit::parse(Path::new("main.cc"), &args, &mut files);
    assert!(tu.diagnostics.is_empty(), "{:?}", tu.diagnostics);
    tu
}

/// The cursors at the top of the unit, leaving out predefined macros.
fn top(tu: &mut TranslationUnit) -> Vec<Cursor> {
    let all = tu.children(Cursor::Unit);
    all.into_iter()
        .filter(|c| tu.kind(*c) != CursorKind::MacroDefinition)
        .collect()
}

/// The declarations in `main.cc` as libclang's cursors show them, with
/// references and parameters left out.
fn dump(tu: &mut TranslationUnit) -> String {
    fn walk(tu: &mut TranslationUnit, c: Cursor, depth: usize, out: &mut String) {
        let kind = tu.kind(c);
        if matches!(kind, CursorKind::DeclRefExpr) {
            return;
        }
        let (line, column) = tu.cursor_location(c).map_or((0, 0), |l| (l.line, l.column));
        let spelling = tu.spelling(c);
        out.push_str(&format!(
            "{}{kind:?} {spelling:?} {line}:{column}\n",
            "  ".repeat(depth)
        ));
        if kind == CursorKind::CxxBaseSpecifier {
            let t = tu.cursor_type(c).unwrap();
            let canonical = tu.canonical_type(t);
            let written = tu.type_spelling(t);
            let canonical = tu.canonical_spelling(canonical);
            out.push_str(&format!(
                "{}  {written:?} canonical {canonical:?}\n",
                "  ".repeat(depth)
            ));
        }
        for child in tu.children(c) {
            walk(tu, child, depth + 1, out);
        }
    }
    let mut out = String::new();
    for c in top(tu) {
        walk(tu, c, 0, &mut out);
    }
    out
}

#[test]
fn templates_their_members_and_specializations_are_shown_as_libclang_shows_them() {
    let mut tu = unit(
        "namespace s { template <class T> struct h; }
template <class T> struct s::h<T*> {};
template <class T, class U = int> struct B {};
template <class T, typename = void> struct D : B<T> {
  D();
  ~D();
  void* operator new(unsigned long);
  bool operator==(const D&) const;
  operator bool() const;
};
",
    );
    assert_eq!(
        dump(&mut tu),
        r#"Namespace "s" 1:11
  ClassTemplate "h" 1:41
    TemplateTypeParameter "T" 1:31
ClassTemplatePartialSpecialization "h" 2:30
  TemplateTypeParameter "T" 2:17
ClassTemplate "B" 3:42
  TemplateTypeParameter "T" 3:17
  TemplateTypeParameter "U" 3:26
ClassTemplate "D" 4:44
  TemplateTypeParameter "T" 4:17
  TemplateTypeParameter "" 4:29
  CxxBaseSpecifier "B<T>" 4:48
    "B<T>" canonical "B<type-parameter-0-0, int>"
  Constructor "D<T, type-parameter-0-1>" 5:3
  Destructor "~D<T, type-parameter-0-1>" 6:3
  CxxMethod "operator new" 7:9
  CxxMethod "operator==" 8:8
  ConversionFunction "operator bool" 9:3
"#
    );
    // The partial specialization is written at file scope and belongs to
    // the namespace.
    let partial = top(&mut tu)[1];
    let parent = tu.semantic_parent(partial).unwrap();
    assert_eq!(tu.kind(parent), CursorKind::Namespace);
}

#[test]
fn a_made_specialization_shows_no_members_but_its_type_has_them() {
    let mut tu = unit(
        "struct B {};
template <class T> struct X : B { T t; void f(); };
template <> struct X<char> : B { int z; };
X<int> xi;
",
    );
    let top = top(&mut tu);
    let explicit = top[2];
    let shown: Vec<String> = tu
        .children(explicit)
        .into_iter()
        .map(|c| tu.spelling(c))
        .collect();
    assert_eq!(shown, ["B", "z"]);
    let xi = top[3];
    let t = tu.cursor_type(xi).unwrap();
    let made = tu.type_declaration(t).unwrap();
    assert_eq!(tu.kind(made), CursorKind::StructDecl);
    assert!(tu.children(made).is_empty());
    let fields: Vec<String> = tu.fields(t).into_iter().map(|c| tu.spelling(c)).collect();
    assert_eq!(fields, ["t"]);
    assert_eq!(tu.bases_of(t).len(), 1);
}

#[test]
fn anonymous_members_and_typedef_named_classes_are_named_as_clang_names_them() {
    let mut tu = unit(
        "namespace n { struct O { struct W { int a; union { int x; float y; }; struct { short s; }; bool shared; }; }; }
typedef struct { int v; } named_t;
",
    );
    let n = top(&mut tu)[0];
    let o = tu.children(n)[0];
    let w = tu.children(o)[0];
    let t = tu.cursor_type(w).unwrap();
    let fields: Vec<String> = tu.fields(t).into_iter().map(|c| tu.spelling(c)).collect();
    assert_eq!(
        fields,
        [
            "a",
            "n::O::W::(anonymous union at main.cc:1:44)",
            "n::O::W::(anonymous struct at main.cc:1:71)",
            "shared"
        ]
    );
    let record = top(&mut tu)[1];
    assert_eq!(tu.spelling(record), "named_t");
}

fn defines(args: &[&str]) -> Vec<String> {
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    super::Invocation::new(&args).config.defines
}

#[test]
fn each_standard_predefines_what_clang_does_for_it() {
    let has = |d: &[String], m: &str| d.iter().any(|x| x == m);
    let named = |d: &[String], n: &str| d.iter().any(|x| x.split('=').next() == Some(n));
    let d = defines(&["-std=c++98"]);
    assert!(has(&d, "__cplusplus=199711L"));
    assert!(!named(&d, "__cpp_constexpr") && !named(&d, "__GXX_EXPERIMENTAL_CXX0X__"));
    let d = defines(&["-std=c++11"]);
    assert!(has(&d, "__cplusplus=201103L") && has(&d, "__cpp_constexpr=200704"));
    assert!(named(&d, "__cpp_lambdas") && !named(&d, "__cpp_generic_lambdas"));
    let d = defines(&["-std=c++14"]);
    assert!(has(&d, "__cplusplus=201402L") && has(&d, "__cpp_generic_lambdas=201304L"));
    let d = defines(&["-std=gnu++23"]);
    assert!(has(&d, "__cplusplus=202302L") && has(&d, "__cpp_range_based_for=202211L"));
    assert!(has(&d, "linux=1") && !named(&d, "__STRICT_ANSI__"));
}

#[test]
fn an_undefined_function_like_macro_is_gone() {
    let d = defines(&["-std=c++20", "-DF(x)=x", "-DG=1", "-UF", "-U__INT64_C"]);
    assert!(
        d.iter()
            .all(|x| !x.starts_with("F(") && !x.starts_with("__INT64_C("))
    );
    assert!(d.iter().any(|x| x == "G=1"));
}

#[test]
fn turning_off_exceptions_and_rtti_answers_has_feature() {
    let args: Vec<String> = ["-fno-exceptions", "-fno-rtti"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let q = super::Invocation::new(&args).config.queries;
    assert_eq!(q["__has_feature(cxx_exceptions)"], 0);
    assert_eq!(q["__has_feature(cxx_rtti)"], 0);
    let q = super::Invocation::new(&[]).config.queries;
    assert_eq!(q["__has_feature(cxx_exceptions)"], 1);
}

#[test]
fn forced_headers_are_read_before_the_main_file() {
    let mut files = Memory(HashMap::from([
        (
            PathBuf::from("main.cc"),
            "int c = FROM_MACROS + FROM_INCLUDE;\n".to_string(),
        ),
        (
            PathBuf::from("m.h"),
            "#define FROM_MACROS 1\nint from_macros;\n".to_string(),
        ),
        (
            PathBuf::from("inc/i.h"),
            "#define FROM_INCLUDE 2\nint from_include;\n".to_string(),
        ),
    ]));
    let args: Vec<String> = ["-x", "c++", "-Iinc", "-imacros", "m.h", "-include", "i.h"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let mut tu = TranslationUnit::parse(Path::new("main.cc"), &args, &mut files);
    assert!(tu.diagnostics.is_empty(), "{:?}", tu.diagnostics);
    let names: Vec<String> = top(&mut tu).into_iter().map(|c| tu.spelling(c)).collect();
    assert_eq!(names, ["from_include", "c"]);
}

#[test]
fn extern_variables_declare_and_static_ones_define() {
    let mut tu = unit(
        "extern int a;\nstatic int b;\nint c;\nextern int d = 1;\nextern \"C\" int e;\nstruct S { static int s; static constexpr int t = 1; };\n",
    );
    let top = top(&mut tu);
    // `extern "C" int e;` is a linkage specification holding `e`.
    let e = tu.children(top[4])[0];
    let vars = [top[0], top[1], top[2], top[3], e];
    let defined: Vec<bool> = vars.iter().map(|c| tu.definition(*c) == Some(*c)).collect();
    assert_eq!(defined, [false, true, true, true, false]);
    let members = tu.children(top[5]);
    let defined: Vec<bool> = members
        .iter()
        .map(|c| tu.definition(*c) == Some(*c))
        .collect();
    assert_eq!(defined, [false, true]);
}

#[test]
fn macros_are_children_only_with_the_detailed_record() {
    let mut tu = unit("#define M 1\nint x;\n");
    tu.detailed = false;
    let kinds: Vec<CursorKind> = tu
        .children(Cursor::Unit)
        .into_iter()
        .map(|c| tu.kind(c))
        .collect();
    assert_eq!(kinds, [CursorKind::VarDecl]);
    tu.detailed = true;
    assert!(tu.children(Cursor::Unit).len() > 100);
}

#[test]
fn a_declared_variable_is_defined_by_its_definition_in_the_same_scope() {
    let mut tu = unit(
        "extern int v;\nint v;\nnamespace n { extern int v; }\nextern int w;\nnamespace m { extern int x; }\nnamespace m { int x; }\n",
    );
    let top = top(&mut tu);
    assert_eq!(tu.definition(top[0]), Some(top[1]));
    let in_n = tu.children(top[2])[0];
    assert_eq!(tu.definition(in_n), None);
    assert_eq!(tu.definition(top[3]), None);
    // A namespace reopened is the same scope.
    let x = tu.children(top[4])[0];
    let defined = tu.children(top[5])[0];
    assert_eq!(tu.definition(x), Some(defined));
}

#[test]
fn an_inline_namespace_member_does_not_define_its_outer_namesake() {
    let mut tu = unit("namespace n { inline namespace v1 { int x; } extern int x; }\n");
    let n = top(&mut tu)[0];
    let outer = tu.children(n)[1];
    assert_eq!(tu.spelling(outer), "x");
    assert_eq!(tu.definition(outer), None);
}

#[test]
fn a_friend_declaration_is_defined_by_its_namespace_definition() {
    let mut tu = unit(
        "struct A { int x; friend int operator+(A, int); };\n\
         int operator+(A a, int b) { return a.x + b; }\n",
    );
    let top = top(&mut tu);
    let friend = tu.children(top[0])[1];
    assert_eq!(tu.kind(friend), CursorKind::FunctionDecl);
    assert_eq!(tu.spelling(friend), "operator+");
    let definition = tu.definition(friend).expect("its namespace definition");
    assert_eq!(definition, top[1]);
}

#[test]
fn std_and_feature_flags_parse_at_the_boundary() {
    use super::{CxxVersion, Flags, Standard, X86Feature};
    let mut f = Flags::default();
    assert_eq!(f.standard.to_string(), "gnu++17");
    for (flag, gnu, version) in [
        ("-std=c++0x", false, CxxVersion::Cxx11),
        ("-std=gnu++1z", true, CxxVersion::Cxx17),
        ("--std=c++2a", false, CxxVersion::Cxx20),
        ("-std=c++2b", false, CxxVersion::Cxx23),
        ("-std=gnu++03", true, CxxVersion::Cxx98),
    ] {
        f.read(flag);
        assert_eq!(f.standard, Standard { gnu, version });
    }
    f.read("-std=c++99x");
    assert_eq!(f.standard.version, CxxVersion::Other("99x".into()));
    f.read("-msse4.2");
    f.read("-mno-avx2");
    f.read("-mfoo");
    f.read("-march=native");
    assert_eq!(
        f.features,
        vec![(X86Feature::Sse42, true), (X86Feature::Avx2, false)]
    );
}
