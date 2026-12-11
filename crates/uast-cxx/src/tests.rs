use super::syntax::*;
use super::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use uast_preprocessor::{Config, Files, preprocess};

struct Memory(HashMap<PathBuf, String>);

impl Files for Memory {
    fn read(&mut self, path: &Path) -> std::io::Result<Option<Vec<u8>>> {
        Ok(self.0.get(path).map(|s| s.as_bytes().to_vec()))
    }
}

/// Reads `source` as a C++ unit.
fn read(source: &str) -> Unit {
    let mut files = Memory(HashMap::from([(
        PathBuf::from("main.cc"),
        source.to_string(),
    )]));
    let config = Config {
        cplusplus: true,
        ..Default::default()
    };
    parse(&preprocess(Path::new("main.cc"), &config, &mut files).unwrap())
}

/// Reads `source`, which must have no errors.
fn clean(source: &str) -> Vec<Declaration> {
    let unit = read(source);
    let errors: Vec<String> = unit
        .errors
        .iter()
        .map(|e| {
            let lo = e.at.saturating_sub(6);
            let hi = (e.at + 4).min(unit.tokens.len());
            let context: Vec<&str> = unit.tokens[lo..hi].iter().map(|t| &*t.text).collect();
            format!("{e} (at `{}`)", context.join(" "))
        })
        .collect();
    assert!(errors.is_empty(), "{}", errors.join("\n"));
    unit.declarations
}

#[test]
fn a_constructor_leaves_its_class_a_type() {
    clean(
        "struct N { N() = delete; N(const N&) = delete; N& operator=(const N&) = delete; ~N() = delete; };
         struct P { static const P less; explicit constexpr P(int v) noexcept : v_(v) {} int v_; };",
    );
}

#[test]
fn a_declared_class_template_takes_arguments() {
    clean(
        "template <class T> struct traits;
         template <class C, class T = traits<C> > class basic;
         template <bool> struct If;
         template <bool B, class A, class C> using cond = typename If<B>::template Select<A, C>;",
    );
}

#[test]
fn using_declarations_take_attributes() {
    clean("typedef int i8; namespace s { using ::i8 __attribute__((__using_if_exists__)); }");
}

#[test]
fn template_lambdas_in_initializers() {
    clean(
        "inline constexpr auto f = []<class T, class U>(const T& t, const U& u)
           requires requires { t < u; } { return t < u; };
         int after;",
    );
}

#[test]
fn nested_template_ids_in_a_typename() {
    clean(
        "template <int I, class T> struct element;
         template <class A, class B> struct pair { A a; B b; };
         template <int I, class A, class B>
         typename element<I, pair<A, B> >::type& get(pair<A, B>& p) noexcept;",
    );
}

#[test]
fn attributes_after_a_pointer_and_asm_labels() {
    clean(
        "template <class T> T* at(T* __attribute__((__diagnose_if__(1, \"x\", \"warning\"))) p);
         extern int wscanf(const char* f, ...) __asm__(\"\" \"__isoc23_wscanf\");
         extern int wscanf2(const char* f, ...) __asm (\"x\") __attribute__((__nothrow__));",
    );
}

#[test]
fn constrained_placeholders() {
    clean(
        "template <class T> concept C = true;
         struct S { template <class T> constexpr C auto operator()(T&& t) const noexcept(noexcept(t.size())) { return 1; } };
         C auto x = 1;
         C decltype(auto) y = x;",
    );
}

#[test]
fn unnamed_template_parameters() {
    clean(
        "typedef unsigned long size_t;
         template <class T> concept ordered = true;
         template <class T> using ref = const T&;
         template <class T, class U> concept ordered_with = ordered<T> && ordered<ref<ref<U>> > && true;
         template <size_t, class> struct element;
         template <size_t N, class T> using element_t = typename element<N, T>::type;",
    );
}

#[test]
fn nullability_and_bit_ints() {
    clean(
        "template <class T> T* at(T* _Nonnull p, T* _Nullable q, T* _Null_unspecified r);
         template <int N> _BitInt(N) abs(_BitInt(N) x);
         unsigned _BitInt(7) small;",
    );
}

#[test]
fn nullability_on_a_class_and_after_a_typedef_name() {
    clean(
        "template <class Sig> class _Nullable callable;
         typedef const struct how_s* how;
         void lock(how _Nonnull h, const how _Nullable g);
         template <class Sig> void check(const callable<Sig>& f);",
    );
}

#[test]
fn bases_with_dependent_arguments() {
    clean(
        "template <class C, class T> struct base {};
         template <class I> struct traits { using category = int; };
         template <class I> class rev : public base<rev<I>, typename traits<I>::category> {};
         template <class C, class I, unsigned E> struct cbase {};
         typedef unsigned wint;
         struct w : cbase<wchar_t, wint, static_cast<wint>(0xffffffffu)> {};",
    );
}

#[test]
fn constructors_with_bodies_close_their_class() {
    let d = clean(
        "template <class, class> struct base {
           constexpr base() noexcept {}
           constexpr base(base const&) noexcept {}
         };
         template <class A, class B> struct pair { using first = A; };",
    );
    assert_eq!(d.len(), 2);
}

#[test]
fn a_class_names_its_own_members() {
    clean(
        "namespace b { class OS { public: enum class MP { kNo };
           static void* Alloc(void* a, OS::MP access); }; }
         namespace i { class S { enum E { kA }; E* f(S::E* e) const; }; }",
    );
}

#[test]
fn a_specialization_leaves_its_template_a_template() {
    clean(
        "namespace std { inline namespace c { template <class T> class numeric_limits {}; } }
         namespace std { template <> class numeric_limits<long> { public: static long max(); }; }
         template <class S> struct R { using L = std::numeric_limits<S>; };",
    );
}

#[test]
fn a_member_value_does_not_hide_a_namespace_before_colons() {
    clean(
        "namespace v8 { namespace base { struct Region {}; }
           namespace internal { class Cage { int base() const; base::Region region() const; }; } }",
    );
}

#[test]
fn members_of_a_named_specialization() {
    clean(
        "template <class C> class ctype;
         template <> class ctype<char> { public: typedef char char_type; };
         template <class C> class byname;
         template <> class byname<char> : public ctype<char> {
           char_type up(char_type) const override;
           const char_type* up(char_type* l, const char_type* h) const override;
         };",
    );
}

#[test]
fn declarations_that_need_no_typename() {
    clean(
        "template <template <class> class H> struct D {
           static typename H<int>::Maybe a(int);
           static H<int>::Maybe b(int);
         };
         namespace v8 { namespace internal { namespace heap {} } }
         namespace heap { namespace base { class Stack; } }
         namespace v8 { namespace internal { class I { ::heap::base::Stack& stack(); }; } }",
    );
}

#[test]
fn members_that_look_like_constructors() {
    clean(
        "class H { H (*combine)(H state, int n); int (*f)(int); };
         struct CF {}; void t(CF& __restrict c, const CF* __restrict p);
         template <class C, bool> struct cb : C { using C::C; explicit cb(C c) : C(c) {} const C& comp() const; };",
    );
}

#[test]
fn a_generic_lambda_after_other_tokens_ends_where_it_ends() {
    let declarations = clean(
        "int c(int);
         int a = 1, b = c([]<class T>(T t) { return t; }(1));
         int y;",
    );
    assert_eq!(declarations.len(), 3);
}

#[test]
fn a_using_declaration_keeps_every_name() {
    let declarations = clean(
        "namespace A { void f(); } namespace B { void g(); }
         using A::f, B::g;",
    );
    let DeclarationKind::Using(names) = &declarations[2].kind else {
        panic!("not a using-declaration: {:?}", declarations[2].kind);
    };
    let names: Vec<_> = names.iter().map(|u| u.name.identifier()).collect();
    assert_eq!(names, [Some("f"), Some("g")]);
}

#[test]
fn lookup_follows_using_directives_transitively() {
    clean(
        "namespace A { template <class> struct X {}; }
         namespace B { using namespace A; }
         using namespace B;
         X<int> x;
         B::X<int> y;",
    );
}

/// The template arguments of the type `declaration` declares a variable of.
fn arguments(declaration: &Declaration) -> &[TemplateArgument] {
    let DeclarationKind::Simple {
        ty: TypeName::Named(name),
        ..
    } = &declaration.kind
    else {
        panic!("not a variable of a named type: {:?}", declaration.kind);
    };
    name.last()
        .arguments
        .as_deref()
        .expect("template arguments")
}

#[test]
fn using_enum_declares_its_enumerators() {
    let declarations = clean(
        "struct A {};
         namespace N { enum class E { A }; using enum E; template <auto> struct C {}; C<A> x; }",
    );
    let DeclarationKind::Namespace { body, .. } = &declarations[1].kind else {
        panic!("not a namespace");
    };
    assert!(matches!(
        arguments(&body[3]),
        [TemplateArgument::Expression(_)]
    ));
}

#[test]
fn an_unscoped_enumeration_names_its_enumerators_too() {
    let declarations = clean(
        "struct A {};
         namespace X { enum E { A }; }
         namespace N { using enum X::E; template <auto> struct C {}; C<A> x; C<X::E::A> y; }",
    );
    let DeclarationKind::Namespace { body, .. } = &declarations[2].kind else {
        panic!("not a namespace");
    };
    assert!(matches!(
        arguments(&body[2]),
        [TemplateArgument::Expression(_)]
    ));
}

#[test]
fn a_value_does_not_hide_a_used_class_before_colons() {
    clean(
        "namespace A { struct X { using Y = int; }; }
         namespace N { using namespace A; int X; }
         N::X::Y v;",
    );
}

#[test]
fn a_linkage_names_a_language_cxx_knows() {
    let unit = read("extern \"Rust\" { int f(); } extern R\"(Rust)\" int g();");
    assert!(
        unit.errors
            .iter()
            .filter(|e| e.to_string().contains("linkage language"))
            .count()
            == 2,
        "{:?}",
        unit.errors
    );
}

#[test]
fn standalone_type_in_does_not_misread_lambda_default_comparisons() {
    let lambda_unit = read("[](int x = a < b, int y = 1 > 0) { return x + y; }");
    let lambda = crate::Parser::lambda_in(&lambda_unit.tokens, 0, lambda_unit.tokens.len())
        .expect("expected standalone lambda to parse cleanly");
    assert_eq!(lambda.ty.parameters.len(), 2);

    let shift_unit = read("[](int x = value<1, 2> << 1) { return x; }");
    let shift_lambda = crate::Parser::lambda_in(&shift_unit.tokens, 0, shift_unit.tokens.len())
        .expect("expected lambda default with template-id before `<<` to parse cleanly");
    assert_eq!(shift_lambda.ty.parameters.len(), 1);

    let type_unit = read("Keep<decltype([](int x = a < b, int y = 1 > 0) { return x + y; })>");
    assert!(
        crate::Parser::type_in(&type_unit.tokens, 0..type_unit.tokens.len()).is_some(),
        "expected standalone type to parse cleanly"
    );

    let subscript_unit = read("Keep<!values<int>[0]>");
    assert!(
        crate::Parser::type_in(&subscript_unit.tokens, 0..subscript_unit.tokens.len()).is_some(),
        "expected template-id subscript inside standalone type to parse cleanly"
    );

    let ternary_unit = read("Keep<!f<true ? 1 : k = 0>()>");
    assert!(
        crate::Parser::type_in(&ternary_unit.tokens, 0..ternary_unit.tokens.len()).is_some(),
        "expected conditional-arm assignment inside template argument to parse cleanly"
    );

    let pair_unit = read("ns::template Pair<a < b, 1>::type");
    assert!(
        crate::Parser::type_in(&pair_unit.tokens, 0..pair_unit.tokens.len()).is_some(),
        "expected comparison inside `ns::template Pair<a < b, 1>::type` not to swallow enclosing `>`"
    );
}
