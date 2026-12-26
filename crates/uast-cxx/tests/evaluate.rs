//! C++ lowered to the semantic layer runs in the evaluator as the C++
//! compiler's build of the same source runs: each program's `main` gives
//! the same value under both.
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

/// What `main` returns when the evaluator runs `source`, or why it could
/// not be lowered or run.
fn evaluated(source: &str) -> Result<i128, String> {
    let mut files = Memory(HashMap::from([(
        PathBuf::from("main.cc"),
        source.to_string(),
    )]));
    let config = Config {
        cplusplus: true,
        ..Default::default()
    };
    let unit = uast_cxx::parse(&preprocess(Path::new("main.cc"), &config, &mut files).unwrap());
    assert!(unit.errors.is_empty(), "{:?}", unit.errors);
    let mut sema = uast_cxx::sema::Sema::new(unit);
    let lowered = uast_cxx::lower::lower(&mut sema, "main").map_err(|e| {
        let at =
            e.at.map(|i| sema.token_text(i..(i + 8).min(sema.tokens.len())))
                .unwrap_or_default();
        format!("{e} (at `{at}`)")
    })?;
    let mut program = lowered.program;
    if let Err(errors) = program.check() {
        let messages: Vec<String> = errors
            .iter()
            .map(|d| {
                let i = d.span.start as usize;
                let at = sema.token_text(i..(i + 6).min(sema.tokens.len()));
                format!("{} (at `{at}`)", d.message)
            })
            .collect();
        if std::env::var_os("UAST_DUMP").is_some() {
            for f in &program.functions {
                eprintln!("{f:#?}");
            }
        }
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

/// The exit status of `source` built by the C++ compiler.
fn compiled(name: &str, source: &str) -> i32 {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("uast-cxx-evaluate")
        .join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("main.cc"), source).unwrap();
    let built = Command::new("c++")
        .args(["-std=c++20", "main.cc", "-o", "main"])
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

/// Runs `source` both ways and compares the exit status, which is the low
/// byte of what `main` returns.
fn same(name: &str, source: &str) {
    let expected = compiled(name, source);
    let got = evaluated(source).unwrap_or_else(|e| panic!("{name}: {e}"));
    assert_eq!((got & 0xff) as i32, expected, "{name}: main gave {got}");
}

#[test]
fn arithmetic_and_control_flow() {
    same(
        "arithmetic",
        r#"
int collatz(unsigned n) {
    int steps = 0;
    while (n != 1) {
        if (n % 2 == 0) n /= 2; else n = 3 * n + 1;
        ++steps;
    }
    return steps;
}
int main() {
    int total = 0;
    for (int i = 1; i < 30; i++) {
        if (i == 7) continue;
        total += collatz(i);
        if (total > 400) break;
    }
    unsigned char c = 250;
    c += 10;
    int k = -7 / 2 + (-7 % 3);
    long big = 1L << 40;
    do { total ^= k; } while (false);
    return (total + c + k + int(big >> 38)) & 0xff;
}
"#,
    );
}

#[test]
fn switch_and_conditionals() {
    same(
        "switch",
        r#"
int classify(int x) {
    int r = 0;
    switch (x) {
    case 0: r = 10; break;
    case 1:
    case 2: r = 20;
    case 3: r += 5; break;
    default: r = -1;
    }
    return r;
}
int main() {
    int s = 0;
    for (int i = 0; i < 6; ++i) s += classify(i);
    bool b = s > 50 && classify(9) < 0;
    return s + (b ? 3 : 4);
}
"#,
    );
}

#[test]
fn references_pointers_and_arrays() {
    same(
        "pointers",
        r#"
void swap(int& a, int& b) { int t = a; a = b; b = t; }
int sum(const int* p, int n) {
    int s = 0;
    for (const int* q = p; q != p + n; ++q) s += *q;
    return s;
}
int main() {
    int a[5] = {5, 4, 3, 2, 1};
    for (int i = 0; i < 5; ++i)
        for (int j = 0; j + 1 < 5 - i; ++j)
            if (a[j] > a[j + 1]) swap(a[j], a[j + 1]);
    int* p = &a[1];
    *p += 10;
    int& r = a[4];
    r *= 2;
    char text[] = "hello";
    int len = 0;
    while (text[len]) ++len;
    return sum(a, 5) * 3 + len + int(sizeof(a)) + int(p - a);
}
"#,
    );
}

#[test]
fn classes_constructors_and_methods() {
    same(
        "classes",
        r#"
struct Point {
    int x = 1;
    int y = 2;
    int sum() const { return x + y; }
};
class Counter {
  public:
    Counter(int start) : count_(start) {}
    void add(int n) { count_ += n; }
    int value() const { return count_; }
  private:
    int count_;
    Point origin_;
};
struct Base { int b; int twice() const { return b * 2; } };
struct Derived : Base { int d; };
Point make(int x) { Point p; p.x = x; return p; }
int area(Point p) { return p.x * p.y; }
int main() {
    Point p;
    Point q{3, 4};
    Counter c(10);
    c.add(p.sum());
    c.add(q.sum());
    Derived d;
    d.b = 5;
    d.d = 6;
    Base& base = d;
    Point m = make(7);
    Point copy = m;
    copy.y = 3;
    return c.value() + base.twice() + d.d + m.sum() + area(copy);
}
"#,
    );
}

#[test]
fn templates_and_overloads() {
    same(
        "templates",
        r#"
template <typename T> T biggest(T a, T b) { return a > b ? a : b; }
int pick(int) { return 1; }
int pick(long) { return 2; }
int pick(const char*) { return 3; }
template <typename T> struct Box {
    T value;
    T get() const { return value; }
    void set(T v) { value = v; }
};
namespace ns {
    struct Tag { int n; };
    int describe(Tag t) { return t.n * 100; }
}
int main() {
    Box<long> b;
    b.set(biggest(3L, 9L));
    Box<char> c{'a'};
    ns::Tag tag{2};
    return int(b.get()) + biggest(4, 2) + pick(1) + pick(1L) + pick("x") + c.get() - 'a'
        + describe(tag) / 100;
}
"#,
    );
}

#[test]
fn operators_globals_and_enums() {
    same(
        "operators",
        r#"
enum class Color { Red = 1, Green = 4, Blue };
enum Small { A, B, C = 10 };
int counter = 3;
const int limit = 50;
struct Vec2 {
    int x, y;
    Vec2(int x, int y) : x(x), y(y) {}
    Vec2 operator+(const Vec2& o) const { return Vec2(x + o.x, y + o.y); }
    bool operator==(const Vec2& o) const { return x == o.x && y == o.y; }
    int& operator[](int i) { return i == 0 ? x : y; }
    static int dot(const Vec2& a, const Vec2& b) { return a.x * b.x + a.y * b.y; }
};
Vec2 operator*(int k, const Vec2& v) { return Vec2(k * v.x, k * v.y); }
int next() {
    static int calls = 0;
    return ++calls + counter;
}
struct Node { int value; Node* next; };
int length(const Node* n) {
    int len = 0;
    while (n && n->value >= 0) { ++len; n = n->next; }
    return len;
}
int main() {
    Vec2 a(1, 2), b(3, 4);
    Vec2 c = a + b;
    Vec2 d = 2 * c;
    d[1] += 1;
    int r = Vec2::dot(a, d) + (c == Vec2(4, 6) ? 7 : 0);
    r += next() + next();
    counter = 10;
    r += next();
    r += int(Color::Blue) + C;
    Node n3{3, nullptr}, n2{2, &n3}, n1{1, &n2};
    r += length(&n1) + length(nullptr);
    unsigned u = 0;
    u -= 1;
    r += int(u >> 28);
    signed char s = -128;
    s -= 1;
    r += s;
    return r < limit ? r : r % limit;
}
"#,
    );
}

#[test]
fn destructors_and_temporaries() {
    same(
        "destructors",
        r#"
int trace = 0;
void note(int n) { trace = trace * 7 + n; trace %= 1000003; }
struct Guard {
    int id;
    Guard(int id) : id(id) { note(id); }
    Guard(const Guard& o) : id(o.id + 10) { note(id); }
    ~Guard() { note(100 + id); }
    int get() const { return id; }
};
struct Pair { Guard a; Guard b; Pair() : a(1), b(2) {} };
struct Holder : Guard { Guard inner; Holder() : Guard(3), inner(4) {} ~Holder() { note(50); } };
Guard make(int n) { Guard g(n); return g; }
int use(Guard g) { return g.get(); }
int early(int n) {
    Guard a(5);
    if (n > 0) { Guard b(6); return n; }
    Guard c(7);
    return 0;
}
int main() {
    {
        Guard g(1);
        Pair p;
        Holder h;
    }
    int s = make(8).get();
    s += use(Guard(9));
    s += early(1) + early(0);
    for (int i = 0; i < 3; ++i) {
        Guard loop(20 + i);
        if (i == 1) continue;
        if (i == 2) break;
    }
    const Guard& kept = Guard(30);
    s += kept.get();
    Guard arr[2] = {Guard(40), Guard(41)};
    return (trace + s) & 0xff;
}
"#,
    );
}

#[test]
fn the_heap_and_the_c_library() {
    same(
        "heap",
        r#"
extern "C" {
void* malloc(unsigned long);
void* calloc(unsigned long, unsigned long);
void* realloc(void*, unsigned long);
void free(void*);
void* memcpy(void*, const void*, unsigned long);
void* memset(void*, int, unsigned long);
int memcmp(const void*, const void*, unsigned long);
unsigned long strlen(const char*);
int strcmp(const char*, const char*);
}
int live = 0;
struct Node {
    int value;
    Node* next;
    Node(int v, Node* n) : value(v), next(n) { ++live; }
    ~Node() { --live; }
};
struct Counter {
    int n;
    Counter() : n(3) { ++live; }
    ~Counter() { live -= 1; }
};
int main() {
    Node* list = nullptr;
    for (int i = 1; i <= 5; i++) list = new Node(i, list);
    int sum = 0;
    for (Node* n = list; n; n = n->next) sum += n->value;
    while (list) {
        Node* next = list->next;
        delete list;
        list = next;
    }
    Counter* cs = new Counter[4];
    int counted = cs[0].n + cs[3].n + live;
    delete[] cs;
    int* xs = new int[10]();
    for (int i = 0; i < 10; i++) xs[i] = i * i;
    int squares = xs[9] + xs[0];
    delete[] xs;
    char* s = (char*)malloc(16);
    memset(s, 0, 16);
    memcpy(s, "hello", 5);
    int len = strlen(s);
    int cmp = strcmp(s, "help") < 0;
    s = (char*)realloc(s, 64);
    int same = memcmp(s, "hello", 5) == 0;
    free(s);
    int* zeros = (int*)calloc(4, sizeof(int));
    int z = zeros[3];
    free(zeros);
    int* one = new int(41);
    ++*one;
    int answer = *one;
    delete one;
    delete (Node*)nullptr;
    return sum + counted + squares + len + cmp + same + z + answer + live * 100;
}
"#,
    );
}

#[test]
fn placement_new_constructs_in_given_storage() {
    same(
        "placement",
        r#"
inline void* operator new(unsigned long, void* place) noexcept { return place; }
struct Pair {
    int a, b;
    Pair(int x, int y) : a(x), b(y) {}
    ~Pair() { a = -1; }
};
int main() {
    alignas(Pair) unsigned char storage[sizeof(Pair)];
    Pair* p = new (storage) Pair(5, 7);
    int sum = p->a * 10 + p->b;
    p->~Pair();
    return sum + (p->a == -1);
}
"#,
    );
}

#[test]
fn virtual_functions_dispatch_on_the_object_s_class() {
    same(
        "virtuals",
        r#"
extern "C" void* malloc(unsigned long);
extern "C" void free(void*);
int destroyed = 0;
struct Shape {
    int id;
    Shape(int i) : id(i) {}
    virtual ~Shape() { destroyed += 1; }
    virtual int area() const = 0;
    virtual int sides() const { return 0; }
    int describe() const { return area() * 10 + sides(); }
};
struct Square : Shape {
    int side;
    Square(int s) : Shape(1), side(s) {}
    ~Square() { destroyed += 10; }
    int area() const override { return side * side; }
    int sides() const override { return 4; }
};
struct Tagged {
    int tag = 7;
    virtual int kind() { return tag; }
};
struct Rect : Square, Tagged {
    int other;
    Rect(int a, int b) : Square(a), other(b) {}
    int area() const override { return side * other; }
    int kind() override { return 100 + tag; }
};
struct Base {
    virtual int who() { return 1; }
    int during;
    Base() { during = who(); }
};
struct Derived : Base {
    int who() override { return 2; }
};
int main() {
    Shape* shapes[3] = {new Square(3), new Rect(2, 5), new Square(1)};
    int total = 0;
    for (int i = 0; i < 3; i++) total += shapes[i]->describe();
    Tagged* t = static_cast<Rect*>(shapes[1]);
    total += t->kind();
    Square local(2);
    Shape& ref = local;
    total += ref.area() + ref.Shape::sides();
    for (int i = 0; i < 3; i++) delete shapes[i];
    Derived d;
    total += d.during * 1000 + d.who() * 100;
    Square copy = local;
    Shape& cref = copy;
    total += cref.area();
    return (total + destroyed) & 0xff;
}
"#,
    );
}

#[test]
fn range_for_packs_and_reference_members() {
    same(
        "range_for",
        r#"
namespace lib {
template <class T> struct It { T* p; T& operator*() const { return *p; } It& operator++() { ++p; return *this; } };
template <class T> bool operator==(const It<T>& a, const It<T>& b) { return a.p == b.p; }
template <class T> bool operator!=(const It<T>& a, const It<T>& b) { return !(a == b); }
template <class T, int N> struct Box {
    T items[N];
    It<T> begin() { return It<T>{items}; }
    It<T> end() { return It<T>{items + N}; }
};
template <class T> It<T> begin(T (&a)[2]) { return It<T>{a}; }
}
struct Counter {
    int& total;
    explicit Counter(int& t) : total(t) {}
    void add(int x) { total += x; }
};
int sum() { return 0; }
template <class T, class... Rest> int sum(T first, Rest... rest) { return int(first) + sum(rest...); }
template <class... Args> int forward_sum(Args... args) { return sum(args..., 1); }
int main() {
    lib::Box<int, 4> box{{3, 5, 7, 11}};
    int total = 0;
    Counter c(total);
    for (int x : box) c.add(x);
    for (int& x : box) x *= 2;
    int doubled = 0;
    for (const int x : box) doubled += x;
    int raw[3] = {1, 2, 4};
    for (int x : raw) total += x * 10;
    int copy[3];
    __builtin_memcpy(copy, raw, sizeof raw);
    if (__builtin_expect(copy[2] == 4, 1)) total += 100;
    return total + doubled + forward_sum(1, 2L, (char)3) + sum();
}
"#,
    );
}

#[test]
fn operands_are_read_in_order_and_unevaluated_ones_make_nothing() {
    same(
        "sequencing",
        r#"
struct G { int v; ~G() { v = 0; } };
G make() { return G{5}; }
template <class A, class B> int id(int x) { return x + int(sizeof(A)) + int(sizeof(B)); }
int take(int x, int y = 100) { return x + y; }
template <class T> int n() { return 50; }
struct T { int k; };
int operator+(int& m, T) { return ++m; }
int operator<<(int m, T t) { return m * 10 + t.k; }
struct W { int k; W(int&) : k(1) {} W(int&&) : k(2) {} };
int operator>>(W w, T) { return w.k; }
enum E { One = 1, Two = 2 };
int bump(E& e) { e = Two; return 1; }
T touch(int& m) { m = 7; return T{3}; }
int main() {
    E e = One;
    int shifted_enum = e << bump(e);
    int w = 4;
    int by_value = w << touch(w);
    int x = 1;
    int converted = x >> T{0};
    int i = 1;
    int shifted = i << ++i;
    int m = 1;
    int bumped = m + T{0};
    int n = 1;
    int lt = n < 2, gt = 3 > 1;
    int size = int(sizeof(make()));
    int a = take(id<int, long>(7));
    int b = id<char, short>(1), c = 2;
    return shifted * 100 + size + a + b + c + bumped * 7 + m * 11 + lt + gt * 3 + n + shifted_enum * 13 + by_value + w + converted * 17;
}
"#,
    );
}

#[test]
fn operators_members_and_non_members_rank_together() {
    same(
        "operator_candidates",
        r#"
inline void* operator new(unsigned long, void* place) noexcept { return place; }
struct S { int v; int operator+(long) { return 1; } };
int operator+(S&, int) { return 2; }
struct B { virtual int f() const { return 1; } virtual ~B() {} };
struct D : B { int f() { return 2; } };
union U { int x; unsigned char c; };
struct P { int x; };
struct Q { int x; Q() = default; };
int main() {
    S s{0};
    D d;
    const B& b = d;
    U u{0x1234};
    P p{42};
    P* q = new (&p) P();
    Q r;
    r.x = 9;
    Q* t = new (&r) Q();
    return (s + 0) * 1000 + b.f() * 100 + (u.x == 0x1234) * 10 + (q->x == 0) + (t->x == 0) * 2;
}
"#,
    );
}

#[test]
fn out_of_class_members_aliases_and_reference_members() {
    same(
        "out_of_class",
        r#"
template <class T> struct Box {
    T v;
    bool set;
    template <class U> struct In { U u; U get() const; };
    Box(T x);
    T twice() const;
    int operator()(int k) const { return v + k; }
};
template <class T> Box<T>::Box(T x) : v(x), set(true) {}
template <class T> T Box<T>::twice() const { return v * 2; }
template <class T> template <class U> U Box<T>::In<U>::get() const { return u + 1; }
struct V {
    int* b;
    class D {
    public:
        D(V& v) : v_(v) {}
        void operator()() { if (v_.b != nullptr) { *v_.b += 1; v_.b = nullptr; } }
    private:
        V& v_;
    };
    ~V();
};
V::~V() { D(*this)(); }
template <class... Ts> unsigned long count(Ts... ts) { return sizeof...(Ts) * 10 + sizeof...(ts); }
Box<int> make(int x) { return Box<int>(x); }
int main() {
    using I = int;
    typedef long L;
    I a = 3;
    L l = 4;
    decltype(a) d = a + 1;
    auto b = make(5);
    Box<int>::In<short> in{6};
    int x = 0;
    { V v{&x}; }
    return b.twice() * 1 + b.operator()(1) * 0 + (b.set ? 100 : 0) + d * 1000 + in.get() * 0
        + (int)count(1, 2.0, 'c') + x * 7 + (int)l * 0 + (sizeof(b.set) == 1) * 50;
}
"#,
    );
}

#[test]
fn local_aliases_are_scoped_and_decltype_reads_declarations() {
    same(
        "scoped_aliases",
        r#"
using T = int;
using I = char;
long x = 5;
struct S { int x; };
struct Base { int b; };
struct Derived : Base { int d; };
struct X { template <class U = int> int f(); };
template <class U> int X::f() { return sizeof(U); }
int main() {
    using T = T;
    T t = 3;
    typedef I I;
    I c = 0;
    t += sizeof(c) - 1;
    int inner = 0;
    {
        using I = long;
        I l = 0;
        inner = sizeof(l);
    }
    int x = 1;
    decltype(x) y = 2;
    S s{1};
    int z = 2;
    decltype(s.x) w = z;
    w = 7;
    Derived e{};
    decltype(e.Base::b) q = e.b;
    q = 9;
    t += e.b * 10000000;
    decltype((e.Base::b)) r = e.b;
    r = 3;
    t += e.b * 1000000;
    X o;
    return t + inner * 10 + sizeof(I) * 100 + sizeof(y) * 1000 + z * 10000 + o.f() * 100000;
}
"#,
    );
}

#[test]
fn specializations_members_are_not_the_primary_template_s() {
    same(
        "specialized_member",
        r#"
template <class T> struct A { int f(); int g() { return f() * 10; } };
template <> int A<int>::f() { return 2; }
template <class T> int A<T>::f() { return 1; }
template <> struct A<char> { int f(); };
int A<char>::f() { return 3; }
int main() {
    A<long> a;
    A<int> b;
    A<char> c;
    return a.g() + b.g() * 100 + c.f() * 1000;
}
"#,
    );
}

#[test]
fn partial_specializations_members_are_not_run_as_the_primary_s() {
    // Members defined out of a partial specialization are not attached
    // yet: calling one is an error rather than a call of the primary
    // template's member.
    let source = r#"
template <class T> struct A { int f(); };
template <class T> int A<T>::f() { return 1; }
template <class T> struct A<T*> { int f(); };
template <class T> int A<T*>::f() { return 2; }
int main() { A<int*> a; return a.f(); }
"#;
    let got = evaluated(source);
    assert!(got.is_err(), "{got:?}");
}

#[test]
fn pointers_gain_qualifiers_at_every_level() {
    same(
        "qualification",
        r#"
static int g(const char* const* v) { return v[0][0]; }
static int k(const volatile int* const* v) { return **v; }
static int count(int n, const char* const* v) { int c = 0; for (int i = 0; i < n; i++) c += v[i] != nullptr; return c; }
int main() {
    char a[] = "x";
    char* p[] = {a, nullptr};
    char** pp = p;
    int n = 5;
    int* q = &n;
    int** qq = &q;
    return g(p) + g(pp) + k(qq) + count(2, pp);
}
"#,
    );
}

#[test]
fn bit_fields_and_anonymous_members() {
    same(
        "bit_fields",
        r#"
struct Flags {
    unsigned a : 3;
    int b : 5;
    unsigned c : 1;
    unsigned long long d : 40;
    bool e : 1;
};
struct __attribute__((packed)) Rep {
    struct __attribute__((packed)) {
        unsigned long is_long : 1;
        unsigned long cap : 63;
    };
    unsigned long size;
};
union U {
    struct { unsigned char lo : 4; unsigned char hi : 4; };
    unsigned char whole;
};
int main() {
    Flags f{};
    f.a = 13;
    f.b = -3;
    f.c = 1;
    f.d = 0x12345678ABull;
    f.e = true;
    f.b += 1;
    Rep r{};
    r.is_long = 1;
    r.cap = 1000;
    r.size = 7;
    U u;
    u.whole = 0xA5;
    int got = f.a + f.b * 10 + f.c * 100 + (int)(f.d >> 32) * 1000 + f.e * 7
        + (int)r.cap + (int)r.is_long * 3 + (int)r.size + u.lo * 2 + u.hi;
    return got;
}
"#,
    );
}

#[test]
fn deduction_adds_qualifiers_to_pointees_under_sfinae() {
    same(
        "pointee_qualified",
        r#"
template <bool B, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { typedef T type; };
template <class... T> using void_t = void;
template <class T> T&& declval();
struct no { static const bool value = false; };
struct yes { static const bool value = true; };
template <class T, class U, class = void> struct lt : no {};
template <class T, class U> struct lt<T, U, void_t<decltype(declval<T>() < declval<U>())>> : yes {};
template <class T, class U, typename enable_if<lt<const T*, const U*>::value, int>::type = 0>
bool in(const T* b, const T* e, const U* p) { return b <= p && p < e; }
template <class T, class U, typename enable_if<!lt<const T*, const U*>::value, int>::type = 0>
bool in(const T*, const T*, const U*) { return false; }
int main() {
    char a[4] = {};
    char* d = a + 1;
    const char* s = a;
    return lt<const char*, const char*>::value * 10 + in(s, s + 2, d);
}
"#,
    );
}

#[test]
fn variable_templates_and_constant_template_arguments() {
    same(
        "variable_templates",
        r#"
template <class T> inline const unsigned long sz = sizeof(T);
template <class T> struct Pad { T v; char c; };
template <class T> inline const unsigned long off = __builtin_offsetof(Pad<T>, c);
template <class T> unsigned long f() { return sz<T> * 100 + off<T>; }
template <class C> struct S {
    typedef unsigned long size_type;
    static const size_type al = 16;
    template <size_type a> static size_type up(size_type s) { return (s + (a - 1)) & ~(a - 1); }
    size_type g(size_type s) {
        const size_type local = 8;
        return up<al>(s) + up<4>(s) + up<local>(s);
    }
};
int main() {
    S<char> s;
    return (int)(sz<int> + sz<char> + f<short>() + s.g(5));
}
"#,
    );
}

#[test]
fn builtins_libcxx_calls() {
    same(
        "builtins_libcxx",
        r#"
template <class T, class... A> T* construct_at(T* p, A... a) { *p = T(a...); return p; }
int main() {
    char a[8] = {1, 2, 3, 4, 5, 6, 7, 8};
    ::__builtin_memmove(a + 1, a, 4);
    int i = 7;
    construct_at(&i);
    int known = __builtin_constant_p(i) ? 100 : 0;
    return a[0] + a[1] * 2 + a[4] * 3 + i + known;
}
"#,
    );
}

#[test]
fn guards_with_reference_members_are_returned_in_place() {
    same(
        "scope_guard",
        r#"
template <class F> struct Guard {
    F f;
    explicit Guard(F x) : f(static_cast<F&&>(x)) {}
    ~Guard() { f(); }
    Guard(const Guard&) = delete;
    Guard(Guard&&) = delete;
};
template <class F> Guard<F> guard(F f) { return Guard<F>(static_cast<F&&>(f)); }
struct Counter {
    struct Bump {
        Counter& c;
        Bump(Counter& c) : c(c) {}
        void operator()() { c.n += 5; }
    };
    int n = 1;
    ~Counter() {}
    int run() {
        { auto g = guard(Bump(*this)); n *= 3; }
        return n;
    }
};
int main() { Counter c; return c.run(); }
"#,
    );
}

#[test]
fn bit_fields_promote_bind_temporaries_and_skip_padding() {
    same(
        "bit_field_rules",
        r#"
struct S {
    unsigned a : 3;
    unsigned b : 5;
    unsigned : 4;
    unsigned c : 4;
};
int read(const unsigned& r) { return (int)r; }
int main() {
    S s{5, 17, 9};
    int r = read(s.b);
    int promoted = s.a < -1;
    int negated = -s.a < 0;
    return r + promoted * 100 + negated * 50 + s.c * 2;
}
"#,
    );
}

#[test]
fn const_locals_hold_converted_values_and_constant_p_does_not_evaluate() {
    same(
        "const_locals_converted",
        r#"
int main() {
    const unsigned char n = 258;
    char a[n];
    const bool b = 7;
    int x[b + 1];
    int k = 1;
    int c = __builtin_constant_p(++k);
    return (int)sizeof(a) * 10 + (int)(sizeof(x) / sizeof(int)) + k * 100 + c;
}
"#,
    );
}

#[test]
fn zero_width_bit_fields_in_classes_with_constructors_and_destructors() {
    same(
        "zero_width_bit_fields",
        r#"
struct Tally {
    int* n;
    ~Tally() { *n += 1; }
};
struct S {
    unsigned a : 3;
    unsigned : 0;
    unsigned b : 4;
    Tally t;
    S(int* n) : a(5), b(9), t{n} {}
};
int main() {
    int n = 0;
    int v;
    {
        S s(&n);
        v = s.a * 16 + s.b;
    }
    return v + n * 100;
}
"#,
    );
}

#[test]
fn over_wide_and_bool_bit_fields_promote_by_their_types_values() {
    same(
        "over_wide_bit_fields",
        r#"
struct S {
    unsigned char a : 32;
    bool b : 1;
    unsigned long long c : 40;
};
int main() {
    S s{};
    s.a = 5;
    s.b = true;
    s.c = 3;
    int narrow = s.a < -1;
    int flag = -s.b < 0;
    int wide = s.c < 0;
    return narrow * 100 + flag * 10 + wide + (int)sizeof(s.a + 0);
}
"#,
    );
}

#[test]
fn constraints_choose_partial_specializations() {
    same(
        "constraints",
        r#"
template <class T, class U> struct same { static constexpr bool value = false; };
template <class T> struct same<T, T> { static constexpr bool value = true; };
template <class T> constexpr bool is_int = same<T, int>::value || same<T, const int>::value;
template <class T, T v> struct constant { static constexpr T value = v; };
template <class T> concept Constant = is_int<decltype(T::value)>;
template <class T> concept Small = sizeof(T) < 4;
template <class T> concept Either = Small<T> || (Constant<T> && !Small<T>);
template <class T> constexpr int M = 7;
template <class T> requires Constant<T> constexpr int M<T> = T::value;
template <class T> struct Kind { static constexpr int value = 1; };
template <class T> requires(Small<T>) struct Kind<T> { static constexpr int value = 2; };
int main() {
    using C = constant<int, 3>;
    return M<long> + M<C> * 10 + Kind<char>::value * 100 + Kind<long>::value
        + (int)Constant<C> + (int)Either<long> * 2 + (int)Either<C> * 4 + (int)Either<char> * 8;
}
"#,
    );
}

#[test]
fn constraints_choose_function_overloads() {
    same(
        "constrained_overloads",
        r#"
template <class T, class U> struct same { static constexpr bool value = false; };
template <class T> struct same<T, T> { static constexpr bool value = true; };
template <class T> T&& declval() noexcept;
template <class T> concept pointer = requires(T t) { *t; } && sizeof(T) == 8;
template <class A, class B> concept convertible = same<A, B>::value || same<A&&, const B&>::value;
struct fn {
    template <class T> requires(!pointer<T>) int operator()(T v) const { return 1; }
    template <class T> requires pointer<T> && (!same<T, void*>::value) int operator()(T v) const { return 10 + (int)sizeof(*v); }
};
inline constexpr fn pick{};
int main() {
    int x = 0;
    char c = 0;
    return pick(3) + pick(&x) + pick(&c) * 2
        + (int)same<decltype(declval<int (&)()>()()), int>::value * 7 + (int)convertible<int&&, int&&> * 3;
}
"#,
    );
}

#[test]
fn constraints_with_defaults_packs_and_logical_arguments() {
    same(
        "constraint_details",
        r#"
template <bool B> concept Truth = B;
template <class T, bool B = false> concept Defaulted = B;
template <class... Ts> concept None = sizeof...(Ts) == 0;
template <class T> constexpr int P = 1;
template <class T> requires Truth<true && true> constexpr int P<T*> = 2;
template <class T> requires(Truth<false || false>) constexpr int P<T&> = 3;
template <class T, class U> struct same { static constexpr bool value = false; };
template <class T> struct same<T, T> { static constexpr bool value = true; };
int main() {
    int r = P<int*> + P<int&> * 10 + (int)Defaulted<int> * 100 + (int)Defaulted<int, true> * 2
        + (int)None<> * 4 + (int)None<int, char> * 8;
    r += (int)same<decltype(Truth<true>), bool>::value * 11;
    return r;
}
"#,
    );
}

#[test]
fn class_objects_converted_by_conversion_functions() {
    same(
        "conversion_functions",
        r#"
template <typename T> class Strict {
  public:
    template <typename Src> constexpr Strict(Src v) : value_(static_cast<T>(v)) {}
    template <typename Dst> constexpr operator Dst() const { return static_cast<Dst>(value_ + 1); }
  private:
    T value_;
};
struct Flag {
    int on;
    explicit operator bool() const { return on != 0; }
    operator long() const { return on * 100; }
};
struct Holder {
    unsigned long n;
    Holder(Strict<unsigned long> count) : n(count) {}
};
int main() {
    Holder h(41);
    Strict<int> s = 6;
    int i = s;
    char c = s;
    Flag f{1};
    Flag z{0};
    long l = z;
    int r = (int)h.n + i + c + (int)l;
    if (f) r += 3;
    if (z) r += 50;
    return r;
}
"#,
    );
}

#[test]
fn if_with_an_init_statement() {
    same(
        "if_init",
        r#"
struct Counter {
    int* hits;
    Counter(int* h) : hits(h) {}
    ~Counter() { *hits += 100; }
    int value() const { return *hits + 1; }
};
int main() {
    int hits = 0;
    int r = 0;
    if (int n = 3; n > 2) r += n;
    if (Counter c(&hits); c.value() > 5) r += 1000; else r += c.value();
    if (int k = r * 2; k == 0) r = 0; else if (k > 100) r -= 1; else r += k;
    return r + hits;
}
"#,
    );
}

#[test]
fn conversion_functions_chosen_and_run_where_cpp_runs_them() {
    same(
        "conversion_choice",
        r#"
struct Both1 {
    operator int() const { return 1; }
    operator int() { return 2; }
};
struct Both2 {
    operator int() { return 3; }
    operator int() const { return 4; }
};
struct Qualified {
    operator int() & { return 5; }
    operator int() && { return 6; }
};
struct Base {
    virtual operator int() const { return 7; }
};
struct Derived : Base {
    operator int() const override { return 8; }
};
struct Ref {
    int x;
    operator int&() { return x; }
};
struct Countdown {
    int* n;
    operator bool() const { return --*n > 0; }
};
int main() {
    Both1 a;
    const Both1 ca{};
    Both2 b;
    const Both2 cb{};
    Qualified q;
    Derived d;
    const Base& base = d;
    Ref r{1};
    int& alias = r;
    alias = 4;
    int calls = 3;
    Countdown down{&calls};
    int loops = 0;
    for (; down;) loops += 1;
    int skipped = 5;
    Countdown never{&skipped};
    bool f = false && never;
    bool t = true || never;
    int x = a, y = ca, z = b, w = cb, u = q, v = Qualified{}, k = base;
    return x + y * 2 + z * 3 + w * 4 + u + v + k + r.x * 10 + loops * 20 + skipped * 30 + f + t;
}
"#,
    );
}

#[test]
fn delegating_constructors() {
    same(
        "delegating",
        r#"
struct Base {
    virtual int kind() const { return 1; }
};
struct Span : Base {
    int* d;
    unsigned long n;
    int calls = 0;
    Span(int* d, unsigned long n) : d(d), n(n) { calls += 1; }
    template <unsigned long N> Span(int (&a)[N]) : Span(a, N) { calls += 10; }
    Span() : Span(nullptr, 0) {}
    int kind() const override { return 2; }
};
int main() {
    [[maybe_unused]] int a[4] = {1, 2, 3, 4};
    [[maybe_unused, gnu::unused]] unsigned long unused = sizeof(a);
    Span s(a);
    Span e;
    const Base& b = s;
    return (int)s.n + s.d[2] + s.calls + (int)e.n + e.calls + b.kind();
}
"#,
    );
}

#[test]
fn auto_results_deduced_from_locals_and_branches_kept() {
    same(
        "auto_results_lowered",
        r#"
int total = 100;
auto sum(int a, int b) {
    int total = a + b;
    return total;
}
const auto* keep(int* p) { return p; }
auto identity(int p) -> decltype(p) { return p; }
template <bool B> auto pick(int x) {
    if constexpr (B) {
        return x * 2;
    } else {
        return (char)x;
    }
}
auto nothing(int* p) { *p += 1; }
int which(const int*) { return 1; }
int which(int*) { return 2; }
int kind(int&) { return 10; }
int kind(int&&) { return 20; }
template <class T> struct Box {
    T v;
    Box(T v) : v(v) {}
};
int main() {
    int x = 4;
    const int* k = keep(&x);
    int i = identity(x);
    i += 1;
    nothing(&x);
    Box a(5);
    Box b(a);
    Box<int> c = b;
    return sum(2, 3) + *k + i + pick<true>(3) + (int)sizeof(pick<false>(3)) + c.v + total / 100
        + which(keep(&x)) + kind(identity(x));
}
"#,
    );
}

#[test]
fn class_template_arguments_deduced_from_guides_and_constructors() {
    same(
        "class_deduction",
        r#"
template <class T> struct remove_ref { typedef T type; };
template <class T> struct remove_ref<T&> { typedef T type; };
template <class T> T&& declval();
template <class T> struct span {
    T* d;
    unsigned long n;
    template <class It> span(It first, unsigned long count) : d(first), n(count) {}
    T& operator[](unsigned long i) const { return d[i]; }
};
template <class It, class E>
span(It, E) -> span<typename remove_ref<decltype(*declval<It&>())>::type>;
template <class A, class B> struct pair {
    A a;
    B b;
    pair(A x, B y) : a(x), b(y) {}
};
int main() {
    int values[3] = {4, 5, 6};
    int* p = values;
    auto s = span(p, 3);
    auto q = pair(1, 'c');
    auto r = pair{2L, s[2]};
    pair t(3, 4u);
    span u{p + 1, 2};
    return (int)s.n + s[1] + q.b + (int)r.a * r.b + t.a * (int)t.b + u[1];
}
"#,
    );
}

#[test]
fn parameters_in_trailing_return_types_and_auto_results() {
    same(
        "auto_results",
        r#"
template <class T> T* address(T* p) { return p; }
template <class P> auto to_address(const P& p) -> decltype(address(p)) { return address(p); }
template <class T> constexpr auto twice(T v) { return v * 2; }
struct Box {
    int v;
    const auto& ref() const { return v; }
    auto& mut() { return v; }
};
template <class T> auto&& forward_it(T&& t) { return static_cast<T&&>(t); }
int main() {
    int x = 3;
    int* q = &x;
    Box b{7};
    b.mut() += 1;
    int& same = forward_it(x);
    same += 10;
    return *to_address(q) + twice(5) + b.ref() + (int)sizeof(twice('a'));
}
"#,
    );
}

#[test]
fn requires_expressions_check_their_requirements() {
    same(
        "requires_expressions",
        r#"
template <class T, class U> struct same { static constexpr bool value = false; };
template <class T> struct same<T, T> { static constexpr bool value = true; };
template <class T, class U> concept same_as = same<T, U>::value;
struct Small { int allocate(int n) { return n; } };
struct Big {
    int allocate(int n) { return n; }
    long allocate_at_least(int n) { return n * 2; }
    using size_type = unsigned;
};
template <class A> long get(A& a, int n) {
    if constexpr (requires { a.allocate_at_least(n); }) {
        return a.allocate_at_least(n);
    } else {
        return a.allocate(n);
    }
}
template <class T> concept Sized = requires { typename T::size_type; };
template <class T> concept Adds = requires (T a, const T& b) { a + b; { a + b } -> same_as<T>; };
template <class T> concept Nested = requires { requires sizeof(T) > 2; };
template <class T> int pick(T) { return 1; }
template <class T> requires requires (T t) { t.allocate_at_least(1); } int pick(T) { return 2; }
int main() {
    Small s;
    Big b;
    long r = get(s, 3) + get(b, 5) * 10;
    r += (int)Sized<Big> * 100 + (int)Sized<Small> * 200;
    r += (int)Adds<int> * 1000 + (int)Adds<Small> * 2000;
    r += (int)Nested<int> * 4000 + (int)Nested<char> * 8000;
    r += pick(s) * 10000 + pick(b) * 30000;
    return (int)(r % 251);
}
"#,
    );
}

#[test]
fn rvalue_conversions_and_less_than_in_constraints() {
    same(
        "review_cases",
        r#"
struct Defaults { int a = 7; int b; int c = a * 2; };
struct Moving { operator int() && { return 20; } };
struct Reading { operator int() const & { return 300; } };
template <class T> int take(T, int n) { return n; }
template <class T> concept Negative = T::value < 0 || true;
struct Pos { static constexpr int value = 1; };
template <class T> int neg() { return 1; }
template <class T> requires Negative<T> int neg() { return 4000; }
int main() {
    Defaults d{};
    Defaults e{1, 2};
    int r = d.a + d.b + d.c + e.c * 3 + e.b;
    r += take(0, Moving{});
    r += take(0, Reading{});
    r += neg<Pos>();
    return r % 251;
}
"#,
    );
}

#[test]
fn globals_initialized_when_the_program_starts() {
    same(
        "global_initializers",
        r#"
typedef unsigned int SkColor;
constexpr SkColor SkColorSetRGB(unsigned r, unsigned g, unsigned b) { return (0xFFu << 24) | (r << 16) | (g << 8) | b; }
struct ColorInfo {
    constexpr ColorInfo(int id, SkColor color, int label_id) : id(id), color(color), label_id(label_id) {}
    int id;
    SkColor color;
    int label_id;
};
inline constexpr ColorInfo kSelectedColorsInfo[] = {
    ColorInfo(1, SkColorSetRGB(239, 235, 233), 100),
    ColorInfo(2, SkColorSetRGB(120, 127, 145), 101),
    ColorInfo(3, SkColorSetRGB(55, 71, 79), 102),
};
struct Defaults { int a = 7; int b; };
Defaults d{};
int counter = 0;
int next() { return ++counter * 10; }
int first = next();
int second = next();
const char* name = "colors";
struct Built { int v; Built(int x) : v(x + first) {} };
Built built(5);
int main() {
    int r = 0;
    for (ColorInfo c : kSelectedColorsInfo) r += c.id * (int)(c.color & 0xFF) + c.label_id;
    r += d.a + first + second * 2 + name[1] + built.v;
    return r % 251;
}
"#,
    );
}

#[test]
fn requires_expressions_scoped_and_failed_parameters() {
    same(
        "requires_scoping",
        r#"
constexpr int global = 1;
template <class A, class B> struct Pair { A first; B second; };
template <class T> concept UsesGlobal = requires { global + 1; };
template <class T> concept Outer = requires(T global) { requires UsesGlobal<T>; };
template <class T> concept HasPair = requires(Pair<int, T> p) { p.first; };
struct Empty {};
struct NoMissing {};
struct WithMissing { using missing = int; };
template <class T> int f() {
    if constexpr (requires(typename T::missing x) { x; }) return 1; else return 2;
}
int destroyed = 0;
struct Tmp { int v = 3; ~Tmp() { ++destroyed; } operator int() const { return v; } };
struct S { int a; int n = Tmp{}; int m = Tmp{} + 1; int k = static_cast<int>(Tmp{}) * 2; };
int main() {
    S s{5};
    int r = (int)Outer<Empty> + 2 * (int)HasPair<int> + 4 * f<NoMissing>() + 16 * f<WithMissing>();
    r += 100 * destroyed + s.n + s.m + s.k;
    return r % 251;
}
"#,
    );
}

#[test]
fn globals_initialized_in_cpp_order() {
    same(
        "global_order",
        r#"
extern int* p;
int x = *p;
int n = 7;
int* p = &n;
int counter = 0;
int next() { return ++counter; }
int unused = next();
int used = next();
template <class T, class U> int f() { return 7; }
int a[] = {f<int, int>(), 2,};
char text[] = "\x41\101\n";
const char wide[] = "é";
int main() {
    return x + used * 10 + (int)(sizeof(a) / sizeof(int)) * 100 + (int)sizeof(text) * 1000 + (int)sizeof(wide) * 10000 + a[0];
}
"#,
    );
}

#[test]
fn lambdas_capture_and_call() {
    same(
        "lambdas",
        r#"
int sum() { return 0; }
template <class... T> int sum(int a, T... r) { return a + sum(r...); }
template <class If, class Else, class... Args>
void if_else(bool c, If i, Else e, Args&&... args) {
    if (c) i(static_cast<Args&&>(args)...); else e(static_cast<Args&&>(args)...);
}
template <class F> struct Guard { F f; ~Guard() { f(); } };
template <class F> Guard<F> make_guard(F f) { return Guard<F>{f}; }
struct V {
    int n = 0;
    int slow = 0;
    template <class... A> void add(A&&... a) {
        if_else(
            n < 4,
            [](V& self, A&&... x) static { self.n += sum(x...); },
            [](V& self, A&&... x) static {
                self.slow += 1;
                auto g = make_guard([&] { self.n += 100; });
                self.n += sum(x...);
            },
            *this, static_cast<A&&>(a)...);
    }
};
template <class F> int twice(F f) { return f(1) + f(2); }
int main() {
    int a = 1, b = 2;
    auto add = [a, &b](int x) { b += x; return a + x; };
    int r = add(3);
    auto counter = [k = 5]() mutable { return ++k; };
    counter();
    r += counter();
    [&] { r += a * 10; }();
    r += twice([=](int x) -> int { return x * a + b; });
    V v;
    v.add(1);
    v.add(2, 3);
    v.add(4);
    return r + b + v.n + v.slow * 7;
}
"#,
    );
}

/// Clang's saturating built-ins, which g++ lacks: checked against the
/// bounds they stop at.
#[test]
fn saturating_arithmetic_builtins() {
    let source = r#"
template <class T> T add(T x, T y) { return __builtin_elementwise_add_sat(x, y); }
template <class T> T sub(T x, T y) { return __builtin_elementwise_sub_sat(x, y); }
int main() {
    const int max = 2147483647, min = -2147483647 - 1;
    const __int128 top = (__int128)(((unsigned __int128)1 << 127) - 1);
    return (add(max, 1) == max) + 2 * (add(min, -1) == min) + 4 * (sub(min, 1) == min)
        + 8 * (sub(max, -1) == max) + 16 * (add(4294967295u, 1u) == 4294967295u)
        + 32 * (sub(5u, 10u) == 0u) + 64 * (add(3, 4) == 7) + 128 * (sub(-3, 4) == -7)
        + 256 * (add(max, min) == -1) + 512 * (sub(-1, max) == min)
        + 1024 * (add((unsigned __int128)-1, (unsigned __int128)1) == (unsigned __int128)-1)
        + 2048 * (add(top, (__int128)1) == top);
}
"#;
    assert_eq!(evaluated(source), Ok(4095));
}

#[test]
fn hidden_friends_decltype_specializations_and_qualified_arrays() {
    same(
        "join_overloads",
        r#"
template <class T> T&& declval();
namespace n {
template <class T> struct Iter {
    T* p;
    friend long operator-(const Iter& a, const Iter& b) { return a.p - b.p; }
    friend bool operator==(const Iter& a, const Iter& b) { return a.p == b.p; }
};
}
template <class T, class = void> struct has_arrow { static constexpr int value = 1; };
template <class T> struct has_arrow<T, decltype((void)declval<T>().operator->())> {
    static constexpr int value = 2;
};
struct Arrow { int* operator->() const { return nullptr; } };
template <class T, class U>
constexpr bool qualifies = __is_convertible(T (*)[], U (*)[]);
struct Counted {
    int v;
    static inline int copies = 0;
    Counted(int x) : v(x) {}
    Counted(const Counted&) = default;
};
int take(const Counted& c) { return c.v; }
int main() {
    int a[4] = {1, 2, 3, 4};
    n::Iter<int> b{a}, e{a + 4};
    int r = (int)(e - b) + (b == b) * 10;
    r += has_arrow<int>::value * 100 + has_arrow<Arrow>::value * 1000;
    r += qualifies<int, const int> * 10000 + qualifies<const int, int> * 20000;
    Counted c{7};
    Counted d = c;
    r += take(5) + d.v;
    return r % 251;
}
"#,
    );
}

#[test]
fn lambdas_as_distinct_types_and_their_captures() {
    same(
        "lambda_kinds",
        r#"
template <class F> int run(F f) { return f(); }
int copies = 0;
struct C { C() {} C(const C&) { ++copies; } int v = 4; };
int counter() { static int s = 3; auto g = [=] { return ++s; }; g(); return s; }
struct W { operator int() const { return 3; } };
template <int N> struct Box { int n = N; };
int n0 = 1;
int bounded[] = {n0 < 2, 3 > 2};
namespace q { template <class A, class B> int f2() { return 1; } }
using q::f2;
int called[] = {f2<int, int>()};
int main() {
    int r = run([] { return 1; }) + 10 * run([] { return 2; });
    C c;
    int x = 5;
    r += [=] { C c; int x = 2; return x + c.v; }() * 100;
    auto sized = [=] { return (int)sizeof(c) + (int)sizeof x; };
    r += (int)sizeof(sized) * 20 + sized();
    char e[] = "\u00e9";
    r += (int)sizeof(e) * 30 + (unsigned char)e[1];
    r += copies * 1000 + counter() * 7;
    W w;
    int n = 4;
    r += n << (n = 1, w);
    int a[] = {n < 2, 3 > 2};
    r += (int)(sizeof(a) / sizeof(int)) * 3;
    r += (int)(sizeof(bounded) / sizeof(int)) * 5 + (int)(sizeof(called) / sizeof(int)) * 9;
    int p = 6, q = 7;
    r += [=] { return p * q; }() + [=] { { int x = 1; (void)x; } return x; }();
    r += [=](long x) { return (int)sizeof(x) + (int)x; }(2) * 11;
    r += [=] { alignas(8) C c; Box<2> x; return c.v + x.n; }() * 13 + copies * 17;
    int arr[2] = {3, 4};
    r += [=] { int s = 0; arr[0] * p; n < 2 * q; for (int k : arr) s += k; if (int t = s; t > 0) s += t; return s + p; }();
    C grid[1][2];
    bool flag = true;
    int before = copies;
    r += [=] {
        int c = 2;
        using T = int;
        T x = 3;
        [[maybe_unused]] C arr2;
        auto y = f2<int, int>();
        int z(4), w{5};
        if (int m = flag ? 1 : 2; m > 0) z += m;
        return c + x + y + z + w + grid[0][1].v + [](int c) { return c; }(1);
    }() * 3;
    r += (copies - before) * 19;
    int xs = 3;
    r += [=] { { using T = int; (void)sizeof(T); } int T = 2; T * xs; return [=](int C) { C * xs; return C + xs; }(T) + xs; }();
    // An enclosing block's alias declares in a nested lambda: no copy of `c`.
    int before2 = copies;
    r += [=] { using T = int; return [=] { T c = 1; return c; }(); }() * 29;
    r += (copies - before2) * 23;
    // A nested lambda's init-capture is a variable, not the enclosing alias.
    r += [=] { using T = int; return [=, T = 2] { T * xs; return T + xs; }(); }() * 31;
    return (r + x) % 251;
}
"#,
    );
}

/// Two specializations of one function template, for classes in different
/// inline namespaces, capture a scalar local of different types by
/// reference: each specialization's closure holds its own member type and
/// the lambda's writes reach the captured variable.
#[test]
fn lambdas_in_inline_namespace_specializations_capture_their_own_variables() {
    same(
        "lambda_inline_namespace_captures",
        r#"
namespace N {
inline namespace I { struct Tag { using T = int; }; }
inline namespace J { struct Tag { using T = long long; }; }
template <class X> int bump(int seed) {
    typename X::T v = seed;
    auto add = [&v](int d) { v += d; };
    add(2);
    auto scale = [&v](int m) { v *= m; };
    scale(3);
    return (int)v;
}
}
int main() {
    int a = N::bump<N::I::Tag>(4);
    int b = N::bump<N::J::Tag>(4);
    return a + b * 10;
}
"#,
    );
}

#[test]
fn static_members_defined_outside_their_class() {
    same(
        "static_members",
        r#"
struct A {
    static int n;
    static int zeroed;
    static const int k[];
    static int bump() { return ++n; }
};
namespace ns { extern int x; }
int A::n = 4;
int A::zeroed;
const int A::k[] = {1, 2, 3};
int ns::x = 6;
int main() {
    A::bump();
    return A::n * 10 + A::zeroed + A::k[2] + (int)(sizeof(A::k) / sizeof(int)) * 100 + ns::x;
}
"#,
    );
}

#[test]
fn arrays_from_adjacent_string_literals() {
    same(
        "adjacent_strings",
        r##"
const char kTemplate[] =
    "// one\n"
    "\n"
    "#include "
    "\"a.h\"\n"
    "end";
int main() {
    char local[] = "ab" "cd";
    int sum = 0;
    for (char c : kTemplate) sum += c;
    return (sum + (int)sizeof(kTemplate) * 3 + local[3] + (int)sizeof(local)) % 251;
}
"##,
    );
}

#[test]
fn pointers_to_derived_classes_deduce_their_bases_arguments() {
    same(
        "pointer_to_derived_deduction",
        r#"
template <class T> struct Base { T value; };
template <class T, class B = Base<T>> struct Impl : B {};
template <class T> T get(Base<T> volatile* b) { return b->value * 2; }
template <class T> T get(Base<T>* b) { return b->value; }
int main() {
    Impl<int> i;
    i.value = 21;
    volatile Impl<int>* v = &i;
    return get(&i) + get(v) * 10;
}
"#,
    );
}

#[test]
fn qualification_breaks_ties_only_between_references_and_pointers() {
    same(
        "qualification_tie_break",
        r#"
template <class T> int f(T) { return 1; }
int f(const int&) { return 2; }
int g(const int&) { return 3; }
int g(int&) { return 4; }
template <class T> int h(T*) { return 5; }
int h(const int*) { return 6; }
int main() {
    int i = 0;
    const int c = 0;
    return f(i) + g(i) * 10 + g(c) * 100 + h(&i) * 1000 % 251;
}
"#,
    );
}

#[test]
fn conversion_functions_feed_defaulted_copy_constructors() {
    same(
        "conversion_to_defaulted_copy",
        r#"
template <class C> struct View {
    struct assume_valid {};
    const C* data;
    int size;
    View(const View&) = default;
    View(typename View::assume_valid, const C* d, int n) : data(d), size(n) {}
};
struct Str {
    const char* p;
    int n;
    using view = View<char>;
    operator view() const { return view(typename view::assume_valid(), p, n); }
};
int measure(View<char> v) { return v.size * 10 + v.data[1]; }
int main() {
    Str s{"abc", 3};
    return measure(s) % 251;
}
"#,
    );
}

#[test]
fn an_alias_names_what_its_own_name_meant_before_it() {
    // Clang takes this; GCC calls it a change of meaning, so the result
    // is worked out by hand.
    let source = r#"
struct Error { int c; };
struct Reader {
    using Error = Error;
    Error e;
    int get() const { return e.c; }
};
int main() { Reader r; r.e.c = 7; return r.get(); }
"#;
    assert_eq!(evaluated(source), Ok(7));
}

#[test]
fn braced_lists_pass_as_arguments() {
    same(
        "braced_list_arguments",
        r#"
namespace std {
typedef decltype(sizeof(0)) size_t;
template <class E> class initializer_list {
    const E* b;
    size_t n;
    constexpr initializer_list(const E* b, size_t n) : b(b), n(n) {}
public:
    constexpr initializer_list() : b(nullptr), n(0) {}
    constexpr size_t size() const { return n; }
    constexpr const E* begin() const { return b; }
    constexpr const E* end() const { return b + n; }
};
}
template <unsigned long... I> struct seq {};
template <unsigned long N> struct counted { int items[N]; };
template <unsigned long... I> using indices = seq<I...>;
template <class T, unsigned long N, unsigned long... I>
counted<N> collect(T (&&a)[N], indices<I...>) { return {{(int)a[I]...}}; }
template <class T, unsigned long N> int count(T (&&a)[N]) {
    return (int)N * 10 + collect(static_cast<T(&&)[N]>(a), seq<0, 1>()).items[1];
}
struct P { int a, b; };
struct Q { int v; Q(int x, int y) : v(x * y) {} };
struct L {
    int v;
    L(int x, int y) : v(x + y) {}
    L(std::initializer_list<int> l) : v((int)l.size() * 100) {}
};
int sum(std::initializer_list<int> l) { int s = 0; for (int x : l) s += x; return s; }
int pa(P p) { return p.a * 10 + p.b; }
int qa(const Q& q) { return q.v; }
int la(L l) { return l.v; }
int main() {
    return (count<int>({4, 5, 6}) + count({7, 8}) * 3 + sum({1, 2, 3}) + sum({}) * 5
            + pa({1, 2}) * 7 + qa({2, 3}) * 11 + la({1, 2}) + la(L(1, 2)) * 13) % 251;
}
"#,
    );
}

#[test]
fn lambdas_capture_this() {
    same(
        "lambdas_capture_this",
        r#"
struct C {
    int v = 3;
    int add(int x) { return v + x; }
    int run() {
        auto f = [this](int k) { return v * k + add(1) + this->v; };
        auto g = [=, this]() { return v + 100; };
        auto h = [&]() { return add(v) * 1000; };
        auto n = [this]() { return [this]() { return v * 10000; }(); };
        int local = 5;
        auto m = [this, local]() { v += local; };
        m();
        return f(2) + g() + h() + n() + v;
    }
};
int main() { C c; return c.run() % 251; }
"#,
    );
}

#[test]
fn braced_list_arguments_choose_as_list_initialization_does() {
    same(
        "braced_list_choice",
        r#"
namespace std {
typedef decltype(sizeof(0)) size_t;
template <class E> class initializer_list {
    const E* b;
    size_t n;
    constexpr initializer_list(const E* b, size_t n) : b(b), n(n) {}
public:
    constexpr initializer_list() : b(nullptr), n(0) {}
    constexpr size_t size() const { return n; }
    constexpr const E* begin() const { return b; }
    constexpr const E* end() const { return b + n; }
};
}
int pick(int&) { return 1; }
int pick(const int&) { return 2; }
int first(int) { return 3; }
int first(std::initializer_list<int>) { return 4; }
int second(std::initializer_list<int>) { return 5; }
int second(int) { return 6; }
struct OnlyList { int n; OnlyList(std::initializer_list<int> l) : n((int)l.size()) {} };
int take(OnlyList o) { return o.n; }
struct One { int x; };
struct Two { int a, b; };
int arity(One) { return 7; }
int arity(Two) { return 8; }
struct Both {
    int v;
    Both(int a, int b) : v(a * b) {}
    Both(std::initializer_list<int> l) : v((int)l.size() * 100) {}
};
template <class... A> int make(A... a) { return Both{a...}.v; }
int counter = 0;
int next() { return ++counter; }
template <int... I> int ordered() {
    int x = 1;
    int a[]{++x, (x += I)...};
    int b[]{next(), (I + next())...};
    return a[0] * 1000 + a[1] * 100 + b[0] * 10 + b[1];
}
struct C {
    int v = 2;
    int run() {
        auto unused = [=] { return 1; };
        auto used = [=] { return v; };
        return (int)sizeof(unused) * 10 + (int)sizeof(used) + used();
    }
};
int main() {
    int x = 0;
    int r = pick({x}) + first({1}) * 2 + second({1}) * 3 + take({1, 2}) * 5;
    r += arity({1, 2}) * 7 + make(2, 3) + ordered<2>() + C().run() * 11;
    return r % 251;
}
"#,
    );
}

#[test]
fn a_trait_that_reaches_itself_fails_to_substitute() {
    // The trait's `decltype` asks for the operator whose constraint asks
    // for the trait: incomplete there, so that candidate drops out.
    same(
        "trait_reaching_itself",
        r#"
template <class T> T&& declval();
template <bool B, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
struct Stream { int n = 0; };
Stream& operator<<(Stream& s, int v) { s.n += v; return s; }
template <class T, class = void> struct Shifts { static constexpr bool value = false; };
template <class T> struct Shifts<T, decltype(void(declval<Stream&>() << declval<const T&>()))> { static constexpr bool value = true; };
struct Point { int x; };
template <class T, class = typename enable_if<!Shifts<T>::value>::type>
Stream& operator<<(Stream& s, const T& t) { s.n += 100; return s; }
int main() { Stream s; s << 3; s << Point{1}; return s.n; }
"#,
    );
}

#[test]
fn a_class_from_a_list_of_its_own_type_takes_its_list_constructor() {
    // By value, an initializer-list constructor takes the list before
    // the item is copied; a reference binds the item itself.
    same(
        "own_type_list_constructor",
        r#"
namespace std {
typedef decltype(sizeof(0)) size_t;
template <class E> class initializer_list {
    const E* b;
    size_t n;
    constexpr initializer_list(const E* b, size_t n) : b(b), n(n) {}
public:
    constexpr initializer_list() : b(nullptr), n(0) {}
    constexpr size_t size() const { return n; }
};
}
struct C {
    int n;
    C() : n(1) {}
    C(const C& o) : n(o.n + 10) {}
    C(std::initializer_list<C> l) : n(9 + (int)l.size() * 0) {}
};
struct D { int n; D() : n(2) {} D(const D& o) : n(o.n + 20) {} };
int take(C c) { return c.n; }
int bind(const C& c) { return c.n; }
int copy(D d) { return d.n; }
int main() { C c; D d; return take({c}) * 10 + bind({c}) + copy({d}); }
"#,
    );
}

#[test]
fn a_pack_expanded_in_braces_keeps_its_items_categories_and_order() {
    // Each expanded item initializes its element before the next runs,
    // an lvalue binding a constructor's reference.
    same(
        "expanded_items_bind",
        r#"
struct Box { int n; Box(int& x) : n(++x) {} };
struct Pick { int n; Pick(int&) : n(1) {} Pick(const int&) : n(2) {} };
template <class... T> int run(T&... x) {
    Box a[]{x..., x...};
    Pick p[]{x...};
    return a[0].n * 1000 + a[1].n * 100 + a[2].n * 10 + a[3].n + p[0].n * 7;
}
int main() { int a = 1, b = 5; int r = run(a, b); return (r + a * 7 + b) % 251; }
"#,
    );
}

#[test]
fn an_ellipsis_is_worse_than_a_braced_list_conversion() {
    same(
        "ellipsis_after_braced",
        r#"
int f(int) { return 1; }
int f(...) { return 2; }
int g(...) { return 3; }
int g(int) { return 4; }
int main() { return f({1}) * 10 + g({1}); }
"#,
    );
}

#[test]
fn lambdas_reach_members_named_with_their_class_or_unevaluated() {
    same(
        "lambda_qualified_members",
        r#"
struct C {
    int v = 3;
    int f() { return v * 2; }
    int run() {
        auto a = [=] { return C::v; };
        auto b = [=] { return C::f(); };
        auto c = [=] { return (int)sizeof(v); };
        auto d = [] { return (int)sizeof(v); };
        auto e = [=] { return [=] { return (int)sizeof(v) + C::v; }(); };
        return a() + b() * 10 + c() * 100 + d() * 1000 + e() * 3 + (int)sizeof(c);
    }
};
int main() { return C().run() % 251; }
"#,
    );
}

#[test]
fn a_specialization_named_while_chosen_is_one_class() {
    // Both names of the incomplete specialization are the same type.
    same(
        "specialization_one_identity",
        r#"
template <class T, class U> struct same { static constexpr bool value = false; };
template <class T> struct same<T, T> { static constexpr bool value = true; };
template <class T> struct X { static constexpr int value = 1; };
template <class T> requires same<X<T>*, X<T>*>::value
struct X<T> { static constexpr int value = 2; };
int main() { return X<int>::value; }
"#,
    );
}

#[test]
fn a_specialization_completed_after_its_constraint_keeps_its_bases() {
    // The constraint deduces against the incomplete class, which has no
    // bases yet; once complete, its layout and conversions have them.
    same(
        "completed_specialization_bases",
        r#"
template <class T> struct Base { int n; };
template <class T> int probe(Base<T>*);
char probe(...);
template <class T> struct X : Base<T> {};
template <class T> requires (sizeof(probe((X<T>*)nullptr)) == 1)
struct X<T> : Base<T> { int m; };
int main() {
    X<int> x;
    x.n = 3;
    x.m = 4;
    Base<int>* b = &x;
    return (int)sizeof(X<int>) * 10 + b->n;
}
"#,
    );
}

#[test]
fn lambdas_capture_this_only_for_their_own_class_qualified_members() {
    same(
        "lambda_qualified_other_class",
        r#"
struct Other {
    static constexpr int v = 40;
    struct In { static constexpr int v = 9; };
};
struct B { int w = 5; };
struct C : B {
    int v = 3;
    int run() {
        auto o = [=] { return Other::v; };
        auto b = [=] { return B::w; };
        auto a = [=] { using A = C; return A::v; };
        auto t = [=] { typedef B T; return T::w; };
        // Aliases of another class: its static members need no object.
        auto u = [=] { using A = Other; return A::v; };
        auto d = [=] { typedef Other D; return D::v; };
        auto n = [=] { using A = Other; return A::In::v; };
        return o() + b() * 2 + (int)sizeof(o) * 100 + (int)(sizeof(b) == sizeof(void*)) * 1000
            + a() * 7 + t() * 11
            + u() + d() * 3 + n() * 5 + (int)(sizeof(u) + sizeof(d) + sizeof(n)) * 13;
    }
};
int main() { return C().run() % 251; }
"#,
    );
}

#[test]
fn temporaries_made_in_one_branch_of_a_conditional_die_only_if_it_ran() {
    // Chromium's `LOG(severity)`: the message, a temporary with a
    // destructor, is made only when the severity is on.
    same(
        "conditional_temporaries",
        r#"
int logged = 0;
int destroyed = 0;
struct Stream { int n = 0; };
Stream& operator<<(Stream& s, int v) { s.n += v; return s; }
struct LogMessage {
    Stream s;
    int severity;
    LogMessage(int severity) : severity(severity) {}
    virtual ~LogMessage() { logged += s.n * severity; ++destroyed; }
    Stream& stream() { return s; }
};
struct Voidify { void operator&(Stream&) {} };
bool on(int severity) { return severity >= 2; }
#define LOG(severity) !(on(severity)) ? (void)0 : Voidify() & LogMessage(severity).stream()
struct Tmp {
    int v;
    Tmp(int v) : v(v) {}
    ~Tmp() { destroyed += 100 * v; }
    int get() const { return v; }
};
int main() {
    LOG(1) << 5;
    LOG(3) << 7 << 1;
    for (int i = 0; i < 4; ++i) LOG(i) << i;
    int x = 0;
    x += x == 0 ? Tmp(2).get() : Tmp(3).get();
    x += x > 100 ? Tmp(4).get() : (x > 1 ? Tmp(5).get() : Tmp(6).get());
    x += x > 1 ? (x > 2 ? Tmp(7).get() + Tmp(8).get() : 0) : Tmp(9).get();
    return (logged + destroyed + x * 1000) % 251;
}
"#,
    );
}

#[test]
fn a_switch_whose_body_is_one_labeled_statement() {
    // Chromium's `CHECK_EQ`: `switch (0) case 0: default: if (...) ; else ...`.
    same(
        "switch_one_statement",
        r#"
int failures = 0;
struct Message { int code; };
Message m;
template <class F> Message* check_eq(int a, int b, F describe) {
    if (a == b) return nullptr;
    m.code = describe(a, b);
    return &m;
}
struct Fail { Fail(Message* m) { failures += m->code; } };
#define CHECK_EQ(a, b) \
    switch (0) case 0: default: \
        if (Message* const on_fail = check_eq((a), (b), [](int x, int y) { return x * 10 + y; }); !on_fail) \
            ; \
        else \
            (Fail)(on_fail)
int main() {
    int r = 0;
    CHECK_EQ(3, 3);
    CHECK_EQ(2, 4);
    for (int i = 0; i < 4; ++i)
        switch (i) case 1: case 3: r += i;
    switch (r) default: r *= 2;
    switch (r) case 100: r = 0;
    return r + failures;
}
"#,
    );
}

#[test]
fn virtual_bases_are_made_once_and_found_through_the_tag() {
    // A diamond: the complete object makes its virtual base once, its
    // bases' constructors run their own virtual functions, and pointers,
    // references and members reach the shared base.
    same(
        "virtual_bases",
        r#"
int trace = 0;
void note(int k) { trace = (trace * 7 + k) % 100003; }
struct V {
    int v;
    V() : v(1) { note(1); }
    V(int x) : v(x) { note(2); }
    virtual int get() { return v; }
    virtual ~V() { note(3); }
};
struct A : virtual V {
    int a = 10;
    A() : V(50) { note(get()); }
    int get() override { return v + a; }
    ~A() { note(4 + get()); }
};
struct B : virtual V {
    int b = 20;
    B() { note(5 + get()); }
    int both() { return v * 2 + b; }
    ~B() { note(6); }
};
struct C : A, B {
    int c = 30;
    C() : V(7) { note(get()); }
    ~C() { note(8); }
};
int f(V& r) { return r.get(); }
int g(B& b) { return b.both(); }
int h(V* p) { return p->v; }
int main() {
    int r = 0;
    {
        C c;
        r = f(c) + g(c) * 100 + c.v * 10000;
        c.v = 9;
        r += c.A::v + h(&c) + (int)(sizeof(C) / 8);
        B* b = &c;
        r += b->v * 3 + b->b;
    }
    {
        A a;
        r += f(a) * 2 + a.v;
    }
    {
        V* p = new C;
        r += p->get();
        delete p;
    }
    return (r + trace) % 251;
}
"#,
    );
}

#[test]
fn a_base_class_twice_calls_each_instances_own_overrider() {
    // A class that is a base twice, not virtually: each instance's
    // virtual functions are those of the bases on its own path, and a
    // class deriving from both overrides them in both.
    same(
        "repeated_bases",
        r#"
struct A {
    int n;
    A() : n(1) {}
    virtual int f() { return n; }
    virtual int g() { return 10 * n; }
    virtual ~A() {}
};
struct L : A { L() { n = 3; } int g() override { return 7 + n; } };
struct B : A { B() { n = 4; } int f() override { return 2 * n; } };
struct D : L, B { int d = 5; };
struct E : D { int f() override { return 100 + d; } };
int call_f(A* a) { return a->f(); }
int call_g(A* a) { return a->g(); }
int main() {
    D d;
    L* l = &d;
    B* b = &d;
    A* la = l;
    A* ba = b;
    int r = call_f(la) + call_g(la) * 3 + call_f(ba) * 5 + call_g(ba) * 7;
    E e;
    L* el = &e;
    B* eb = &e;
    r += call_f(el) * 11 + call_f(eb) * 13 + call_g(eb);
    return r % 251;
}
"#,
    );
}

#[test]
fn constructors_inherited_through_using_declarations() {
    // `using Base::Base;`: the base's constructors make the base, the
    // class's other bases and members are made as its default
    // constructor makes them, in order; one declared with the same
    // parameters hides the base's; a chain of them passes through; and
    // Chromium's `CheckNoreturnError` is made by a cast from a pointer.
    same(
        "inheriting_constructors",
        r#"
int trace = 0;
void note(int k) { trace = (trace * 13 + k) % 100003; }
struct Message { int severity; };
struct Error {
    Message* m;
    int extra;
    explicit Error(Message* m, int extra = 3) : m(m), extra(extra) { note(1 + m->severity); }
    Error(int a, int b) : m(nullptr), extra(a * b) { note(2); }
    virtual int code() { return extra + (m ? m->severity : 0); }
    virtual ~Error() { note(3); }
};
struct Fatal : Error {
  private:
    using Error::Error;
  public:
    int code() override { return 100 + Error::code(); }
    ~Fatal() override { note(4); }
};
struct Counter { int n = 7; Counter() { note(n); } ~Counter() { note(8); } };
struct First { int f; First() : f(9) { note(f); } };
struct Pair { int a, b; };
struct Base {
    int x;
    Base(int v) : x(v) { note(10 + v); }
    Base(Pair p) : x(p.a - p.b) { note(11); }
    Base(int v, int w) : x(v + w) { note(12); }
    template <class T> Base(T* p, T q) : x(*p + q) { note(13); }
};
struct Derived : First, Base {
    using Base::Base;
    Counter c;
    int y = 5;
    Derived(int v, int w) : Base(v * w) { note(14); }
};
struct Further : Derived {
    using Derived::Derived;
    int z = 6;
};
template <class T> struct Holder {
    T value;
    Holder(T v) : value(v) { note(15); }
    Holder(T a, T b) : value(a - b) {}
};
template <class T> struct Box : Holder<T> {
    using Holder<T>::Holder;
    T twice() { return this->value * 2; }
};
int use(Error* e) { return e->code(); }
int main() {
    int r = 0;
    Message m{4};
    {
        Fatal f = (Fatal)(&m);
        r += use(&f) + f.extra;
    }
    {
        Fatal* f = new Fatal(&m, 5);
        r += use(f) * 2;
        delete f;
    }
    {
        Derived d(3);
        r += d.x + d.y * 2 + d.c.n * 3 + d.f;
        Derived e(4, 5);
        r += e.x;
        Derived g(Pair{9, 2});
        r += g.x;
        int k = 20;
        Derived h(&k, 1);
        r += h.x;
    }
    {
        Further f(2);
        r += f.x + f.z + f.y + f.c.n;
        Further g(3, 4);
        r += g.x;
    }
    {
        Box<long> b(21L);
        Box<int> c(9, 4);
        r += (int)b.twice() + c.twice();
    }
    return (r + trace) % 251;
}
"#,
    );
}

#[test]
fn inherited_constructors_name_their_base_and_reach_virtual_bases() {
    // The base a using-declaration names, qualified or through an
    // alias; a constructor template with the parameters of an inherited
    // constructor hides nothing; a constructor inherited from a virtual
    // base is run by the complete object, and as a subobject not at all,
    // its arguments unevaluated.
    same(
        "inheriting_constructors_bases",
        r#"
int trace = 0;
void note(int k) { trace = (trace * 17 + k) % 100003; }
int ticks = 0;
int tick() { return ++ticks; }
namespace a { struct B { int n; B() : n(1) {} B(int x) : n(x + 100) {} }; }
namespace b { struct B { int n; B() : n(2) {} B(int x) : n(x + 200) {} }; }
struct Both : a::B, b::B { using b::B::B; };
struct Plain { int p; Plain() : p(3) {} Plain(int x) : p(x * 3) {} };
using Alias = Plain;
struct Aliased : Alias { using Alias::Alias; };
struct Templated : Plain {
    using Plain::Plain;
    template <class T> Templated(int x) : Plain(x + 1000) {}
};
struct A { int n; A() : n(1) { note(1); } A(int x) : n(x) { note(2 + x); } };
struct VB : virtual A { using A::A; int v = 4; };
struct VC : VB { using VB::VB; };
struct NoDefault { int m; NoDefault(int x) : m(x) { note(30); } };
struct ND1 : virtual NoDefault { using NoDefault::NoDefault; ND1() : NoDefault(0) {} };
struct ND2 : ND1 { using ND1::ND1; };
struct V { int w; V(int x) : w(x) { note(40 + x); } };
struct VB2 : virtual V { using V::V; int k = 6; };
struct VD : VB2 { VD() : V(1), VB2(tick()) { note(ticks); } };
struct Wide { int w; Wide(int x) : w(x * 2) {} explicit Wide(char* p) : w(*p) {} };
struct Converted : Wide { using Wide::Wide; };
struct Lower;
struct Upper { int u; Upper(int x) : u(x) {} Upper(const Lower& l); };
struct Lower : Upper { Lower(int x) : Upper(x * 4) {} };
Upper::Upper(const Lower& l) : u(l.u + 1) {}
struct Taker : Upper { using Upper::Upper; };
int consume(Converted c) { return c.w; }
int main() {
    int r = 0;
    Both both(7);
    r += both.a::B::n + both.b::B::n * 3;
    Aliased al(5);
    r += al.p;
    Templated tp(4);
    r += tp.p;
    VC c(7);
    r += c.n * 5 + c.v;
    VB vb(9);
    r += vb.n + vb.v;
    ND2 nd(8);
    r += nd.m * 7;
    VD vd;
    r += vd.w * 11 + vd.k + ticks * 13;
    r += consume(21);
    Lower low(3);
    Taker taker(low);
    r += taker.u;
    return (r + trace) % 251;
}
"#,
    );
}

#[test]
fn copies_and_moves_member_by_member() {
    // The copy and move constructors and assignments a class has without
    // one written, or written `= default` in it or outside it: its bases
    // and members copied or moved one by one, by their own; a class
    // declaring a destructor is copied where it would be moved.
    same(
        "member_copies",
        r#"
int trace = 0;
void note(int k) { trace = (trace * 19 + k) % 100003; }
struct Str {
    int n;
    Str(int k) : n(k) {}
    Str(const Str& o) : n(o.n) { note(1); }
    Str(Str&& o) : n(o.n) { o.n = 0; note(2); }
    Str& operator=(const Str& o) { n = o.n; note(3); return *this; }
    Str& operator=(Str&& o) { n = o.n; o.n = -1; note(4); return *this; }
    ~Str() { note(5); }
};
struct Base { Str s; int b = 7; Base(int k) : s(k) {} };
struct Plain : Base {
    Str t;
    int arr[3] = {1, 2, 3};
    int& ref;
    Plain(int k, int& r) : Base(k), t(k + 1), ref(r) {}
};
struct Holder {
    Str s;
    int x;
    Holder(int k) : s(k), x(k * 2) {}
    ~Holder() { note(6); }
};
struct Defaulted {
    Str s;
    Defaulted(int k) : s(k) {}
    Defaulted(const Defaulted&) = default;
    Defaulted(Defaulted&&) = default;
    Defaulted& operator=(const Defaulted&) = default;
    Defaulted& operator=(Defaulted&&);
};
Defaulted& Defaulted::operator=(Defaulted&&) = default;
struct Assigned { Str s; int v; Assigned(int k) : s(k), v(k) {} };
template <class T> T&& move(T& t) { return static_cast<T&&>(t); }
int main() {
    int r = 0;
    int target = 40;
    {
        Plain p(3, target);
        Plain q = p;
        r += q.s.n + q.t.n + q.b + q.arr[2] + q.ref;
        Plain m = move(p);
        r += m.s.n * 2 + p.s.n + m.t.n;
        q.ref = 41;
        r += target;
    }
    {
        Holder h(5);
        Holder i = move(h);
        r += i.s.n + h.s.n + i.x;
    }
    {
        Defaulted d(8);
        Defaulted e = d;
        Defaulted f = move(d);
        r += e.s.n + f.s.n + d.s.n;
        e = f;
        f = move(e);
        r += e.s.n * 3 + f.s.n;
    }
    {
        Assigned a(2), b(9);
        a = b;
        r += a.s.n + a.v;
        a = move(b);
        r += b.s.n + a.v;
        Assigned c(1);
        (c = a).v += 100;
        r += c.v;
    }
    return (r + trace) % 251;
}
"#,
    );
}

#[test]
fn functions_as_values_and_calls_through_pointers() {
    // A function's name where a pointer or reference to a function is
    // initialized; a template deduced from the pointer's type, as
    // `stream << std::endl` deduces `endl`; calls through pointers kept
    // in variables, members and arrays; results of class type.
    same(
        "function_pointers",
        r#"
int trace = 0;
void note(int k) { trace = (trace * 23 + k) % 100003; }
template <class C> struct Stream {
    int written = 0;
    Stream& operator<<(int v) { written = written * 10 + v; return *this; }
    Stream& operator<<(Stream& (*manipulator)(Stream&)) { return manipulator(*this); }
};
template <class C> Stream<C>& endl(Stream<C>& s) { s.written = s.written * 10 + 9; note(1); return s; }
int twice(int x) { return x * 2; }
int square(int x) { return x * x; }
int apply(int (*f)(int), int v) { return f(v) + 1; }
int apply_ref(int (&f)(int), int v) { return f(v) + 2; }
struct Pair { int a, b; };
Pair make(int x) { Pair p{x, x + 1}; return p; }
struct Table { int (*op)(int); int bias; };
void hello() { note(7); }
int main() {
    int r = 0;
    Stream<char> s;
    s << 3 << endl << 4;
    r += s.written;
    r += apply(twice, 5) + apply(&square, 4) + apply_ref(square, 3);
    int (*f)(int) = twice;
    r += f(10) + (*f)(1);
    f = &square;
    r += f(6);
    Table t[2] = {{twice, 1}, {square, 2}};
    for (int i = 0; i < 2; i++) r += t[i].op(i + 3) + t[i].bias;
    Pair (*m)(int) = make;
    Pair p = m(8);
    r += p.a + p.b;
    void (*h)() = hello;
    if (h != nullptr) h();
    int (*none)(int) = nullptr;
    if (!none) r += 1;
    r += (f == &square) + (f != twice) * 2;
    return (r + trace) % 251;
}
"#,
    );
}

#[test]
fn streams_shaped_as_libcxx_lays_them_out_run() {
    // libc++'s streams: `basic_ostream : virtual basic_ios`, a string
    // stream deriving from it with a buffer member, `iostream` joining
    // two streams over one `basic_ios`; and virtual bases with no virtual
    // functions.
    same(
        "stream_virtual_bases",
        r#"
int trace = 0;
void note(int k) { trace = (trace * 11 + k) % 100003; }
struct Base { int flags = 0; void set(int f) { flags |= f; } };
struct Ios : Base {
    int state = 0;
    Ios() { note(1); }
    void init(int s) { state = s; note(2 + s); }
    virtual ~Ios() { note(3); }
};
struct Ostream : virtual Ios {
    explicit Ostream(int sb) { this->init(sb); }
    virtual int put(int c) { set(c); return c + state; }
    ~Ostream() override { note(4); }
};
struct Istream : virtual Ios {
    int got = 0;
    Istream() { got = state * 2; }
};
struct Iostream : Istream, Ostream {
    Iostream() : Ostream(7) { note(got); }
};
struct Buf { int n = 3; ~Buf() { note(9); } };
struct Ostringstream : Ostream {
    Buf buf;
    Ostringstream() : Ostream(5) { note(buf.n); }
    int put(int c) override { return Ostream::put(c) * 10 + buf.n; }
    ~Ostringstream() { note(6); }
};
struct Plain { int x = 4; };
struct Left : virtual Plain { int l = 1; };
struct Right : virtual Plain { int r = 2; };
struct Both : Left, Right { int b = 3; };
struct Holder { int h = 1; Ostringstream s; };
int write(Ostream& o, int c) { return o.put(c); }
int flags(Ios& i) { return i.flags + i.state * 100; }
int main() {
    int r = 0;
    {
        Ostringstream s;
        r += write(s, 2) + flags(s);
    }
    {
        Iostream io;
        r += write(io, 4) * 3 + io.got + flags(io);
    }
    {
        Both b;
        b.x += 10;
        Left* l = &b;
        Right* rr = &b;
        r += l->x + rr->x * 2 + (int)sizeof(Both);
    }
    {
        Holder h;
        r += write(h.s, 1) + h.h;
    }
    {
        Ios* p = new Ostringstream;
        delete p;
    }
    return (r + trace) % 251;
}
"#,
    );
}

#[test]
fn virtual_bases_in_order_through_delegation_initializers_and_value_initialization() {
    // A virtual base's own virtual base made first; a delegating
    // constructor of a subobject; the final overrider across a diamond; a
    // virtual base's member read in a base's initializer; value- and
    // brace-initialization; a base both virtual and not; an anonymous
    // union's member through a virtual base.
    same(
        "virtual_bases_review",
        r#"
int trace = 0;
void note(int k) { trace = (trace * 13 + k) % 100003; }
struct V0 { int v = 1; V0() { note(1); } ~V0() { note(2); } };
struct A0 : virtual V0 { A0() { note(3 + v); } ~A0() { note(4); } };
struct D1 : virtual A0 { D1() { note(5); } ~D1() { note(6); } };
struct VD { int n; VD() : n(2) { note(7); } };
struct AD : virtual VD { int k; AD() : AD(3) {} AD(int x) : k(x) { note(8 + n); } };
struct DD : AD { DD() {} };
struct VF { virtual int f() { return 1; } virtual ~VF() {} };
struct AF : virtual VF {};
struct BF : virtual VF { int f() override { return 2; } };
struct DF : AF, BF {};
struct VI { int x = 9; };
struct BI { int y; BI(int y) : y(y) {} };
struct DI : virtual VI, BI { DI() : BI(x + 1) {} };
struct P { virtual int p() { return 1; } };
struct DP : P, virtual VI, BI { DP() : P(), BI(x * 2) {} };
struct VV { int a; };
struct DV : virtual VV { int b; };
struct VE { int x = 4; };
struct DE : virtual VE {};
struct HE { DE d{}; int h = 1; };
int made = 0;
struct VN { int n; VN() : n(++made) {} };
struct AN : virtual VN { AN() {} };
struct DN : VN, AN { DN() {} };
struct VU { union { int x; float f; }; VU() : x(6) {} };
struct DU : virtual VU {};
int main() {
    int r = 0;
    { D1 d; r += d.v; }
    { DD d; r += d.k * 10 + d.n; }
    { DF d; VF* p = &d; r += p->f() * 100; }
    { DI d; r += d.y + d.x; }
    { DP d; r += d.y * 3 + d.p(); }
    { DV d{}; r += d.a + d.b; DV e = DV(); r += e.a; }
    { DE d{}; r += d.x; HE h; r += h.d.x + h.h; r += DE{}.x; }
    { DN d; AN& a = d; r += a.n * 7 + (int)sizeof(DN) / 4; }
    { DU d; r += d.x; }
    return (r + trace) % 251;
}
"#,
    );
}

#[test]
fn c11_atomics_run_as_plain_reads_and_writes() {
    // Clang's atomics, as libc++ backs `std::atomic` with them; the C++
    // compiler here has neither, so the result is worked out by hand.
    let source = r#"
struct Holder { _Atomic(int) a; _Atomic(bool) flag; _Atomic(double) d; };
Holder h;
int orders = 0;
int order() { ++orders; return 5; }
int main() {
    __c11_atomic_init(&h.a, 3);
    __c11_atomic_store(&h.flag, true, order());
    int r = __c11_atomic_load(&h.flag, 5) ? 10 : 0;
    r += __c11_atomic_fetch_add(&h.a, 2, 5);
    r += __c11_atomic_load(&h.a, 5) * 100;
    int expected = 5;
    if (__c11_atomic_compare_exchange_strong(&h.a, &expected, 9, order(), order())) r += 1000;
    expected = 1;
    if (!__c11_atomic_compare_exchange_weak(&h.a, &expected, 4, 5, 5)) r += expected * 10000;
    r += __c11_atomic_exchange(&h.a, 7, order()) * 3;
    __c11_atomic_fetch_max(&h.a, 12, 5);
    __c11_atomic_fetch_min(&h.a, 20, 5);
    r += __c11_atomic_fetch_sub(&h.a, 1, order());
    __c11_atomic_thread_fence(order());
    r += orders * 100000000;
    __builtin_clear_padding(&expected);
    // Compared by their bytes: -0.0 is not 0.0.
    __c11_atomic_init(&h.d, -0.0);
    double zero = 0.0;
    if (!__c11_atomic_compare_exchange_strong(&h.d, &zero, 1.0, 5, 5)) r += 2;
    return r + __c11_atomic_load(&h.a, 5) * 1000000;
}
"#;
    // 10 + 3 + 500 + 1000 + 90000 + 27 + 12, then 11 left in `a`, and
    // each of the six memory orders from `order()` evaluated once.
    assert_eq!(
        evaluated(source),
        Ok(10 + 3 + 500 + 1000 + 90000 + 27 + 12 + 2 + 11_000_000 + 600_000_000)
    );
}

#[test]
fn copies_read_const_moves_move_arrays_and_calls_read_their_callee_first() {
    // A defaulted or implicit copy reads the other object's members as
    // `const`, so `M(const M&)` is chosen over `M(M&)`; a move moves an
    // array member's elements; a call through a pointer reads the
    // pointer before its arguments change it; `&f` of an overloaded `f`
    // is chosen by the pointer it initializes.
    same(
        "const_copies_and_callees",
        r#"
struct M {
    int k;
    M(int v) : k(v) {}
    M(M&) : k(1) {}
    M(const M&) : k(2) {}
    M& operator=(M&) { k = 10; return *this; }
    M& operator=(const M&) { k = 20; return *this; }
};
struct H {
    M m;
    H(int v) : m(v) {}
    H(const H&) = default;
    H& operator=(const H&) = default;
};
struct I { M m; };
// A copy declared from a non-const reference, an implicit one that a
// member makes non-const, and a `mutable` member read as it is.
struct HN { M m; HN(int v) : m(v) {} HN(HN&) = default; };
struct N { int k; N(int v) : k(v) {} N(N&) : k(9) {} };
struct J { N n; };
struct Q { mutable M m; Q(int v) : m(v) {} Q(const Q&) = default; };
int stored = 6;
struct Box { operator int&() const { return stored; } };
int read(int& x) { return x; }
struct T {
    int n;
    T(int v) : n(v) {}
    T(const T& o) : n(o.n + 100) {}
    T(T&& o) : n(o.n + 1) {}
};
struct A { T ts[2] = {T(1), T(2)}; };
template <class X> X&& move(X& x) { return static_cast<X&&>(x); }
int twice(int x) { return x * 2; }
int square(int x) { return x * x; }
template <class X> struct Bare { using type = X; };
template <class X> struct Bare<X&> { using type = X; };
template <class X> X&& fwd(typename Bare<X>::type& x) { return static_cast<X&&>(x); }
template <class X> X&& declared();
struct G { int v; int get() { return v; } };
// `const J&` with `J` a reference is `J`: no `const` reaches `G`.
template <class J> int through(const J& j) { return fwd<J>(j).get(); }
template <class J> auto typed() -> decltype(fwd<J>(declared<const J&>()).get()) { return 4; }
int (*fp)(int) = twice;
int change() { fp = square; return 3; }
int over(int x) { return x + 1; }
int over(double x) { return 7; }
int main() {
    int r = 0;
    H h(5);
    H g = h;
    r += g.m.k;
    g = h;
    r += g.m.k;
    I a{M(3)};
    I b = a;
    r += b.m.k * 3;
    b = a;
    r += b.m.k;
    A x;
    A y = move(x);
    r += y.ts[0].n + y.ts[1].n * 2;
    A z = y;
    r += z.ts[0].n;
    r += fp(change());
    r += fp(2);
    int (*p)(int) = &over;
    int (*q)(double) = &over;
    r += p(4) + q(1.0);
    G gv{2};
    const M cm(3);
    M dm = cm;
    r += through<G&>(gv) * 5 + typed<G&>() + dm.k * 7;
    HN hn(4);
    HN hn2 = hn;
    J ja{N(1)};
    J jb = ja;
    Q qa(2);
    Q qb = qa;
    const Box cb{};
    r += hn2.m.k * 11 + jb.n.k * 13 + qb.m.k * 17 + read(cb) * 19;
    return r % 251;
}
"#,
    );
}

#[test]
fn copies_follow_their_parameters_and_references_bind_only_lvalues() {
    // A non-const lvalue reference takes no temporary a built-in
    // conversion makes; a copy does not look through reference members,
    // which may refer back to the class; a copy assignment taking its
    // class by value takes a `const` source.
    same(
        "copy_parameters_and_bindings",
        r#"
int pick(int&) { return 1; }
int pick(const long&) { return 2; }
struct M {
    int k;
    M(int v) : k(v) {}
    M(M&) : k(1) {}
    M(const M&) : k(2) {}
};
struct N { int k; N(int v) : k(v) {} N(N&) : k(9) {} };
struct B;
struct A { B& b; M m; A(B& x, int v) : b(x), m(v) {} };
struct B { A& a; int k; B(A& x) : a(x), k(0) {} };
struct R { N& n; M m; R(N& x, int v) : n(x), m(v) {} };
struct X {
    int k;
    X(int v) : k(v) {}
    X& operator=(X&) { k = 10; return *this; }
    X& operator=(const X&) { k = 20; return *this; }
};
struct V { int v; V(int a) : v(a) {} V& operator=(V o) { v = o.v + 5; return *this; } };
struct NA { int k; NA(int v) : k(v) {} NA& operator=(NA&) { k = 30; return *this; } };
struct U { V v; X x; };
struct W { V v; NA na; X x; };
int main() {
    int r = 0;
    const short s = 1;
    r += pick(s);
    // `A` and `B` refer to each other; `c0.b` is bound to storage only.
    alignas(B) char storage[sizeof(B)];
    A c0(*reinterpret_cast<B*>(storage), 3);
    A c = c0;
    r += c.m.k * 3 + (&c.b == &c0.b);
    N n(5);
    R ra(n, 6);
    R rb = ra;
    r += rb.m.k * 5 + rb.n.k;
    U u1{V(1), X(2)}, u2{V(3), X(4)};
    u1 = u2;
    r += u1.v.v + u1.x.k;
    W w1{V(1), NA(2), X(3)}, w2{V(4), NA(5), X(6)};
    w1 = w2;
    r += w1.v.v + w1.na.k + w1.x.k;
    return r % 251;
}
"#,
    );
}

#[test]
fn the_more_constrained_overload_wins_and_type_constraints_are_checked() {
    // Of two templates alike but for their constraints, the one whose
    // constraints subsume the other's: concept-ids are expanded to their
    // definitions, so the same concept used by both gives the same atoms.
    // A parameter's type-constraint is part of what has to hold. A
    // variable template's specialization may be declared from another
    // namespace.
    same(
        "constraint_subsumption",
        r#"
namespace lib {
namespace r { template <class T> inline constexpr bool borrowed = false; }
template <class C, class D> struct view { C c; D d; };
template <class C, class D> inline constexpr bool r::borrowed<view<C, D> > = true;
}
template <class T> struct remove_ref { using type = T; };
template <class T> struct remove_ref<T&> { using type = T; };
template <class T> struct remove_ref<const T&> { using type = T; };
template <typename T> concept Small = sizeof(typename remove_ref<T>::type) <= 16;
template <typename T> concept Borrowed = lib::r::borrowed<T>;
template <class T> struct is_int { static constexpr bool v = false; };
template <> struct is_int<int> { static constexpr bool v = true; };
template <typename T> concept Integral = is_int<T>::v;
template <int&... Barrier, typename T> requires(Small<const T&>) int f(const T&) { return 1; }
template <int&... Barrier, typename T>
    requires(Small<const T&> && Borrowed<T>) int f(const T&) { return 3; }
template <typename T> concept Sized = sizeof(T) > 0;
template <typename T> concept SizedIntegral = Sized<T> && Integral<T>;
template <Sized T> int g(T) { return 10; }
template <SizedIntegral T> int g(T) { return 20; }
template <typename T> concept Either = Integral<T> || Small<T>;
template <Either T> int h(T) { return 100; }
template <Integral T> int h(T) { return 200; }
template <class T> struct K { static constexpr int v = 1; };
template <Sized T> struct K<T*> { static constexpr int v = 2; };
template <SizedIntegral T> struct K<T*> { static constexpr int v = 3; };
int main() {
    lib::view<char, int> s{'a', 1};
    int x = 5;
    return f(s) + f(x) * 4 + g(x) + g(1.5) + h(x) + h(2.5) + K<int*>::v * 7 + K<double*>::v;
}
"#,
    );
}

#[test]
fn concepts_with_defaults_packs_and_forwarded_arguments_are_compared_whole() {
    // A concept's defaulted or pack parameter, an argument passed on from
    // one concept to another, an unnamed parameter whose type-constraint
    // ends in `>>`, and a parameter named as its own concept.
    same(
        "constraint_mappings",
        r#"
template <class T, class U = T&> concept C = sizeof(T) > 0;
template <C T> int f(T) { return 1; }
template <class T> requires(C<T> && sizeof(T) > 0) int f(T) { return 2; }
template <class T, class... U> concept P = sizeof(T) > 0;
template <P T> int g(T) { return 1; }
template <class T> requires(P<T> && sizeof(T) > 0) int g(T) { return 4; }
template <class T> concept Base = sizeof(T) > 0;
template <class T> concept Weak = Base<const T&>;
template <class T> concept Wrap = Base<T>;
template <Weak T> int h(T) { return 1; }
template <class T> requires(Wrap<const T&> && sizeof(T) > 0) int h(T) { return 8; }
template <class T, class U> concept SameSize = sizeof(T) == sizeof(U);
template <SameSize<int>> int k() { return 16; }
template <Base Base> int m(Base) { return 32; }
int main() { return f(1) + g(1) + h(1) + k<unsigned>() + m(1); }
"#,
    );
}

#[test]
fn equal_mappings_match_however_reached_and_repeats_are_checked_once() {
    // A mapping reached through another concept spells as one written
    // directly; a defaulted argument given explicitly is the default; a
    // specialization declared from outside its namespace reads its
    // arguments where it is written; thirty repeats of a disjunction are
    // checked once.
    same(
        "constraint_mappings_reached",
        r#"
template <class T, class U = int> concept A = sizeof(T) > 0;
template <class T> requires A<T> int f(T) { return 1; }
template <class T> requires(A<T, int> && sizeof(T) > 1) int f(T) { return 2; }
template <class T> concept P = sizeof(T) > 0;
template <class T> concept Q = P<T*>;
template <class T> requires P<T**> int g(T) { return 1; }
template <class T> requires(Q<T*> && sizeof(T) > 1) int g(T) { return 4; }
template <int N> concept Even = N % 2 == 0;
template <int N> concept Next = Even<(N + 1) * 2>;
template <int N> requires Even<(N + 1) * 2> int e() { return 1; }
template <int N> requires(Next<N> && N > 0) int e() { return 8; }
struct X {};
namespace n { struct X {}; template <class T> inline constexpr int v = 0; }
template <> inline constexpr int n::v<X> = 16;
template <class T> concept L = sizeof(T) > 1;
template <class T> concept R = sizeof(T) > 2;
template <class T> concept LR = L<T> || R<T>;
template <class T> requires(LR<T> && LR<T> && LR<T> && LR<T> && LR<T> && LR<T> && LR<T> && LR<T>
  && LR<T> && LR<T> && LR<T> && LR<T> && LR<T> && LR<T> && LR<T> && LR<T> && LR<T> && LR<T>
  && LR<T> && LR<T> && LR<T> && LR<T> && LR<T> && LR<T> && LR<T> && LR<T> && LR<T> && LR<T>
  && sizeof(T) > 3) int h(T) { return 32; }
template <class T> requires LR<T> int h(T) { return 64; }
int main() { return f(1) + g(1) + e<3>() + n::v<n::X> + n::v<X> + h(1); }
"#,
    );
}

#[test]
fn type_constraint_arguments_see_earlier_parameters() {
    // `C<U*> T`: the concept's arguments are read in the template, where
    // `U` is seen, as pointers, references and qualified types.
    same(
        "type_constraint_arguments",
        r#"
template <class T, class V> concept Z = sizeof(V) == 0;
template <class V> struct is_ptr { static constexpr bool v = false; };
template <class V> struct is_ptr<V*> { static constexpr bool v = true; };
template <class V> struct is_ref { static constexpr bool v = false; };
template <class V> struct is_ref<V&> { static constexpr bool v = true; };
template <class V> struct is_cst { static constexpr bool v = false; };
template <class V> struct is_cst<const V> { static constexpr bool v = true; };
template <class T, class V> concept Ptr = is_ptr<V>::v;
template <class T, class V> concept Ref = is_ref<V>::v;
template <class T, class V> concept Cst = is_cst<V>::v;
template <class U, class T> int f(T) { return 2; }
template <class U, Z<U*> T> int f(T) { return 1; }
template <class U, class T> int p(T) { return 0; }
template <class U, Ptr<U*> T> int p(T) { return 4; }
template <class U, class T> int r(T) { return 0; }
template <class U, Ref<U&> T> int r(T) { return 8; }
template <class U, class T> int c(T) { return 0; }
template <class U, Cst<const U> T> int c(T) { return 16; }
int main() { return f<int>(0) + p<int>(0) + r<int>(0) + c<int>(0); }
"#,
    );
}

#[test]
fn specializations_from_outside_read_arguments_where_written_and_initializers_in_their_namespace() {
    // A variable template's specialization declared from outside its
    // namespace: its arguments name what is seen where it is written
    // (`::X`), its initializer what the namespace has (`n::k`, `only`),
    // for explicit and partial specializations alike.
    same(
        "specialization_scopes",
        r#"
constexpr int k = 3;
struct X {};
template <class A, class B> struct P {};
namespace n {
constexpr int k = 7;
constexpr int only = 5;
struct X {};
template <class T> inline constexpr int v = 0;
template <class T> inline constexpr int w = 1;
}
template <> inline constexpr int n::v<int> = k;
template <> inline constexpr int n::v<long> = only;
template <> inline constexpr int n::v<X> = 11;
template <class T> inline constexpr int n::w<P<T, X>> = k * 10;
int main() { return n::v<int> + n::v<long> * 2 + n::v<X> + n::v<n::X> * 100 + n::w<P<int, X>> + n::w<P<int, n::X>> * 1000; }
"#,
    );
}

#[test]
fn a_specialization_from_outside_reads_its_header_where_written() {
    // The type-constraints and requires clause of a partial specialization
    // declared from outside its namespace name what is seen where it is
    // written, for satisfaction and for subsumption alike.
    same(
        "specialization_headers",
        r#"
template <class T> concept C = true;
namespace n {
template <class T> concept C = false;
template <class T> inline constexpr int v = 0;
template <class T> inline constexpr int w = 0;
template <class T> inline constexpr int u = 0;
}
template <C T> inline constexpr int n::v<T*> = 1;
template <class T> requires C<T> inline constexpr int n::w<T*> = 2;
template <class T> concept D = sizeof(T) > 1;
template <class T> requires C<T> inline constexpr int n::u<T*> = 4;
template <class T> requires(C<T> && D<T>) inline constexpr int n::u<T*> = 8;
int main() { return n::v<int*> + n::w<int*> + n::u<int*> + n::u<char*> * 2; }
"#,
    );
}

#[test]
fn a_constraint_reentering_its_specialization_reads_the_initializer_in_the_namespace() {
    // The header of `n::v<N>` is read where it is written while its
    // constraint evaluates `n::v<N - 1>`, whose initializer is still read
    // in `n`.
    same(
        "specialization_reentered",
        r#"
constexpr int flag = 0;
namespace n { constexpr int flag = 1; template <int N> inline constexpr int v = 0; }
template <int N> concept C = N == 0 || n::v<N - 1> == 1;
template <int N> requires C<N> inline constexpr int n::v<N> = flag;
int main() { return n::v<1> + n::v<0> * 2; }
"#,
    );
}

#[test]
fn format_specs_deduce_from_the_other_arguments_and_work_out_their_conversions() {
    // absl's `FormatSpec<Args...>`: an alias whose arguments are calls
    // (`ToConv<Args>()...`) deduces nothing, so `Args` comes from the
    // other arguments and the string converts to it. Working the
    // conversions out takes a string literal's character (`"c"[0]`), a
    // variadic constexpr function calling itself with `rest...`,
    // `decltype(call){}`, an enumeration's functional cast as a template
    // argument, and a base class named through `decltype(C)...`.
    same(
        "format_specs",
        r#"
typedef unsigned long uint64_t;
typedef unsigned char uint8_t;
enum class Conv : uint64_t;
enum class Char : uint8_t { c, s, d };
struct CharInternal { static constexpr Char c = Char::c, s = Char::s, d = Char::d; };
constexpr uint64_t ToInt(Char c) { return uint64_t{1} << (1 + static_cast<uint8_t>(c)); }
constexpr uint64_t ToInt(char conv) {
    return conv == "c"[0] ? ToInt(CharInternal::c)
         : conv == "s"[0] ? ToInt(CharInternal::s)
         : conv == "d"[0] ? ToInt(CharInternal::d) : conv == '*' ? 1 : 0;
}
enum class Conv : uint64_t { c = ToInt('c'), s = ToInt('s'), d = ToInt('d') };
constexpr Conv Union(Conv a) { return a; }
template <typename... Rest> constexpr Conv Union(Conv a, Rest... rest) {
    return static_cast<Conv>(static_cast<uint64_t>(a) | static_cast<uint64_t>(Union(rest...)));
}
template <Conv C> struct Result { bool value; };
template <Conv C> constexpr Conv Extract(Result<C>) { return C; }
Result<Union(Conv::c, Conv::d)> Impl(int);
Result<Conv::s> Impl(const char*);
template <typename T> T&& declval();
template <typename Arg> constexpr Conv ToConv() { return Extract(decltype(Impl(declval<const Arg&>())){}); }
struct Untyped { explicit Untyped(const char* s) : s_(s) {} const char* s_; };
template <typename T, typename...> struct MakeDependent { using type = T; };
template <Conv... C>
class Spec : public MakeDependent<Untyped, decltype(C)...>::type {
    using Base = typename MakeDependent<Untyped, decltype(C)...>::type;
  public:
    Spec(const char* s) : Base(s) {}
    static constexpr uint64_t all = (0 | ... | static_cast<uint64_t>(C));
};
template <typename... Args> using FormatSpec = Spec<ToConv<Args>()...>;
template <typename... Args>
int Print(const FormatSpec<Args...>& format, const Args&...) {
    return *format.s_ + static_cast<int>(FormatSpec<Args...>::all) * 2 + sizeof...(Args);
}
template <Conv C> struct Q { static constexpr Conv v = C; };
int main() {
    int k = 3;
    return Print("x%d", k) + Print("y%s %d", "s", k) * 3 + static_cast<int>(Q<Conv(4)>::v) * 7;
}
"#,
    );
}

#[test]
fn friends_named_by_parenthesized_qualified_names() {
    // `friend int(::ns::f)(args);`, as Chromium befriends functions in
    // other namespaces: the parentheses hold a qualified declarator-id.
    same(
        "parenthesized_friends",
        r#"
namespace content { struct Params { int v; }; int RendererMain(Params); }
namespace l10n { struct Str { int n; }; Str Locale(int, bool); }
int global_hook(int);
class Hidden {
    static int secret() { return 7; }
    friend int(::content::RendererMain)(::content::Params);
    friend l10n::Str (::l10n::Locale)(int, bool);
    friend int(::global_hook)(int);
};
namespace content { int RendererMain(Params p) { return p.v + Hidden::secret(); } }
namespace l10n { Str Locale(int a, bool b) { return {a * (b ? 2 : 1) + Hidden::secret()}; } }
int global_hook(int x) { return x + Hidden::secret(); }
int main() { return content::RendererMain({3}) + l10n::Locale(5, true).n + global_hook(1); }
"#,
    );
}

#[test]
fn functions_hide_classes_of_their_name_in_constant_calls() {
    // `struct hook` and `hook()` in one scope: the call names the function.
    same(
        "function_hides_class",
        r#"
template<int N> struct Value { static constexpr int v = N; };
struct hook {};
constexpr int hook(int x) { return x + 7; }
enum shade { dark };
constexpr int shade(int x) { return x * 3; }
int main() { return Value<hook(1)>::v + Value<shade(2)>::v; }
"#,
    );
}

#[test]
fn constant_function_packs_convert_each_element_to_its_type() {
    // `Byte<Ts>... xs` holds unsigned chars, so 257 is 1 inside.
    same(
        "pack_element_types",
        r#"
template<int N> struct Value { static constexpr int v = N; };
template<class> using Byte = unsigned char;
constexpr int take(int n) { return n; }
constexpr int take(int a, int b) { return a * 10 + b; }
template<class... Ts> constexpr int packed(Byte<Ts>... xs) { return take(xs...); }
template<class... Ts> constexpr int mixed(Ts... xs) { return take(xs...); }
constexpr int one = packed<int>(300) == 44;
constexpr int two = packed<int, long>(258, 259) == 23;
constexpr int three = mixed<bool, int>(5, 4);
int main() { return Value<one>::v + Value<two>::v * 2 + Value<three>::v * 4; }
"#,
    );
}

#[test]
fn utf8_string_literal_elements_are_unsigned_char8() {
    // `u8"\xFF"[0]` is the char8_t 255, and chooses a char8_t overload.
    same(
        "utf8_literal_elements",
        r#"
template<int N> struct Value { static constexpr int v = N; };
constexpr int pick(char) { return 1; }
constexpr int pick(char8_t) { return 2; }
int main() { return Value<u8"\xFF"[0] == 255>::v + Value<pick(u8"x"[0])>::v * 2 + Value<pick("x"[0])>::v * 4 + Value<"a" u8"\xFE"[1] == 254>::v * 8; }
"#,
    );
}

#[test]
fn packs_an_inner_expansion_consumes_are_not_expanded_again() {
    // `count(Ts{}...)` and `sizeof...(Ts)` expand Ts themselves, so the
    // outer `...` expands only Us.
    same(
        "inner_expansions",
        r#"
int count(...);
template<class A, class B> struct Pair {};
template<class... T> struct List { static constexpr int size = sizeof...(T); };
template<class... Ts> struct Outer {
    template<class... Us> using type = List<Pair<decltype(count(Ts{}...)), Us>...>;
    template<class... Us> using sized = List<Pair<Us, char[sizeof...(Ts)]>...>;
    template<class... Us> using counted = List<Pair<Ts, char[sizeof...(Us)]>...>;
};
int main() {
    return Outer<int, char>::type<long>::size
        + Outer<int, char>::sized<long, short, int>::size * 2
        + Outer<int, char, bool>::counted<long>::size * 10;
}
"#,
    );
}

#[test]
fn injected_class_names_are_not_hidden_by_enclosing_functions() {
    // Inside `A`, `A` is its injected class name, so `A{3}` and `A(3)`
    // construct; outside, the function `A` declared beside it hides it.
    same(
        "injected_class_names",
        r#"
template<int N> struct Value { static constexpr int v = N; };
struct A {
    int x;
    constexpr A(int v) : x(v) {}
    static constexpr int braced() { return A{3}.x; }
    static constexpr int parens() { return A(4).x; }
    struct B { static constexpr int get() { return A{5}.x; } };
};
constexpr int A(int x) { return x * 10; }
int main() { return Value<A::braced()>::v + Value<A::parens()>::v * 2 + Value<A::B::get()>::v * 3 + Value<A(6)>::v; }
"#,
    );
}

/// A hex escape with more digits than any byte holds keeps the value's
/// last byte, as g++ does, in a string and in a character.
#[test]
fn long_hex_escapes_keep_their_last_byte() {
    same(
        "long_hex_escapes",
        r##"
template<int N> struct Value { static constexpr int v = N; };
const char kLong[] = "\x100000043z";
int main() {
    char local[] = "\x123456789abcdef41";
    return kLong[0] + kLong[1] + local[0] + (int)sizeof(kLong) * 3 + (int)sizeof(local) + Value<sizeof("\x1000000000043")>::v;
}
"##,
    );
}

/// A constant function's body may name a type through an alias it
/// declares, as absl's `ArgumentToConv<Arg>()` does with `using
/// ConvResult = decltype(...)`, and its value is a template argument.
#[test]
fn constant_functions_declare_type_aliases() {
    same(
        "constant_function_aliases",
        r##"
struct R1 { static constexpr int v = 7; };
struct R2 { static constexpr int v = 9; };
R1 Conv(int);
R2 Conv(unsigned);
template <class R> constexpr int Extract(R) { return R::v; }
template <typename Arg> constexpr int ToConv() {
  using C = decltype(Conv(Arg{}));
  return Extract(C{});
}
template <typename Arg> constexpr int Typedefed() {
  typedef decltype(Conv(Arg{})) C;
  { using C = R1; if (C::v != 7) return 0; }
  return C::v * 2;
}
template <int N> struct Value { static constexpr int v = N; };
template <int... X> struct T { int v = sizeof...(X) * 100; };
constexpr auto k = ToConv<unsigned>();
int main() {
  T<k> t;
  return t.v + Value<ToConv<int>()>::v + Value<k>::v * 2 + Value<Typedefed<unsigned>()>::v;
}
"##,
    );
}

/// `T()` of a class with no definition is no valid expression, so a
/// requirement naming it is not met: base::span's `kComputedExtent`
/// tells `std::tuple_size<T>()` apart this way.
#[test]
fn constructing_an_incomplete_class_fails_a_requirement() {
    same(
        "incomplete_class_requirement",
        r##"
template <typename T> struct Size;
template <> struct Size<int> { static constexpr int v = 3; };
template <typename T> concept Sized = requires { Size<T>(); };
template <typename T> concept Braced = requires { Size<T>{}; };
template <typename T> inline constexpr unsigned long K = 9;
template <typename T>
  requires requires { Size<T>(); }
inline constexpr unsigned long K<T> = Size<T>::v;
template <unsigned long N> struct Value { static constexpr unsigned long v = N; };
int main() {
  return (Sized<char> ? 1 : 2) + (Sized<int> ? 10 : 20) + (Braced<char> ? 100 : 0)
      + static_cast<int>(Value<K<char>>::v + Value<K<int>>::v * 2);
}
"##,
    );
}

/// A `constexpr` local is `const`, so a constant expression after it
/// reads its value, a template argument among them.
#[test]
fn constexpr_locals_are_template_arguments() {
    same(
        "constexpr_local_arguments",
        r##"
template <class T, unsigned long N> struct S { S(int a, int b) : v(a + b + N) {} unsigned long v; };
template <class T, unsigned long E> auto f(T x) {
  constexpr unsigned long k = E == 0 ? 0 : sizeof(T) * E;
  return S<T, k>(x, 1);
}
int main() {
  constexpr unsigned long n = 8;
  S<int, n> s(1, 2);
  return (int)f<int, 2>(3).v + (int)f<int, 0>(3).v * 10 + (int)s.v * 3;
}
"##,
    );
}

/// What an unbraced branch or loop body declares ends with it, as a
/// braced one's does; a body's aliases leave its parameters in sight; and
/// a `constexpr auto` local is a constant too.
#[test]
fn constant_function_aliases_keep_their_scopes() {
    same(
        "constant_function_alias_scopes",
        r##"
using T = char;
constexpr int f() { if (true) using T = long; return sizeof(T); }
constexpr int f2() { for (int i = 0; i < 1; ++i) typedef long T; return sizeof(T); }
constexpr int g(long x) { using A = int; using B = decltype(x); return sizeof(B) + sizeof(A) * 0; }
constexpr int g2(long x) { typedef int A; typedef decltype(x) B; return sizeof(B) + sizeof(A); }
template <int N> struct W { char a[N]; };
template <int N> struct S { static constexpr int v = N; };
constexpr int h() { constexpr auto n = 8; return S<n>::v; }
int main() {
  constexpr auto m = 5;
  return S<f()>::v + S<f2()>::v * 2 + static_cast<int>(sizeof(W<g(0)>)) * 3 + S<g2(0)>::v * 5
      + S<h()>::v * 7 + S<m>::v * 11;
}
"##,
    );
}

#[test]
fn constant_function_locals_and_parameters_keep_their_types() {
    same(
        "constant_function_local_types",
        r##"
template <int N> struct S { static constexpr int v = N; };
using T = char;
constexpr int n = 7;
constexpr int f1() { const int n = 3; return sizeof(n); }
constexpr int f2(T x) { using T = long; return sizeof(x); }
constexpr int f2b(T x) { using T = long; using U = decltype(x); return sizeof(U) + sizeof(T); }
constexpr int f3() { for (const int n = 0; n < 1;) break; return S<n>::v; }
constexpr int f4(long x) { { using A = int; int x = 0; return sizeof(x); } }
constexpr int f5(long x) { { using A = int; int x = 0; using B = decltype(x); return sizeof(B); } }
int main() {
  return S<f1()>::v + S<f2(0)>::v * 10 + S<f2b(0)>::v * 100 + S<f3()>::v * 1000
      + S<f4(0)>::v * 10000 + S<f5(0)>::v * 100000;
}
"##,
    );
}

#[test]
fn constant_function_locals_are_typed_as_declared_where_declared() {
    same(
        "constant_function_locals_declared",
        r##"
template <int N> struct S { static constexpr int v = N; };
char g(const int&);
long g(int&);
long x;
using T = decltype(x);
constexpr int f1(const int p) { return sizeof(g(p)); }
constexpr int f2() { int x = 0; return sizeof(T) + x; }
constexpr int f3(long x) { using U = decltype(x); { int x = 0; return sizeof(U) + x; } }
constexpr int f4() { const int y = 0; int z = 0; return sizeof(g(y)) * 10 + sizeof(g(z)); }
constexpr int f5() { int a[2] = {1, 2}; const int b[2] = {3, 4}; return sizeof(g(a[0])) * 10 + sizeof(g(b[0])); }
int main() {
  return S<f1(0)>::v + S<f2()>::v * 10 + S<f3(0)>::v * 100 + S<f4()>::v * 1000
      + S<f5()>::v * 100000;
}
"##,
    );
}

#[test]
fn constant_function_template_locals_and_written_const() {
    same(
        "constant_function_template_locals",
        r##"
template <int N> struct S { static constexpr int v = N; };
template <class T> constexpr int f() { T x{}; return sizeof(x); }
template <class T> struct Box {};
char g(const Box<const int>&);
long g(Box<const int>&);
char h(const int* const&);
long h(const int*&);
constexpr int b1() { Box<const int> x{}; return sizeof(g(x)); }
constexpr int b2() { Box<const int> a[2]{}; return sizeof(g(a[0])); }
constexpr int b3() { const int* p = 0; return 1; }
constexpr int b4() { const int* const p = nullptr; return sizeof(h(p)); }
int main() {
  int r = S<f<char>()>::v + S<f<long>()>::v * 10;
  r += S<f<long>()>::v * 100 + S<f<char>()>::v * 1000;
  return (r + S<b1()>::v + S<b2()>::v * 2 + S<b3()>::v * 3 + S<b4()>::v * 5) % 256;
}
"##,
    );
}

#[test]
fn constexpr_after_the_type_and_references_to_constants() {
    same(
        "constexpr_after_type_and_const_references",
        r##"
template <int N> struct S { static constexpr int v = N; };
constexpr int k = 4;
constexpr int f() { int constexpr n = 5; return S<n>::v; }
constexpr int g() { const int& n = k; return S<n>::v; }
constexpr int h() { int const constexpr m = 6; long constexpr inline_ = 1; return S<m>::v + S<inline_>::v * 0; }
int main() { return S<f()>::v + S<g()>::v * 10 + S<h()>::v * 30 + sizeof(decltype(k)); }
"##,
    );
}

#[test]
fn constexpr_and_const_inside_a_written_type_are_not_the_declarations() {
    same(
        "nested_constexpr_and_const",
        r##"
template <class T> struct IsConst { static constexpr int value = 0; };
template <class T> struct IsConst<const T> { static constexpr int value = 1; };
template <int N> struct S { static constexpr int value = N; };
constexpr int f() { decltype(sizeof([]() constexpr {})) n = 1; return IsConst<decltype(n)>::value; }
constexpr int g1() { decltype(1 < 2) constexpr n = true; return S<n>::value; }
constexpr int g2() { decltype(2 > 1) constexpr n = true; return S<n>::value; }
constexpr int g3() { decltype(1 >> 0) constexpr n = 3; return S<n>::value; }
template <bool B> struct Box { static constexpr int value = B ? 5 : 6; };
constexpr int g4() { Box<(1 < 2)> b{}; return 4; }
int main() {
  return S<f()>::value + 2 + S<g1()>::value * 3 + S<g2()>::value * 5 + S<g3()>::value * 7
      + S<g4()>::value * 11;
}
"##,
    );
}

#[test]
fn braced_and_static_constant_locals_are_template_arguments() {
    same(
        "constant_locals_braced_static",
        r##"
template <int N> struct S { static constexpr int v = N; };
constexpr int h() { constexpr int k{3}; constexpr int m(4); return S<k>::v + S<m>::v; }
int r() { static constexpr int k = 5; return S<k>::v; }
int q() { static const int k{6}; const int m(7); return S<k>::v * S<m>::v; }
int main() {
  constexpr int b{2};
  return S<h()>::v + r() * 3 + q() + S<b>::v * 100;
}
"##,
    );
}

#[test]
fn a_throw_not_reached_lowers_and_the_rest_runs() {
    same(
        "throw_not_reached",
        r#"
struct failure { const char* what; int code; failure(const char* w) : what(w), code(7) {} };
int checked(int x) { if (x < 0) throw failure("negative"); return x * 2; }
int pick(int x) { return x > 0 ? x : throw x; }
int pick2(int x) { return x <= 0 ? throw failure("no") : x; }
[[noreturn]] void fail(const char* m) { throw failure(m); }
int halved(int x) { if (x % 2) fail("odd"); return x / 2; }
int main() { return checked(5) + pick(3) + pick2(4) * 10 + halved(8); }
"#,
    );
}

#[test]
fn an_uncaught_throw_ends_the_program() {
    let source = r#"
struct failure { int code; };
int stop(int x) { if (x > 0) throw failure{x}; return 0; }
int main() { return stop(4); }
"#;
    assert!(
        evaluated(source).is_err(),
        "an uncaught `throw` ends the run"
    );
}

#[test]
fn source_location_builtins_name_the_call_using_the_default() {
    same(
        "source_location_builtins",
        r#"
#define HERE here()
struct Loc { const char* f; const char* fn; unsigned line; };
Loc here(const char* fn = __builtin_FUNCTION(), const char* f = __builtin_FILE(),
         unsigned line = __builtin_LINE()) {
  return Loc{f, fn, line};
}
int len(const char* s) { int n = 0; while (s[n]) ++n; return n; }
int caller() {
  Loc a = here();
  Loc b =
      HERE;
  return a.line * 3 + b.line * 5 + len(a.fn) * 7 + len(a.f) * 11 + (b.fn[0] == 'c');
}
int main() { return caller() + __builtin_LINE() + len(__builtin_FUNCTION()); }
"#,
    );
}

#[test]
fn a_parenthesized_throw_operand_gives_the_other_operand() {
    same(
        "parenthesized_throw",
        r#"
int pick(bool ok) { return ok ? 7 : (throw 1); }
int pick2(bool ok) { return ok ? ((throw 1)) : 8; }
struct E { int code; };
int pick3(bool fail) { return fail ? (throw E{2}) : 9; }
int main() { return pick(true) + pick2(false) * 10 + pick3(false) * 3; }
"#,
    );
}

/// A comma expression starting with a throw is not a throw-expression:
/// it has the type of its right side, and the conditional converts to it.
#[test]
fn a_comma_expression_starting_with_a_throw_keeps_its_type() {
    same(
        "comma_after_throw",
        r#"
int a() { return int(((true ? 3 : (throw 1, 2.5)) / 2) * 10); }
int b() { return int(((false ? (throw 1, 2.5) : 3) / 2) * 10); }
int c() { return int(((false ? throw 1, 2.5 : 3) / 2) * 10); }
int d() { return int(((false ? (throw 1), 2.5 : 3) / 2) * 10); }
int e() { return int(((true ? 3 : ((throw 1), 2.5)) / 2) * 10); }
int f() { return int(((true ? 3 : ((throw 1))) / 2) * 10); }
int main() { return a() + b() + c() + d() + e() + f() * 3; }
"#,
    );
}

#[test]
fn integers_and_doubles_convert_both_ways() {
    same(
        "int_double_conversions",
        r#"
int main() {
  double d = 7u;
  int i = -2.7;
  bool b = 0.5;
  unsigned u = 3.9;
  double t = true;
  long long big = 1e15;
  return int(d * 2) + i * 10 + b * 100 + int(u + t) * 1000 + int(big / 1000000000000);
}
"#,
    );
}

/// An unsigned 128-bit integer above the signed range is positive as a
/// double, and a double that large converts back.
#[test]
fn wide_unsigned_integers_and_doubles_convert_both_ways() {
    same(
        "wide_unsigned_double",
        r#"
int main() {
  unsigned __int128 top = (unsigned __int128)1 << 127;
  unsigned __int128 below = top - 1;
  double d = top;
  double e = below;
  unsigned __int128 back = d;
  return (d > 0.0) + (e > 0.0) * 2 + (back == top) * 4 + (d == e) * 8;
}
"#,
    );
}

#[test]
fn a_thrown_local_is_moved_from() {
    same(
        "thrown_local_moved",
        r#"
struct E { E() {} E(E&&) {} E(const E&) = delete; };
int f(bool fail) { E e; if (fail) throw e; return 7; }
int g(bool fail, E e) { if (fail) throw e; return 5; }
int main() { return f(false) + g(false, E()) * 10; }
"#,
    );
}

/// `#line` renumbers and renames the lines after it for the builtins as
/// for `__LINE__`, as clang and g++ give them (433043).
#[test]
fn source_location_builtins_follow_line_directives() {
    let source = "#line 40 \"gen/made.cc\"
unsigned ln(unsigned l = __builtin_LINE()) { return l; }
int main() {
  const char* f = __builtin_FILE();
  return ln() + (f[0] == 'g') * 1000 + (f[4] == 'm') * 2000 + __LINE__ * 10000;
}
";
    assert_eq!(evaluated(source), Ok(433043));
}

/// A `#line` that goes on to another line counts from its first line, as
/// clang counts (21773; g++ counts from its last, 20773), and a name's
/// escapes are decoded.
#[test]
fn source_location_builtins_follow_continued_and_escaped_line_directives() {
    let source = "int main() {
#line 2\\
0
  unsigned l = __builtin_LINE();
#line 5 \"a\\tb\\040c.c\"
  const char* g = __builtin_FILE();
  int n = 0; while (g[n]) n++;
  return l * 1000 + __builtin_LINE() * 100 + n * 10 + (g[1] == 9) + (g[3] == 32) * 2;
}
";
    assert_eq!(evaluated(source), Ok(21773));
}

/// The columns clang gives: the call's first token, also for a call
/// using a default argument (`__builtin_COLUMN` is clang's alone).
#[test]
fn source_location_columns_are_where_the_call_begins() {
    let source = "unsigned col(unsigned c = __builtin_COLUMN()) { return c; }
int main() {
  unsigned a =    col();
  unsigned b = __builtin_COLUMN();
  return a * 100 + b;
}
";
    assert_eq!(evaluated(source), Ok(19 * 100 + 16));
}

#[test]
fn source_location_builtins_in_constant_expressions() {
    same(
        "source_location_constants",
        r#"
template <int N> struct Tag { static constexpr int v = N; };
int main() {
  return Tag<__builtin_LINE()>::v * 3 + static_cast<int>(sizeof(__builtin_LINE()))
      + static_cast<int>(sizeof(__builtin_FILE()));
}
"#,
    );
}

/// The line clang gives a call whose name and `(` are on different lines:
/// the name's (g++ gives the parenthesis's).
#[test]
fn source_location_lines_are_where_the_call_begins() {
    let source = "unsigned ln(unsigned l = __builtin_LINE()) { return l; }
int main() {
  unsigned a = ln
    ();
  return a;
}
";
    assert_eq!(evaluated(source), Ok(3));
}

/// GNU statement expressions, as Chromium's `HANDLE_EINTR` writes them:
/// the last statement's value, locals of their own, loops inside, a
/// `void` one, and one whose value outlives a destructor run at its end.
#[test]
fn statement_expressions_give_their_last_statement_s_value() {
    same(
        "statement_expressions",
        r#"
static int calls = 0;
int attempt(int n) { ++calls; return calls < n ? -1 : calls * 10; }
struct Noisy { int* p; ~Noisy() { *p += 100; } };
#define RETRY(x)                                  \
  ({                                              \
    int counter = 0;                              \
    decltype(x) result;                           \
    do {                                          \
      result = (x);                               \
    } while (result == -1 && counter++ < 100);    \
    result;                                       \
  })
int main() {
    int a = RETRY(attempt(3));
    int b = ({ int x = 4; int y = 5; x * y; }) + 1;
    int c = 0;
    ({ c += 7; (void)0; });
    ({ for (int i = 0; i < 3; ++i) c += i; });
    int d = ({ Noisy n{&c}; c + 1; });
    long e = ({ long v = 2; v << 3; });
    return a + b + c + d + (int)e;
}
"#,
    );
}

/// `float`: four bytes, each result rounded to binary32, globals with a
/// `float` initializer (as skia's `g_text_contrast`), conversions both
/// ways, `float` literals, and a `float` passed to `...` as a `double`.
#[test]
fn floats_are_binary32_and_round_each_result() {
    same(
        "floats",
        r#"
extern "C" int snprintf(char*, unsigned long, const char*, ...);
extern "C" unsigned long strlen(const char*);
namespace { float g_contrast = 0.2; float g_gamma = 1.2f; }
struct Pixel { float r; float g; char tag; };
float scale(float x, int n) { return x * n / 3; }
int main() {
    int score = 0;
    float a = 0.1f, b = 0.2f;
    double sum_d = 0.1 + 0.2;
    float sum_f = a + b;
    if (sum_f != (float)sum_d) score += 1;
    if ((double)sum_f != sum_d) score += 2;
    if (sizeof(float) == 4 && sizeof(Pixel) == 12) score += 4;
    Pixel p{1.5f, g_contrast, 'x'};
    p.r *= 3;
    if (p.r == 4.5f) score += 8;
    if (g_contrast == 0.2f && g_contrast != 0.2) score += 16;
    float big = 16777217;  // rounds to 2^24
    if ((long)big == 16777216) score += 32;
    int back = (int)(g_gamma * 10.0f);
    score += back;  // 12
    char text[32];
    snprintf(text, sizeof text, "%.9g", scale(g_contrast, 7));
    score += (int)strlen(text);
    float acc = 0;
    for (int i = 0; i < 10; ++i) acc += 0.1f;
    if (acc != 1.0f) score += 64;
    return score;
}
"#,
    );
}

/// A class template's specialization naming its template with other
/// arguments inside itself, the way `base::span`'s dynamic-extent partial
/// specialization returns `span<element_type>` from `first()`, and an
/// `auto` result deduced past a lambda that a check's `else` holds (as
/// `CHECK` expands), whose own `return` is not the function's.
#[test]
fn a_specialization_names_its_template_and_auto_skips_a_lambda_s_return() {
    same(
        "specialization_names_template",
        r#"
typedef unsigned long size_t;
struct Failure { int code; };
inline constexpr size_t dyn = static_cast<size_t>(-1);
template <typename T, size_t N = dyn, typename P = T*> class sp;
template <typename T, size_t N, typename P> class sp {
 public:
  T* p_;
};
template <typename T, typename P> class sp<T, dyn, P> {
 public:
  using element_type = T;
  constexpr sp(T* p, size_t n) : p_(p), n_(n) {}
  constexpr sp(const sp&) noexcept = default;
  constexpr sp(sp&&) noexcept = default;
  constexpr sp& operator=(const sp&) noexcept = default;
  constexpr sp& operator=(sp&&) noexcept = default;
  constexpr auto first(size_t c) const {
    if (c <= n_) ; else [&]() { return Failure{1}; }();
    return sp<element_type>(p_, c);
  }
  constexpr auto rest(size_t c) const {
    if (c <= n_) ; else [&]() { return Failure{2}; }();
    return sp<element_type, dyn, element_type*>(p_ + c, n_ - c);
  }
  size_t size() const { return n_; }
  T* p_;
  size_t n_;
};
template <typename T> struct box {
  T v;
  auto again() const { return box<T>{v + 1}; }
};
int walk(sp<const unsigned char> data) {
  int n = 0;
  while (data.size() > 2) {
    data = data.first(data.size() - 1);
    n += data.p_[data.size() - 1];
  }
  data = data.rest(1);
  return n * 10 + data.p_[0];
}
int main() {
  const unsigned char d[6] = {1, 2, 3, 4, 5, 6};
  box<int> b{3};
  return walk(sp<const unsigned char>(d, 6)) + b.again().again().v;
}
"#,
    );
}

/// A `float` as a condition, negated and converted to `bool`: compared
/// with a zero of its own width.
#[test]
fn a_float_is_a_condition() {
    same(
        "float_conditions",
        r#"
int main() {
    float x = 1.5f;
    float z = 0.0f;
    int r = 0;
    if (x) r += 1;
    if (z) r += 2;
    if (!z) r += 4;
    bool b = x;
    r += b ? 8 : 0;
    r += static_cast<bool>(z) ? 16 : 32;
    while (x) { x = 0.0f; r += 64; }
    return r;
}
"#,
    );
}

/// A statement expression that returns from inside an enclosing
/// expression with a temporary still to destroy: the temporary is
/// destroyed on the way out, and once more only where the return is not
/// taken.
#[test]
fn a_statement_expression_returns_past_an_enclosing_temporary() {
    same(
        "statement_expression_returns",
        r#"
static int destroyed = 0;
struct N { int v; ~N() { destroyed += v; } };
int f(int k) { return (N{1}, ({ ({ if (k > 0) return 7; 0; }); }) + 3); }
int g() { return (N{4}, ({ ({ return 5; 0; }); })); }
int main() {
    int a = f(1);
    int d1 = destroyed;
    int b = f(0);
    int d2 = destroyed;
    int c = g();
    return a + b * 2 + d1 * 10 + d2 * 20 + c + (destroyed - d2) * 3;
}
"#,
    );
}

/// `__builtin_return_address` and `__builtin_extract_return_addr`, as
/// base::Location records its caller: a pointer kept, never followed.
#[test]
fn a_return_address_is_kept_as_a_pointer() {
    same(
        "return_address",
        r#"
typedef unsigned long uintptr_t;
struct Location {
    const char* file;
    int line;
    uintptr_t pc;
};
__attribute__((noinline)) Location Current(const char* file, int line) {
    return Location{file, line,
        reinterpret_cast<uintptr_t>(__builtin_extract_return_addr(__builtin_return_address(0)))};
}
const void* GetProgramCounter() { return __builtin_extract_return_addr(__builtin_return_address(0)); }
int main() {
    Location here = Current("a.cc", 42);
    const void* pc = GetProgramCounter();
    (void)pc;
    (void)here.pc;
    return here.line + (here.file[0] == 'a' ? 1 : 0);
}
"#,
    );
}

/// Lambdas with a template parameter list: called with the arguments
/// written (`.template operator()<3>()`), with arguments deduced, with a
/// parameter of a namespace's enumeration type, and right where made.
#[test]
fn a_lambda_with_template_parameters_is_called_with_arguments() {
    same(
        "template_lambdas",
        r#"
namespace base { enum FeatureState { A, B }; }
template <int N> struct K { static constexpr int v = N; };
int extra() { return ([]<base::FeatureState kD>() { return static_cast<int>(kD) + 2; }.template operator()<(base::B)>()); }
int main() {
  auto f = []<int N>() { return N * 2; };
  auto g = []<typename T>(T x) { return x + 1; };
  int a = f.template operator()<3>();
  int b = g(4);
  int c = ([]<int M>() { return K<M>::v; }.template operator()<(5)>());
  return a + b + c + extra();
}
"#,
    );
}

/// base::Feature's state storage, as `BASE_FEATURE` makes it: a lambda
/// with a template parameter called where it is made, `decltype([] {})`
/// a type of its own each time, and the variable template's
/// specialization for it an object of its own, initialized when the
/// program starts.
#[test]
fn each_feature_s_state_storage_is_its_own_object() {
    same(
        "feature_state_storage",
        r#"
typedef unsigned int uint32_t;
enum FeatureState { FEATURE_DISABLED_BY_DEFAULT, FEATURE_ENABLED_BY_DEFAULT };
struct Storage { uint32_t tags[4]; };
template <typename Tag, uint32_t initial>
inline constinit Storage storage{{initial, 0, 0, 0}};
template <uint32_t k>
constexpr void* Tagged(Storage& s) { return &s.tags[k]; }
struct Feature {
  const char* name;
  void* state;
  constexpr Feature(const char* n, void* s) : name(n), state(s) {}
};
#define STATE(d)                                                   \
  ([]<FeatureState kD>() {                                         \
    static_assert(kD <= FEATURE_ENABLED_BY_DEFAULT);               \
    return Tagged<static_cast<uint32_t>(kD)>(                      \
        storage<decltype([] {}), 7>);                              \
  }.template operator()<(d)>())
constinit const Feature kA("A", STATE(FEATURE_ENABLED_BY_DEFAULT));
constinit const Feature kB("B", STATE(FEATURE_DISABLED_BY_DEFAULT));
int main() {
  uint32_t* a = static_cast<uint32_t*>(kA.state);
  uint32_t* b = static_cast<uint32_t*>(kB.state);
  *b += 1;
  return (a[-1] == 7) + (*b == 8) * 2 + (a - 1 != b) * 4 + (kA.name[0] == 'A') * 8;
}
"#,
    );
}

/// `?:` choosing between class prvalues, one of them a comma expression
/// (as libc++'s `string_view::substr` writes it).
#[test]
fn a_conditional_chooses_between_class_objects() {
    same(
        "conditional_class_objects",
        r#"
struct P { int a; int b; };
static int n = 0;
void f() { ++n; }
P g(int c) { return c > 2 ? (f(), P{1, 2}) : P{c, 3}; }
P h() { P p = (f(), P{4, 5}); return p; }
int main() { P x = g(5); P y = g(1); P z = h(); return x.a + x.b * 2 + y.a * 4 + y.b * 8 + z.a + n * 16; }
"#,
    );
}

/// What the return and frame address builtins give when the program runs
/// as no machine code: null for an address, and the address given back
/// by the two that adjust one. Not compared with a native build, whose
/// addresses are its own.
#[test]
fn return_and_frame_addresses_are_null_and_adjusting_one_gives_it_back() {
    let source = r#"
int main() {
    int x = 0;
    int r = 0;
    if (__builtin_return_address(0) == nullptr) r += 1;
    if (__builtin_frame_address(0) == nullptr) r += 2;
    if (__builtin_extract_return_addr(&x) == &x) r += 4;
    if (__builtin_frob_return_addr(&x) == &x) r += 8;
    return r;
}
"#;
    assert_eq!(evaluated(source), Ok(15));
}

/// `?:` choosing between class prvalues with a destructor builds the
/// chosen one in the result: no copy, one object destroyed, and a class
/// that cannot be copied or moved is fine.
#[test]
fn a_conditional_s_class_prvalue_is_built_in_its_result() {
    same(
        "conditional_class_elided",
        r#"
static int destroyed = 0;
static int copies = 0;
struct S {
    int v;
    S(int v) : v(v) {}
    S(const S& o) : v(o.v) { ++copies; }
    ~S() { ++destroyed; }
};
struct N {
    int v;
    N(int v) : v(v) {}
    N(const N&) = delete;
    ~N() { ++destroyed; }
};
S pick(bool c) { return c ? S{1} : S{2}; }
static int argc = 1;
int main() {
    int sum = 0;
    {
        S s = argc > 0 ? S{3} : S{4};
        sum += s.v;
    }
    int after_one = destroyed;
    {
        N n = argc > 5 ? N{5} : N{6};
        sum += n.v;
    }
    S t = pick(argc > 5);
    sum += t.v;
    S u(7);
    S w = argc > 0 ? u : S{8};
    sum += w.v;
    return sum + after_one * 32 + destroyed * 64 + copies * 16;
}
"#,
    );
}

/// A variable template's primary, partial and explicit specializations
/// are each their own object, though a partial specialization's own
/// parameters, or an explicit one's none, are the same for several.
#[test]
fn each_variable_template_specialization_is_its_own_object() {
    same(
        "variable_specializations_apart",
        r#"
template <class T> int slot = 1;
template <class T> int slot<T*> = 2;
template <> int slot<char> = 3;
template <> int slot<short> = 4;
int main() {
    slot<int> += 10;
    slot<int*> += 20;
    slot<char> += 40;
    slot<short> += 80;
    return slot<int> + slot<int*> + slot<char> + slot<short> + slot<long> + slot<long*> * 2;
}
"#,
    );
}

/// A variable template's specialization initialized to an address is set
/// before any initializer runs, so one run earlier reads it.
#[test]
fn an_address_in_a_variable_template_is_set_before_initializers_run() {
    same(
        "variable_specialization_address_first",
        r#"
int* get();
int* q = get();
int x = 5;
template <class T> int* p = &x;
int* get() { return p<int>; }
int main() { return (q == &x) + (q ? *q * 2 : 0); }
"#,
    );
}

/// An array member, or an array's arrays, initialized from a list with
/// their braces elided: as `std::array` is from `{true, false, ...}`.
#[test]
fn an_array_member_s_braces_may_be_elided() {
    same(
        "array_brace_elision",
        r#"
template <class T, unsigned long N> struct Array { T elems[N]; T operator[](unsigned long i) const { return elems[i]; } };
const Array<bool, 8> kFlags = { true, false, true, true, false, false, true, false };
struct Pair { int a[2]; int b; };
int main() {
    Array<int, 4> local = { 1, 2, 3 };
    Pair p = { 4, 5, 6 };
    Pair q = { { 7 }, 8 };
    int grid[2][3] = { 1, 2, 3, 4, 5 };
    const char* names[2][2] = { "a", "bb", "ccc" };
    char words[2][4] = { "abc", "de" };
    int r = 0;
    for (int i = 0; i < 8; ++i) r = r * 2 + kFlags[i];
    r += local[0] + local[1] * 2 + local[2] * 3 + local[3] * 4;
    r += p.a[0] + p.a[1] + p.b + q.a[0] + q.a[1] + q.b;
    r += grid[1][1] * grid[0][2] + grid[1][2];
    r += (names[1][0][2] == 'c') + (names[1][1] == nullptr) + words[1][1] - 'a';
    return r % 251;
}
"#,
    );
}

/// An array of unknown bound counts the elements its list initializes:
/// with braces elided, `int[][2]` from `{1, 2, 3, 4}` has two rows.
#[test]
fn an_array_s_bound_counts_brace_elided_rows() {
    same(
        "array_bound_brace_elision",
        r#"
int global[][3] = { 1, 2, 3, 4 };
const char* names[][2] = { "a", "b", "c" };
int main() {
    int flat[][2] = { 1, 2, 3, 4 };
    int mixed[][2] = { { 1, 2 }, 3, 4, 5 };
    char words[][4] = { "abc", "de", "f" };
    int cube[][2][2] = { 1, 2, 3, 4, 5 };
    int r = sizeof(flat) / sizeof(flat[0]);
    r = r * 10 + sizeof(mixed) / sizeof(mixed[0]);
    r = r * 10 + sizeof(words) / sizeof(words[0]);
    r = r * 10 + sizeof(cube) / sizeof(cube[0]);
    r = r * 10 + sizeof(global) / sizeof(global[0]);
    r = r * 10 + sizeof(names) / sizeof(names[0]);
    return (r + flat[1][1] + mixed[2][0] + mixed[2][1] + cube[1][0][0] + global[1][0] + words[2][0]) % 251;
}
"#,
    );
}

/// A pack expansion stands for its elements in a brace-elided list, an
/// empty one for none.
#[test]
fn an_array_s_bound_counts_a_pack_s_elements() {
    same(
        "array_bound_pack_elision",
        r#"
template <int... N> int rows() {
    int a[][2] = { { 1, 2 }, N... };
    return sizeof(a) / sizeof(a[0]) * 10 + a[0][1];
}
int main() { return rows<>() + rows<3, 4, 5>() * 3; }
"#,
    );
}

/// An element that takes no initializer, `int[][0]` from `{1}`, leaves
/// the list more initializers than the array has.
#[test]
fn an_array_of_empty_rows_takes_no_initializer() {
    let got = evaluated("int main() { int a[][0] = { 1 }; return sizeof(a); }");
    assert!(got.is_err(), "{got:?}");
}

/// A static local of class type is built the first time control passes
/// it, and keeps its state: absl's btree's empty node, whose constructor
/// points it at itself.
#[test]
fn a_static_local_object_is_built_once() {
    same(
        "static_local_object",
        r#"
int built = 0;
struct Counter { int n; Counter(int start) : n(start) { ++built; } int next() { return ++n; } };
struct Node { Node* parent; int count = 3; constexpr Node() : parent(this) {} };
int tick() { static Counter c(10); return c.next(); }
Node* empty() { alignas(8) static constexpr Node node; return const_cast<Node*>(&node); }
int main() {
    int r = tick();
    r += tick() * 2;
    Node* a = empty();
    Node* b = empty();
    return r + built * 100 + (a == b) * 50 + (a->parent == a) * 20 + a->count;
}
"#,
    );
}

/// `__func__` and its GNU spellings hold the enclosing function's name;
/// `__extension__` before an expression changes nothing.
#[test]
fn a_function_s_name_is_a_string() {
    same(
        "function_name_strings",
        r#"
namespace n { struct S { static int size() { return sizeof(__func__) + sizeof(__FUNCTION__) * 10; } }; }
int length(const char* s) { int n = 0; while (s[n]) ++n; return n; }
int main() {
    constexpr int k = __extension__ 3;
    const char* a = __func__;
    const char* b = __func__;
    return n::S::size() + length(__func__) * 2 + (__func__[0] == 'm') + __extension__ k + (a == b) * 50;
}
"#,
    );
}

/// `&&` and `||` between objects of classes that convert to `bool`, with
/// no `operator&&` declared: built in, each side converted, the right
/// evaluated only when it decides, as `std::is_same<A, B>() && ...` is.
#[test]
fn logical_operators_convert_class_operands() {
    same(
        "logical_class_operands",
        r#"
template <class T, T v> struct constant { static constexpr T value = v; constexpr operator T() const { return value; } };
template <class T> struct is_int : constant<bool, false> {};
template <> struct is_int<int> : constant<bool, true> {};
int calls = 0;
struct Flag { bool on; explicit operator bool() const { ++calls; return on; } };
template <class T> constexpr bool both = is_int<T>() && is_int<int>();
int main() {
    bool a = is_int<int>() && is_int<long>();
    bool b = is_int<long>() || is_int<int>();
    Flag yes{true}, no{false};
    bool c = no && yes;
    bool d = yes || no;
    return a + b * 2 + c * 4 + d * 8 + both<int> * 16 + both<char> * 32 + calls * 64;
}
"#,
    );
}

/// A constructor's member initializers name its bases in a pack
/// expansion, as absl's `CompressedTuple` does: one base for each element,
/// each initialized from its own argument.
#[test]
fn bases_are_initialized_by_a_pack_expansion() {
    same(
        "base_pack_expansion",
        r#"
template <class T> struct no_ref { using type = T; };
template <class T> struct no_ref<T&> { using type = T; };
template <class T> T&& forward(typename no_ref<T>::type& t) { return static_cast<T&&>(t); }
template <unsigned long... I> struct seq {};
template <class T, T v> struct constant { static constexpr T value = v; };
template <class T, unsigned long I> struct Storage { T value; constexpr Storage() = default; template <class V> explicit Storage(int, V&& v) : value(forward<V>(v) * (I + 1)) {} };
template <class S, class... Ts> struct Impl;
template <unsigned long... I, class... Ts>
struct Impl<seq<I...>, Ts...> : Storage<Ts, constant<unsigned long, I>::value>... {
    template <class... Vs> explicit Impl(int tag, Vs&&... args) : Storage<Ts, I>(tag, forward<Vs>(args))... {}
};
int main() {
    Impl<seq<0, 1, 2>, int, long, short> t(0, 3, 4L, 5);
    Storage<int, 0>& a = t;
    Storage<long, 1>& b = t;
    Storage<short, 2>& c = t;
    return a.value + b.value * 10 + c.value;
}
"#,
    );
}

/// A floating global initialized from an integer constant, as Skia's
/// `const SkScalar kMaxDashCount = 1000000;` is.
#[test]
fn a_floating_global_takes_an_integer_constant() {
    same(
        "floating_global_integer",
        r#"
typedef float Scalar;
const Scalar kMax = 1000000;
const double kBig = 16777217;
const float kOdd = 16777217;
static float counts[2] = { 3, 4 };
int main() { return (kMax == 1e6f) + (kBig == 16777217.0) * 2 + (kOdd == 16777216.0f) * 4 + int(counts[1]) * 8; }
"#,
    );
}

/// `x = {a, b}` for an object of a class: assigned an object of its class
/// the list initializes, as absl's btree iterator does with
/// `*this = {node, position};`.
#[test]
fn a_braced_list_is_assigned_to_an_object() {
    same(
        "braced_assignment",
        r#"
int assigned = 0;
struct P { int a, b; P& operator=(const P& o) { a = o.a; b = o.b; ++assigned; return *this; } void reset(int x) { *this = { x, x + 1 }; } };
struct Q { int a = 1; long b = 2; };
int main() {
    P p{1, 2};
    p = { 5, 6 };
    p.reset(9);
    Q q;
    q = { 7 };
    q = {};
    return p.a * 10 + p.b + assigned * 100 + q.a + int(q.b);
}
"#,
    );
}

/// `P::template f<T>()`: a dependent name's member template, called in an
/// expression and in a constant, as absl's btree does.
#[test]
fn a_dependent_member_template_is_named_with_template() {
    same(
        "dependent_template_keyword",
        r#"
struct Params { template <class T> static constexpr bool multi() { return sizeof(T) > 4; } template <class T> static int size() { return sizeof(T); } };
template <class P> int run() {
    constexpr bool k = P::template multi<long>();
    return P::template size<short>() * 10 + k + P::template multi<char>() * 4;
}
int main() { return run<Params>(); }
"#,
    );
}

/// `__builtin_invoke`, which libc++'s `std::invoke` and `invoke_result`
/// are made of where the compiler has it (GCC has not: there the call is
/// written out, for the same result).
#[test]
fn builtin_invoke_calls_and_types() {
    same(
        "builtin_invoke",
        r#"
#if __has_builtin(__builtin_invoke)
#define INVOKE(f, ...) __builtin_invoke(f, __VA_ARGS__)
#else
#define INVOKE(f, ...) (f)(__VA_ARGS__)
#endif
template <class T> T&& declval();
template <class F, class... A> using result = decltype(INVOKE(declval<F>(), declval<A>()...));
template <class R> struct K { static constexpr int v = 1; };
template <> struct K<bool> { static constexpr int v = 2; };
template <> struct K<long> { static constexpr int v = 3; };
struct Less { bool operator()(const int& a, const int& b) const { return a < b; } };
long twice(int x) { return 2L * x; }
int main() {
    Less less;
    int r = INVOKE(less, 1, 2) + INVOKE(twice, 5) * 2 + INVOKE(&twice, 1);
    return r + K<result<Less, int, int>>::v * 30 + K<result<long (*)(int), int>>::v * 100;
}
"#,
    );
}

/// A partial specialization for a function type, `R<F(Args...)>`, as
/// absl's `result_of` is.
#[test]
fn a_partial_specialization_matches_a_function_type() {
    same(
        "function_type_specialization",
        r#"
template <class T> struct Sig;
template <class F, class... A> struct Sig<F(A...)> { using type = F; static constexpr int count = sizeof...(A); };
template <class T> using first = typename Sig<T>::type;
struct S { int x; };
struct Cmp { bool operator()(const S&, const S&) const { return true; } };
int main() {
    first<long(int, char)> a = 3;
    first<Cmp(const S&, const S&)> c;
    char x = 1;
    int casts = long(x) + char(x) * 2;
    return sizeof(a) + Sig<Cmp(const S&, const S&)>::count * 10 + Sig<void()>::count * 100
        + Sig<long(S, S*, int)>::count * 3 + c(S{1}, S{2}) + casts;
}
"#,
    );
}

/// A constant function's parameter hides a function of its name, even
/// when it is called in parentheses: `(comp)(0)`.
#[test]
fn a_parameter_hides_a_function_called_in_parentheses() {
    same(
        "constant_parenthesized_parameter",
        r#"
constexpr int comp(int) { return 9; }
struct F { constexpr int operator()(int) const { return 3; } };
constexpr int g(F comp) { return (comp)(0); }
constexpr int h() { return (comp)(0); }
template <int N> struct K { static constexpr int v = N; };
int main() { return K<g(F{})>::v * 10 + K<h()>::v; }
"#,
    );
}

/// `this->Base::clear();` and `Base::mutable_allocator()` with `using Base
/// = typename D::B;`: a base named through the derived class by an alias
/// to its injected-class-name, as absl's btree_set reaches the
/// btree_container it derives from, whose `clear` the derived class
/// overloads. Read as the derived class, `Base::clear()` would be its
/// own, and the base's would never run.
#[test]
fn a_base_named_by_an_alias_is_reached() {
    same(
        "base_named_by_alias",
        r#"
template <class P> struct btree {
    void clear() { if (!empty()) reset(); }
    int n;
    btree() : n(1) {}
    bool empty() const { return false; }
    void reset() { n = 0; }
};
template <class P> struct btree_container : btree<P> {
    typedef int allocator_type;
    allocator_type& mutable_allocator() { return a; }
    allocator_type a;
    btree_container() : a(7) {}
};
template <class P> struct btree_set : btree_container<P> {
    using Base = typename btree_set::btree_container;
    void clear() { this->Base::clear(); }
    void clear(int) {
        this->Base::clear();
        Base::mutable_allocator() = 3;
    }
};
int main() {
    btree_set<int> s;
    s.clear(0);
    int r = s.n * 10 + int(s.a);
    btree_set<int> t;
    t.clear();
    return r + t.n;
}
"#,
    );
}

#[test]
fn a_using_declaration_names_the_specialized_base_alias() {
    same(
        "specialized_base_alias",
        r#"
struct A { int f() { return 1; } };
struct B { int f() { return 2; } };
namespace ns {
template <class T> struct Provider { using Scope = B; };
template <> struct Provider<int> { using Scope = A; };
}
using Scope = A;
struct Mid : ns::Provider<int> {
    using ns::Provider<int>::Scope;
};
struct D : A, B, Mid { using Mid::Scope; };
struct E : A, B, ns::Provider<int> {
    using ns::Provider<int>::Scope;
};
int main() { D d; E e; return d.Scope::f() + e.Scope::f(); }
"#,
    );
}

#[test]
fn an_alias_names_an_indirect_base() {
    same(
        "indirect_base_alias",
        r#"
struct A { int f() { return 1; } };
struct B : A { int f() { return 2; } };
struct D : B { using First = A; using Scope = First; int f() { return 3; } };
int main() { D d; return d.Scope::f(); }
"#,
    );
}

#[test]
fn an_alias_can_have_the_same_name_as_its_base() {
    same(
        "same_name_base_alias",
        r#"
struct B { int f() { return 9; } };
namespace ns {
struct B { int f() { return 1; } };
struct D : B { using B = B; int f() { return 2; } };
}
int main() { ns::D d; return d.B::f(); }
"#,
    );
}

#[test]
fn an_objects_injected_class_name_hides_an_inherited_alias() {
    same(
        "injected_class_hides_alias",
        r#"
struct A { int f() { return 1; } };
struct B { using D = A; };
struct D : A, B { int f() { return 2; } };
struct C { using T = A; };
template <class X> struct T : A, C { int f() { return 3; } };
int main() { D d; T<int> t; return d.D::f() + t.T::f(); }
"#,
    );
}

#[test]
fn a_virtual_base_alias_is_hidden_by_a_more_derived_alias() {
    same(
        "virtual_base_hidden_alias",
        r#"
struct A { int f() { return 1; } };
struct B { int f() { return 2; } };
struct Source { using Scope = A; };
struct Left : virtual Source {};
struct Right : virtual Source { using Scope = B; };
struct D : A, B, Left, Right {};
struct E : A, B, Right, Left {};
using Scope = B;
int main() { D d; E e; return d.Scope::f() + e.Scope::f(); }
"#,
    );
}

#[test]
fn a_field_does_not_hide_a_virtual_base_type_qualifier() {
    same(
        "virtual_base_type_qualifier",
        r#"
struct A { int f() { return 1; } };
struct B { int f() { return 2; } };
struct Source { using Scope = A; };
struct Left : virtual Source {};
struct Right : virtual Source { int Scope; };
struct D : A, B, Left, Right {};
using Scope = B;
int main() { D d; return d.Scope::f(); }
"#,
    );
}

/// A base's member of the base's own name hides the base's name.
#[test]
fn a_base_s_member_of_its_own_name_is_found() {
    same(
        "base_member_named_like_base",
        r#"
struct B { int B = 7; };
struct D : B {};
int main() { D d; d.B += 1; return d.B; }
"#,
    );
}

/// GCC's and Clang's `NULL` in C++, `__null`: a null pointer constant.
#[test]
fn gnu_null_is_a_null_pointer_constant() {
    same(
        "gnu_null",
        r#"
static int x = 3;
int* pick(bool b) { return b ? &x : __null; }
int main() {
    int* p = __null;
    const char* s = __null;
    int r = 0;
    if (p == __null) r += 1;
    if (!s) r += 2;
    if (pick(true) != __null) r += 4;
    if (pick(false) == __null) r += 8;
    return r;
}
"#,
    );
}

/// A base class named through its derived class's scope by its
/// injected-class-name: `typename D::Base`, as absl's `btree_map` names its
/// container base to bring in its members.
#[test]
fn a_base_is_named_through_the_derived_class() {
    same(
        "injected_base_name",
        r#"
template <class T> struct Container { bool empty() const { return v == 0; } int size() const { return v; } int v = 2; };
template <class T> struct SetContainer : public Container<T> {};
template <class T> struct MapContainer : public SetContainer<T> {};
template <class K, class V>
class Map : public MapContainer<K> {
    using Base = typename Map::MapContainer;
    using Top = typename Map::Container;
public:
    Map() {}
    using Base::Base;
    using Base::empty;
    using Top::size;
};
int main() { Map<int, long> m; return (m.empty() ? 5 : 1) + m.size() * 10; }
"#,
    );
}

/// Constant evaluation of what absl's `GetFromListOr` does: a function
/// named in parentheses and called, `(std::min)(N, sizeof...(P))`, with
/// an alias template's value argument of its parameter's type, and a
/// constant object's call operator.
#[test]
fn a_constant_calls_a_parenthesized_function_and_a_call_operator() {
    same(
        "constant_parenthesized_call",
        r#"
template <unsigned long I, class... T> struct Pick;
template <class H, class... T> struct Pick<0, H, T...> { using type = H; };
template <unsigned long I, class H, class... T> struct Pick<I, H, T...> { using type = typename Pick<I - 1, T...>::type; };
struct Less { constexpr bool operator()(const unsigned long& a, const unsigned long& b) const { return a < b; } };
template <class T> constexpr const T& least(const T& a, const T& b) { return Less()(b, a) ? b : a; }
template <class Or, unsigned long N, class... P>
using GetOr = typename Pick<(least)(N, sizeof...(P)), P..., Or>::type;
template <unsigned long N> constexpr unsigned long Least = (least)(N, 3ul);
constexpr unsigned long Align() { return 8; }
int main() {
    GetOr<long, 1> a = 3;
    GetOr<long, 0, short> b = 4;
    GetOr<long, 1, short, char> c = 5;
    alignas(Align()) static int aligned = 6;
    return sizeof(a) + sizeof(b) * 10 + sizeof(c) * 100 + a + b + c + Least<7> + Least<1> + aligned;
}
"#,
    );
}

/// `return &operator*();`: a member function calls an operator function
/// of its own class by name, as absl's btree iterator does.
#[test]
fn an_operator_function_is_called_by_name() {
    same(
        "operator_called_by_name",
        r#"
struct It {
    int* p;
    int& operator*() const { return *p; }
    int* operator->() const { return &operator*(); }
    int twice() const { return operator*() * 2; }
};
int main() {
    int x = 21;
    It i{&x};
    return *i.operator->() + i.twice();
}
"#,
    );
}

/// `Less(c)`: a class with no constructor written takes another class's
/// object through that class's explicit conversion function, as absl's
/// btree turns its adapted comparator back into `std::less`.
#[test]
fn an_explicit_conversion_function_makes_an_object() {
    same(
        "explicit_conversion_constructs",
        r#"
struct Less { int tag = 3; };
struct Adapted {
    int n;
    explicit operator Less() const { Less l; l.tag = n; return l; }
};
const Adapted& comp(const Adapted& a) { return a; }
int main() {
    Adapted a{7};
    Less l = Less(comp(a));
    Less m(a);
    return l.tag * 10 + m.tag;
}
"#,
    );
}

/// C++20's `<=>`: built in on scalars, giving the comparison category
/// `<compare>` declares, and `a < b` rewritten as `(a <=> b) < 0` for a
/// class that declares only `<=>`, as libc++'s `std::string` does.
#[test]
fn relational_operators_are_rewritten_from_three_way_comparison() {
    same(
        "three_way_rewrite",
        r#"
namespace std {
struct strong_ordering {
    signed char v;
    static const strong_ordering less, equal, equivalent, greater;
    friend constexpr bool operator<(strong_ordering a, int) { return a.v < 0; }
    friend constexpr bool operator>(strong_ordering a, int) { return a.v > 0; }
    friend constexpr bool operator<=(strong_ordering a, int) { return a.v <= 0; }
    friend constexpr bool operator>=(strong_ordering a, int) { return a.v >= 0; }
    friend constexpr bool operator<(int, strong_ordering a) { return 0 < a.v; }
    friend constexpr bool operator>(int, strong_ordering a) { return 0 > a.v; }
};
inline constexpr strong_ordering strong_ordering::less{-1}, strong_ordering::equal{0},
    strong_ordering::equivalent{0}, strong_ordering::greater{1};
struct partial_ordering {
    signed char v;
    static const partial_ordering less, equivalent, greater, unordered;
};
inline constexpr partial_ordering partial_ordering::less{-1}, partial_ordering::equivalent{0},
    partial_ordering::greater{1}, partial_ordering::unordered{-127};
}
struct Word {
    int n;
    friend std::strong_ordering operator<=>(const Word& a, const Word& b) { return a.n <=> b.n; }
};
struct Mixed {
    long k;
    std::strong_ordering operator<=>(int i) const { return k <=> i; }
};
int main() {
    Word a{3}, b{5};
    int r = (a < b) + (b > a) * 2 + (a <= a) * 4 + (b >= a) * 8 + (b < a) * 16;
    Mixed m{7};
    r += (m < 9) * 32 + (9 < m) * 64 + (m > 2) * 128;
    double x = 1.5;
    r += ((x <=> 2.0).v == -1) * 256 + ((x <=> 1.5).v == 0) * 512;
    int* p = &r;
    r += ((p <=> p).v == 0) * 1024;
    return r % 251 + r / 251;
}
"#,
    );
}

/// `get<0>(t)`: a pack the explicit template arguments do not reach is
/// deduced from the call's arguments, and `T&` where `T` is `int&&` is
/// `int&`, as libc++'s `std::get` on a `tuple<int&&>` has them.
#[test]
fn a_pack_after_explicit_arguments_is_deduced() {
    same(
        "pack_after_explicit_arguments",
        r#"
template <class T> struct holder { T v; holder(T&& a) : v(static_cast<T&&>(a)) {} };
template <class T> struct id { typedef T type; };
template <int I, class T> typename id<T>::type& get(holder<T>& h) { return static_cast<typename id<T>::type&>(h.v); }
template <int I, class T> T&& take(holder<T>& h) { return static_cast<T&&>(h.v); }
template <class... T> struct tup;
template <class T> struct tup<T> { T v; tup(T&& a) : v(static_cast<T&&>(a)) {} };
template <class A, class B> struct tup<A, B> { A a; B b; };
template <unsigned long I, class... T> struct element;
template <class T> struct element<0, tup<T>> { using type = T; };
template <unsigned long I, class... T> typename element<I, tup<T...>>::type& get(tup<T...>& t) { return t.v; }
template <unsigned long I, class... T> int count(tup<T...>&) { return I * 10 + sizeof...(T); }
int main() {
    int x = 4;
    holder<int&&> h{static_cast<int&&>(x)};
    get<0>(h) += 3;
    holder<int&> g{x};
    take<0>(g) *= 2;
    tup<int&&> t(static_cast<int&&>(x));
    get<0>(t) += 1;
    tup<int, long> u{1, 2};
    return x + count<3>(u) + count<1>(t);
}
"#,
    );
}

/// `static_cast<Leaf<I, T>&>(impl)`: a reference to a base class of a
/// pack expansion of bases, as libc++'s tuple reads its elements.
#[test]
fn a_cast_to_a_base_reference_finds_a_pack_s_base() {
    same(
        "cast_to_pack_base",
        r#"
template <class T> struct is_final { static constexpr bool value = false; };
template <unsigned long I, class T, bool = is_final<T>::value> struct leaf {
    T v;
    leaf(T a) : v(static_cast<T&&>(a)) {}
    T& get() { return v; }
};
template <unsigned long... I> struct seq {};
template <class S, class... T> struct impl;
template <unsigned long... I, class... T> struct impl<seq<I...>, T...> : leaf<I, T>... {
    impl(T... a) : leaf<I, T>(static_cast<T&&>(a))... {}
};
struct Base { int b = 5; };
struct Derived : Base { int d = 7; };
int main() {
    impl<seq<0, 1>, int, long&&> t(3, 9L);
    long x = 11;
    impl<seq<0>, long&&> u(static_cast<long&&>(x));
    static_cast<leaf<0, long&&>&>(u).get() += 1;
    Derived d;
    static_cast<Base&>(d).b += 1;
    const Base& cb = static_cast<const Base&>(d);
    return static_cast<leaf<0, int>&>(t).get() + int(x) + cb.b * 10 + static_cast<Derived&>(static_cast<Base&>(d)).d;
}
"#,
    );
}

/// `tuple<T&&...>(t...)`: a class template named with a pack expansion
/// of a pattern, made by a functional cast, as `std::forward_as_tuple`
/// does, for no elements and for some.
#[test]
fn a_functional_cast_names_a_pack_expansion_s_class() {
    same(
        "pack_expansion_class_cast",
        r#"
template <class... T> struct tup;
template <> struct tup<> { int n = 0; };
template <class A> struct tup<A> { A a; int n = 1; tup(A x) : a(static_cast<A>(x)) {} };
template <class A, class B> struct tup<A, B> { A a; B b; int n = 2; tup(A x, B y) : a(static_cast<A>(x)), b(static_cast<B>(y)) {} };
template <class... T> tup<T&&...> forward_as(T&&... t) { return tup<T&&...>(static_cast<T&&>(t)...); }
struct S { int v = 3; };
int main() {
    int x = 4;
    S s;
    auto e = forward_as();
    auto one = forward_as(static_cast<int&&>(x));
    auto two = forward_as(x, s);
    two.b.v += 1;
    return e.n + one.n * 10 + one.a + two.n * 100 + two.a + s.v;
}
"#,
    );
}

/// `s = {5}` calls `operator=(int)` when the class declares one: the list
/// is the argument, which each assignment operator initializes its own
/// parameter from.
#[test]
fn a_braced_list_is_assigned_through_the_operator_it_matches() {
    same(
        "braced_assignment_overload",
        r#"
struct S { int n; S& operator=(int x) { n = x + 1; return *this; } };
struct L { int sum = 0; L& operator=(const L& o) { sum = o.sum * 100; return *this; } L() = default; L(int a, int b) : sum(a + b) {} };
int main() {
    S s{0};
    s = {5};
    L l;
    l = {1, 2};
    return s.n + l.sum;
}
"#,
    );
}

/// `a && b` calls an `operator&&` that only the right operand's
/// namespace declares, found by argument-dependent lookup; both operands
/// are then evaluated, the left first.
#[test]
fn a_logical_operator_is_found_through_the_right_operand() {
    same(
        "logical_operator_right_adl",
        r#"
int order = 0;
namespace a { struct A { explicit operator bool() const { return false; } }; }
namespace b {
struct B { int tag; explicit operator bool() const { return true; } };
bool operator&&(a::A, B) { return true; }
bool operator||(a::A, B y) { return y.tag == 2; }
}
a::A left() { order = order * 10 + 1; return {}; }
b::B right(int t) { order = order * 10 + 2; return {t}; }
int main() {
    bool x = left() && right(1);
    bool y = left() || right(2);
    bool z = a::A{} && true;
    return x * 100 + y * 10 + z + order % 7;
}
"#,
    );
}

/// `F{} && F{}` calls a class's `operator&&` (and `!F{}` its
/// `operator!`), not the built-in operator over its conversion to
/// `bool`, in a constant as at run time.
#[test]
fn an_overloaded_logical_operator_is_not_folded_as_built_in() {
    same(
        "overloaded_logical_constant",
        r#"
struct F {
    constexpr explicit operator bool() const { return false; }
    friend constexpr bool operator&&(F, F) { return true; }
    constexpr bool operator!() const { return false; }
};
struct T { constexpr explicit operator bool() const { return true; } };
constexpr bool k = F{} && F{};
const bool n = !F{};
constexpr bool t = T{} && !T{};
int main() {
    bool r = F{} && F{};
    return k * 100 + n * 10 + t + r * 2;
}
"#,
    );
}

/// `static auto s = make();` calls `make` once: the initializer's type
/// is deduced without running it, and it runs inside the guard.
#[test]
fn a_static_auto_local_is_initialized_once() {
    same(
        "static_auto_once",
        r#"
int calls = 0;
struct S { int n; };
S make() { ++calls; return S{calls * 10}; }
int count() { ++calls; return calls; }
int f() { static auto s = make(); static auto k = count(); static auto g = [] { return 3; }; return s.n + k + g(); }
int main() {
    int a = f();
    int b = f();
    return a + b + calls * 100;
}
"#,
    );
}

/// A constant built by an inherited constructor: the other bases are
/// built by their default constructors, through two levels of
/// inheritance too.
#[test]
fn a_constant_from_an_inherited_constructor_builds_the_other_bases() {
    same(
        "constant_inherited_other_bases",
        r#"
struct A { int a; constexpr A(int x) : a(x) {} };
struct B { int n; constexpr B() : n(7) {} };
struct D : A, B { using A::A; int own = 2; };
struct C { int c; constexpr C() : c(5) {} };
struct E : D, C { using D::D; };
constexpr D d(1);
constexpr E e(3);
static_assert(d.n == 7 && e.n == 7 && e.c == 5);
int main() {
    constexpr int k = d.a + d.n * 10 + d.own * 100;
    constexpr int m = e.a + e.n + e.c + e.own;
    return k % 256 + m;
}
"#,
    );
}

/// `Bases(args)...` naming virtual bases: each is built once, from its
/// element of the function parameter pack.
#[test]
fn virtual_bases_are_initialized_by_a_pack_expansion() {
    same(
        "virtual_base_pack_expansion",
        r#"
struct X { int x; X(int v = 1) : x(v) {} };
struct Y { int y; Y(int v = 2) : y(v) {} };
template <class... B> struct M : virtual B... {
    template <class... A> M(A... a) : B(a * 10)... {}
};
int main() {
    M<X, Y> m(3, 4);
    return m.x + m.y;
}
"#,
    );
}

/// `__builtin_invoke` in a requirement: a call with the wrong number of
/// arguments, or arguments that do not convert, is no call, so the
/// overload that needs it drops out.
#[test]
fn builtin_invoke_rejects_calls_that_do_not_fit() {
    same(
        "builtin_invoke_sfinae",
        r#"
#if __has_builtin(__builtin_invoke)
#define INVOKE(f, ...) __builtin_invoke(f __VA_OPT__(,) __VA_ARGS__)
#else
#define INVOKE(f, ...) (f)(__VA_ARGS__)
#endif
template <class T> T&& declval();
struct S { };
template <class F, class... A> constexpr auto can(int) -> decltype(INVOKE(declval<F>(), declval<A>()...), true) { return true; }
template <class F, class... A> constexpr bool can(long) { return false; }
int main() {
    int r = can<long (*)(int), int>(0) + can<long (*)(int)>(0) * 2 + can<long (*)(int), S>(0) * 4
        + can<long (*)(int), int, int>(0) * 8 + can<int (*)(int, ...), int, int>(0) * 16;
    return r;
}
"#,
    );
}

/// `(long(x)) + 1`: parentheses around a functional cast of a variable
/// hold an expression, not a type, so they are no cast.
#[test]
fn parentheses_around_a_functional_cast_are_no_cast() {
    same(
        "grouped_functional_cast",
        r#"
int main() {
    int x = 4;
    long y = (long(x)) + 1;
    int z = (int(y)) * 2 + (unsigned(x));
    return int(y) + z;
}
"#,
    );
}

/// Gotos as ICU's converters write them: forward into a branch of a later
/// `else if`, backward to retry, out of nested loops, past declarations,
/// and into a loop's body.
#[test]
fn gotos_jump_forward_backward_and_into_blocks() {
    same(
        "gotos",
        r#"
static int convert(const int* in, int n) {
    int sum = 0;
    int i = 0;
    int c;
    while (i < n) {
        c = in[i++];
        if (c < 10) {
            sum += c;
        } else if (c < 100) {
            if (i < n) {
                goto getTrail;
            }
            sum += 1000;
        } else {
            sum -= 1;
            continue;
getTrail:
            c = c * 2 + in[i++];
            sum += c;
        }
    }
    return sum;
}

static int retry(int x) {
    int tries = 0;
again:
    int y = x * 3;
    ++tries;
    if (y < 50 && tries < 10) {
        x = y;
        goto again;
    }
    return y + tries;
}

static int nested(int limit) {
    int found = 0;
    for (int a = 0; a < limit; ++a) {
        for (int b = 0; b < limit; ++b) {
            if (a * b == 12) {
                found = a * 100 + b;
                goto done;
            }
        }
    }
    found = -1;
done:
    return found;
}

static int into_loop(int n) {
    int total = 0;
    int k = 5;
    goto middle;
    while (k < n) {
        total += 100;
middle:
        total += k;
        ++k;
    }
    return total;
}

static int skips(int x) {
    if (x > 2) goto later;
    {
        int z = x * 7;
        x += z;
    }
later:
    int w = x + 1;
    return w;
}

int main() {
    int in[] = {3, 42, 5, 120, 7, 99};
    int r = convert(in, 6) % 97;
    r = r * 3 + retry(2) % 13;
    r = r * 5 + nested(6) % 11;
    r = r * 7 + into_loop(9) % 17;
    return (r * 3 + skips(1) + skips(5)) % 256;
}
"#,
    );
}

/// A goto into a case of a `switch` falls on through the cases after it,
/// and a labelled branch of `if constexpr` leaves what follows in place.
#[test]
fn gotos_into_switch_cases_fall_through() {
    same(
        "goto_switch",
        r#"
static int into_case(int k) {
    int x = 0;
    if (k > 0) goto L;
    switch (k) {
    case 1:
L:
        x += 1;
    case 2:
        x += 2;
        break;
    case 3:
        x += 4;
    }
    return x;
}

int main() {
    int y = 0;
    if constexpr (true) M: { y = 3; }
    if (y > 5) goto M2;
    y += into_case(1) * 10 + into_case(-1) * 100;
M2:
    return y;
}
"#,
    );
}

/// A variable the lowering names is no function's namesake: a function
/// of the program named as the lowering names an unnamed parameter of a
/// virtual function (`p0`), or as it names a local, a temporary or an
/// address (`x__1`, `t__2`, `at__1`), is still called, and the variable
/// has a name of its own.
#[test]
fn a_variable_has_no_function_s_name() {
    same("named_p0", include_str!("classes/named_p0.cc"));
    same("named_locals", include_str!("classes/named_locals.cc"));
}

/// A function of `count` locals, each bound to what is computed of a
/// global and the first local, the two names looked up past every local
/// declared since.
fn many_locals(count: usize) -> String {
    let mut source = String::from("int g = 1;\nint main() {\n    int x = 2;\n");
    for at in 0..count {
        source.push_str(&format!("    int a{at} = g + x + g * x;\n"));
    }
    source.push_str(&format!("    return a{} - 5;\n}}\n", count - 1));
    source
}

/// Each name is looked up among the locals in scope by a map of each
/// scope's, not by a walk of every local declared: four times as many
/// locals are lowered in less than eight times as long, where they took
/// nine. Each size is timed as the least of three runs, the two in turn;
/// the function gives what the C++ compiler's build gives.
#[test]
fn a_function_of_many_locals_is_lowered_in_time_near_linear_in_them() {
    const COUNT: usize = 4000;
    let lowering = |source: &str| {
        let mut files = Memory(HashMap::from([(
            PathBuf::from("main.cc"),
            source.to_string(),
        )]));
        let config = Config {
            cplusplus: true,
            ..Default::default()
        };
        let unit = uast_cxx::parse(&preprocess(Path::new("main.cc"), &config, &mut files).unwrap());
        assert!(unit.errors.is_empty(), "{:?}", unit.errors);
        let mut sema = uast_cxx::sema::Sema::new(unit);
        let started = std::time::Instant::now();
        uast_cxx::lower::lower(&mut sema, "main").unwrap_or_else(|e| panic!("lowers: {e}"));
        started.elapsed()
    };
    let (few, many) = (many_locals(COUNT / 4), many_locals(COUNT));
    let (mut least_few, mut least_many) = (std::time::Duration::MAX, std::time::Duration::MAX);
    for _ in 0..3 {
        least_few = least_few.min(lowering(&few));
        least_many = least_many.min(lowering(&many));
    }
    assert!(
        least_many < least_few * 8,
        "lowering {COUNT} locals took {least_many:?}, {} {least_few:?}",
        COUNT / 4
    );
    same("many_locals", &many_locals(100));
}

/// A function of `count` locals, each followed by an `if constexpr`
/// whose condition names it and, sixteen times, the first local.
fn many_constant_branches(count: usize) -> String {
    let mut source = String::from("int main() {\n    int t = 0;\n");
    let first = vec!["t"; 16].join(" + ");
    for at in 0..count {
        source.push_str(&format!(
            "    int a{at} = {at};\n    if constexpr (sizeof({first}) == sizeof(a{at})) {{ t += a{at} & 1; }} else {{ t -= 1; }}\n"
        ));
    }
    source.push_str("    return t & 7;\n}\n");
    source
}

/// The condition of an `if constexpr` is given the locals it names, each
/// found by the map of each scope, not every local of every scope open,
/// each looked through for each name: four times as many locals, each
/// with a branch whose condition names the first local sixteen times,
/// are lowered in less than eight times as long, where they took twelve.
/// Each size is timed as the least of three runs, the two in turn; the
/// function gives what the C++ compiler's build gives.
#[test]
fn many_constant_branches_among_many_locals_are_lowered_in_time_near_linear_in_them() {
    const COUNT: usize = 4000;
    let lowering = |source: &str| {
        let mut files = Memory(HashMap::from([(
            PathBuf::from("main.cc"),
            source.to_string(),
        )]));
        let config = Config {
            cplusplus: true,
            ..Default::default()
        };
        let unit = uast_cxx::parse(&preprocess(Path::new("main.cc"), &config, &mut files).unwrap());
        assert!(unit.errors.is_empty(), "{:?}", unit.errors);
        let mut sema = uast_cxx::sema::Sema::new(unit);
        let started = std::time::Instant::now();
        uast_cxx::lower::lower(&mut sema, "main").unwrap_or_else(|e| panic!("lowers: {e}"));
        started.elapsed()
    };
    let (few, many) = (
        many_constant_branches(COUNT / 4),
        many_constant_branches(COUNT),
    );
    let (mut least_few, mut least_many) = (std::time::Duration::MAX, std::time::Duration::MAX);
    for _ in 0..3 {
        least_few = least_few.min(lowering(&few));
        least_many = least_many.min(lowering(&many));
    }
    assert!(
        least_many < least_few * 8,
        "lowering {COUNT} constant branches took {least_many:?}, {} {least_few:?}",
        COUNT / 4
    );
    same("many_constant_branches", &many_constant_branches(100));
}

/// An array defined without its bound takes the bound an earlier
/// declaration of it in the same scope gives, as C++ has it: the one
/// global it is has the three elements, what reads it before the
/// definition and what writes it after reach the same elements, and
/// `sizeof` after the definition counts three. Each program gives what
/// the C++ compiler's build gives.
#[test]
fn an_array_defined_without_its_bound_takes_the_bound_declared_before() {
    let inherited = "extern int a[3];\n\
                     int main() { a[2] = 7; return a[2]; }\n\
                     int a[];\n";
    same("inherited_bound", inherited);
    let shared = "extern int a[3];\n\
                  static int read() { return a[1] + a[2]; }\n\
                  int a[];\n\
                  static void write(int v) { a[1] = v; a[2] = v + 2; }\n\
                  int main() { write(5); return read() * 10 + sizeof(a) / sizeof(a[0]); }\n";
    same("inherited_bound_shared", shared);
    // And the other way: a bound the definition gives completes an
    // earlier declaration without one.
    same(
        "completed_bound",
        "extern int a[];\nstatic int read() { return a[2]; }\nint a[3];\n\
         int main() { a[2] = 4; return read() + a[0]; }\n",
    );
    let mut files = Memory(HashMap::from([(
        PathBuf::from("main.cc"),
        shared.to_string(),
    )]));
    let config = Config {
        cplusplus: true,
        ..Default::default()
    };
    let unit = uast_cxx::parse(&preprocess(Path::new("main.cc"), &config, &mut files).unwrap());
    let mut sema = uast_cxx::sema::Sema::new(unit);
    let lowered = uast_cxx::lower::lower(&mut sema, "main").unwrap_or_else(|e| panic!("{e}"));
    let arrays: Vec<&uast_semantic::Global> = lowered
        .program
        .globals
        .iter()
        .filter(|g| g.name.starts_with('a'))
        .collect();
    assert_eq!(arrays.len(), 1, "{:?}", lowered.program.globals);
}

/// A static member function template's address, named with its arguments
/// as written, in a table of function pointers: protobuf's
/// `TcParser::kMiniParseTable` holds `&MpVarint<false>` and
/// `&MpVarint<true>`, and `&Error` beside them. Each is the address of
/// that specialization, so the table's items are distinct functions.
#[test]
fn a_static_member_template_specialization_takes_its_own_address() {
    let source = r#"
struct Msg { int n; };
typedef const char* (*Fn)(Msg*);
struct P {
    template <bool split>
    static const char* Mp(Msg* m) { return split ? "split" : "whole"; }
    static const char* Err(Msg* m) { return "error"; }
    static const Fn kTable[];
};
const Fn P::kTable[] = { &P::Err, &P::Mp<false>, &P::Mp<true> };
int main() {
    Msg m{0};
    if (P::kTable[0](&m) != P::Err(&m)) return 1;
    if (P::kTable[1](&m) != P::Mp<false>(&m)) return 2;
    if (P::kTable[2](&m) != P::Mp<true>(&m)) return 3;
    if (P::kTable[1](&m) == P::kTable[2](&m)) return 4;
    return 0;
}
"#;
    assert_eq!(evaluated(source), Ok(0));
}

/// The shape protobuf's `TcParser::kMiniParseTable` has: a `constexpr`
/// static member array defined out of line, each item the address of a
/// static member function template's specialization named with its
/// arguments as written, mixed with plain static member functions.
#[test]
fn a_constexpr_static_member_table_of_template_specializations() {
    let source = r#"
struct Msg { int n; };
typedef const char* (*TailCallParseFunc)(Msg*);
struct TcParser {
    template <bool split>
    static const char* MpVarint(Msg* m) { return split ? "split" : "whole"; }
    template <bool split>
    static const char* MpFixed(Msg* m) { return split ? "sfixed" : "fixed"; }
    static const char* MpFallback(Msg* m) { return "fallback"; }
    static const char* Error(Msg* m) { return "error"; }
    static constexpr TailCallParseFunc kMiniParseTable[] = {
        &MpFallback,
        &MpVarint<false>,
        &MpFixed<false>,
        &MpVarint<true>,
        &MpFixed<true>,
        &Error,
    };
};
int main() {
    Msg m{0};
    if (TcParser::kMiniParseTable[0](&m) != TcParser::MpFallback(&m)) return 1;
    if (TcParser::kMiniParseTable[1](&m) != TcParser::MpVarint<false>(&m)) return 2;
    if (TcParser::kMiniParseTable[2](&m) != TcParser::MpFixed<false>(&m)) return 3;
    if (TcParser::kMiniParseTable[3](&m) != TcParser::MpVarint<true>(&m)) return 4;
    if (TcParser::kMiniParseTable[4](&m) != TcParser::MpFixed<true>(&m)) return 5;
    if (TcParser::kMiniParseTable[5](&m) != TcParser::Error(&m)) return 6;
    return 0;
}
"#;
    assert_eq!(evaluated(source), Ok(0));
}

/// A specialization's arguments are all consumed: two arguments name the
/// two-parameter overload, not the one-parameter one with one left over.
#[test]
fn an_address_consumes_every_argument_of_its_specialization() {
    let source = r#"
struct S {
    template <int N> static int f() { return 1; }
    template <int N, int M> static int f() { return 2; }
};
int main() { int (*p)() = &S::f<1, 2>; return p(); }
"#;
    assert_eq!(evaluated(source), Ok(2));
}

/// Taking a function's address does not call it, so a parameter that a
/// call would need an argument for is no reason to refuse its address.
#[test]
fn an_address_needs_no_argument_for_a_parameter() {
    let source = r#"
struct S {
    template <class T> static int f(T) { return 1; }
    template <class T> static int f(T, T) { return 2; }
};
int main() { int (*p)(int) = &S::f<int>; return p(0); }
"#;
    assert_eq!(evaluated(source), Ok(1));
}

/// A constrained overload whose arguments do not meet its constraint is not
/// the one an address names, even though taking the address calls nothing.
#[test]
fn an_address_skips_an_unsatisfied_constraint() {
    let source = r#"
struct S {
    template <int N> requires (N == 0) static int f() { return 1; }
    template <int N> requires (N != 0) static int f() { return 2; }
};
int main() { int (*p)() = &S::f<1>; return p(); }
"#;
    assert_eq!(evaluated(source), Ok(2));
}

/// A parameter the arguments do not reach takes its default, as a call's
/// does, so the address names a complete specialization.
#[test]
fn an_address_fills_a_defaulted_parameter() {
    let source = r#"
struct S {
    template <int N, int M = 7> static int f() { return M; }
    template <class T> static int f() { return 0; }
};
int main() { int (*p)() = &S::f<1>; return p(); }
"#;
    assert_eq!(evaluated(source), Ok(7));
}

/// A default that does not substitute is not a specialization: no `f` is
/// formed for a `T` without the `type` its default needs, though every
/// parameter the signature names is bound. The name is the other overload's,
/// as the compiler takes it.
#[test]
fn an_address_skips_a_default_that_does_not_substitute() {
    same(
        "failing_default",
        r#"
struct Empty {};
struct S {
    template <class T, class U = int, class = typename T::type> static int f(U) { return 1; }
    template <class T> static int f(int) { return 2; }
};
int main() { int (*p)(int) = &S::f<Empty>; return p(0); }
"#,
    );
}

/// The same default is filled when the name picks out one function, which
/// is not the overload path: `&S::f<2>` names the only `f`, and `M` still
/// takes its default of 7 for the body to read.
#[test]
fn an_address_fills_a_default_when_the_name_is_no_overload() {
    same(
        "sole_default",
        r#"
struct S { template <int N, int M = 7> static int f() { return M * N; } };
int main() { int (*p)() = &S::f<2>; return p(); }
"#,
    );
}

/// A specialization's name is the pointer to it, written without `&`:
/// `apply(compare<int>)` passes the one function its arguments name, where
/// an overloaded name alone would have nothing to choose among yet.
#[test]
fn a_specialization_is_passed_as_the_pointer_it_names() {
    same(
        "bare_spec",
        r#"
struct S { template <class T> static int f(T x) { return x + 1; } };
int apply(int (*g)(int)) { return g(1); }
int main() { return apply(S::f<int>); }
"#,
    );
}

/// An unqualified elaborated type specifier (`typedef struct OpaqueStruct Opaque;`,
/// `typedef struct Same Same;`, `int f(struct NeverDefined*);`) declares an
/// incomplete record in the enclosing namespace scope when no type of that
/// name exists yet, so pointers to it match across declarations and calls.
#[test]
fn opaque_elaborated_struct_types_match_in_calls() {
    same(
        "opaque_elaborated_struct",
        r#"
typedef struct PreparedDictStruct PreparedDict;
typedef struct SameName SameName;
struct Holder { PreparedDict* dict; SameName* same; };
int destroy_dict(PreparedDict* d) { return d ? 7 : 3; }
int inspect_same(const SameName* s) { return s ? 11 : 5; }
int accept_raw(struct RawOpaque* r) { return r ? 13 : 2; }
int main() {
    int dummy = 0;
    Holder h{reinterpret_cast<PreparedDict*>(&dummy), nullptr};
    return destroy_dict(h.dict) + inspect_same(h.same) + accept_raw(nullptr);
}
"#,
    );
}

/// Inside a non-complete-class member declaration (such as a static data
/// member's type and in-class initializer), unqualified lookup sees only
/// members of the enclosing class declared before it, so an inherited
/// `enum class Kind` is found before a nested `enum class Kind` declared
/// later in the derived class.
#[test]
fn member_declaration_lookup_respects_declaration_order() {
    same(
        "member_declaration_order",
        r#"
struct Base {
    enum class Kind { kFirst = 3, kDerived = 7 };
    const Kind kind;
    Base(Kind k) : kind(k) {}
};
struct Derived : Base {
    static const Kind kKind = Kind::kDerived;
    static bool matches(const Base* b) { return b->kind == kKind; }
    enum class Kind { kOne = 10, kTwo = 20 };
    Derived(Kind k) : Base(kKind), inner(k) {}
    Kind inner;
};
int main() {
    Derived d(Derived::Kind::kTwo);
    return (Derived::matches(&d) ? 1 : 0) + static_cast<int>(d.kind) + static_cast<int>(d.inner);
}
"#,
    );
}

/// A `static constexpr auto` member initialized by calling a function whose
/// `auto` return type is deduced from a local variable in its body deduces
/// the callee's return type before laying out or using the member.
#[test]
fn auto_static_member_deduces_pending_callee_return_type() {
    same(
        "auto_static_member_pending_return",
        r#"
template <int N>
struct Arr {
    int elems[N];
    constexpr const int* data() const { return elems; }
};
template <int... Xs>
struct Traits {
    template <int Scale>
    static constexpr auto calc() {
        Arr<sizeof...(Xs) + 1> result{};
        int off = 1;
        int i = 0;
        (((result.elems[i++] = off), (off += Xs * Scale)), ...);
        result.elems[i] = off;
        return result;
    }
    static constexpr auto kOffsets = calc<2>();
};
const int* const table[] = {
    Traits<1, 3>::kOffsets.data(),
    Traits<2>::kOffsets.data(),
};
int main() {
    return table[0][0] + table[0][1] + table[0][2] + table[1][0] + table[1][1];
}
"#,
    );
}

/// Declarations as conditions in `if`, `while`, `for`, and `switch`,
/// including pointer nullability qualifiers (`_Nullable`), post-declarator
/// attributes (`[[maybe_unused]]`), and per-iteration destruction of
/// objects declared in loop conditions across normal exit, `continue`, and
/// `break`.
#[test]
fn declarations_as_conditions_in_control_flow() {
    same(
        "declaration_conditions",
        r#"
static int dtors = 0;
struct Guard {
    int v;
    explicit operator bool() const { return v > 0; }
    ~Guard() { dtors += 1; }
};
static const char* next_msg(int* n) {
    if (*n <= 0) return nullptr;
    *n -= 1;
    return "x";
}
static int next_val(int* n) {
    int v = *n;
    *n -= 1;
    return v;
}
int main() {
    int sum = 0;
    if (int a = 5) {
        sum += a;
    } else {
        sum += 100;
    }
    if (int b = 0) {
        sum += 100;
    } else {
        sum += b + 2;
    }
    int count = 3;
    while (const char* msg [[maybe_unused]] = next_msg(&count)) {
        sum += 4;
    }
    int g = 4;
    while (Guard x = Guard{next_val(&g)}) {
        if (x.v == 3) continue;
        sum += x.v;
        if (x.v == 2) break;
    }
    int f = 3;
    for (int step = 1; Guard y = Guard{next_val(&f)}; step += 1) {
        sum += y.v * step;
    }
    switch (int s = 2) {
        case 2: sum += s * 10; break;
        default: sum += 100; break;
    }
    return sum + dtors;
}
"#,
    );
    // Clang's `_Nullable` qualifier on a pointer declared in a `while` condition
    // with a trailing `[[maybe_unused]]` attribute (as Abseil's `ABSL_DCHECK_GE`
    // expands to).
    let nullable_source = r#"
static const char* next_msg(int* n) {
    if (*n <= 0) return nullptr;
    *n -= 1;
    return "x";
}
int main() {
    int n = 3;
    int sum = 0;
    while (const char* _Nullable msg [[maybe_unused]] = next_msg(&n)) {
        sum += 5;
    }
    return sum;
}
"#;
    assert_eq!(evaluated(nullable_source), Ok(15));
}

/// Standalone type parsing (`Parser::type_in`) inside a constant template
/// argument expression recognizes nested template-ids like
/// `!std::is_reference_v<To>` inside `std::enable_if_t<..., std::remove_cv_t<To>>`,
/// as `absl::implicit_cast` writes them.
#[test]
fn template_id_inside_standalone_type_expression() {
    same(
        "standalone_type_template_id",
        r#"
namespace std {
template <bool B, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <bool B, class T = void> using enable_if_t = typename enable_if<B, T>::type;
template <class T, T v> struct integral_constant { static constexpr T value = v; };
template <bool B> using bool_constant = integral_constant<bool, B>;
using true_type = bool_constant<true>;
using false_type = bool_constant<false>;
template <class T> struct is_reference : false_type {};
template <class T> struct is_reference<T&> : true_type {};
template <class T> struct is_reference<T&&> : true_type {};
template <class T> inline constexpr bool is_reference_v = is_reference<T>::value;
template <class T> struct remove_cv { using type = T; };
template <class T> struct remove_cv<const T> { using type = T; };
template <class T> struct remove_cv<volatile T> { using type = T; };
template <class T> struct remove_cv<const volatile T> { using type = T; };
template <class T> using remove_cv_t = typename remove_cv<T>::type;
template <class T> struct is_pointer : false_type {};
template <class T> struct is_pointer<T*> : true_type {};
template <class T> struct is_pointer<T* const> : true_type {};
template <class T> inline constexpr bool is_pointer_v = is_pointer<T>::value;
template <class T> inline constexpr bool is_class_v = __is_class(T);
}
namespace absl {
template <class T> struct type_identity { using type = T; };
template <class T> using type_identity_t = typename type_identity<T>::type;
namespace type_traits_internal {
template <typename T, typename = void>
struct IsViewImpl : std::false_type {};
template <typename T>
struct IsViewImpl<T, std::enable_if_t<std::is_class_v<typename T::absl_internal_is_view>>>
    : T::absl_internal_is_view {};
template <typename T>
struct IsView : std::bool_constant<std::is_pointer_v<T> || IsViewImpl<T>::value> {};
}
template <typename To>
constexpr std::enable_if_t<
    !type_traits_internal::IsView<std::enable_if_t<
        !std::is_reference_v<To>, std::remove_cv_t<To>>>::value,
    To>
implicit_cast(absl::type_identity_t<To> to) {
    return to;
}
template <typename To>
constexpr std::enable_if_t<
    type_traits_internal::IsView<std::enable_if_t<!std::is_reference_v<To>,
                                                  std::remove_cv_t<To>>>::value,
    To>
implicit_cast(absl::type_identity_t<To> to) {
    return to;
}
}
int main() {
    const char* s = "hi";
    const char* p = absl::implicit_cast<const char*>(s);
    int x = absl::implicit_cast<int>(7);
    return (p == s ? 1 : 0) + x;
}
"#,
    );
}

/// An unsized array initialized by a pack expansion (`T a[] = { pack... }`)
/// takes its bound from the expanded pack length rather than counting the
/// expansion as a single element.
#[test]
fn array_bound_counts_pack_expansion_elements() {
    same(
        "array_bound_pack_expansion",
        r#"
template <int... Ns>
struct Table {
    static constexpr int values[] = { (Ns * 2)... };
    static constexpr int count = sizeof(values) / sizeof(values[0]);
};
int main() {
    return Table<1, 3, 5>::count * 10 + Table<1, 3, 5>::values[0]
        + Table<1, 3, 5>::values[1] + Table<1, 3, 5>::values[2];
}
"#,
    );
}

/// Temporaries with destructors made on the right-hand side of `&&` or `||`
/// are constructed and destroyed only when that side actually runs.
#[test]
fn logical_rhs_temporaries_are_destroyed_only_when_evaluated() {
    same(
        "logical_rhs_temporaries",
        r#"
static int ctors = 0;
static int dtors = 0;
struct Box {
    int v;
    Box(int x) : v(x) { ctors += 1; }
    ~Box() { dtors += 1; }
};
static Box make(int x) { return Box(x); }
int main() {
    int score = 0;
    if (false && make(1).v == 1) score += 100;
    if (true || make(2).v == 2) score += 1;
    if (true && make(3).v == 3) score += 2;
    if (false || make(4).v == 4) score += 4;
    if (true && make(5).v == 99) score += 100;
    return score + ctors * 10 + dtors * 10;
}
"#,
    );
}

/// C string builtins (`__builtin_strrchr`, `__builtin_strchr`,
/// `__builtin_strcmp`, `__builtin_strncmp`, `__builtin_strstr`,
/// `__builtin_memchr`) lower to the matching C library calls.
#[test]
fn c_string_builtins_lower_to_libc() {
    same(
        "c_string_builtins",
        r#"
int main() {
    const char* path = "a/b/file.txt";
    const char* last = __builtin_strrchr(path, '/');
    const char* first = __builtin_strchr(path, '/');
    const char* sub = __builtin_strstr(path, "file");
    int eq = __builtin_strcmp(last + 1, "file.txt") == 0;
    int neq = __builtin_strncmp(first + 1, "b/", 2) == 0;
    int found = __builtin_memchr(path, '.', 12) != nullptr;
    return int(last - path) + int(first - path) + int(sub - path) + eq + neq + found;
}
"#,
    );
}

/// An integer literal `0` converts to a pointer parameter in calls and
/// constructors while still preferring an exact integer overload over a
/// pointer overload.
#[test]
fn zero_literal_converts_to_pointer_parameter() {
    same(
        "zero_literal_null_pointer",
        r#"
static int take_ptr(unsigned long* p) { return p ? 1 : 7; }
static int pick(int) { return 3; }
static int pick(int*) { return 100; }
struct Box {
    int* p;
    Box(int* ptr) : p(ptr) {}
};
int main() {
    Box b(0);
    return take_ptr(0) + pick(0) + (b.p == nullptr ? 5 : 0);
}
"#,
    );
}

/// Generic lambdas with `auto` parameters (`[&](auto x)`, `[](const auto& x)`,
/// `decltype(tag)::type`) synthesize template parameters on the closure's
/// `operator()` and lower for each instantiation.
#[test]
fn generic_lambda_with_auto_parameters() {
    same(
        "generic_lambda_auto",
        r#"
template <class T> struct Tag { using type = T; };
template <class F> int dispatch(bool wide, F f) {
    if (wide) return f(Tag<long>{});
    return f(Tag<int>{});
}
int main() {
    int base = 3;
    auto add = [&](const auto& x) { return base + int(x); };
    int a = dispatch(false, [&](auto tag) {
        using T = typename decltype(tag)::type;
        return add(T(4));
    });
    int b = dispatch(true, [&](auto tag) {
        using T = typename decltype(tag)::type;
        return add(T(sizeof(T)));
    });
    return a + b;
}
"#,
    );
}

/// Temporaries made on the right-hand side of `&&` / `||` stay alive until the
/// enclosing full-expression ends, including across nested short-circuiting.
#[test]
fn logical_rhs_temporaries_live_until_full_expression_end() {
    same(
        "logical_rhs_temporary_lifetime",
        r#"
static int dtors = 0;
struct Box {
    int v;
    Box(int x) : v(x) {}
    ~Box() { dtors += 1; }
};
static Box make(int x) { return Box(x); }
static int check(int a, int b) {
    int before = dtors;
    bool r = (a != 0) && ((b != 0) && make(b).v > 0);
    int after = dtors;
    return (r ? 10 : 0) + (after - before);
}
int main() {
    int d_mid1 = ((true && make(1).v == 1), dtors);
    int d_after1 = dtors;
    bool still_alive = (true && make(2).v == 2) && (dtors == d_after1);
    int d_after2 = dtors;
    return d_mid1 * 1000
        + d_after1 * 100
        + (still_alive ? 10 : 0)
        + d_after2
        + check(0, 1)
        + check(1, 0)
        + check(1, 2);
}
"#,
    );
}

/// Fold expressions follow C++17 evaluation order, freeze scalar operands
/// before RHS effects, evaluate assignment RHS before LHS, and dispatch
/// overloaded `,` and `&&` operators.
#[test]
fn fold_expressions_preserve_sequencing_and_overloads() {
    same(
        "fold_sequencing_and_overloads",
        r#"
static int order = 0;
static int slots[4] = {0, 0, 0, 0};
static int& slot(int i) {
    order = order * 10 + i;
    return slots[i];
}
template <int... Is>
static void right_assign() {
    (slot(Is) = ... = 7);
}
template <int... Is>
static int right_assign_mutation() {
    int p[4] = {0, 0, 0, 0};
    int k = 0;
    ((p[k++ + Is]) = ... = (10 + k));
    return p[0] + p[1] * 2 + p[2] * 3 + p[3] * 4 + k;
}
template <class... Ts>
static int shift_left_aliased(Ts&... xs) {
    return ((++xs) << ...);
}
template <class... Ts>
static int shift_left_fold_aliased(Ts&... xs) {
    return (... << (++xs));
}
template <int... Xs>
static int shift_right_mutation() {
    int v = 1;
    return (v << ... << (v = Xs));
}
struct Val {
    int v;
};
static Val operator,(Val a, Val b) { return Val{a.v * 10 + b.v}; }
static Val operator&&(Val a, Val b) { return Val{a.v * 7 + b.v}; }
template <class... Ts>
static int comma_right(Ts... xs) { return (xs , ...).v; }
template <class... Ts>
static int comma_left(Ts... xs) { return (... , xs).v; }
template <class... Ts>
static int and_right(Ts... xs) { return (xs && ...).v; }
template <class... Ts>
static int and_left(Ts... xs) { return (... && xs).v; }
int main() {
    right_assign<1, 2, 3>();
    int a = 0;
    int s1 = shift_left_aliased(a, a, a);
    int b = 0;
    int s1b = shift_left_fold_aliased(b, b, b);
    int s2 = shift_right_mutation<1, 2>();
    int r1 = comma_right(Val{1}, Val{2}, Val{3});
    int r2 = comma_left(Val{1}, Val{2}, Val{3});
    int r3 = and_right(Val{1}, Val{2}, Val{3});
    int r4 = and_left(Val{1}, Val{2}, Val{3});
    return order + slots[1] + slots[2] + slots[3]
        + right_assign_mutation<0, 1>() + s1 + s1b + s2 + r1 + r2 + r3 + r4;
}
"#,
    );
}

/// Only integer literal `0` (not `'\0'`, `const int z = 0`, or `+0`) is a null
/// pointer constant; converting `0` to `std::nullptr_t` ranks as a conversion
/// rather than an exact match; and virtual-base inherited constructors chosen
/// with `0` are omitted in derived constructors.
#[test]
fn zero_literal_null_pointer_constant_provenance_and_ranking() {
    same(
        "zero_literal_provenance_and_ranking",
        r#"
static int take_long_or_ptr(long) { return 1; }
static int take_long_or_ptr(int*) { return 100; }

static int pick_null(decltype(nullptr)) { return 10; }
template <class T>
static int pick_null(T) { return 3; }

static int ticks = 0;
static int tick() {
    ticks += 1;
    return 99;
}
struct VBase {
    int v;
    VBase() : v(5) {}
    VBase(int*, int x) : v(x) {}
};
struct Mid : virtual VBase {
    using VBase::VBase;
};
struct Derived : Mid {
    Derived() : VBase(), Mid(0, tick()) {}
};

int main() {
    const int z = 0;
    int r = take_long_or_ptr('\0')
        + take_long_or_ptr(z)
        + take_long_or_ptr(+0)
        + pick_null(0)
        + pick_null(nullptr);
    Derived d;
    return r + d.v + ticks * 100;
}
"#,
    );
}

/// Functional casts (`bool(n)`, `int(n)`, `int{n}`, `void(n)`,
/// `typename Box<int>::type(n)`) are parsed as expressions rather than
/// declarations in conditions and statements.
#[test]
fn functional_casts_in_conditions_and_statements() {
    same(
        "functional_casts_in_conditions",
        r#"
template <class T> struct Box { using type = T; };
int main() {
    int sum = 0;
    int n = 4;
    for (; bool(n); --n) {
        sum += n;
    }
    int m = 3;
    for (; int{m}; --m) {
        sum += m * 2;
    }
    int k = 2;
    switch (int(k)) {
        case 2: sum += 7; break;
        default: sum += 100; break;
    }
    if (typename Box<int>::type(k)) {
        sum += 5;
    }
    void(k + 0);
    return sum;
}
"#,
    );
}

/// Non-semantic GNU attributes (`unused`, `__maybe_unused__`) are accepted,
/// while semantic GNU attributes (`cleanup`, `aligned`) are rejected rather
/// than silently dropped.
#[test]
fn semantic_gnu_attributes_are_rejected_and_non_semantic_allowed() {
    same(
        "non_semantic_gnu_attributes",
        r#"
int main() {
    __attribute__((unused)) int a = 3;
    int b __attribute__((__maybe_unused__)) = 4;
    return a + b;
}
"#,
    );
    let cleanup_source = r#"
static void clean(int* p) { *p = 0; }
int main() {
    int x __attribute__((cleanup(clean))) = 5;
    return x;
}
"#;
    assert!(
        evaluated(cleanup_source).is_err(),
        "semantic `__attribute__((cleanup(...)))` must be rejected"
    );
    let aligned_source = r#"
int main() {
    int x __attribute__((aligned(64))) = 5;
    return x;
}
"#;
    assert!(
        evaluated(aligned_source).is_err(),
        "semantic `__attribute__((aligned(64)))` must be rejected"
    );
}

/// Standalone fragment parsing does not mistake comparisons across lambda
/// default arguments for template-ids, and generic lambdas replace `auto`
/// inside array references and member pointers.
#[test]
fn lambda_default_comparisons_and_generic_array_member_params() {
    same(
        "lambda_defaults_and_generic_array_member",
        r#"
struct S {
    int a;
    int b;
};
template <class T> T declval();
static constexpr auto mem_size = [](auto S::*) { return 9L; };
static constexpr int mem_ret_sz = int(sizeof(mem_size(declval<int S::*>())));
static int double_it(int x) { return x * 2; }
static constexpr int ga = 1;
static constexpr int gb = 2;
template <class T> struct Keep { using type = T; };
using CmpSize = Keep<decltype(sizeof([](int x = ga < gb, int y = 1 > 0) { return x + y; }))>::type;
int main() {
    auto cmp = [](int x = ga < gb, int y = 3 > 1) { return x * 10 + y; };
    auto sum_arr = [](auto (&arr)[3]) { return arr[0] + arr[1] + arr[2]; };
    auto call_fn = [](auto (*f)(int)) { return f(4); };
    int arr[3] = {2, 4, 6};
    return cmp() + int(sizeof(CmpSize)) + sum_arr(arr) + mem_ret_sz + call_fn(&double_it);
}
"#,
    );
}

/// Default member initializers evaluate in a complete-class context during
/// constant evaluation, seeing static members declared later in the class.
#[test]
fn constexpr_default_member_initializer_sees_later_static_member() {
    same(
        "constexpr_default_member_complete_class",
        r#"
struct S {
    int x = k + 1;
    static constexpr int k = 7;
};
constexpr S s{};
int main() {
    return s.x;
}
"#,
    );
}

/// An unsized array bound counts elements from the expanded pack while
/// ignoring packs consumed inside `sizeof...(Ts)`.
#[test]
fn array_bound_pack_expansion_ignores_sizeof_pack() {
    same(
        "array_bound_pack_sizeof",
        r#"
template <class... Ts>
struct Outer {
    template <int... Ns>
    struct Inner {
        static constexpr int values[] = { (int(sizeof...(Ts)) + Ns)... };
        static constexpr int count = sizeof(values) / sizeof(values[0]);
    };
};
int main() {
    using I = Outer<char, short, int, long>::Inner<1, 2>;
    return I::count * 10 + I::values[0] + I::values[1];
}
"#,
    );
}

/// C string builtins convert arguments to their exact C pointer parameter
/// types, stop `memchr` at the first match without reading past it, and
/// handle huge `n` in `strncat`/`strncpy` without panicking.
#[test]
fn c_string_builtins_pointer_types_and_bounds() {
    same(
        "c_string_builtins_bounds",
        r#"
struct ConstVoidBuf {
    const char* ro;
    operator const void*() const { return ro; }
};
struct StrBuf {
    char* rw;
    const char* ro;
    operator char*() { return rw; }
    operator const char*() const { return ro; }
};
int main() {
    char single[1] = {'x'};
    bool found_exact = __builtin_memchr(single, 'x', 2) == single;

    const char* ro = "xyz";
    const ConstVoidBuf vb{ro};
    bool memchr_uses_const_void = __builtin_memchr(vb, 'y', 3) == ro + 1;

    char dst[16] = "";
    StrBuf sb{dst, ro};
    __builtin_strcpy(sb, "hi");
    __builtin_strncat(dst, "!", ~0UL);
    bool copied = __builtin_strcmp(dst, "hi!") == 0;
    return (found_exact ? 1 : 0)
        + (memchr_uses_const_void ? 2 : 0)
        + (copied ? 4 : 0);
}
"#,
    );
    let oversized_strncpy = r#"
int main() {
    char dst[4] = {};
    __builtin_strncpy(dst, "hi", ~0UL);
    return 0;
}
"#;
    assert!(
        evaluated(oversized_strncpy).is_err(),
        "oversized `__builtin_strncpy` must fail with a memory error rather than panic"
    );
}

/// Follow-up regressions: member assignment RHS snapshot, overloaded logical
/// scalar snapshot, enum comma folds + comma `decltype`, parenthesized
/// statement declarations shadowing outer bindings, multi-`auto` function
/// pointer lambdas, `operator void*()` conversion to `const void*` in
/// `__builtin_memchr`, and block-scoped elaborated struct tags.
#[test]
fn follow_up_review_regressions() {
    same(
        "follow_up_fold_and_lambda_regressions",
        r#"
static int g_val = 1;
struct Cell {
    int stored = 0;
    Cell& operator=(int x) {
        stored = x;
        return *this;
    }
};
static Cell cells[2];
static Cell& mutate_and_cell(int i) {
    g_val = 9;
    return cells[i];
}
template <int... Is>
static int test_member_assign_fold() {
    g_val = 1;
    (mutate_and_cell(Is) = ... = g_val);
    return cells[0].stored * 10 + cells[1].stored;
}

struct TagY {
    int v;
};
static int l_val = 1;
static TagY mutate_and_y(int i) {
    l_val = 9;
    return TagY{i};
}
static int operator&&(int a, TagY b) { return a * 10 + b.v; }
template <int... Is>
static int test_logical_scalar_snapshot() {
    l_val = 1;
    return (l_val && ... && mutate_and_y(Is));
}

struct PairX {
    int a;
};
static long long operator,(PairX x, PairX y) { return (long long)(x.a + y.a); }
enum EnumComma { EC_A = 2, EC_B = 3 };
static int operator,(EnumComma a, EnumComma b) { return int(a) * 10 + int(b); }
template <int... Is>
static int test_comma_decltype() {
    using R = decltype((PairX{Is}, ...));
    return int(sizeof(R));
}
template <EnumComma... Es>
static int test_enum_comma_fold() {
    return (Es, ...);
}

static long widen_inc(int x) { return long(x) + 10L; }

template <int A, int B>
static constexpr int sum_ab = A + B;

struct MutableVoidBuf {
    char* rw;
    operator void*() { return rw; }
};

template <class A, class B>
struct IsSame {
    static constexpr int value = 0;
};
template <class A>
struct IsSame<A, A> {
    static constexpr int value = 1;
};
static auto block_tag_a() {
    struct Local* p = nullptr;
    struct Local* q = p;
    (void)q;
    return p;
}
static auto block_tag_b() {
    struct Local* p = nullptr;
    return p;
}

int main() {
    int shadowed = 1;
    {
        int (shadowed);
        shadowed = 2;
    }
    auto call_fp = [](auto (*p)(int)) { return int(p(3)); };
    auto shift_default = [](int x = sum_ab<1, 2> << 1) { return x; };
    char buf[4] = "xyz";
    MutableVoidBuf mvb{buf};
    bool memchr_void_conv = __builtin_memchr(mvb, 'y', 3) == buf + 1;
    int distinct_tags = IsSame<decltype(block_tag_a()), decltype(block_tag_b())>::value;
    return test_member_assign_fold<0>()
        + test_logical_scalar_snapshot<4>()
        + test_comma_decltype<1, 2>()
        + test_enum_comma_fold<EC_A, EC_B>()
        + shadowed
        + call_fp(&widen_inc)
        + shift_default()
        + (memchr_void_conv ? 1 : 0)
        + distinct_tags * 100;
}
"#,
    );
    // Distinct `auto` placeholders inside one parameter (`auto (*p)(auto)`)
    // receive independent invented template parameters (GCC extension).
    let multi_auto_fp = r#"
static long widen_inc(int x) { return long(x) + 10L; }
int main() {
    auto call_fp = [](auto (*p)(auto)) { return int(p(3)); };
    return call_fp(&widen_inc);
}
"#;
    assert_eq!(evaluated(multi_auto_fp), Ok(13));
    // Double-parenthesized statement declaration must stay on the declaration
    // path (rejected as unsupported) rather than silently lowering as a cast
    // and mutating an outer variable.
    let double_paren = r#"
int main() {
    int x = 1;
    {
        int ((x));
        x = 2;
    }
    return x;
}
"#;
    assert!(
        evaluated(double_paren).is_err(),
        "unsupported double-parenthesized declaration must not silently lower as a cast"
    );
}

/// Distinct function template specializations with block-local elaborated
/// struct tags produce distinct template specialization keys, comma typing
/// ranks member and free operators together, and conversion function selection
/// ranks implicit object ref-qualifiers and qualification conversions before
/// template tie-breakers.
#[test]
fn block_tag_specializations_comma_ranking_and_rvalue_conversions() {
    same(
        "block_tag_comma_and_rvalue_conv",
        r#"
template <int I>
static auto ptr_for() {
    struct Local* p = nullptr;
    return p;
}
template <class T>
static int count_for(T) {
    static int n = 0;
    return ++n;
}

struct CommaRank {
    char operator,(long) const { return 1; }
};
static int operator,(CommaRank, int) { return 2; }

static int conv_a = 1;
static int conv_b = 5;
struct RvalConv {
    operator int*() const & { return &conv_a; }
    template <class T> operator T() const && { return &conv_b; }
};

static int item = 7;
static auto read_before_tag() {
    int a = item;
    struct item* p = nullptr;
    (void)p;
    return a;
}

static int AliasTag = 3;
static auto alias_tag_through_lambda() {
    int before = AliasTag;
    using A = struct AliasTag*;
    auto g = [] {
        A p = nullptr;
        return p;
    };
    auto p = g();
    AliasTag* q = p;
    return q == nullptr ? before + 4 : 0;
}

static auto typedef_tag_unused() {
    typedef struct TypedefTag* B;
    (void)sizeof(B);
    TypedefTag* q = nullptr;
    return q == nullptr ? 5 : 0;
}

template <class T, class U>
struct SameArgs {
    static constexpr int value = 0;
};
template <class T>
struct SameArgs<T, T> {
    static constexpr int value = 1;
};

static int Value = 11;
static int MixVal = 13;
static int earlier_alias_before_later_tag() {
    using Before = decltype(Value);
    using After = struct Value*;
    (void)sizeof(After);
    using Reused = SameArgs<struct ReuseTag*, ReuseTag*>;
    using Mix = SameArgs<decltype(MixVal), struct MixVal*>;
    return int(sizeof(Before)) + Reused::value * 10 + Mix::value * 100;
}

static auto deferred_helper() {
    int x = 3;
    return x;
}

struct CastField {
    char field;
};
struct GlobalLeaf {
    int x;
};
struct GlobalOuter {
    GlobalLeaf leaf;
};
struct LocalLeaf {
    char x;
};
struct LocalOuter {
    LocalLeaf leaf;
};
template <class T>
struct Box {
    int v;
};
template <class A, class B>
static constexpr int var_tpl = int(sizeof(A)) + int(sizeof(B));
static GlobalOuter outer_chain{};
static CastField* global_cast_ptr = nullptr;
static int LambdaBodyTag = 9;
static long shadowed_global = 0;
static int lazy_alias_noexcept_and_deferred_array() {
    int shadowed_global = 0;
    using ShadowA = decltype(shadowed_global);
    typedef decltype(shadowed_global) ShadowB;
    LocalOuter outer_chain{};
    using ChainA = decltype(outer_chain.leaf.x);
    typedef decltype(outer_chain.leaf.x) ChainB;
    using CastPtrA = decltype((CastField*) global_cast_ptr->field);
    typedef decltype((CastField*) global_cast_ptr->field) CastPtrB;
    using CastAlias = decltype(static_cast<struct CastTag*>(nullptr));
    CastTag* ct = nullptr;
    using LambdaBodyUnused = decltype([] { return static_cast<struct LambdaBodyTag*>(nullptr); });
    using CapInitUnused = decltype([p = static_cast<struct CapTag*>(nullptr), q = SameArgs<struct CapTplA*, int>::value] { return static_cast<struct LambdaBodyTag*>(nullptr); });
    using CapVarTplUnused = decltype([v = var_tpl<int, char>] { return static_cast<struct LambdaBodyTag*>(nullptr); });
    CapTag* cap_t = nullptr;
    CapTplA* cap_tpl = nullptr;
    int arr_cmp[1] = {0};
    using BracketCmpUnused = decltype(arr_cmp[0] < sizeof(struct BracketTag*));
    BracketTag* bt = nullptr;
    using NewArrUnused = decltype(new int[1]{int(sizeof(struct NewArrTag*))});
    NewArrTag* nat = nullptr;
    int arr_len = 1;
    using CapBitandUnused = decltype([bitand arr_len] { return static_cast<struct LambdaBodyTag*>(nullptr); });
    using NewPtrArrUnused = decltype(new int*[arr_len]{reinterpret_cast<int*>(sizeof(struct NewPtrArrTag*))});
    NewPtrArrTag* npat = nullptr;
    using NewBoxArrUnused = decltype(new Box<int>[arr_len]{Box<int>{int(sizeof(struct BoxArrTag*))}});
    BoxArrTag* bat = nullptr;
    Box<int>* box_ptr = nullptr;
    using NewCmpLambdaUnused = decltype(new Box<int>() < box_ptr > [] { return static_cast<struct LambdaBodyTag*>(nullptr) != nullptr; }());
    using ExtLambdaUnused = decltype(__extension__ [] { return static_cast<struct LambdaBodyTag*>(nullptr); });
    int x = 0;
    using NoexceptA = decltype(noexcept(x));
    typedef decltype(noexcept(x)) NoexceptB;
    using Arr = decltype(deferred_helper())[2];
    auto n = deferred_helper();
    return int(sizeof(ShadowA))
        + int(sizeof(ShadowB))
        + int(sizeof(ChainA))
        + int(sizeof(ChainB))
        + int(sizeof(CastPtrA))
        + int(sizeof(CastPtrB))
        + (ct == nullptr ? 1 : 0)
        + LambdaBodyTag
        + (cap_t == nullptr ? 1 : 0)
        + (cap_tpl == nullptr ? 1 : 0)
        + (bt == nullptr ? 1 : 0)
        + (nat == nullptr ? 1 : 0)
        + (npat == nullptr ? 1 : 0)
        + (bat == nullptr ? 1 : 0)
        + int(sizeof(NoexceptA))
        + int(sizeof(NoexceptB))
        + int(sizeof(Arr))
        + n;
}

int main() {
    int c1 = count_for(ptr_for<1>());
    int c2 = count_for(ptr_for<2>());
    int comma_sz = int(sizeof(decltype((CommaRank{}, 1))));
    const int* p = RvalConv{};
    return c1 * 10
        + c2
        + comma_sz * 100
        + *p
        + read_before_tag()
        + alias_tag_through_lambda()
        + typedef_tag_unused()
        + earlier_alias_before_later_tag()
        + lazy_alias_noexcept_and_deferred_array();
}
"#,
    );
}

/// A using-declaration in a function brings a name into its block from
/// there on: libc++ writes `using __adl_only::make_error_code;` before an
/// unqualified call that argument-dependent lookup may answer instead, and
/// `using std::swap; swap(a, b);` is the common form.
#[test]
fn using_declarations_in_functions_name_from_there_on() {
    same(
        "local_using",
        r#"
namespace util {
int twice(int x) { return x * 2; }
void swap(int& a, int& b) { int t = a; a = b; b = t; }
struct Kind { int v; };
}
namespace adl {
void make(); // the poison pill: never chosen
struct E { int v; };
int make(E e) { return e.v + 1; }
}
int make(int x) { return x + 100; }
namespace lib { int count = 2; }
namespace A { int f(int) { return 1; } }
namespace B { int f(double) { return 2; } }
// An outer local is hidden by a block's using-declaration of its name;
// two using-declarations in one block both give overloads.
int hidden() {
    int count = 1;
    int seen;
    {
        using lib::count;
        count += 1;
        seen = count;
    }
    using A::f;
    using B::f;
    return seen * 1000 + count * 100 + f(1) * 10 + f(1.0);
}
int use(adl::E e) {
    using adl::make;
    return make(e);
}
int main() {
    int a = 1, b = 9;
    {
        using util::swap;
        swap(a, b);
    }
    using util::twice;
    using typename util::Kind;
    Kind k{4};
    return twice(a) + b * 10 + use(adl::E{5}) + make(1) * 0 + k.v + hidden();
}
"#,
    );
}

/// A class defined in a function is seen from there on in its block, with
/// its members, constructors and destructor; libc++'s
/// `iostream_category()` defines a union so to keep its object alive.
#[test]
fn classes_defined_in_functions() {
    same(
        "local_classes",
        r#"
struct Counter { int n; int next() { return ++n; } };
// A class a function template defines is laid out for each
// specialization.
template <class T> int size() { struct S { T value; }; return sizeof(S); }
int category() {
    union Keep {
        Counter counter;
        constexpr explicit Keep() : counter() {}
        ~Keep() {}
    };
    static Keep keep;
    return keep.counter.next();
}
int main() {
    struct Point {
        int x, y;
        int sum() const { return x + y; }
    };
    Point p{3, 4};
    category();
    struct Twice : Point { int doubled() const { return sum() * 2; } };
    Twice t{};
    t.x = 1;
    t.y = 2;
    return p.sum() + category() * 10 + t.doubled() * 100 + size<char>() + size<long long>() * 2;
}
"#,
    );
}

/// A variable is declared from its declarator on: its initializer may
/// name it in an unevaluated operand, as libc++'s `__libcpp_refstring`
/// sizes an allocation by `sizeof(*rep)`.
#[test]
fn an_initializer_may_take_the_size_of_its_variable() {
    same(
        "self_sizeof",
        r#"
extern "C" void* malloc(unsigned long);
extern "C" void free(void*);
struct Rep { long len; long cap; int count; };
int main() {
    Rep* rep = static_cast<Rep*>(malloc(sizeof(*rep) + 8));
    rep->count = 3;
    int n = (int)sizeof(n) + rep->count;
    free(rep);
    // The variable being declared hides an outer local and an outer type
    // of its name in its initializer.
    long long m = 0;
    typedef char T;
    {
        int m = (int)sizeof(m);
        int T = (int)sizeof(T) + 10;
        int a[2] = {(int)sizeof(a)[0], 3};
        n += m * 10 + T * 100 + a[0] * 1000 + a[1];
    }
    return n + (int)m;
}
"#,
    );
}

/// GCC's atomic builtins, which libc++abi uses, are the C11 ones under
/// other names: on one thread, plain reads and writes.
#[test]
fn gcc_atomic_builtins_read_and_write() {
    same(
        "gcc_atomics",
        r#"
#ifndef __ATOMIC_RELAXED
#define __ATOMIC_RELAXED 0
#define __ATOMIC_ACQ_REL 4
#define __ATOMIC_SEQ_CST 5
#endif
template <class T> T load(const T* p) { return __atomic_load_n(p, __ATOMIC_SEQ_CST); }
int main() {
    long n = 5;
    __atomic_store_n(&n, 7, __ATOMIC_RELAXED);
    long old = __atomic_exchange_n(&n, 9, __ATOMIC_ACQ_REL);
    long added = __atomic_add_fetch(&n, 2, __ATOMIC_SEQ_CST);
    long before = __atomic_fetch_sub(&n, 1, __ATOMIC_SEQ_CST);
    long expected = 10;
    bool swapped = __atomic_compare_exchange_n(&n, &expected, 20, false, __ATOMIC_SEQ_CST, __ATOMIC_SEQ_CST);
    long expected2 = 3;
    bool failed = __atomic_compare_exchange_n(&n, &expected2, 30, true, __ATOMIC_SEQ_CST, __ATOMIC_SEQ_CST);
    // The generic forms pass values and take results through pointers.
    long source = 42, result = 0, put = 6, swapped_out = 0, want = 6, next = 8;
    __atomic_load(&source, &result, __ATOMIC_SEQ_CST);
    __atomic_store(&source, &put, __ATOMIC_SEQ_CST);
    __atomic_exchange(&source, &result, &swapped_out, __ATOMIC_SEQ_CST);
    bool generic = __atomic_compare_exchange(&source, &want, &next, false, __ATOMIC_SEQ_CST, __ATOMIC_SEQ_CST);
    long generic_sum = result + source * 3 + swapped_out * 5 + generic * 7 + want;
    return (int)(load(&n) + old * 2 + added * 3 + before + swapped * 100 + failed * 50 + expected2 + generic_sum);
}
"#,
    );
}

/// A call through a class template's specialization sees that
/// specialization's members only, not the primary template's.
#[test]
fn qualified_names_see_only_what_was_visible() {
    same(
        "qualified_visibility",
        r#"
namespace N {
struct X {};
inline namespace I { int operator+(X, long) { return 1; } }
}
namespace A = N;
namespace S { int g(N::X, long) { return 1; } }
namespace T { int g(N::X, int) { return 2; } }
namespace Q { using namespace S; }
namespace a { int f(double) { return 1; } }
namespace b { int f(long) { return 2; } }
namespace api { using a::f; using b::f; }
// Through an alias, a directive written before a later one, and two
// using-declarations: each sees only what was declared before it.
int through_alias(N::X x) { return A::operator+(x, 0); }
int before_directive(N::X x) { return Q::g(x, 0); }
int through_usings() { return api::f(1.0f); }
namespace N { inline namespace J { int operator+(X, int) { return 2; } } }
namespace Q { using namespace T; }
namespace b { int f(float) { return 3; } }
int after_directive(N::X x) { return Q::g(x, 0); }
int main() {
    N::X x;
    return through_alias(x) + before_directive(x) * 10 + through_usings() * 100
        + after_directive(x) * 3;
}
"#,
    );
}

#[test]
fn imported_functions_take_later_default_arguments() {
    same(
        "imported_defaults",
        r#"
namespace b { int f(int, int); }
namespace api {
int f(long) { return 1; }
using b::f;
}
// Before the default is declared, the call cannot omit it.
int early() { return api::f(0); }
namespace b { int f(int, int x = 7) { return x; } }
// A function of the same type in another namespace is another function.
namespace old { int g(int, int); }
namespace c { using namespace old; }
namespace api2 {
int g(long) { return 1; }
using c::g;
}
namespace c { int g(int, int x = 7) { return x; } }
int main() { return api::f(0) * 10 + api2::g(0) + early() * 100; }
"#,
    );
}

#[test]
fn a_return_type_may_call_an_earlier_overload() {
    same(
        "decltype_earlier_overload",
        r#"
namespace N {
int f(int x) { return x; }
decltype(N::f(1)) f(int x, int y) { return x + y; }
}
int main() { return N::f(1, 2) + N::f(4); }
"#,
    );
}

#[test]
fn qualified_operators_see_every_inline_namespace() {
    same(
        "qualified_operators",
        r#"
namespace N {
struct X {};
inline namespace I { int operator+(X, long) { return 1; } }
inline namespace J { char operator+(X, int) { return 2; } }
}
N::X value() { return N::X(); }
int main() {
    return (int)sizeof(decltype(N::operator+(value(), 0))) * 10 + N::operator+(value(), 0);
}
"#,
    );
}

#[test]
fn specializations_overload_on_their_own_members() {
    same(
        "specialized_overloads",
        r#"
template <class T> struct Pick { static double f(double) { return 1; } };
template <> struct Pick<int> { static int f(int) { return 2; } };
template <class T> struct C { static int f(int) { return 1; } };
template <> struct C<double> { static int f(double) { return 2; } };
int f(double) { return 1; }
namespace api {
using ::f;
int f(float) { return 2; }
}
int g(double) { return 1; }
namespace late { using ::g; }
namespace client {
int api;
int late;
// The qualifier names the namespace, past a nearer variable.
int call() { return api::f(1.0f); }
// Only what the namespace declares before the call is seen.
int call_late() { return late::g(1.0f); }
}
namespace late { int g(float) { return 2; } }
namespace la { struct A { static int f(int) { return 1; } }; }
namespace lb { struct B { static int f(double) { return 2; } }; }
// A class's using-declarations give a qualified call both overloads.
int local_overloads() {
    struct Local : la::A, lb::B { using la::A::f; using lb::B::f; };
    return Local::f(1) * 10 + Local::f(1.0);
}
int main() {
    return (int)Pick<int>::f(1.5) * 10 + C<double>::f(1) + (int)Pick<char>::f(1) * 100
        + client::call() * 3 + client::call_late() * 50 + local_overloads() * 7;
}
"#,
    );
}

#[test]
fn asm_c_symbol_label_calls_host_c_library() {
    same(
        "asm_c_symbol_label",
        r#"
static int strrchr(int x) { return x + 10; }
extern "C" {
extern "C++" {
extern char* strrchr(char* s, int c) __asm("strrchr");
extern const char* strrchr(const char* s, int c) __asm("strrchr");
extern const char* find_last(const char* s, int c) __asm("strrchr");
extern const char* find_last_late(const char* s, int c);
extern const char* find_last_late(const char* s, int c) __asm("strrchr");
}
}
int main() {
    int local = strrchr(5);
    const char* path = "/usr/local/bin/tool";
    const char* slash = strrchr(path, '/');
    const char* aliased = find_last(path, '/');
    const char* late = find_last_late(path, '/');
    return local
        + (slash ? (int)(slash - path) : -1)
        + (aliased == slash ? 1 : 0)
        + (late == slash ? 2 : 0);
}
"#,
    );
}

#[test]
fn decltype_of_local_in_explicit_template_arguments() {
    same(
        "decltype_local_template_arg",
        r#"
template <typename T>
struct pass_through {
    using type = T;
};
template <typename A, typename B>
int check_gt(A a, B b, const char* msg) {
    return (a > b) ? (msg[0] == 'x' ? 1 : 2) : 0;
}
auto probe(int x) -> decltype(x);
int probe(int x) { return x; }
template <typename T>
int size_of_type() { return (int)sizeof(T); }
int main() {
    int first = 9;
    int second = 4;
    long x = 100;
    return check_gt<typename pass_through<decltype(first)>::type,
                    typename pass_through<decltype(second)>::type>(first, second, "x > y")
        + size_of_type<decltype(probe(0))>()
        + (x > 0 ? 1 : 0);
}
"#,
    );
}

#[test]
fn conditional_null_pointer_constant_zero_takes_pointer_type() {
    same(
        "conditional_zero_pointer",
        r#"
struct Iter {
    int* p;
    explicit Iter(int* ptr) : p(ptr) {}
};
Iter make_iter(bool empty, int* base) {
    return Iter(empty ? 0 : base + 1);
}
template <typename T>
concept can_mix_nonzero_with_ptr = requires(T v, T* p) { true ? v : p; };
template <typename T>
concept can_mix_one_with_ptr = requires(T* p) { true ? 1 : p; };
template <typename T>
concept can_mix_zero_with_ptr = requires(T* p) { true ? 0 : p; };
int main() {
    int arr[3] = {10, 20, 30};
    Iter a = make_iter(true, arr);
    Iter b = make_iter(false, arr);
    int* c = false ? arr + 2 : 0;
    return (a.p == nullptr ? 1 : 0)
        + (b.p ? *b.p : 0)
        + (c == nullptr ? 3 : 0)
        + (can_mix_nonzero_with_ptr<int> ? 10 : 0)
        + (can_mix_one_with_ptr<int> ? 20 : 0)
        + (can_mix_zero_with_ptr<int> ? 5 : 0);
}
"#,
    );
}

#[test]
fn void_value_init_double_angle_cast_and_bit_builtins() {
    same(
        "void_cast_and_bit_builtins",
        r#"
template <typename T>
struct unwrap {
    using type = T;
};
template <typename T>
using unwrap_t = typename unwrap<T>::type;
int main() {
    int x = 5;
    (x > 0) ? void() : void(0);
    void{};
    __builtin_prefetch(&x, 0, 3);
    int y = static_cast<unwrap_t<int>>(x);
    int a = __builtin_clz(0x00100000u);
    int b = __builtin_ctz(0x00100000u);
    int c = __builtin_popcount(0b101101u);
    int side = 0;
    auto bump = [&]() {
        side += 1;
        return 32;
    };
    int d = __builtin_ctzg(0u, bump());
    int e = __builtin_clzg(0u, bump());
    int d2 = __builtin_ctzg(4u, bump());
    int e2 = __builtin_clzg(4u, bump());
    unsigned short s = __builtin_bswap16(0x1234u);
    unsigned int w = __builtin_bswap32(0x12345678u);
    return (y + a + b + c + d + e + d2 + e2 + side + (s == 0x3412u ? 1 : 0) + (w == 0x78563412u ? 2 : 0)) % 251;
}
"#,
    );
}

#[test]
fn out_of_class_member_trailing_requires_keeps_definition_parameter_names() {
    same(
        "out_of_class_trailing_requires",
        r#"
struct S {
    template <class T>
    int f(T x) requires (sizeof(decltype(x)) == 4);
};
template <class T>
int S::f(T y) requires (sizeof(decltype(y)) == 4) {
    return y + 7;
}
int main() {
    S s;
    return s.f(5);
}
"#,
    );
}
