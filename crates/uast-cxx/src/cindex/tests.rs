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
