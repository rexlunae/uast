use super::*;
use crate::parse;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use uast_preprocessor::{Config, Files, preprocess};

struct Memory(HashMap<PathBuf, String>);

impl Files for Memory {
    fn read(&mut self, path: &Path) -> std::io::Result<Option<Vec<u8>>> {
        Ok(self.0.get(path).map(|s| s.as_bytes().to_vec()))
    }
}

/// Reads `source` as a C++ unit, with its meaning.
fn sema(source: &str) -> Sema {
    let mut files = Memory(HashMap::from([(
        PathBuf::from("main.cc"),
        source.to_string(),
    )]));
    let config = Config {
        cplusplus: true,
        ..Default::default()
    };
    let unit = parse(&preprocess(Path::new("main.cc"), &config, &mut files).unwrap());
    assert!(unit.errors.is_empty(), "{:?}", unit.errors);
    Sema::new(unit)
}

/// The defined, non-template class named `q`.
fn class(s: &mut Sema, q: &str) -> EntityId {
    for i in 0..s.entities.len() {
        let id = EntityId(i as u32);
        let Some(r) = s.record(id) else { continue };
        if !r.defined || r.parameters.is_some() {
            continue;
        }
        if s.qualified_spelling(id) == q {
            return id;
        }
    }
    panic!("no class {q}");
}

#[test]
fn a_same_named_alias_resolves_to_the_inherited_class() {
    let mut s = sema(
        "struct B {};
         namespace ns {
             struct B {};
             struct D : B { using B = B; };
         }",
    );
    let derived = class(&mut s, "ns::D");
    let base = class(&mut s, "ns::B");
    let alias = s.lookup_member(derived, "B")[0];
    let ty = s.type_of_entity(alias);
    let ty = s.canonical(ty);
    assert_eq!(s.record_of(ty), Some(base));
}

#[test]
fn a_using_declaration_finds_its_namespace_member() {
    let mut s = sema("namespace ns { struct A {}; } using ns::A;");
    let base = class(&mut s, "ns::A");
    let using = s.lookup("A", EntityId::UNIT)[0];
    assert_eq!(s.using_named(using), vec![base]);
}

#[test]
fn qualifier_lookup_distinguishes_virtual_and_nonvirtual_base_subobjects() {
    let mut s = sema(
        "struct A {}; struct B {};
         struct Source { using Scope = A; };
         struct Left : virtual Source {};
         struct Right : virtual Source { using Scope = B; };
         struct Shared : A, B, Left, Right {};
         struct OtherLeft : Source {};
         struct OtherRight : Source { using Scope = B; };
         struct Separate : A, B, OtherLeft, OtherRight {};",
    );
    let a = class(&mut s, "A");
    let b = class(&mut s, "B");
    let shared = class(&mut s, "Shared");
    let separate = class(&mut s, "Separate");
    assert!(!s.names_base(shared, "Scope", a));
    assert!(s.names_base(shared, "Scope", b));
    assert!(s.names_base(separate, "Scope", a));
    assert!(s.names_base(separate, "Scope", b));
}

/// A class's size and alignment, then each field's offset in bits and
/// canonical type.
fn describe(s: &mut Sema, q: &str) -> String {
    let id = class(s, q);
    let ty = s.type_of_entity(id);
    let (size, align) = s.size_align(ty).unwrap_or((u64::MAX, u64::MAX));
    let mut out = format!("size={size} align={align}");
    let def = s.definition(id).unwrap();
    s.instantiate_members(def);
    let layout = s.layout(def);
    for m in s.entity(def).children.clone() {
        let EntityKind::Field(f) = s.entity(m).kind.clone() else {
            continue;
        };
        let ctx = s.context_of(m);
        let t = s.resolve_type(&f.ty, &ctx);
        let c = s.canonical(t);
        let cs = s.spelling(c);
        let off = layout
            .as_ref()
            .and_then(|l| l.fields.get(&m).copied())
            .map(|o| o as i64)
            .unwrap_or(-1);
        out.push_str(&format!(" {}@{off}:{cs}", s.entity(m).name));
    }
    out
}

#[test]
fn a_default_argument_from_a_forward_declaration_completes_a_specialization() {
    let mut s = sema(
        "namespace n {
         struct D {};
         struct Map {};
         template <typename T, typename S = D> class Member;
         template <typename T, typename S> class Member { unsigned int v; };
         struct H { Member<Map> map; };
         }",
    );
    assert_eq!(
        describe(&mut s, "n::H"),
        "size=4 align=4 map@0:n::Member<n::Map, n::D>"
    );
}

#[test]
fn an_alias_template_names_a_member_of_a_class_template_given_a_pack() {
    let mut s = sema(
        "template <typename... Ts> struct H { using type = long; };
         template <typename... Ts> using U = typename H<Ts...>::type;
         struct S { U<char, short> x; };",
    );
    assert_eq!(describe(&mut s, "S"), "size=8 align=8 x@0:long");
}

#[test]
fn a_partial_specialization_derives_from_its_primary_template() {
    let mut s = sema(
        "template <class T> struct is_int { static const bool value = false; };
         template <> struct is_int<unsigned> { static const bool value = true; };
         template <class T, bool = is_int<T>::value> struct base { T a; };
         template <class T> struct base<T, true> : public base<T, false> { };
         template <class T> struct atomic : base<T> { };
         struct S { atomic<unsigned> x; };",
    );
    assert_eq!(
        describe(&mut s, "S"),
        "size=4 align=4 x@0:atomic<unsigned int>"
    );
}

#[test]
fn a_partial_specialization_whose_substitution_fails_is_not_chosen() {
    let mut s = sema(
        "template <class...> using void_t = void;
         template <class D, class A, template <class...> class Op, class... Args>
         struct detector { using type = D; };
         template <class D, template <class...> class Op, class... Args>
         struct detector<D, void_t<Op<Args...> >, Op, Args...> { using type = Op<Args...>; };
         template <class D, template <class...> class Op, class... Args>
         using detected_or_t = typename detector<D, void, Op, Args...>::type;
         template <class T> using pointer_member = typename T::pointer;
         struct Deleter {};
         struct Fancy { using pointer = short; };
         struct S { detected_or_t<int*, pointer_member, Deleter> a; detected_or_t<int*, pointer_member, Fancy> b; };",
    );
    assert_eq!(
        describe(&mut s, "S"),
        "size=16 align=8 a@0:int * b@64:short"
    );
}

#[test]
fn a_member_with_no_unique_address_overlaps() {
    let mut s = sema(
        "struct E {};
         struct P { long a; char b; P(); };
         struct A { [[no_unique_address]] long* p; [[no_unique_address]] E e; };
         struct B { [[no_unique_address]] E e; [[no_unique_address]] E f; int x; };
         struct C { [[no_unique_address]] P p; char c; };
         struct D { [[__no_unique_address__]] E e; };",
    );
    assert_eq!(describe(&mut s, "A"), "size=8 align=8 p@0:long * e@0:E");
    assert_eq!(describe(&mut s, "B"), "size=4 align=4 e@0:E f@8:E x@0:int");
    assert_eq!(describe(&mut s, "C"), "size=16 align=8 p@0:P c@72:char");
    assert_eq!(describe(&mut s, "D"), "size=1 align=1 e@0:E");
}

#[test]
fn a_compressed_pair_pads_only_a_padded_member() {
    let mut s = sema(
        "template <class T> struct First { [[no_unique_address]] T v; char first_padding; };
         template <class T> inline const unsigned long datasizeof_v = __builtin_offsetof(First<T>, first_padding);
         template <class T> inline const bool unpadded = __is_empty(T) || sizeof(T) == datasizeof_v<T>;
         template <class T> inline const bool unpadded<T&> = true;
         template <class T, bool = unpadded<T> > class padding { char p[sizeof(T) - datasizeof_v<T>] = {}; };
         template <class T> class padding<T, true> {};
         template <class T> struct del {};
         template <class T, class D = del<T> > struct uptr {
           struct {
             [[no_unique_address]] T* ptr;
             [[no_unique_address]] padding<T*> pad1;
             [[no_unique_address]] D d;
             [[no_unique_address]] padding<D> pad2;
           };
         };
         struct P { long a; char b; P(); };
         struct S { uptr<int> a; padding<P> b; };",
    );
    assert_eq!(
        describe(&mut s, "S"),
        "size=16 align=8 a@0:uptr<int, del<int>> b@64:padding<P, false>"
    );
}

/// A class's layout, its bases' and its members' classes', for reading
/// when a test fails.
#[allow(dead_code)]
fn explain(s: &mut Sema, rec: EntityId, depth: usize, out: &mut String) {
    let pad = "  ".repeat(depth);
    let Some(def) = s.definition(rec) else {
        out.push_str(&format!(
            "{pad}(no definition: {})\n",
            s.qualified_spelling(rec)
        ));
        return;
    };
    if depth > 6 {
        return;
    }
    s.instantiate_members(def);
    let ty = s.type_of_entity(def);
    let sa = s.size_align(ty);
    let q = s.qualified_spelling(def);
    out.push_str(&format!("{pad}{q} #{} {sa:?}\n", def.0));
    for b in s.bases(def).iter() {
        let c = s.canonical(*b);
        let cs = s.spelling(c);
        out.push_str(&format!("{pad} base {cs}\n"));
        if let Some(r) = s.record_of(*b) {
            explain(s, r, depth + 1, out);
        }
    }
    let layout = s.layout(def);
    for m in s.entity(def).children.clone() {
        let EntityKind::Field(f) = s.entity(m).kind.clone() else {
            continue;
        };
        let ctx = s.context_of(m);
        let t = s.resolve_type(&f.ty, &ctx);
        let c = s.canonical(t);
        let cs = s.spelling(c);
        let size = s.size_align(t);
        let off = layout.as_ref().and_then(|l| l.fields.get(&m).copied());
        out.push_str(&format!(
            "{pad} field {} off={off:?} {cs} {size:?} {:?}\n",
            s.entity(m).name,
            s.ty(c)
        ));
        if let Some(r) = s.record_of(t) {
            explain(s, r, depth + 1, out);
        }
    }
}

#[test]
fn decltype_gives_an_expression_its_type() {
    let mut s = sema(
        "typedef decltype(sizeof(int)) size_t;
         typedef decltype(static_cast<int*>(nullptr) - static_cast<int*>(nullptr)) ptrdiff_t;
         template <class T, class U = T&&> U declval_(int);
         template <class T> T declval_(long);
         template <class T> decltype(declval_<T>(0)) declval() noexcept;
         struct A { short s; };
         template <class... T> struct List {};
         template <class T> List<T> as_list(T*);
         template <class... U> struct Union {};
         template <class... U> List<U...> as_list(Union<U...>*);
         template <class... A, class... B> List<A..., B...> operator+(List<A...>, List<B...>);
         template <class... In> struct Flatten {
           using flat = decltype((as_list(static_cast<In*>(nullptr)) + ...));
         };
         struct S {
           size_t a;
           ptrdiff_t b;
           decltype(declval<A>().s) c;
           decltype(declval<A&>()) d;
           Flatten<int, Union<char, long>, A>::flat e;
           decltype(1 + 2u) f;
           decltype(1.0f * 2) g;
         };",
    );
    assert_eq!(
        describe(&mut s, "S"),
        "size=48 align=8 a@0:unsigned long b@64:long c@128:short d@192:A & \
         e@256:List<int, char, long, A> f@288:unsigned int g@320:float"
    );
}

#[test]
fn an_assignment_fold_takes_a_free_operators_type() {
    let mut s = sema(
        "struct Delta {};
         struct Mine { int v; Mine& operator+=(int); };
         int& r();
         Mine& m();
         char operator+=(int&, Delta);
         template <class... T> struct Fold {
           using free = decltype((r() += ... += T()));
           using member = decltype((m() += ... += T()));
         };
         struct S { Fold<Delta>::free a; Fold<int>::member b; Fold<int>::free c; };",
    );
    assert_eq!(
        describe(&mut s, "S"),
        "size=24 align=8 a@0:char b@64:Mine & c@128:int &"
    );
}

#[test]
fn an_assignment_fold_with_no_operator_fails_a_requirement() {
    let mut s = sema(
        "int& r();
         struct NoAdd {};
         struct Delta {};
         struct Converts { operator int() const; };
         enum E { e0 };
         E& en();
         char operator+=(int&, Delta);
         template <class... T> concept CanAdd = requires { (r() += ... += T()); };
         template <class... T> concept EnumAdd = requires { (en() += ... += T()); };
         template <class T> concept Assigns = requires { r() += T(); };
         struct S {
           char a[CanAdd<NoAdd> ? 2 : 1];
           char b[CanAdd<Delta> ? 2 : 1];
           char c[CanAdd<Converts> ? 2 : 1];
           char d[CanAdd<int> ? 2 : 1];
           char e[EnumAdd<int> ? 2 : 1];
           char f[Assigns<NoAdd> ? 2 : 1];
           char g[Assigns<Converts> ? 2 : 1];
         };
         template <class T> struct Pick { using type = long; };
         template <class T> requires CanAdd<T> struct Pick<T> { using type = short; };
         struct P { Pick<NoAdd>::type a; Pick<int>::type b; };",
    );
    assert_eq!(
        describe(&mut s, "S"),
        "size=11 align=1 a@0:char[1] b@8:char[2] c@24:char[2] d@40:char[2] \
         e@56:char[1] f@64:char[1] g@72:char[2]"
    );
    assert_eq!(describe(&mut s, "P"), "size=16 align=8 a@0:long b@64:short");
}

#[test]
fn a_fold_and_a_deduplicated_pack_flatten_a_union() {
    let mut s = sema(
        "template <class T, class U> inline constexpr bool is_same_v = __is_same(T, U);
         template <bool B, class T, class F> struct cond { using type = T; };
         template <class T, class F> struct cond<false, T, F> { using type = F; };
         template <class... T> struct List {};
         template <class... U> struct Union {};
         template <class L> struct ToUnion;
         template <class... T> struct ToUnion<List<T...> > { using type = Union<T...>; };
         template <class T> struct ToUnion<List<T> > { using type = T; };
         struct Smi {}; struct A {}; struct B {};
         template <class T> List<T> as_list(T*);
         template <class... U> List<U...> as_list(Union<U...>*);
         template <class... X, class... Y> List<X..., Y...> operator+(List<X...>, List<Y...>);
         template <class L> struct Dedup;
         template <class... F> struct Dedup<List<F...> > {
           static constexpr bool has_smi = (is_same_v<Smi, F> || ...);
           using deduped = typename cond<has_smi, List<__builtin_dedup_pack<Smi, F...>...>,
                                         List<__builtin_dedup_pack<F...>...> >::type;
           using type = typename ToUnion<deduped>::type;
         };
         template <class... In> struct Flatten {
           using flat = decltype((as_list(static_cast<In*>(nullptr)) + ...));
           using type = typename Dedup<flat>::type;
         };
         template <class... Ts> using UnionOf = typename Flatten<Ts...>::type;
         struct S { UnionOf<A, Smi, B, A> a; UnionOf<UnionOf<B>, A> b; UnionOf<A, A> c; };",
    );
    assert_eq!(
        describe(&mut s, "S"),
        "size=3 align=1 a@0:Union<Smi, A, B> b@8:Union<B, A> c@16:A"
    );
}

#[test]
fn an_alias_template_s_value_arguments_are_read_with_its_parameters() {
    let mut s = sema(
        "template <class T> struct is_int { static const bool value = false; };
         template <> struct is_int<int> { static const bool value = true; };
         template <class T> inline constexpr bool is_int_v = is_int<T>::value;
         template <bool A, bool B> struct base { };
         template <> struct base<true, false> { int x; };
         template <class T> using base_t = base<is_int<T>::value, (is_int_v<T> && false)>;
         template <class T> struct storage { T v; };
         template <class T> struct optional : storage<T>, base_t<T> { };
         struct S { optional<int> a; };",
    );
    assert_eq!(describe(&mut s, "S"), "size=8 align=4 a@0:optional<int>");
}

#[test]
fn type_traits_choose_a_specialization() {
    let mut s = sema(
        "template <class T> struct is_trivially_destructible { static const bool value = __is_trivially_destructible(T); };
         template <class T> struct is_copy_constructible { static const bool value = __is_constructible(T, const T&); };
         template <class T> struct is_move_assignable { static const bool value = __is_assignable(T&, T&&); };
         template <bool> struct pick { char c; };
         template <> struct pick<true> { long l; };
         struct NT { ~NT(); int x; };
         struct NC { NC(const NC&) = delete; int x; };
         struct C { C(const C&); int x; };
         struct NA { NA& operator=(NA&&) = delete; };
         struct S {
           pick<is_trivially_destructible<bool>::value> a;
           pick<is_trivially_destructible<NT>::value> b;
           pick<is_copy_constructible<NC>::value> c;
           pick<is_copy_constructible<C>::value> d;
           pick<__is_trivially_copyable(C)> e;
           pick<is_move_assignable<NA>::value> f;
           pick<is_move_assignable<int>::value> g;
           pick<__is_convertible(int, long)> h;
           pick<__is_convertible(NC, int)> i;
         };",
    );
    assert_eq!(
        describe(&mut s, "S"),
        "size=56 align=8 a@0:pick<true> b@64:pick<false> c@72:pick<false> d@128:pick<true> \
         e@192:pick<false> f@200:pick<false> g@256:pick<true> h@320:pick<true> i@384:pick<false>"
    );
}

#[test]
fn a_default_argument_reads_traits_through_variable_templates() {
    let mut s = sema(
        "template <class T, T v> struct integral_constant { static constexpr T value = v; };
         template <class T> using add_l = __add_lvalue_reference(T);
         template <class T> using add_r = __add_rvalue_reference(T);
         template <class T> struct is_tcc : integral_constant<bool, __is_trivially_constructible(T, add_l<const T>)> {};
         template <class T> inline constexpr bool is_tcc_v = is_tcc<T>::value;
         template <class T> struct is_tca : integral_constant<bool, __is_trivially_assignable(add_l<T>, add_l<const T>)> {};
         template <class T> inline constexpr bool is_tca_v = is_tca<T>::value;
         template <class T> struct is_tma : integral_constant<bool, __is_trivially_assignable(add_l<T>, add_r<T>)> {};
         template <class T> inline constexpr bool is_tma_v = is_tma<T>::value;
         template <class T> struct is_td : integral_constant<bool, __is_trivially_destructible(T)> {};
         template <class T> inline constexpr bool is_td_v = is_td<T>::value;
         template <class T, bool = (is_td_v<T> && is_tcc_v<T> && is_tca_v<T>)> struct base { char c; };
         template <class T> struct base<T, false> { long l; };
         template <class T, bool = (is_td_v<T> && is_tma_v<T>)> struct mbase : base<T> { };
         template <class T> struct mbase<T, false> : base<T> { int i; };
         template <bool B> struct Empty {};
         struct NC { NC(const NC&); };
         struct S { mbase<Empty<false>> a; mbase<NC> b; mbase<int> c; base<NC> d; base<Empty<false>> e; char f; };",
    );
    assert_eq!(
        describe(&mut s, "S"),
        "size=40 align=8 a@0:mbase<Empty<false>, true> b@64:mbase<NC, true> c@128:mbase<int, true> \
         d@192:base<NC, false> e@256:base<Empty<false>, true> f@264:char"
    );
}

#[test]
fn a_variable_template_s_arguments_may_end_in_a_double_angle() {
    let mut s = sema(
        "template <class T> inline constexpr bool is_int_v = false;
         template <> inline constexpr bool is_int_v<int> = true;
         template <bool> struct pick { char c; };
         template <> struct pick<true> { long l; };
         template <class T, bool = is_int_v<T>> struct base { char c; };
         template <class T> struct base<T, true> { int i; };
         template <class T> struct box { T t; };
         struct S { pick<is_int_v<int>> a; base<int> b; base<char> c; pick<is_int_v<box<int>>> d; };",
    );
    assert_eq!(
        describe(&mut s, "S"),
        "size=16 align=8 a@0:pick<true> b@64:base<int, true> c@96:base<char, false> d@104:pick<false>"
    );
}

#[test]
fn inherited_constructors_do_not_hide_the_base() {
    let mut s = sema(
        "template <class T> struct A { T t; };
         template <class T> struct B : A<T> { using A<T>::A; };
         template <class T> struct C : B<T> { using B<T>::B; };
         struct S { C<long> c; char d; };",
    );
    assert_eq!(
        describe(&mut s, "S"),
        "size=16 align=8 c@0:C<long> d@64:char"
    );
}

#[test]
fn a_member_class_defined_outside_its_template_is_instantiated() {
    let mut s = sema(
        "template <class E, unsigned long N> struct Table {
           struct Head;
           struct Segment;
           Head head;
         };
         template <class Entry, unsigned long size> struct Table<Entry, size>::Head {
           Entry entries[size];
           unsigned length;
         };
         struct S { Table<short, 3> t; char c; };",
    );
    assert_eq!(
        describe(&mut s, "S"),
        "size=16 align=4 t@0:Table<short, 3> c@96:char"
    );
}

#[test]
fn a_using_declaration_brings_a_global_typedef_into_a_namespace() {
    let mut s = sema(
        "typedef unsigned int uint32_t;
         namespace std { inline namespace __1 { using ::uint32_t; } }
         namespace std { inline namespace __1 { template <class T> struct atomic { T v; }; using atomic_uint32_t = atomic<uint32_t>; } }
         struct S { std::uint32_t a; std::atomic_uint32_t b; };",
    );
    assert_eq!(
        describe(&mut s, "S"),
        "size=8 align=4 a@0:unsigned int b@32:std::atomic<unsigned int>"
    );
}

#[test]
fn a_name_before_a_scope_operator_passes_over_functions() {
    let mut s = sema(
        "namespace base { struct Mutex { long m; }; }
         struct Table { char* base() const; };
         template <class E> struct Derived : Table { struct Space { char c; base::Mutex mutex; }; };
         struct S { Derived<int>::Space s; };",
    );
    assert_eq!(
        describe(&mut s, "S"),
        "size=16 align=8 s@0:Derived<int>::Space"
    );
}

#[test]
fn attributes_after_a_function_body_belong_to_the_next_member() {
    let mut s = sema(
        "struct A {};
         template <class T> struct alignas(8) P { [[no_unique_address]] A a; T* b; };
         template <class T> struct Q { T* f() { return b; } [[no_unique_address]] A a; T* b; };
         struct alignas(8) R { [[no_unique_address]] A a; int* b; };
         struct Q2 { int* f() { return b; } [[no_unique_address]] A a; int* b; };
         struct Q3 { int* f(); [[no_unique_address]] A a; int* b; };
         struct S { P<int> p; Q<int> q; R r; Q2 q2; Q3 q3; };",
    );
    assert_eq!(
        describe(&mut s, "S"),
        "size=40 align=8 p@0:P<int> q@64:Q<int> r@128:R q2@192:Q2 q3@256:Q3"
    );
}

#[test]
fn a_packed_class_template() {
    let mut s = sema(
        "template <class T> struct __attribute__((__packed__)) F { T v; bool set; };
         struct __attribute__((__packed__)) G { int v; bool set; };
         struct S { F<int> f; G g; char c; };",
    );
    assert_eq!(
        describe(&mut s, "S"),
        "size=11 align=1 f@0:F<int> g@40:G c@80:char"
    );
}

#[test]
fn a_default_argument_calls_a_static_member_function() {
    let mut s = sema(
        "typedef unsigned long size_t;
         template <class T, bool = __is_integral(T)> class lim_base { public: typedef T type; static constexpr type max() noexcept { return type(); } };
         template <class T> class lim_base<T, true> {
          public:
           typedef T type;
           static constexpr const bool is_signed = type(-1) < type(0);
           static constexpr const type __min = is_signed ? type(type(1) << (sizeof(T) * 8 - 1)) : type(0);
           static constexpr const type __max = is_signed ? type(type(~0) ^ __min) : type(~0);
           [[__nodiscard__]] static constexpr type max() noexcept { return __max; }
         };
         template <class T> class numeric_limits : private lim_base<T> {
           typedef lim_base<T> __base;
          public:
           [[__nodiscard__]] static constexpr typename __base::type max() noexcept { return __base::max(); }
         };
         inline constexpr size_t dynamic_extent = numeric_limits<size_t>::max();
         template <class T, size_t E = dynamic_extent> class span { T* p; char n[4]; };
         template <class T> class span<T, dynamic_extent> { T* p; size_t n; };
         struct S { span<int> a; span<int, 2> b; };",
    );
    assert_eq!(
        describe(&mut s, "S"),
        "size=32 align=8 a@0:span<int, 18446744073709551615> b@128:span<int, 2>"
    );
}

#[test]
fn an_integral_constant_reads_a_variable_template() {
    let mut s = sema(
        "template <class T, T v> struct integral_constant { static constexpr T value = v; };
         template <class T> using remove_cv_t = __remove_cv(T);
         template <class T> inline const bool is_fp_impl = false;
         template <> inline const bool is_fp_impl<float> = true;
         template <class T> struct is_fp : integral_constant<bool, is_fp_impl<remove_cv_t<T> > > {};
         template <bool> struct pick { char c; };
         template <> struct pick<true> { long l; };
         struct S { pick<is_fp<const float>::value> a; pick<is_fp<long>::value> b; };",
    );
    assert_eq!(
        describe(&mut s, "S"),
        "size=16 align=8 a@0:pick<true> b@64:pick<false>"
    );
}

#[test]
fn a_variable_template_named_like_a_trait_is_not_a_trait() {
    let mut s = sema(
        "namespace std { inline namespace __1 {
         template <class _Tp, _Tp __v> struct integral_constant { static inline constexpr const _Tp value = __v; typedef _Tp value_type; typedef integral_constant type; constexpr operator value_type() const noexcept { return value; } };
         template <class _Tp> using __remove_cv_t __attribute__((__nodebug__)) = __remove_cv(_Tp);
         template <class _Tp> inline const bool __is_fp_impl = false;
         template <> inline const bool __is_fp_impl<double> = true;
         template <class _Tp> struct is_fp : integral_constant<bool, __is_fp_impl<__remove_cv_t<_Tp> > > {};
         } }
         template <bool> struct pick { char c; };
         template <> struct pick<true> { long l; };
         struct S { pick<std::is_fp<double>::value> a; pick<std::is_fp<long>::value> b; };",
    );
    assert_eq!(
        describe(&mut s, "S"),
        "size=16 align=8 a@0:pick<true> b@64:pick<false>"
    );
}

#[test]
fn array_bounds_call_constant_functions() {
    let mut s = sema(
        "template <class T> struct limits { static constexpr int digits = sizeof(T) * 8; };
         template <class T> constexpr int countl_zero(T t) noexcept { return __builtin_clzg(t, limits<T>::digits); }
         template <class T> constexpr T bit_ceil(T t) noexcept {
           if (t < 2)
             return 1;
           const unsigned n = limits<T>::digits - countl_zero((T)(t - 1u));
           if constexpr (sizeof(T) >= sizeof(unsigned))
             return T{1} << n;
           else {
             return 0;
           }
         }
         template <typename T, unsigned bits = sizeof(T) * 8>
         inline constexpr unsigned clz(T value) {
           static_assert(bits > 0, \"invalid\");
           return value == 0 ? bits : bits == 64 ? __builtin_clzll(value) : __builtin_clz(value) - (32 - bits);
         }
         template <typename T> constexpr int bit_width(T x) { return limits<T>::digits - clz(x); }
         constexpr int triangle(int n) { int sum = 0; for (int i = 1; i <= n; ++i) { sum += i; } return sum; }
         constexpr int fact(int n) { return n <= 1 ? 1 : n * fact(n - 1); }
         struct S {
           static constexpr unsigned kStride = bit_ceil(12u);
           static constexpr unsigned long kLog = bit_width(1000ul);
           unsigned char map[3][kStride];
           char b[1 << kLog];
           char c[triangle(4)];
           char d[fact(4)];
         };",
    );
    assert_eq!(
        describe(&mut s, "S"),
        "size=1106 align=1 map@0:unsigned char[3][16] b@384:char[1024] c@8576:char[10] d@8656:char[24]"
    );
}

#[test]
fn an_operand_not_evaluated_may_hold_template_arguments() {
    let mut s = sema(
        "template <class T, class U> struct same { static constexpr bool value = false; };
         template <class T> struct same<T, T> { static constexpr bool value = true; };
         template <class T> struct integral { static constexpr bool value = false; };
         template <> struct integral<int> { static constexpr bool value = true; };
         template <class T, bool = integral<T>::value && !same<T, bool>::value> struct base { char c; };
         template <class T> struct base<T, true> { long l; };
         constexpr int f(int n) { return n == 0 ? 0 : 1 + f(n - 1); }
         struct S { base<void*> a; base<int> b; char c[f(3) || same<int, char>::value ? 2 : 3]; };",
    );
    assert_eq!(
        describe(&mut s, "S"),
        "size=24 align=8 a@0:base<void *, false> b@64:base<int, true> c@128:char[2]"
    );
}

#[test]
fn virtual_bases_go_after_the_non_virtual_part() {
    let mut s = sema(
        "struct Ios { virtual ~Ios(); long state; char fill; };
         struct Ostream : virtual Ios { long put; };
         struct Stream : Ostream { char buf; };
         struct S { Stream s; char c; };",
    );
    assert_eq!(
        describe(&mut s, "S"),
        "size=56 align=8 s@0:Stream c@384:char"
    );
}

#[test]
fn a_vector_typedef_is_as_large_as_its_vector() {
    let mut s = sema(
        "typedef long long m128i __attribute__((__vector_size__(16), __aligned__(16)));
         typedef float v3 __attribute__((vector_size(12)));
         struct S { char a; m128i ctrl; v3 f; };",
    );
    assert_eq!(
        describe(&mut s, "S"),
        "size=48 align=16 a@0:char \
         ctrl@128:__attribute__((__vector_size__(2 * sizeof(long long)))) long long \
         f@256:__attribute__((__vector_size__(3 * sizeof(float)))) float"
    );
}

#[test]
fn enumerators_call_constant_function_templates() {
    let mut s = sema(
        "namespace std { template <class T> inline constexpr bool is_integral_v = __is_integral(T); }
         #define DCHECK(c) ((void)0)
         #define DCHECK_GE(a, b) ((void)0)
         template <long m, typename T>
         constexpr T RoundDown(T x) {
           static_assert(std::is_integral_v<T>);
           static_assert(m != 0 && ((m & (m - 1)) == 0));
           return x & static_cast<T>(-m);
         }
         template <long m, typename T>
         constexpr T RoundUp(T x) {
           static_assert(std::is_integral_v<T>);
           DCHECK_GE(x, 0);
           return RoundDown<m, T>(static_cast<T>(x + (m - 1)));
         }
         #define ONE(CamelName, SIZE, ...) k##CamelName##Offset, k##CamelName##Size = (SIZE), k##CamelName##OffsetEnd = k##CamelName##Offset + (SIZE) - 1,
         #define PADDING_FIELD(Alignment, V, Name, hacker_name) V(Name, (RoundUp<Alignment>(k##Name##Offset) - k##Name##Offset), hacker_name)
         #define FIELDS(V) V(A, 8, a) V(B, 1, b) PADDING_FIELD(8, V, Pad, pad) V(Size, 0)
         struct S {
           enum { FIELDS_StartOffset = 0 - 1, FIELDS(ONE) };
           long a; char b; unsigned char pad[kPadSize]; char all[kSizeOffset];
         };",
    );
    assert_eq!(
        describe(&mut s, "S"),
        "size=32 align=8 a@0:long b@64:char pad@72:unsigned char[7] all@128:char[16]"
    );
}

#[test]
fn a_partial_specialization_s_base_depends_on_its_pack() {
    let mut s = sema(
        "namespace std {
           template <bool B, class T, class F> struct conditional { using type = T; };
           template <class T, class F> struct conditional<false, T, F> { using type = F; };
           template <bool B, class T, class F> using conditional_t = typename conditional<B, T, F>::type;
           template <class T, T v> struct integral_constant { static constexpr T value = v; };
           using true_type = integral_constant<bool, true>;
           using false_type = integral_constant<bool, false>;
           template <class T, class U> struct is_same : false_type {};
           template <class T> struct is_same<T, T> : true_type {};
           template <class... B> struct disjunction : false_type {};
           template <class B1, class... Bn> struct disjunction<B1, Bn...> : conditional_t<bool(B1::value), B1, disjunction<Bn...>> {};
           template <class... B> inline constexpr bool disjunction_v = disjunction<B...>::value;
         }
         struct Smi; struct Object; struct HeapObject; struct JSObject; struct Str;
         template <class T> struct Weak {};
         template <class... T> struct Union {};
         template <class T> struct is_maybe_weak : std::false_type {};
         template <class T> struct is_maybe_weak<Weak<T>> : std::true_type {};
         struct StrongBase { long ptr; };
         struct WeakBase { long ptr; };
         template <class T> class Tagged;
         template <class T> struct BaseForTagged { using type = Tagged<HeapObject>; };
         template <class... T> struct BaseForTagged<Union<T...>> {
           template <class U> using is_non_heap_object = std::disjunction<std::is_same<U, Smi>, std::is_same<U, Object>>;
           using type = std::conditional_t<std::disjunction_v<is_maybe_weak<T>...>, WeakBase,
             std::conditional_t<std::disjunction_v<is_non_heap_object<T>...>, Tagged<Object>, Tagged<HeapObject>>>;
         };
         template <> class Tagged<Object> : public StrongBase {};
         template <> class Tagged<HeapObject> : public StrongBase {};
         template <class... Ts> class Tagged<Union<Ts...>> : public BaseForTagged<Union<Ts...>>::type {
           using Base = typename BaseForTagged<Union<Ts...>>::type;
         };
         template <class T> class Tagged : public BaseForTagged<T>::type {};
         struct S { Tagged<Union<JSObject, Str>> object_; int offset_; Tagged<Union<Smi, Str>> o2; };",
    );
    assert_eq!(
        describe(&mut s, "S"),
        "size=24 align=8 object_@0:Tagged<Union<JSObject, Str>> offset_@64:int o2@128:Tagged<Union<Smi, Str>>"
    );
}

#[test]
fn a_packed_class_s_table_pointer_is_packed_too() {
    let mut s = sema(
        "#pragma pack(push)
         #pragma pack(4)
         struct M { virtual int f(); };
         #pragma pack(pop)
         struct S { char c; M m; };",
    );
    assert_eq!(describe(&mut s, "S"), "size=12 align=4 c@0:char m@32:M");
}

#[test]
fn a_class_type_template_argument() {
    let mut s = sema(
        "enum Tag : unsigned short { kNull, kA = 77, kB = 95 };
         template <typename T> struct TagRange {
           constexpr TagRange(T first, T last) : first(first), last(last) {}
           constexpr TagRange(T tag) : first(tag), last(tag) {}
           constexpr TagRange() : TagRange(static_cast<T>(0)) {}
           constexpr bool IsEmpty() const { return first == 0 && last == 0; }
           constexpr unsigned long Size() const { if (IsEmpty()) { return 0; } else { return last - first + 1; } }
           const T first;
           const T last;
         };
         using Range = TagRange<Tag>;
         constexpr Range kAny(kA, kB);
         constexpr Range kOne = Range(kA);
         struct P { int x = 3; char c{2}; };
         constexpr P kP{};
         template <Range R> struct Member { char storage[R.Size()]; };
         template <P p> struct Q { char a[p.x]; char b[p.c]; };
         struct S { Member<kAny> m; Member<kOne> o; Member<Range{kA, kB}> n; Q<kP> q; char e[Range().Size() + 1]; };",
    );
    assert_eq!(
        describe(&mut s, "S"),
        "size=45 align=1 m@0:Member<TagRange<Tag>{77, 95}> o@152:Member<TagRange<Tag>{77, 77}> \
         n@160:Member<TagRange<Tag>{77, 95}> q@312:Q<P{3, 2}> e@352:char[1]"
    );
}

#[test]
fn a_lambda_called_where_it_is_written_reads_a_local_array() {
    let mut s = sema(
        "enum class Tag : unsigned short { kNull, kA = 7, kB, kC };
         #define AS_LIST(name) Tag::k##name,
         #define LIST(V) V(A) V(B) V(C)
         constexpr Tag kFirst = []() { Tag items[] = {LIST(AS_LIST)}; return items[0]; }();
         constexpr Tag kLast = [] { Tag items[] = {LIST(AS_LIST)}; return items[(sizeof(items) / sizeof(items[0])) - 1]; }();
         constexpr int kSum = [](int a, int b) { int x[4] = {a}; x[1] = b; return x[0] + x[3] + a * b; }(2, 3);
         struct S { char a[(int)kFirst]; char b[(int)kLast]; char c[kSum]; };",
    );
    assert_eq!(
        describe(&mut s, "S"),
        "size=24 align=1 a@0:char[7] b@56:char[9] c@128:char[8]"
    );
}

#[test]
fn a_partial_specialization_for_function_types() {
    let mut s = sema(
        "template <class F> class function;
         template <class R, class... Args> class function<R(Args...)> { void* f; R (*call)(Args...); };
         template <class F> struct traits { char none; };
         template <class R, class A> struct traits<R(A)> { R r; A a; };
         template <class R, class C> struct traits<R C::*> { long member; };
         struct K { int x; };
         struct S { function<void*(const char*, int)> a; function<void()> b; traits<char(long)> c; traits<int K::*> d; };",
    );
    assert_eq!(
        describe(&mut s, "S"),
        "size=56 align=8 a@0:function<void * (const char *, int)> b@128:function<void ()> \
         c@256:traits<char (long)> d@384:traits<int K::*>"
    );
}

#[test]
fn a_type_list_applies_a_template_without_its_default_suffix() {
    let mut s = sema(
        "namespace std {
           template <class T, T v> struct integral_constant { static constexpr T value = v; };
           template <class T, class U> struct is_same : integral_constant<bool, false> {};
           template <class T> struct is_same<T, T> : integral_constant<bool, true> {};
           template <class T, class U> inline constexpr bool is_same_v = is_same<T, U>::value;
           template <bool B, class T = void> struct enable_if {};
           template <class T> struct enable_if<true, T> { typedef T type; };
           template <bool B, class T = void> using enable_if_t = typename enable_if<B, T>::type;
         }
         template <typename... T> struct TypeList {
           template <template <typename...> class Template> using Apply = Template<T...>;
         };
         template <template <typename...> class Template, typename D, typename T, typename L = TypeList<>, typename = void>
         struct ApplyWithoutDefaultSuffix { using type = typename L::template Apply<Template>; };
         template <template <typename...> class Template, typename D, typename... Ds, typename T, typename... Ts, typename... L>
         struct ApplyWithoutDefaultSuffix<Template, TypeList<D, Ds...>, TypeList<T, Ts...>, TypeList<L...>,
             std::enable_if_t<!std::is_same_v<TypeList<D, Ds...>, TypeList<T, Ts...>>>>
           : ApplyWithoutDefaultSuffix<Template, TypeList<Ds...>, TypeList<Ts...>, TypeList<L..., T>> {};
         template <class... Ps> struct set { char c[sizeof...(Ps)]; };
         struct A; struct B; struct X;
         struct S {
           ApplyWithoutDefaultSuffix<set, TypeList<A, B>, TypeList<A, X>>::type two;
           ApplyWithoutDefaultSuffix<set, TypeList<A, B>, TypeList<X, B>>::type one;
           ApplyWithoutDefaultSuffix<set, TypeList<A, B, B>, TypeList<X, X, X>>::type three;
         };",
    );
    assert_eq!(
        describe(&mut s, "S"),
        "size=6 align=1 two@0:set<A, X> one@16:set<X> three@24:set<X, X, X>"
    );
}

#[test]
fn a_call_runs_the_body_of_the_overload_it_chooses() {
    let mut s = sema(
        "constexpr int f(int);
         constexpr int f(long) { return 2; }
         constexpr int f(int) { return 1; }
         struct S { char c[f(1)]; char d[f(1L) + 1]; };",
    );
    assert_eq!(
        describe(&mut s, "S"),
        "size=4 align=1 c@0:char[1] d@8:char[3]"
    );
}

#[test]
fn a_member_template_of_a_specialization_has_its_fields() {
    let mut s = sema(
        "template <class T> struct Outer { template <class U> struct Inner { T a; U b; }; };
         struct S { Outer<int>::Inner<long> x; char c; };",
    );
    assert_eq!(
        describe(&mut s, "S"),
        "size=24 align=8 x@0:Outer<int>::Inner<long> c@128:char"
    );
}

#[test]
fn a_cast_s_operand_may_begin_with_a_unary_operator() {
    let mut s = sema(
        "constexpr unsigned long n = (unsigned long)-1;
         constexpr int m = (int)+3;
         struct S { char a[n >> 60]; char b[m]; char c[(unsigned char)-2]; };",
    );
    assert_eq!(
        describe(&mut s, "S"),
        "size=272 align=1 a@0:char[15] b@120:char[3] c@144:char[254]"
    );
}

#[test]
fn traits_see_final_inherited_pure_functions_and_field_access() {
    let mut s = sema(
        "struct A { virtual void f() = 0; virtual ~A() = 0; };
         struct B : A {};
         struct C : B { void f() override; };
         struct F final {};
         struct E {};
         struct M { private: int a; public: int b; };
         struct P { int a; int b; };
         struct D : P { int c; };
         struct G : E { int x; };
         struct H : E { E e; };
         struct S {
           char a[__is_abstract(B) ? 2 : 1];
           char b[__is_abstract(C) ? 2 : 1];
           char c[__is_final(F) ? 2 : 1];
           char d[__is_final(E) ? 2 : 1];
           char e[__is_standard_layout(M) ? 2 : 1];
           char f[__is_standard_layout(P) ? 2 : 1];
           char g[__is_standard_layout(D) ? 2 : 1];
           char h[__is_standard_layout(G) ? 2 : 1];
           char i[__is_standard_layout(H) ? 2 : 1];
         };",
    );
    assert_eq!(
        describe(&mut s, "S"),
        "size=13 align=1 a@0:char[2] b@16:char[1] c@24:char[2] d@40:char[1] e@48:char[1] \
         f@56:char[2] g@72:char[1] h@80:char[2] i@96:char[1]"
    );
}

#[test]
fn a_pure_destructor_makes_only_its_own_class_abstract_and_a_shared_base_is_overridden_once() {
    let mut s = sema(
        "struct A { virtual ~A() = 0; };
         struct B : A {};
         struct V { virtual void f() = 0; };
         struct L : virtual V { void f() override {} };
         struct R : virtual V {};
         struct D : L, R {};
         struct NL : V { void f() override {} };
         struct NR : V {};
         struct N : NL, NR {};
         struct S {
           char a[__is_abstract(A) ? 2 : 1];
           char b[__is_abstract(B) ? 2 : 1];
           char d[__is_abstract(D) ? 2 : 1];
           char n[__is_abstract(N) ? 2 : 1];
         };",
    );
    assert_eq!(
        describe(&mut s, "S"),
        "size=6 align=1 a@0:char[2] b@16:char[1] d@24:char[1] n@32:char[2]"
    );
}

#[test]
fn a_written_cxx_linkage_is_not_c_linkage() {
    let s = sema(
        "extern \"C\" int c_function();
         extern \"C++\" int cxx_function();
         extern \"C\" { extern \"C++\" { int inner_cxx(); } int inner_c(); }
         extern R\"(C)\" int raw_c();
         extern R\"x(C++)x\" { int raw_cxx(); }
         extern \"\\x43\" int escaped_c();
         extern u8\"C++\" int prefixed_cxx();
         extern \"\\x100000043\" int long_escape_c();
         int plain();",
    );
    let linkage = |name: &str| {
        let id = (0..s.entities.len())
            .map(|i| EntityId(i as u32))
            .find(|id| &*s.entity(*id).name == name)
            .unwrap_or_else(|| panic!("no {name}"));
        s.c_linkage(id)
    };
    assert!(linkage("c_function"));
    assert!(!linkage("cxx_function"));
    assert!(!linkage("inner_cxx"));
    assert!(linkage("inner_c"));
    assert!(linkage("raw_c"));
    assert!(!linkage("raw_cxx"));
    assert!(linkage("escaped_c"));
    assert!(!linkage("prefixed_cxx"));
    assert!(linkage("long_escape_c"));
    assert!(!linkage("plain"));
}

#[test]
fn a_fold_over_a_compound_assignment_is_the_object_assigned_to() {
    let mut s = sema(
        "int &r();
         template <class... T> struct F { using t = decltype((r() += ... += T())); };
         struct S { F<int, long>::t a; };",
    );
    assert_eq!(describe(&mut s, "S"), "size=8 align=8 a@0:int &");
}

#[test]
fn an_operand_not_evaluated_may_hold_a_three_way_comparison() {
    // `<=>` binds tighter than `==` and `&&`: the right operand of `&&`
    // is `(1 <=> 2) == 0`, passed over whole.
    let mut s = sema("struct S { char c[false && 1 <=> 2 == 0 ? 2 : 3]; };");
    assert_eq!(describe(&mut s, "S"), "size=3 align=1 c@0:char[3]");
}

#[test]
fn builtin_operator_candidates_compete_with_user_operators() {
    let mut s = sema(
        "struct Tag {};
         struct Arg { operator int() const; operator Tag() const; };
         int& r();
         char operator+=(const int&, Tag);
         struct Compound { decltype(r() += Arg()) a; };
         char operator+(long, Tag);
         struct Binary { decltype(r() + Arg()) b; };",
    );
    assert_eq!(describe(&mut s, "Compound"), "size=8 align=8 a@0:int &");
    assert_eq!(describe(&mut s, "Binary"), "size=4 align=4 b@0:int");
}

#[test]
fn unqualified_operator_lookup_does_not_see_later_declarations() {
    let mut s = sema(
        "namespace N { struct Arg { operator int() const; }; }
         int& r();
         struct S { decltype(r() += N::Arg()) a; };
         struct B { decltype(1 + N::Arg()) b; };
         char operator+=(int&, N::Arg);
         char operator+(int, N::Arg);",
    );
    assert_eq!(describe(&mut s, "S"), "size=8 align=8 a@0:int &");
    assert_eq!(describe(&mut s, "B"), "size=4 align=4 b@0:int");
}

#[test]
fn adl_does_not_see_later_declarations_in_the_global_namespace() {
    let mut s = sema(
        "struct Arg { operator int() const; };
         int& r();
         struct S { decltype(r() += Arg()) a; };
         struct B { decltype(r() + Arg()) b; };
         char operator+=(int&, Arg);
         char operator+(int, Arg);",
    );
    assert_eq!(describe(&mut s, "S"), "size=8 align=8 a@0:int &");
    assert_eq!(describe(&mut s, "B"), "size=4 align=4 b@0:int");
}

#[test]
fn adl_does_not_see_later_declarations_in_an_associated_namespace() {
    let mut s = sema(
        "namespace N { struct Arg { operator int() const; }; }
         int& r();
         struct S { decltype(r() += N::Arg()) a; };
         struct B { decltype(r() + N::Arg()) b; };
         struct E { decltype(1 + N::Arg()) e; };
         namespace N {
           char operator+=(int&, Arg);
           char operator+(int, Arg);
         }",
    );
    assert_eq!(describe(&mut s, "S"), "size=8 align=8 a@0:int &");
    assert_eq!(describe(&mut s, "B"), "size=4 align=4 b@0:int");
    assert_eq!(describe(&mut s, "E"), "size=4 align=4 e@0:int");
}

#[test]
fn adl_still_finds_hidden_friend_operators() {
    let mut s = sema(
        "struct Arg {
           operator int() const;
           friend char operator+=(int&, Arg) { return 'x'; }
         };
         int& r();
         struct S { decltype(r() += Arg()) a; };",
    );
    assert_eq!(describe(&mut s, "S"), "size=1 align=1 a@0:char");
}

#[test]
fn adl_finds_operators_declared_before_in_an_associated_namespace() {
    let mut s = sema(
        "namespace N {
           struct Arg { operator int() const; };
           char operator+=(int&, Arg);
         }
         int& r();
         struct S { decltype(r() += N::Arg()) a; };",
    );
    assert_eq!(describe(&mut s, "S"), "size=1 align=1 a@0:char");
}

#[test]
fn dependent_operator_lookup_sees_later_declarations_at_instantiation() {
    let mut s = sema(
        "int& r();
         namespace N { struct Arg { operator int() const; }; }
         template <class T> struct Fold { using free = decltype(r() += T()); };
         namespace N { char operator+=(int&, Arg); }
         struct S { Fold<N::Arg>::free a; };",
    );
    assert_eq!(describe(&mut s, "S"), "size=1 align=1 a@0:char");
}

#[test]
fn enum_only_operands_filter_converting_nonmember_operators() {
    let mut s = sema(
        "enum E { e };
         struct Delta { Delta(E); };
         char operator+=(int&, Delta);
         int& r();
         struct S { decltype(r() += e) a; };
         char operator+(int, Delta);
         struct B { decltype(1 + e) b; };",
    );
    assert_eq!(describe(&mut s, "S"), "size=8 align=8 a@0:int &");
    assert_eq!(describe(&mut s, "B"), "size=4 align=4 b@0:int");
}

#[test]
fn enum_operands_still_accept_exact_enum_nonmember_operator() {
    let mut s = sema(
        "enum E { e };
         int& r();
         char operator+=(int&, E);
         struct S { decltype(r() += e) a; };
         char operator+(int, E);
         struct B { decltype(1 + e) b; };",
    );
    assert_eq!(describe(&mut s, "S"), "size=1 align=1 a@0:char");
    assert_eq!(describe(&mut s, "B"), "size=1 align=1 b@0:char");
}
