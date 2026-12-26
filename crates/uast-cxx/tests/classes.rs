//! C++ classes kept as records with their member functions
//! (`uast_cxx::lower::lower_classes`): each program gives the same exit
//! status built by the C++ compiler, run by the evaluator before and
//! after its pointers are made references, and compiled as the Rust it
//! is written out as, where a class is a `struct` with an `impl`.
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::{fs, process::Command};

use uast_core::Span;
use uast_preprocessor::{Config, Files, preprocess};
use uast_semantic::{Expression, ExpressionKind, FallbackReason as Reason, Program, Statement};

struct Memory(HashMap<PathBuf, String>);

impl Files for Memory {
    fn read(&mut self, path: &Path) -> std::io::Result<Option<Vec<u8>>> {
        Ok(self.0.get(path).map(|s| s.as_bytes().to_vec()))
    }
}

fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("uast-cxx-classes")
        .join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// The exit status of `source` built by the C++ compiler.
fn built(name: &str, source: &str) -> i32 {
    let dir = scratch(&format!("{name}-cc"));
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

/// The low byte of what `entry` gives when the evaluator runs `program`.
fn evaluated(program: &Program, entry: &str) -> i32 {
    let mut program = program.clone();
    program.body.push(Statement::Let {
        name: "result".into(),
        value_type: None,
        value: Expression::new(
            ExpressionKind::Call {
                function: entry.into(),
                arguments: vec![],
            },
            Span::EMPTY,
        ),
        span: Span::EMPTY,
    });
    let mut interpreter = uast_eval::Interpreter::new(uast_eval::BareHost);
    let module = interpreter
        .run(program)
        .unwrap_or_else(|e| panic!("runs: {:?}", e.value));
    let uast_eval::Value::Map(map) = module else {
        panic!("a module");
    };
    let result = map.borrow().get_str("result");
    match result {
        Some(uast_eval::Value::Int(n)) => (n & 0xff) as i32,
        other => panic!("{entry} gave {other:?}"),
    }
}

/// The low byte of what `entry` gives when the evaluator runs `program`,
/// or nothing where the run stops before `entry` gives anything.
fn outcome(program: &Program, entry: &str) -> Option<i32> {
    let mut program = program.clone();
    program.body.push(Statement::Let {
        name: "result".into(),
        value_type: None,
        value: Expression::new(
            ExpressionKind::Call {
                function: entry.into(),
                arguments: vec![],
            },
            Span::EMPTY,
        ),
        span: Span::EMPTY,
    });
    let mut interpreter = uast_eval::Interpreter::new(uast_eval::BareHost);
    let uast_eval::Value::Map(map) = interpreter.run(program).ok()? else {
        panic!("a module");
    };
    let result = map.borrow().get_str("result");
    match result {
        Some(uast_eval::Value::Int(n)) => Some((n & 0xff) as i32),
        other => panic!("{entry} gave {other:?}"),
    }
}

/// The exit status of `program` compiled as Rust, and the Rust, its
/// tokens separated by single spaces.
fn compiled(program: &Program, entry: &str, name: &str) -> (i32, String) {
    let tree = uast_rustgen::compile_program(program, &HashSet::new(), Some(entry), name)
        .unwrap_or_else(|e| panic!("{e}"));
    let files = uast_rustgen::render_crate(&tree).unwrap_or_else(|e| panic!("{e}"));
    let dir = scratch(&format!("{name}-rs"));
    let mut main = String::new();
    for (path, contents) in &files {
        let target = dir.join(path);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        let contents = if path == "Cargo.toml" {
            format!("{contents}\n[workspace]\n")
        } else {
            contents.clone()
        };
        if path == "src/main.rs" {
            main = contents.split_whitespace().collect::<Vec<_>>().join(" ");
        }
        fs::write(target, contents).unwrap();
    }
    let output = Command::new(env!("CARGO"))
        .args(["run", "--quiet", "--offline", "--manifest-path"])
        .arg(dir.join("Cargo.toml"))
        .env(
            "CARGO_TARGET_DIR",
            dir.parent().expect("a scratch parent").join("target"),
        )
        .output()
        .unwrap();
    let status = output
        .status
        .code()
        .unwrap_or_else(|| panic!("{}", String::from_utf8_lossy(&output.stderr)));
    (status, main)
}

/// Lowers `source` with its classes kept, checks that it runs as the C++
/// compiler's build does at every stage, and gives the Rust it compiles
/// to with what the lowering left as bytes and what stayed an address,
/// each as its report.
fn translated(name: &str, source: &str) -> (String, Vec<String>) {
    let expected = built(name, source);
    let mut files = Memory(HashMap::from([(
        PathBuf::from("main.cc"),
        source.to_string(),
    )]));
    let config = Config {
        cplusplus: true,
        standard_headers: true,
        ..Default::default()
    };
    let unit = uast_cxx::parse(&preprocess(Path::new("main.cc"), &config, &mut files).unwrap());
    assert!(unit.errors.is_empty(), "{:?}", unit.errors);
    let mut sema = uast_cxx::sema::Sema::new(unit);
    let lowered =
        uast_cxx::lower::lower_classes(&mut sema, "main").unwrap_or_else(|e| panic!("{name}: {e}"));
    let mut program = lowered.program;
    program
        .check()
        .unwrap_or_else(|e| panic!("{name} checks: {e:?}"));
    assert_eq!(evaluated(&program, &lowered.entry), expected, "{name}");
    let fallbacks = program.infer_references();
    program
        .check()
        .unwrap_or_else(|e| panic!("{name} checks with references: {e:?}"));
    assert_eq!(
        evaluated(&program, &lowered.entry),
        expected,
        "{name} with references"
    );
    let (status, main) = compiled(&program, &lowered.entry, name);
    assert_eq!(status, expected, "{name} as Rust: {main}");
    let reports = lowered
        .declined
        .iter()
        .cloned()
        .chain(fallbacks.iter().map(ToString::to_string))
        .collect();
    (main, reports)
}

fn has(main: &str, expected: &[&str]) {
    for expected in expected {
        assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
    }
}

/// A class with a constructor and member functions is a `struct` with
/// an `impl`: a member function that reads takes `&self`, one that
/// writes `&mut self`, and each is called on the object. A constructor
/// fills an object where it stands, so it is a method (`init`), and a
/// variable made by it is bound to what `new` gives, which makes the
/// object and fills it.
#[test]
fn a_class_is_a_struct_with_its_methods() {
    let (main, fallbacks) = translated("counter", include_str!("classes/counter.cc"));
    assert_eq!(fallbacks, Vec::<String>::new());
    has(
        &main,
        &[
            "pub struct Counter { pub count : i32 , pub step : i32 }",
            "impl Counter {",
            "fn get ( & self ) -> i32",
            "fn bump ( & mut self ) { self . count = self . count . wrapping_add ( self . step ) ;",
            "fn init ( & mut self , mut s__1 : i32 ) { self . count = 0i32 ; self . step = s__1 ;",
            "fn new ( mut s__1 : i32 ) -> Counter { \
             let mut made : Counter = Counter { count : 0i32 , step : 0i32 } ; \
             made . init ( s__1 ) ; return made ; }",
            "let mut k__1 : Counter = Counter :: new ( 3i32 ) ; k__1 . bump ( ) ; k__1 . bump ( ) ;",
            "k__1 . get ( )",
        ],
    );
    assert!(!main.contains("unsafe {"), "{main}");
    assert!(!main.contains("unsafe fn"), "{main}");
    assert!(!main.contains("* mut u8"), "{main}");
}

/// Classes that hold classes, references and pointers to objects, a
/// class returned by value, a static member function and a destructor:
/// every pointer is a reference, a member of a member is reached in
/// place, and the destructor is the class's `Drop`.
#[test]
fn objects_are_passed_by_reference() {
    let (main, fallbacks) = translated("shapes", include_str!("classes/shapes.cc"));
    assert_eq!(fallbacks, Vec::<String>::new());
    has(
        &main,
        &[
            "pub struct Rect { pub lo : Point , pub hi : Point }",
            "fn origin ( ) -> i32",
            "fn dot ( & self , mut o__1 : & Point ) -> i32",
            // A class returned by value is built where the caller says.
            "fn plus ( & self , mut result__ : & mut Point , mut o__1 : & Point )",
            "a__1 . plus ( & mut c__3 , & b__2 ) ;",
            "fn scale ( & mut self , mut k__1 : i32 )",
            // The members of a class are made by their own constructors.
            "self . lo . init ( a__1 , b__2 ) ; self . hi . init ( c__3 , d__4 ) ;",
            // A variable is made by `new`, which takes what the
            // constructor does.
            "let mut a__1 : Point = Point :: new ( 1i32 , 2i32 ) ;",
            "let mut r__5 : Rect = Rect :: new ( 0i32 , 0i32 , c__3 . x , c__3 . y ) ;",
            "fn new ( mut a__1 : i32 , mut b__2 : i32 , mut c__3 : i32 , mut d__4 : i32 ) -> Rect",
            // The destructor runs where the one `Rect` ends: `Drop`.
            "fn destroy ( & mut self )",
            "impl core :: ops :: Drop for Rect { fn drop ( & mut self ) { self . destroy ( ) ; } }",
            "fn twice ( mut p__1 : & mut Point ) -> i32 { p__1 . scale ( 2i32 ) ;",
            "fn bump ( mut n__1 : & mut i32 )",
            "Point :: origin ( )",
        ],
    );
    assert!(!main.contains("unsafe {"), "{main}");
    assert!(!main.contains("unsafe fn"), "{main}");
    assert!(!main.contains("* mut u8"), "{main}");
}

/// A function of the program named as the variable a constructor makes
/// would be (`made`) does not keep constructors from being made.
#[test]
fn a_constructor_s_variable_has_no_function_s_name() {
    let source = include_str!("classes/counter.cc").replace(
        "int main() {",
        "static int made() { return 4; }\nint main() {\n    int extra = made();",
    );
    let source = source.replace("return k.get();", "return k.get() + extra;");
    let (main, fallbacks) = translated("made", &source);
    assert_eq!(fallbacks, Vec::<String>::new());
    has(
        &main,
        &[
            "fn made ( ) -> i32",
            "let mut k__3 : Counter = Counter :: new ( 3i32 ) ;",
            "let mut made_ : Counter = Counter { count : 0i32 , step : 0i32 } ; made_ . init ( s__1 ) ; return made_ ;",
        ],
    );
}

/// A destructor is `Drop` where every object of the class is a variable
/// that ends with its scope: at the end of a function, of a branch and
/// of a loop's turn, and where a `return`, `break` or `continue` leaves
/// them. The destructors run in the order the C++ build runs them.
#[test]
fn a_destructor_is_drop() {
    let (main, fallbacks) = translated("scoped", include_str!("classes/scoped.cc"));
    assert_eq!(fallbacks, Vec::<String>::new());
    has(
        &main,
        &[
            "pub struct Tag { pub id : i32 }",
            "impl core :: ops :: Drop for Tag { fn drop ( & mut self ) { unsafe { self . destroy ( ) } } }",
            "let mut a__2 : Tag = Tag :: new ( 1i32 ) ;",
            "fn new ( mut i__1 : i32 ) -> Tag { let mut made : Tag = Tag { id : 0i32 } ; \
             made . init ( i__1 ) ; return made ; }",
            // Nothing is written where an object ends.
            "let mut t__7 : i32 = t__6 . wrapping_add ( t__5 ) ; return t__7 ; }",
            "if i__4 == 2i32 { break 'for__5 ; }",
        ],
    );
    assert_eq!(main.matches(". destroy ( )").count(), 1, "{main}");
    assert!(!main.contains("derive"), "{main}");
}

/// A class whose objects are held by other objects keeps its destructor
/// a method, called where the C++ build calls it: a value with a
/// finalizer is so far only a variable's.
#[test]
fn a_destructor_of_a_member_is_called() {
    let (main, _) = translated("held", include_str!("classes/held.cc"));
    has(
        &main,
        &[
            "pub struct Pair { pub first : Tag , pub second : Tag }",
            "self . second . destroy ( )",
            "both__2 . destroy ( )",
            "lone__1 . destroy ( )",
        ],
    );
    assert!(!main.contains("impl core :: ops :: Drop"), "{main}");
}

/// Classes in a namespace and made from a template, overloaded
/// operators, an array member, default member initializers: each class
/// is a `struct` with an `impl`, an operator a method named as Rust
/// names the operation. What the semantic layer does not see to be a
/// reference stays an address and is reported; the program runs the
/// same.
#[test]
fn what_is_not_seen_to_be_a_reference_stays_an_address() {
    let (main, fallbacks) = translated("mixed", include_str!("classes/mixed.cc"));
    has(
        &main,
        &[
            "pub struct geo__Vec3 { pub x : i64 , pub y : i64 , pub z : i64 }",
            "pub struct Box_int_ { pub value : i32 , pub hits : i32 }",
            "pub struct Box_long_ { pub value : i64 , pub hits : i32 }",
            "pub struct Stack { pub items : [ i32 ; 4 ] , pub size : i32 }",
            "pub struct Account { pub balance : i32 , pub tier : i8 }",
            "impl Box_int_ { fn set ( & mut self , mut v__1 : i32 )",
            "fn get ( & mut self ) -> i32",
            "fn empty ( & self ) -> bool",
            "fn deposit ( & mut self , mut n__1 : i32 )",
            "fn total ( & self ) -> i32",
            "fn add ( & self ,",
            "fn eq (",
            "fn add_assign (",
        ],
    );
    let stays = |function: &str, name: &str| {
        fallbacks
            .iter()
            .any(|f| f.starts_with(&format!("`{name}` in `{function}` stays an address")))
    };
    // An element of an array member at an index that is not a constant.
    assert!(stays("Stack_push", "this__"), "{fallbacks:?}");
    // `*this` returned as a reference that no call reads: nothing given.
    assert!(!stays("geo_Vec3_operator_2", "this__"), "{fallbacks:?}");
    // What needs none of these is a reference.
    for function in ["Box_int__get", "Account_total", "Stack_empty"] {
        assert!(!stays(function, "this__"), "{fallbacks:?}");
    }
}

/// Two classes whose names spell alike as identifiers, one made from a
/// template (`Box<int>`) and one named so (`Box_int_`), are two records
/// with names of their own.
#[test]
fn classes_that_spell_alike_are_records_of_their_own() {
    let (main, _) = translated(
        "alike",
        "template <class T> struct Box { T value; int hits; \
         explicit Box(T v) : value(v), hits(0) {} T get() { hits++; return value; } };\n\
         struct Box_int_ { int low; int high; int span() const { return high - low; } };\n\
         int main() { Box<int> a(20); Box_int_ b; b.low = 3; b.high = 10; \
         return a.get() + b.span(); }\n",
    );
    let structs = main.matches("pub struct Box_int_").count();
    assert_eq!(structs, 2, "{main}");
    has(&main, &["pub struct Box_int_ {", "pub struct Box_int__2 {"]);
}

/// Classes are named in time near linear in their number, however many
/// spell alike: each name is found in a few lookups of those given, not
/// in a scan of every type of the program for each number tried. With
/// 500 and with 2000 classes `S`, one in each of as many namespaces,
/// lowering four times as many takes less than eight times as long,
/// where a scan for each number would take sixteen. Each size is timed
/// as the least of three runs, the two sizes in turn, as a pause of the
/// machine lengthens a run and never shortens one.
#[test]
fn many_classes_spelled_alike_are_named_in_time_near_linear_in_them() {
    let source = |count: usize| {
        let mut source = String::new();
        for i in 0..count {
            source.push_str(&format!(
                "namespace n{i} {{ struct S {{ int a; int b; }}; \
                 static int f() {{ S x; x.a = {i}; return x.a; }} }}\n"
            ));
        }
        source.push_str("int main() {\n int t = 0;\n");
        for i in 0..count {
            source.push_str(&format!(" t += n{i}::f();\n"));
        }
        source.push_str(" return t & 1;\n}\n");
        (count, source)
    };
    let lowering = |(count, source): &(usize, String)| {
        let mut files = Memory(HashMap::from([(PathBuf::from("main.cc"), source.clone())]));
        let config = Config {
            cplusplus: true,
            ..Default::default()
        };
        let unit = uast_cxx::parse(&preprocess(Path::new("main.cc"), &config, &mut files).unwrap());
        let mut sema = uast_cxx::sema::Sema::new(unit);
        let started = std::time::Instant::now();
        let lowered = uast_cxx::lower::lower_classes(&mut sema, "main").unwrap();
        let took = started.elapsed();
        let names: HashSet<&str> = lowered
            .program
            .types
            .iter()
            .filter_map(|d| match d {
                uast_semantic::TypeDefinition::Record { name, .. } => Some(name.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(names.len(), *count);
        let half = format!("S_{}", count / 2);
        let last = format!("S_{count}");
        for name in ["S", "S_2", &half, &last] {
            assert!(names.contains(name), "{name}");
        }
        took
    };
    let (few, many) = (source(500), source(2000));
    let (mut least_few, mut least_many) = (std::time::Duration::MAX, std::time::Duration::MAX);
    for _ in 0..3 {
        least_few = least_few.min(lowering(&few));
        least_many = least_many.min(lowering(&many));
    }
    assert!(
        least_many < least_few * 8,
        "lowering 2000 classes took {least_many:?}, 500 {least_few:?}"
    );
}

/// An object of a class that implements an interface is copied field by
/// field in time linear in its fields: the offset of each is found once
/// for the record, not walked to from the first field for each copy.
/// With a class of 500 and of 2000 members, copied in sixteen places,
/// half where a copy is made and half where one is assigned, lowering
/// four times as many takes less than eight times as long, where a walk
/// for each field would take sixteen. Each size is timed as the least of
/// three runs, the two sizes in turn.
#[test]
fn an_object_with_many_members_is_copied_in_time_linear_in_them() {
    let source = |count: usize| {
        let members: Vec<String> = (0..count).map(|i| format!("m{i}")).collect();
        let source = format!(
            "struct Shape {{ virtual int area() const = 0; }};\n\
             struct Wide : Shape {{\n int {};\n \
             Wide(int v) {{ {} }}\n \
             int area() const override {{ return m0 + m{}; }}\n}};\n\
             static int measure(const Shape& s) {{ return s.area(); }}\n\
             int main() {{\n Wide a(1);\n Wide c(2);\n{}\n return measure(a) + measure(c);\n}}\n",
            members.join(", "),
            members
                .iter()
                .map(|m| format!("{m} = v;"))
                .collect::<Vec<_>>()
                .join(" "),
            count - 1,
            (0..8)
                .map(|i| format!(" Wide b{i} = c;\n c = b{i};"))
                .collect::<Vec<_>>()
                .join("\n"),
        );
        (count, source)
    };
    let lowering = |(count, source): &(usize, String)| {
        let mut files = Memory(HashMap::from([(PathBuf::from("main.cc"), source.clone())]));
        let config = Config {
            cplusplus: true,
            ..Default::default()
        };
        let unit = uast_cxx::parse(&preprocess(Path::new("main.cc"), &config, &mut files).unwrap());
        let mut sema = uast_cxx::sema::Sema::new(unit);
        let started = std::time::Instant::now();
        let lowered = uast_cxx::lower::lower_classes(&mut sema, "main").unwrap();
        let took = started.elapsed();
        let fields = lowered.program.types.iter().find_map(|d| match d {
            uast_semantic::TypeDefinition::Record { name, fields, .. } if name == "Wide" => {
                Some(fields.len())
            }
            _ => None,
        });
        // The members, and the number of the class.
        assert_eq!(fields, Some(count + 1));
        took
    };
    let (few, many) = (source(500), source(2000));
    let (mut least_few, mut least_many) = (std::time::Duration::MAX, std::time::Duration::MAX);
    for _ in 0..3 {
        least_few = least_few.min(lowering(&few));
        least_many = least_many.min(lowering(&many));
    }
    assert!(
        least_many < least_few * 8,
        "2000 members took {least_many:?}, 500 {least_few:?}"
    );
}

/// An array of objects of a class that implements an interface, held by
/// one kept as a record, is copied element by element in time linear in
/// its elements and in the classes whose objects are made: the number
/// of the class each element holds is found in an index of the numbers,
/// not in a scan of those of every class made before it. With 250 and
/// with 4000 classes made, and as many elements copied in sixty-four
/// places, lowering sixteen times as many takes less than thirty-two
/// times as long, where a scan for each element would take near two
/// hundred and fifty-six once the scans outweigh the rest; at four times
/// as many, the scans of the smaller size are too few to show. Each size
/// is timed as the least of three runs, the two sizes in turn.
#[test]
fn an_array_of_implementing_objects_is_copied_in_time_linear_in_them_and_the_classes() {
    let source = |count: usize| {
        let mut source = String::from(
            "struct Shape { virtual int area() const = 0; };\n\
             static int measure(const Shape& s) { return s.area(); }\n",
        );
        for i in 0..count {
            source.push_str(&format!(
                "struct C{i} : Shape {{ C{i}() {{}} \
                 int area() const override {{ return {i}; }} }};\n\
                 static int make{i}() {{ C{i} a; return measure(a); }}\n"
            ));
        }
        source.push_str(&format!(
            "struct Cell : Shape {{ Cell() {{}} \
             int area() const override {{ return 1; }} }};\n\
             struct Grid {{ Cell cells[{count}]; }};\n\
             static int dup(const Grid& g) {{\n Grid h0 = g;\n{}\n \
             return measure(h63.cells[{}]);\n}}\n\
             int main() {{\n static Grid g;\n int r = dup(g);\n",
            (1..64)
                .map(|i| format!(" Grid h{i} = h{};", i - 1))
                .collect::<Vec<_>>()
                .join("\n"),
            count - 1,
        ));
        for i in 0..count {
            source.push_str(&format!(" r += make{i}();\n"));
        }
        source.push_str(" return r & 1;\n}\n");
        (count, source)
    };
    let lowering = |(count, source): &(usize, String)| {
        let mut files = Memory(HashMap::from([(PathBuf::from("main.cc"), source.clone())]));
        let config = Config {
            cplusplus: true,
            ..Default::default()
        };
        let unit = uast_cxx::parse(&preprocess(Path::new("main.cc"), &config, &mut files).unwrap());
        let mut sema = uast_cxx::sema::Sema::new(unit);
        let started = std::time::Instant::now();
        let lowered = uast_cxx::lower::lower_classes(&mut sema, "main").unwrap();
        let took = started.elapsed();
        let records = lowered
            .program
            .types
            .iter()
            .filter(|d| matches!(d, uast_semantic::TypeDefinition::Record { .. }))
            .count();
        // The classes made, `Cell` and `Grid`.
        assert_eq!(records, count + 2);
        took
    };
    let (few, many) = (source(250), source(4000));
    let (mut least_few, mut least_many) = (std::time::Duration::MAX, std::time::Duration::MAX);
    for _ in 0..3 {
        least_few = least_few.min(lowering(&few));
        least_many = least_many.min(lowering(&many));
    }
    assert!(
        least_many < least_few * 32,
        "4000 classes and elements took {least_many:?}, 250 {least_few:?}"
    );
}

/// `main` is given a name nothing else the program binds has: not that
/// of a global.
#[test]
fn the_entry_s_name_is_no_global_s() {
    let source = "int cxx_main = 20;\nint cxx_main_ = 7;\n\
                  int main() { return cxx_main + cxx_main_; }\n";
    let mut files = Memory(HashMap::from([(
        PathBuf::from("main.cc"),
        source.to_string(),
    )]));
    let config = Config {
        cplusplus: true,
        ..Default::default()
    };
    let unit = uast_cxx::parse(&preprocess(Path::new("main.cc"), &config, &mut files).unwrap());
    let mut sema = uast_cxx::sema::Sema::new(unit);
    let lowered = uast_cxx::lower::lower_classes(&mut sema, "main").unwrap();
    let globals: Vec<&str> = lowered
        .program
        .globals
        .iter()
        .map(|g| g.name.as_str())
        .collect();
    assert!(globals.contains(&"cxx_main"), "{globals:?}");
    assert_eq!(lowered.entry, "cxx_main_");
    assert!(!globals.contains(&lowered.entry.as_str()), "{globals:?}");
    // The whole of it checks, runs and compiles.
    translated("entry", source);
}

/// A class of nothing but pure virtual functions is a `trait`, a class
/// derived from it a `struct` that implements the trait by its
/// overriders, a pointer or reference to the base `&dyn` (`&mut dyn`
/// where a function called through it writes), and a virtual call a
/// method call. The function the lowering wrote to find the overrider
/// by the object's tag is gone; the tag stays a field the constructor
/// writes.
#[test]
fn a_class_of_pure_virtual_functions_is_a_trait() {
    let (main, fallbacks) = translated("interface", include_str!("classes/interface.cc"));
    assert_eq!(fallbacks, Vec::<String>::new());
    has(
        &main,
        &[
            "pub struct Square { pub tag__ : u64 , pub side : i32 }",
            // A method's parameters have the names the class declares.
            "pub trait Shape { fn area ( & self ) -> i32 ; fn grow ( & mut self , by : i32 ) ; }",
            "impl Shape for Square { fn area ( & self ) -> i32 { Square :: area ( self ) } \
             fn grow ( & mut self , by : i32 ) { Square :: grow ( self , by ) } }",
            "impl Shape for Rect { fn area ( & self ) -> i32 { Rect :: area ( self ) } \
             fn grow ( & mut self , by : i32 ) { Rect :: grow ( self , by ) } }",
            "fn total ( mut a__1 : & dyn Shape , mut b__2 : & dyn Shape ) -> i32",
            "a__1 . area ( )",
            "fn grown ( mut s__1 : & mut dyn Shape , mut by__2 : i32 ) -> i32 { s__1 . grow ( by__2 ) ;",
            "grown ( & mut q__1 , 1i32 )",
            "total ( & q__1 , & r__2 )",
            // A virtual call on an object of a class nothing derives
            // from is a call of that class's function.
            "r__2 . area ( )",
        ],
    );
    assert!(!main.contains("unsafe {"), "{main}");
    assert!(!main.contains("unsafe fn"), "{main}");
    assert!(!main.contains("virtual_"), "{main}");
    assert!(!main.contains("* mut u8"), "{main}");
    // What only the functions written out called is declared no more.
    assert!(!main.contains("abort"), "{main}");
}

/// A pointer and a reference bound to an object, a reference passed on
/// to a function that only reads, and virtual functions of one name:
/// each overload is a method with a name of its own.
#[test]
fn an_interface_is_reached_through_pointers_and_references() {
    let (main, fallbacks) = translated(
        "interface_local",
        include_str!("classes/interface_local.cc"),
    );
    assert_eq!(fallbacks, Vec::<String>::new());
    has(
        &main,
        &[
            "pub trait Shape { fn area ( & self ) -> i32 ; fn area_2 ( & self , scale : i32 ) -> i32 ; \
             fn grow ( & mut self , by : i32 ) ; }",
            "fn through ( mut s__1 : & mut dyn Shape ) -> i32 { s__1 . grow ( 1i32 ) ; \
             let mut t__2 : i32 = twice ( & * s__1 ) ;",
            "fn twice ( mut s__1 : & dyn Shape ) -> i32",
            "s__1 . area_2 ( 2i32 )",
            "through ( & mut q__1 )",
            "through ( & mut d__2 )",
        ],
    );
    assert!(!main.contains("unsafe {"), "{main}");
    assert!(!main.contains("unsafe fn"), "{main}");
    assert!(!main.contains("virtual_"), "{main}");
}

/// A virtual function that takes references and pointers: the method
/// takes what each overrider takes, a reference to the interface among
/// them, one that writes where any overrider writes through it.
#[test]
fn a_method_takes_references() {
    let (main, fallbacks) = translated(
        "interface_passed",
        include_str!("classes/interface_passed.cc"),
    );
    assert_eq!(fallbacks, Vec::<String>::new());
    has(
        &main,
        &[
            "pub trait Shape { fn area ( & self ) -> i32 ; \
             fn more ( & self , other : & dyn Shape ) -> i32 ; \
             fn take ( & mut self , from : & dyn Shape , count : & mut i32 ) ; }",
            "fn more ( & self , mut other__1 : & dyn Shape ) -> i32",
            // A virtual call on `this` is a call of the class's own.
            "self . area ( )",
            "other__1 . area ( )",
            "fn take ( & mut self , mut from__1 : & dyn Shape , mut count__2 : & mut i32 )",
            "q__1 . take ( & r__2 , & mut count__3 ) ;",
            "r__2 . take ( & q__1 , & mut count__3 ) ;",
            "fn compare ( mut a__1 : & dyn Shape , mut b__2 : & dyn Shape ) -> i32",
            "a__1 . more ( b__2 )",
        ],
    );
    assert!(!main.contains("unsafe {"), "{main}");
    assert!(!main.contains("unsafe fn"), "{main}");
    assert!(!main.contains("virtual_"), "{main}");
}

/// A pointer to the base that may be null is an `Option` of the
/// reference: null is `None`, and a virtual call through it, made where
/// it was found not to be null, is a call on what it holds.
#[test]
fn a_pointer_to_an_interface_may_be_null() {
    let (main, fallbacks) = translated("interface_null", include_str!("classes/interface_null.cc"));
    assert_eq!(fallbacks, Vec::<String>::new());
    has(
        &main,
        &[
            "fn maybe ( mut s__1 : Option < & dyn Shape > ) -> i32 { if s__1 . is_some ( ) {",
            ". area ( )",
            "fn either ( mut a__1 : & dyn Shape , mut b__2 : Option < & dyn Shape > ) -> i32",
            "maybe ( Some ( & * a__1 ) )",
            "maybe ( b__2 )",
            "either ( & q__1 , None )",
            "fn bump ( mut s__1 : Option < & mut dyn Shape > , mut by__2 : i32 )",
            "bump ( Some ( & mut q__1 ) , 1i32 )",
            "bump ( None , 5i32 )",
        ],
    );
    assert!(!main.contains("unsafe {"), "{main}");
    assert!(!main.contains("unsafe fn"), "{main}");
}

/// A pointer that may be null is null still where it is given on as a
/// pointer to the base: one to an object of the class, which is made a
/// reference to the interface where it holds one, and one to the base
/// that writes, which is lent again for each call it is given to.
#[test]
fn a_pointer_given_on_as_the_interface_may_be_null() {
    let (main, fallbacks) = translated(
        "interface_null_passed",
        include_str!("classes/interface_null_passed.cc"),
    );
    assert_eq!(fallbacks, Vec::<String>::new());
    has(
        &main,
        &[
            "fn of ( mut q__1 : Option < & Square > ) -> i32 { \
             let mut t__2 : i32 = maybe ( q__1 . map ( | lent | lent as & dyn Shape ) ) ;",
            "fn grown ( mut q__1 : Option < & mut Square > , mut by__2 : i32 ) { \
             bump ( q__1 . as_deref_mut ( ) . map ( | lent | lent as & mut dyn Shape ) , by__2 ) ;",
            "fn twice ( mut s__1 : Option < & mut dyn Shape > , mut by__2 : i32 ) { \
             bump ( s__1 . as_deref_mut ( ) . map ( | lent | lent as & mut dyn Shape ) , by__2 ) ; \
             bump ( s__1 . as_deref_mut ( ) . map ( | lent | lent as & mut dyn Shape ) , by__2 ) ;",
            "of ( Some ( & q__1 ) )",
            "of ( None )",
            // A global is not spelled as what the `Option` holds is
            // bound by.
            "static mut lent_global : i32 = 1i32 ;",
        ],
    );
}

/// A call is of the function the program names, whatever else has the
/// name where the call is written. `value.name(..)` is Rust's choice
/// among the methods of that name: one of a `trait` the value's type
/// implements is taken before the type's own where it borrows less
/// (`&self` before `&mut self`), and `into` is every type's. A member
/// with the name of another function's method in a `trait` its class
/// implements, or of a method every value has, is called by its path,
/// and so is such a method of the `trait`.
#[test]
fn a_member_named_as_another_method_is_called_by_its_path() {
    let (main, fallbacks) = translated(
        "interface_named_alike",
        include_str!("classes/interface_named_alike.cc"),
    );
    assert_eq!(fallbacks, Vec::<String>::new());
    has(
        &main,
        &[
            "pub trait Counter { fn get ( & self ) -> i32 ; fn grow ( & mut self , by : i32 ) ; \
             fn into ( & self ) -> i32 ; fn size ( & self ) -> i32 ; }",
            // The overloads that are not the methods' functions.
            "let mut t__3 : i32 = One :: get ( & mut q__1 ) ;",
            "One :: size ( & mut q__1 , 5i32 ) ;",
            // What every value has: `Clone::clone`, `Into::into`.
            "One :: clone ( & mut q__1 ) ;",
            "let mut t__5 : i32 = One :: into ( & q__1 ) ;",
            "let mut t__2 : i32 = Counter :: into ( & * c__1 ) ;",
            // A method called as one where it is the only one of its
            // name.
            "c__1 . grow ( 1i32 ) ;",
            "c__1 . get ( )",
            "c__1 . size ( )",
        ],
    );
}

/// A base whose destructor does nothing is still an interface: an
/// object of a derived class has nothing of the base to destroy, and
/// its own destructor is its method.
#[test]
fn an_interface_may_have_a_destructor_that_does_nothing() {
    let (main, fallbacks) = translated(
        "interface_dropped",
        include_str!("classes/interface_dropped.cc"),
    );
    assert_eq!(fallbacks, Vec::<String>::new());
    has(
        &main,
        &[
            "pub trait Shape { fn area ( & self ) -> i32 ; }",
            "impl Shape for Square { fn area ( & self ) -> i32 { Square :: area ( self ) } }",
            "impl Shape for Dot { fn area ( & self ) -> i32 { Dot :: area ( self ) } }",
            "fn measure ( mut s__1 : & dyn Shape ) -> i32",
            "measure ( & b__3 )",
            "b__3 . destroy ( )",
        ],
    );
    assert!(!main.contains("virtual_"), "{main}");
}

/// What is not stated as an interface stays bytes behind addresses,
/// with the lowering's own dispatch, and runs the same: a base with
/// data, a base with a virtual function that has a body, a class that
/// is derived from and derives, an object deleted through a pointer to
/// its base, pointers to the base kept in an array and in a global or
/// compared with null, a base whose constructor calls a virtual
/// function, and an object whose bytes are written through its address.
#[test]
fn what_is_no_interface_keeps_the_lowering_s_dispatch() {
    for (name, source, dispatcher) in [
        (
            "interface_kept",
            include_str!("classes/interface_kept.cc"),
            "virtual_Named_value",
        ),
        (
            "interface_default",
            include_str!("classes/interface_default.cc"),
            "virtual_Animal_legs",
        ),
        (
            "interface_derived",
            include_str!("classes/interface_derived.cc"),
            "virtual_Shape_area",
        ),
        (
            "interface_deleted",
            include_str!("classes/interface_deleted.cc"),
            "virtual_Shape_area",
        ),
        (
            "interface_stored",
            include_str!("classes/interface_stored.cc"),
            "virtual_Shape_area",
        ),
        // A base whose constructor calls a virtual function, which is
        // then the base's own: an object says it is a base until its
        // base is made.
        (
            "interface_base_constructed",
            include_str!("classes/interface_base_constructed.cc"),
            "virtual_Base_kind",
        ),
        // An object whose bytes are written through its address.
        (
            "interface_bytes",
            include_str!("classes/interface_bytes.cc"),
            "virtual_Shape_area",
        ),
    ] {
        let (main, fallbacks) = translated(name, source);
        assert!(!fallbacks.is_empty(), "{name}");
        assert!(!main.contains("dyn "), "{name}: {main}");
        // No class implements a trait none of whose methods was made.
        assert_eq!(
            main.matches(" for ").count(),
            main.matches("impl core :: ops :: Drop for ").count(),
            "{name}: {main}"
        );
        has(&main, &[&format!("unsafe fn {dispatcher} (")]);
    }
}

/// `source` lowered with its classes kept, and the name of the entry.
fn lowered(source: &str) -> (Program, String) {
    let mut files = Memory(HashMap::from([(
        PathBuf::from("main.cc"),
        source.to_string(),
    )]));
    let config = Config {
        cplusplus: true,
        ..Default::default()
    };
    let unit = uast_cxx::parse(&preprocess(Path::new("main.cc"), &config, &mut files).unwrap());
    let mut sema = uast_cxx::sema::Sema::new(unit);
    let lowered = uast_cxx::lower::lower_classes(&mut sema, "main").unwrap();
    (lowered.program, lowered.entry)
}

/// The classes of `classes/interface.cc` lowered with their classes
/// kept, and the name of the entry.
fn shapes() -> (Program, String) {
    lowered(include_str!("classes/interface.cc"))
}

/// Where `name` is among the functions of `program`.
fn function(program: &Program, name: &str) -> usize {
    program
        .functions
        .iter()
        .position(|f| f.name == name)
        .unwrap_or_else(|| panic!("{name}"))
}

/// Whether `statement` is a call of the function `name`, or binds what
/// one gives.
fn calls(statement: &Statement, name: &str) -> bool {
    match statement {
        Statement::Evaluate { value } | Statement::Let { value, .. } => {
            matches!(&value.kind, ExpressionKind::Call { function, .. } if function == name)
        }
        _ => false,
    }
}

/// Makes references of the pointers of `program` and holds that no
/// interface was made, for the `reason` given: a value lent as one is
/// not shown to hold its number, is reached as bytes, or is of a record
/// not held to its number. The methods written out, `kept`, are
/// functions still, and the program does what it did, which is
/// returned (nothing where it stops).
fn declined(mut program: Program, entry: &str, case: (&str, Reason), kept: &[&str]) -> Option<i32> {
    let (case, reason) = case;
    program
        .check()
        .unwrap_or_else(|e| panic!("{case} checks: {e:?}"));
    let before = outcome(&program, entry);
    let fallbacks = program.infer_references();
    program
        .check()
        .unwrap_or_else(|e| panic!("{case} checks with references: {e:?}"));
    assert!(
        fallbacks.iter().any(|f| f.reason == reason),
        "{case}: {fallbacks:?}"
    );
    assert_eq!(methods(&program), Vec::<String>::new(), "{case}");
    assert!(program.implementations.is_empty(), "{case}");
    for name in kept {
        assert!(
            program.functions.iter().any(|f| f.name == *name),
            "{case}: {name}"
        );
    }
    assert_eq!(outcome(&program, entry), before, "{case}");
    before
}

/// The methods of the interface `interface` of `program`, by name.
fn methods_of(program: &Program, interface: &str) -> Vec<String> {
    program
        .types
        .iter()
        .find_map(|t| match t {
            uast_semantic::TypeDefinition::Interface { name, methods, .. } if name == interface => {
                Some(methods.iter().map(|m| m.name.clone()).collect())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("{interface}"))
}

/// The methods of the program's one interface, by name.
fn methods(program: &Program) -> Vec<String> {
    program
        .types
        .iter()
        .find_map(|t| match t {
            uast_semantic::TypeDefinition::Interface { methods, .. } => {
                Some(methods.iter().map(|m| m.name.clone()).collect())
            }
            _ => None,
        })
        .unwrap_or_default()
}

/// What a frontend states of dispatch is held to the program: a
/// function is a method written out only where its body is that and
/// nothing else, for every record stated to implement the interface;
/// and the records hold the numbers stated wherever the program writes
/// them. What does not hold leaves the function a function, called
/// with addresses, and the program runs as before.
#[test]
fn what_is_stated_of_dispatch_is_checked() {
    use uast_semantic::{ExpressionKind as K, Literal, Statement as S, ValueType};
    // As lowered: both virtual functions are methods, the functions that
    // found the overrider are gone.
    let (mut program, entry) = shapes();
    let expected = evaluated(&program, &entry);
    program.infer_references();
    assert_eq!(methods(&program), ["area", "grow"]);
    assert_eq!(program.implementations.len(), 2);
    assert!(
        !program
            .functions
            .iter()
            .any(|f| f.name.starts_with("virtual_")),
    );
    assert_eq!(evaluated(&program, &entry), expected);

    // A constructor that writes another number than the one stated of
    // its class: the interface is not made, the constructor is
    // reported for it, and the program does what it did.
    let (mut program, entry) = shapes();
    let at = function(&program, "Square_Square");
    let written = program.functions[at]
        .body
        .iter_mut()
        .find_map(|s| match s {
            S::Store { value, .. } => Some(value),
            _ => None,
        })
        .expect("the tag is stored");
    let K::Literal(Literal::Fixed { value, .. }) = &mut written.kind else {
        panic!("a constant tag");
    };
    // The other class's number.
    *value = if value == "1" { "2" } else { "1" }.to_string();
    let renumbered = program.clone();
    declined(
        program,
        &entry,
        ("another number", Reason::Renumbered),
        &["virtual_Shape_grow", "virtual_Shape_area"],
    );
    let mut program = renumbered.clone();
    let fallbacks = program.infer_references();
    assert!(
        fallbacks
            .iter()
            .any(|f| f.function == "Square_Square" && f.reason == Reason::Renumbered),
        "{fallbacks:?}"
    );
    // The same constructor stated to reach nothing: its object is given
    // to it as an address, through which the number is written, and the
    // object's bytes are reached by that address.
    let mut program = renumbered;
    program.claims.targets.remove("Square_Square");
    declined(
        program,
        &entry,
        ("another number through an address", Reason::Exposed),
        &["virtual_Shape_grow", "virtual_Shape_area"],
    );

    // A function stated to be a method that also reads past the number:
    // it stays a function, and what is passed to it an address. The
    // objects passed to it are then reached by addresses, so nothing
    // that is given them is a method either.
    let (mut program, entry) = shapes();
    let at = function(&program, "virtual_Shape_grow");
    let receiver = program.functions[at].parameters[0].name.clone();
    let read = Expression::new(
        K::Load {
            value_type: ValueType::Fixed {
                bits: 32,
                signedness: uast_semantic::Signedness::Signed,
            },
            address: Box::new(Expression::new(
                K::Binary {
                    op: uast_semantic::BinaryOp::Add,
                    left: Box::new(Expression::new(K::Name(receiver), Span::EMPTY)),
                    right: Box::new(Expression::new(
                        K::Literal(Literal::Fixed {
                            value: "8".into(),
                            bits: 64,
                            signedness: uast_semantic::Signedness::Signed,
                        }),
                        Span::EMPTY,
                    )),
                },
                Span::EMPTY,
            )),
            order: Some(uast_core::ByteOrder::Little),
        },
        Span::EMPTY,
    );
    program.functions[at]
        .body
        .insert(1, S::Evaluate { value: read });
    program.check().expect("checks");
    assert_eq!(evaluated(&program, &entry), expected);
    program.infer_references();
    program.check().expect("checks with references");
    assert_eq!(methods(&program), Vec::<String>::new());
    for name in ["virtual_Shape_grow", "virtual_Shape_area"] {
        assert!(
            program
                .functions
                .iter()
                .any(|f| f.name == name && f.parameters[0].value_type == ValueType::Pointer),
            "{name}"
        );
    }
    assert_eq!(evaluated(&program, &entry), expected);

    // A function stated to be a method with no call for one of the
    // records: no method.
    let (mut program, _) = shapes();
    let at = function(&program, "virtual_Shape_area");
    let case = program.functions[at]
        .body
        .iter()
        .position(|s| matches!(s, S::If { .. }))
        .expect("a call for a record");
    program.functions[at].body.remove(case);
    program.check().expect("checks");
    program.infer_references();
    program.check().expect("checks with references");
    assert_eq!(methods(&program), Vec::<String>::new());
    assert!(
        program
            .functions
            .iter()
            .any(|f| f.name == "virtual_Shape_area")
    );

    // A record stated to hold a number in a field it does not have:
    // nothing is a method.
    let (mut program, entry) = shapes();
    for tagged in program.claims.tagged.values_mut() {
        tagged.field = "side".into();
    }
    program.infer_references();
    program.check().expect("checks with references");
    assert_eq!(methods(&program), Vec::<String>::new());
    assert_eq!(evaluated(&program, &entry), expected);
}

/// An object of a class that implements an interface is copied by its
/// members: the copy is given its own class's number as a constant, as
/// a constructor gives it, and an assignment leaves the number of what
/// is assigned to as it is. The other members are copied each whole, as
/// its type, whatever its width and the padding after or in it. The
/// object assigned to holds another value in every member before, so a
/// member the copy left out would change what the program gives; the
/// pointer of the object copied reaches a number the area reads, both
/// where a copy is made and where one is assigned, so a copy that wrote
/// it null would too. The number is then written only as itself, and
/// the class is a `struct` that implements the `trait` where its
/// objects are copied too.
#[test]
fn a_copy_of_an_object_writes_its_own_number() {
    let (main, fallbacks) = translated(
        "interface_copied",
        include_str!("classes/interface_copied.cc"),
    );
    // The pointer member reaches a number the object does not own.
    assert_eq!(
        fallbacks,
        ["`seen` in `Mixed` stays an address: it is used as an address in its own right"]
    );
    has(
        &main,
        &[
            "pub trait Shape { fn area ( & self ) -> i32 ; }",
            "impl Shape for Counter { fn area ( & self ) -> i32 { Counter :: area ( self ) } }",
            "impl Shape for Other {",
            "b__2 . tag__ = 1u64 ; b__2 . n = a__1 . n ;",
            "let mut c__6 : Counter = Counter :: new ( 7i32 as u64 ) ; c__6 . n = a__1 . n ;",
            "fn bump ( mut k__1 : & mut i32 )",
            "measure ( & b__2 )",
            // Each field is copied whole, whatever its width and the
            // padding after or in it.
            "impl Shape for Mixed {",
            "p__12 . tag__ = 2u64 ; p__12 . side = m__11 . side ; \
             p__12 . mark = m__11 . mark ; p__12 . pad = m__11 . pad ;",
            "let mut q__16 : Mixed = Mixed :: new ( 1i32 ) ; q__16 . side = m__11 . side ; \
             q__16 . mark = m__11 . mark ; q__16 . pad = m__11 . pad ; \
             q__16 . hue = m__11 . hue ; q__16 . seen = m__11 . seen ; \
             q__16 . weight = m__11 . weight ; q__16 . scale = m__11 . scale ;",
            "measure ( & p__12 )",
        ],
    );
    assert!(!main.contains("virtual_"), "{main}");
    assert!(!main.contains("tag__ = a__1"), "{main}");
    assert!(!main.contains("tag__ = m__11"), "{main}");
}

/// A class with no interface of its own that holds an object of a class
/// that implements one, as a member or as the elements of an array, is
/// copied field by field too, and into each object it holds: a copy
/// gives each such object its class's number as a constant, as the
/// holder's constructor gives it, and an assignment leaves those of what
/// is assigned to as they are; the other members are copied each whole.
/// The objects assigned to hold other values before, and the program
/// reads every member of each object copied into what it gives, each
/// with a weight that is not zero, so a member the copy left out would
/// change what the program gives, in the C++, the evaluator and the
/// Rust alike. The class that
/// implements the interface is a `struct` that implements the `trait`,
/// where the copy of each holder 8 bytes at a time, the number of what
/// it holds in them, left it written out. Where an object a holder holds
/// is lent as the interface, which the references made do not reach,
/// the interface is written out and finds the class by the number each
/// copy wrote: the C++, the evaluator before and after the references
/// are made, and the Rust agree there too.
#[test]
fn a_copy_of_an_object_that_holds_one_that_implements_an_interface_writes_its_number() {
    let source = include_str!("classes/interface_held.cc");
    let (main, fallbacks) = translated("interface_held", source);
    assert_eq!(fallbacks, Vec::<String>::new());
    has(
        &main,
        &[
            "pub trait Shape { fn area ( & self ) -> i32 ; }",
            "impl Shape for Square { fn area ( & self ) -> i32 { Square :: area ( self ) } }",
            "fn measure ( mut s__1 : & dyn Shape ) -> i32",
            // Made: the number of what it holds is its class's.
            "b__2 . s . tag__ = 1u64 ; b__2 . s . side = a__1 . s . side ;",
            "t__9 . mark = r__8 . mark ; \
             t__9 . s [ 0u64 as usize ] . tag__ = 1u64 ; \
             t__9 . s [ 0u64 as usize ] . side = r__8 . s [ 0u64 as usize ] . side ; \
             t__9 . s [ 1u64 as usize ] . tag__ = 1u64 ; \
             t__9 . s [ 1u64 as usize ] . side = r__8 . s [ 1u64 as usize ] . side ; \
             t__9 . weight = r__8 . weight ;",
            // Assigned: the number is kept.
            "c__5 . s . side = a__1 . s . side ;",
            "u__12 . mark = r__8 . mark ; \
             u__12 . s [ 0u64 as usize ] . side = r__8 . s [ 0u64 as usize ] . side ; \
             u__12 . s [ 1u64 as usize ] . side = r__8 . s [ 1u64 as usize ] . side ; \
             u__12 . weight = r__8 . weight ;",
        ],
    );
    assert!(!main.contains("virtual_"), "{main}");
    assert!(!main.contains("tag__ = a__1"), "{main}");
    assert!(!main.contains("tag__ = r__8"), "{main}");
    assert!(!main.contains("c__5 . s . tag__"), "{main}");
    assert!(
        !main.contains("u__12 . s [ 0u64 as usize ] . tag__"),
        "{main}"
    );

    // The held objects lent as the interface, through the numbers.
    let measured = source.replace(
        "return measure(x) + ",
        "return measure(b.s) + measure(c.s) * 3 + measure(t.s[1]) * 5 + measure(u.s[0]) * 7 + \
         measure(x) + ",
    );
    assert_ne!(measured, source);
    let (main, _) = translated("interface_held_lent", &measured);
    has(&main, &["unsafe fn virtual_Shape_area ("]);
}

/// A `bool` member of a class that implements an interface, alone, in a
/// member or in an array, is copied as the byte it is in memory, as
/// the class reads and writes it everywhere else, both where a copy is
/// made and where one is assigned: the program checks, and the C++,
/// the evaluator before and after the references are made, and the
/// Rust agree, the object assigned to holding another value in every
/// member and element before. A `bool` read through `this` as its byte
/// is no part of the record the inference reaches, so such a class
/// stays bytes and the interface written out, as it did where it was
/// not copied.
#[test]
fn a_copy_of_an_object_with_a_bool_member_copies_its_byte() {
    let (main, fallbacks) = translated(
        "interface_copied_bool",
        include_str!("classes/interface_copied_bool.cc"),
    );
    assert!(
        fallbacks.iter().any(|f| f
            == "`this__` in `Flag_area` stays an address: it reaches bytes that are not one \
                part of its target"),
        "{fallbacks:?}"
    );
    has(&main, &["unsafe fn virtual_Shape_area ("]);
}

/// The assignment of an object of a class that implements an interface,
/// written member by member since a member has an assignment of its
/// own, assigns no base stated as the interface, as the constructor
/// makes none and the destructor ends none: the base has nothing but
/// the number, which the object assigned to keeps, so the assignment
/// reads and writes no number. The assignment gives the object assigned
/// to, which no call reads, so it gives nothing and takes the object as
/// a borrow.
#[test]
fn an_assignment_member_by_member_keeps_the_number() {
    let (main, fallbacks) = translated(
        "interface_assigned",
        include_str!("classes/interface_assigned.cc"),
    );
    assert!(!main.contains("that__ . tag__"), "{main}");
    assert!(
        !fallbacks
            .iter()
            .any(|f| f.contains("Square_copy_assignment")),
        "{fallbacks:?}"
    );
}

/// The assignment of a class kept as a record with no interface of its
/// own, written member by member since a member has an assignment of
/// its own, assigns an array it holds of objects of a class that
/// implements an interface element by element, into each, as one
/// copied whole is: each element's members are assigned whole as their
/// types, and its number is neither read nor written, so the object
/// that gives what is assigned is a reference to the record, where an
/// assignment of the array 8 bytes at a time read and wrote each
/// number, and each member with the padding after it, which left it
/// an address. The members assigned to hold other values before, so a
/// member the assignment left out would change what the program gives.
#[test]
fn an_assignment_member_by_member_assigns_an_array_of_held_objects_element_by_element() {
    let source = include_str!("classes/interface_held_assigned.cc");
    let (program, _) = lowered(source);
    let assignment = &program.functions[function(&program, "Row_copy_assignment")];
    let stored: Vec<_> = assignment
        .body
        .iter()
        .filter_map(|statement| match statement {
            Statement::Store { value, .. } => match &value.kind {
                ExpressionKind::Load { value_type, .. } => Some(*value_type),
                _ => None,
            },
            _ => None,
        })
        .collect();
    // The side of each element, and no number.
    assert_eq!(
        stored,
        vec![
            uast_semantic::ValueType::Fixed {
                bits: 32,
                signedness: uast_semantic::Signedness::Signed
            };
            2
        ],
        "{:?}",
        assignment.body
    );
    let (main, fallbacks) = translated("interface_held_assigned", source);
    has(
        &main,
        &[
            // The object it gives back no call reads, so it gives
            // nothing and its object is a borrow.
            "fn assign ( & mut self , mut that__ : & Row )",
        ],
    );
    assert!(
        !main.contains("that__ . s [ 0u64 as usize ] . tag__"),
        "{main}"
    );
    assert!(
        !main.contains("that__ . s [ 1u64 as usize ] . tag__"),
        "{main}"
    );
    assert!(
        !fallbacks.iter().any(|f| f.contains("Row_copy_assignment")),
        "{fallbacks:?}"
    );
    assert!(
        !fallbacks
            .iter()
            .any(|f| f.starts_with("`that__` in `Row_copy_assignment`")),
        "{fallbacks:?}"
    );
}

/// A class that implements an interface and has no data of its own is
/// a record of its number alone, and implements the interface as a
/// class with data does: one such class among those of an interface
/// leaves none of them as bytes.
#[test]
fn a_class_with_no_data_implements_its_interface() {
    let (main, fallbacks) = translated(
        "interface_stateless",
        include_str!("classes/interface_stateless.cc"),
    );
    assert_eq!(fallbacks, Vec::<String>::new());
    has(
        &main,
        &[
            "pub struct Unit { pub tag__ : u64 }",
            "impl Shape for Square {",
            "impl Shape for Unit { fn area ( & self ) -> i32 { Unit :: area ( self ) } }",
            "fn measure ( mut s__1 : & dyn Shape ) -> i32",
        ],
    );
    assert!(!main.contains("virtual_"), "{main}");
}

/// An interface and the classes that implement it may be declared in a
/// namespace or made from a template, and an interface's destructor
/// may be defaulted: each is named by its spelling, as a plain class
/// is.
#[test]
fn an_interface_in_a_namespace_is_a_trait() {
    let (main, fallbacks) = translated(
        "interface_scoped",
        include_str!("classes/interface_scoped.cc"),
    );
    assert_eq!(fallbacks, Vec::<String>::new());
    has(
        &main,
        &[
            "pub trait geo__Shape { fn area ( & self ) -> i32 ; }",
            "impl geo__Shape for geo__Square {",
            "impl geo__Shape for Box_int_ {",
            "impl geo__Shape for Box_long_ {",
            "fn measure ( mut s__1 : & dyn geo__Shape ) -> i32",
        ],
    );
    assert!(!main.contains("virtual_"), "{main}");
}

/// What is left as bytes, with the lowering's own dispatch, runs as
/// the C++ build does: a class with two bases or a virtual base, a
/// base with a member that is not a pure virtual function, and a
/// pointer that may be null given to a virtual call with no test of it
/// before, which leaves every object it may reach an address.
#[test]
fn what_is_left_as_bytes_runs_the_same() {
    let (main, _) = translated(
        "interface_bases",
        include_str!("classes/interface_bases.cc"),
    );
    assert!(!main.contains(" for Square"), "{main}");
    assert!(!main.contains(" for Dot"), "{main}");
    assert!(!main.contains(" for Crate"), "{main}");
    has(
        &main,
        &[
            "unsafe fn virtual_Shape_area (",
            "unsafe fn virtual_Named_length (",
            "unsafe fn virtual_Sized_size (",
        ],
    );

    let (main, fallbacks) = translated(
        "interface_untested",
        include_str!("classes/interface_untested.cc"),
    );
    assert!(!main.contains("impl Shape for"), "{main}");
    assert!(
        fallbacks
            .iter()
            .any(|f| f.starts_with("`s__1` in `maybe` stays an address")),
        "{fallbacks:?}"
    );
    has(
        &main,
        &[
            "unsafe fn maybe ( mut s__1 : * mut u8 , mut use__2 : bool ) -> i32",
            "fn bump ( mut k__1 : & mut i32 )",
        ],
    );
}

/// `dynamic_cast` and `typeid` read what the lowering keeps of a class
/// to find it when the program runs, which it does not lower yet: a
/// program that uses either is not lowered, and says why. (No system
/// header is read, so `typeid` is used here with no `<typeinfo>`.)
#[test]
fn dynamic_cast_and_typeid_are_not_lowered() {
    for (name, used) in [
        ("dynamic_cast", "dynamic_cast<Square*>(s) ? 0 : 1"),
        ("typeid", "typeid(*s) == typeid(Square) ? 0 : 1"),
    ] {
        let source = format!(
            "struct Shape {{ virtual ~Shape() {{}} virtual int area() const = 0; }};\n\
             struct Square : Shape {{ int side; Square(int v) : side(v) {{}} \
             int area() const override {{ return side * side; }} }};\n\
             int main() {{ Square q(3); Shape* s = &q; return {used}; }}\n"
        );
        let mut files = Memory(HashMap::from([(PathBuf::from("main.cc"), source)]));
        let config = Config {
            cplusplus: true,
            ..Default::default()
        };
        let unit = uast_cxx::parse(&preprocess(Path::new("main.cc"), &config, &mut files).unwrap());
        let mut sema = uast_cxx::sema::Sema::new(unit);
        let Err(error) = uast_cxx::lower::lower_classes(&mut sema, "main") else {
            panic!("{name} is lowered");
        };
        assert!(
            error
                .to_string()
                .contains(&format!("`{name}` has no lowering yet")),
            "{name}: {error}"
        );
    }
}

/// A function may take a reference to an interface and call nothing on
/// it, in a program that calls no virtual function through the
/// interface at all: the `trait` has no methods, the class given
/// implements it all the same, and the rest of the program has its
/// references.
#[test]
fn an_interface_no_method_is_called_on_is_implemented() {
    let (main, fallbacks) = translated(
        "interface_unused",
        include_str!("classes/interface_unused.cc"),
    );
    assert_eq!(fallbacks, Vec::<String>::new());
    has(
        &main,
        &[
            "pub trait Shape { }",
            "impl Shape for Square { }",
            "fn log ( mut unnamed__1 : & dyn Shape ) -> i32",
            "log ( & q__1 )",
            "fn twice ( mut k__1 : & mut i32 )",
            "twice ( & mut k__3 )",
            "fn bump ( & mut self )",
            "c__2 . bump ( ) ;",
        ],
    );
}

/// An object made over another where it stands (placement `new` over
/// a variable) is made through the variable's address, which reaches
/// the bytes of its number: the variable is lent as no interface, the
/// program runs the class whose number it holds, and the rest of its
/// pointers are references.
#[test]
fn an_object_made_over_another_is_reached_by_its_address() {
    let (main, fallbacks) = translated(
        "interface_placed",
        include_str!("classes/interface_placed.cc"),
    );
    assert!(
        fallbacks
            .iter()
            .any(|f| f.starts_with("`a__1` in `cxx_main`")
                && f.ends_with(
                    "where an address, or what the program does not define, reaches its bytes"
                )),
        "{fallbacks:?}"
    );
    assert!(!main.contains("impl Shape for"), "{main}");
    has(
        &main,
        &[
            "unsafe fn virtual_Shape_area ( mut this__ : * mut u8 ) -> i32",
            "fn bump ( mut k__1 : & mut i32 ) -> i32",
        ],
    );
}

/// What keeps one interface from being made leaves the program's other
/// interfaces and its other references as they are: the value is
/// reported with its reason, the methods of its record's interface
/// stay written out, and nothing else is given up.
#[test]
fn what_one_interface_is_not_made_for_leaves_the_others() {
    use uast_semantic::{ExpressionKind as K, Statement as S, ValueType};
    let source = include_str!("classes/interface_two.cc");
    let (main, fallbacks) = translated("interface_two", source);
    assert_eq!(fallbacks, Vec::<String>::new());
    has(
        &main,
        &[
            "pub trait Shape { fn area ( & self ) -> i32 ; }",
            "pub trait Named { fn length ( & self ) -> i32 ; }",
            "impl Shape for Square {",
            "impl Named for Label {",
            "fn bump ( mut k__1 : & mut i32 )",
        ],
    );
    let expected = built("interface_two_declined", source);
    // The interfaces that are not made, by what is reported.
    let interface = |reason: Reason| {
        matches!(
            reason,
            Reason::InterfaceUnchecked | Reason::Unnumbered | Reason::Exposed | Reason::Renumbered
        )
    };
    // What is left of the program where `kept` is made and `left` is
    // not, the function that found a record of `left` still there.
    let rest = |program: &Program, entry: &str, case: &str, kept: &str, left: &str| {
        program
            .check()
            .unwrap_or_else(|e| panic!("{case} checks with references: {e:?}"));
        assert_eq!(methods_of(program, left), Vec::<String>::new(), "{case}");
        assert_eq!(methods_of(program, kept).len(), 1, "{case}");
        assert_eq!(program.implementations.len(), 1, "{case}");
        for name in ["bump", "Tally_add"] {
            let f = &program.functions[function(program, name)];
            assert!(
                matches!(f.parameters[0].value_type, ValueType::Reference(_)),
                "{case}: {f:?}"
            );
        }
        assert_eq!(evaluated(program, entry), expected, "{case}");
        let (status, main) = compiled(program, entry, &format!("interface_two_{case}"));
        assert_eq!(status, expected, "{case}: {main}");
        main
    };

    // A function that takes a reference to one interface, called from
    // where the calls are not seen.
    let (mut program, entry) = lowered(source);
    program.claims.exported.insert("measure".into());
    let fallbacks = program.infer_references();
    let reported: Vec<String> = fallbacks
        .iter()
        .filter(|f| interface(f.reason))
        .map(ToString::to_string)
        .collect();
    assert_eq!(
        reported,
        [
            "`s__1` in `measure` stays a value found by the number it holds: it holds or \
             reaches a record's number where an address, or what the program does not define, \
             reaches its bytes"
        ],
    );
    let main = rest(&program, &entry, "exported", "Named", "Shape");
    has(
        &main,
        &[
            "pub trait Named { fn length ( & self ) -> i32 ; }",
            "impl Named for Label {",
            "fn count ( mut n__1 : & dyn Named ) -> i32",
            "unsafe fn virtual_Shape_area (",
            "fn bump ( mut k__1 : & mut i32 )",
        ],
    );
    assert!(!main.contains("dyn Shape"), "{main}");

    // A constructor that writes its object's number a second time, as
    // what it reads there and not as the constant.
    let (mut program, entry) = lowered(source);
    let at = function(&program, "Label_Label");
    let this = program.functions[at].parameters[0].name.clone();
    let word = ValueType::Fixed {
        bits: 64,
        signedness: uast_semantic::Signedness::Unsigned,
    };
    let here = || Box::new(Expression::new(K::Name(this.clone()), Span::EMPTY));
    let first = program.functions[at]
        .body
        .iter()
        .position(|s| matches!(s, S::Store { .. }))
        .expect("the number is stored");
    program.functions[at].body.insert(
        first + 1,
        S::Store {
            address: *here(),
            value: Expression::new(
                K::Load {
                    value_type: word,
                    address: here(),
                    order: Some(uast_core::ByteOrder::Little),
                },
                Span::EMPTY,
            ),
            order: Some(uast_core::ByteOrder::Little),
        },
    );
    program.check().expect("checks");
    assert_eq!(evaluated(&program, &entry), expected);
    let fallbacks = program.infer_references();
    let reported: Vec<(&str, Reason)> = fallbacks
        .iter()
        .filter(|f| interface(f.reason))
        .map(|f| (f.function.as_str(), f.reason))
        .collect();
    assert_eq!(reported, [("Label_Label", Reason::Renumbered)]);
    let main = rest(&program, &entry, "renumbered", "Shape", "Named");
    has(
        &main,
        &[
            "pub trait Shape { fn area ( & self ) -> i32 ; }",
            "impl Shape for Square {",
            "fn measure ( mut s__1 : & dyn Shape ) -> i32",
            "unsafe fn virtual_Named_length (",
        ],
    );
    assert!(!main.contains("dyn Named"), "{main}");

    // A function stated to be a method with no name, which the check
    // of the program with its interfaces refuses in the definition of
    // its interface: that interface is not made, it is reported by its
    // name, and the rest is inferred with the other made.
    let (mut program, entry) = lowered(source);
    program
        .claims
        .dispatchers
        .get_mut("virtual_Named_length")
        .expect("a method written out")
        .method
        .clear();
    let fallbacks = program.infer_references();
    let reported: Vec<(&str, &str, Reason)> = fallbacks
        .iter()
        .filter(|f| interface(f.reason))
        .map(|f| (f.function.as_str(), f.name.as_str(), f.reason))
        .collect();
    assert_eq!(reported, [("", "Named", Reason::InterfaceUnchecked)]);
    let main = rest(&program, &entry, "unnamed", "Shape", "Named");
    has(
        &main,
        &[
            "pub trait Shape { fn area ( & self ) -> i32 ; }",
            "impl Shape for Square {",
            "unsafe fn virtual_Named_length (",
            "fn add ( & mut self , mut by__1 : i32 )",
        ],
    );
    assert!(!main.contains("dyn Named"), "{main}");
}

/// A virtual function's parameter may have the name of a global, which
/// it hides: the method of the `trait` and of each `impl` has the
/// parameter's name, and the global is given another, since a
/// parameter does not hide a `static` in Rust.
#[test]
fn a_method_s_parameter_may_have_the_name_of_a_global() {
    let (main, fallbacks) = translated(
        "interface_parameter_global",
        include_str!("classes/interface_parameter_global.cc"),
    );
    assert_eq!(fallbacks, Vec::<String>::new());
    has(
        &main,
        &[
            "pub trait Shape { fn area ( & self ) -> i32 ; fn grow ( & mut self , count : i32 ) ; \
             fn shrink ( & mut self , by : i32 ) ; }",
            "fn grow ( & mut self , count : i32 ) { unsafe { Square :: grow ( self , count ) } }",
            "fn shrink ( & mut self , by : i32 ) { Square :: shrink ( self , by ) }",
            "static mut count_ : i32 = 0i32 ;",
            "static mut by_ : i32 = 2i32 ;",
        ],
    );
}

/// A constructor writes what its object is before anything else, so
/// its body may lend the object as the interface and call a virtual
/// function on it: the class is still a `struct` that implements the
/// `trait`. What it lends the object to is not followed, so it is not
/// shown to hold its borrow for the call alone, and no `new` is made of
/// it, which is said.
#[test]
fn a_constructor_lends_its_object_as_the_interface() {
    let (main, fallbacks) = translated(
        "interface_constructing",
        include_str!("classes/interface_constructing.cc"),
    );
    assert_eq!(
        fallbacks,
        [
            "`init` in `Square_Square` stays an initializer of what it fills, with no \
             constructor made of it: it may keep the borrow of what it fills past the call"
        ]
    );
    has(
        &main,
        &[
            "pub trait Shape { fn area ( & self ) -> i32 ; }",
            "impl Shape for Square { fn area ( & self ) -> i32 { Square :: area ( self ) } }",
            "self . tag__ = 1u64 ; self . side = s__1 ; \
             let mut t__2 : i32 = measure ( & * self ) ;",
            "self . area ( )",
            "measure ( & q__1 )",
        ],
    );
    assert!(!main.contains("virtual_"), "{main}");
}

/// A method written out finds a value's record by the number the value
/// holds, and a reference to an interface by the record the value was
/// borrowed as. They agree where the number was written before the
/// value is lent and stays written: where the program does not show
/// that, no interface is made, the methods stay written out, the value
/// is reported, and the program does what it did.
#[test]
fn a_value_lent_as_an_interface_is_shown_to_hold_its_number() {
    use uast_semantic::{ExpressionKind as K, Place, Statement as S, ValueType};
    let kept = ["virtual_Shape_grow", "virtual_Shape_area"];
    // The first object of the entry: its variable and its record.
    let object = |program: &Program, entry: &str| {
        program.functions[function(program, entry)]
            .body
            .iter()
            .find_map(|s| match s {
                S::Let {
                    name,
                    value_type: Some(ty @ ValueType::Aggregate(_)),
                    ..
                } => Some((name.clone(), *ty)),
                _ => None,
            })
            .expect("an object")
    };

    // The object written over whole once its constructor has run: the
    // method written out finds no record for the number it then holds.
    let (mut program, entry) = shapes();
    let (name, ty) = object(&program, &entry);
    let main = function(&program, &entry);
    let made = program.functions[main]
        .body
        .iter()
        .position(|s| calls(s, "Square_Square"))
        .expect("the constructor is called");
    program.functions[main].body.insert(
        made + 1,
        S::Set {
            place: Place {
                root: name,
                path: vec![],
            },
            value: Expression::new(K::Zero(ty), Span::EMPTY),
            span: Span::EMPTY,
        },
    );
    assert_eq!(
        declined(program, &entry, ("written over", Reason::Unnumbered), &kept),
        None
    );

    // The object's address lent, once its constructor has run, to a
    // function that writes the bytes there: the number goes, and no
    // statement names it. The object is then reached by its address
    // and not through references alone, so it is lent as no interface
    // and no method is made.
    let (mut program, entry) = shapes();
    let (name, _) = object(&program, &entry);
    let word = |value: &str, signedness| {
        Expression::new(
            K::Literal(uast_semantic::Literal::Fixed {
                value: value.into(),
                bits: 64,
                signedness,
            }),
            Span::EMPTY,
        )
    };
    let signed = ValueType::Fixed {
        bits: 64,
        signedness: uast_semantic::Signedness::Signed,
    };
    program.functions.push(uast_semantic::Function {
        name: "wipe".into(),
        parameters: vec![
            uast_semantic::Parameter::new("p", ValueType::Pointer, Span::EMPTY),
            uast_semantic::Parameter::new("at", signed, Span::EMPTY),
        ],
        return_type: ValueType::Unit,
        body: vec![S::Store {
            address: Expression::new(
                K::Binary {
                    op: uast_semantic::BinaryOp::Add,
                    left: Box::new(Expression::new(K::Name("p".into()), Span::EMPTY)),
                    right: Box::new(Expression::new(K::Name("at".into()), Span::EMPTY)),
                },
                Span::EMPTY,
            ),
            value: word("0", uast_semantic::Signedness::Unsigned),
            order: Some(uast_core::ByteOrder::Little),
        }],
        span: Span::EMPTY,
    });
    let main = function(&program, &entry);
    let made = program.functions[main]
        .body
        .iter()
        .position(|s| calls(s, "Square_Square"))
        .expect("the constructor is called");
    program.functions[main].body.insert(
        made + 1,
        S::Evaluate {
            value: Expression::new(
                K::Call {
                    function: "wipe".into(),
                    arguments: vec![
                        Expression::new(
                            K::Address(Place {
                                root: name,
                                path: vec![],
                            }),
                            Span::EMPTY,
                        ),
                        word("0", uast_semantic::Signedness::Signed),
                    ],
                },
                Span::EMPTY,
            ),
        },
    );
    assert_eq!(
        declined(
            program,
            &entry,
            ("its address lent", Reason::SharedVariable),
            &kept
        ),
        None
    );

    // The object lent before its constructor has run.
    let (mut program, entry) = shapes();
    let main = function(&program, &entry);
    let body = &mut program.functions[main].body;
    let made = body
        .iter()
        .position(|s| calls(s, "Square_Square"))
        .expect("the constructor is called");
    let constructor = body.remove(made);
    let lent = body
        .iter()
        .position(|s| calls(s, "grown"))
        .expect("the object is lent");
    body.insert(lent + 1, constructor);
    assert_eq!(
        declined(program, &entry, ("lent first", Reason::Unnumbered), &kept),
        None
    );

    // A constructor that lends its object before it writes the number.
    let (mut program, entry) = shapes();
    let constructor = function(&program, "Square_Square");
    let this = program.functions[constructor].parameters[0].name.clone();
    let one = Expression::new(
        K::Literal(uast_semantic::Literal::Fixed {
            value: "1".into(),
            bits: 32,
            signedness: uast_semantic::Signedness::Signed,
        }),
        Span::EMPTY,
    );
    program.functions[constructor].body.insert(
        0,
        S::Evaluate {
            value: Expression::new(
                K::Call {
                    function: "grown".into(),
                    arguments: vec![Expression::new(K::Name(this), Span::EMPTY), one.clone()],
                },
                Span::EMPTY,
            ),
        },
    );
    assert_eq!(
        declined(
            program,
            &entry,
            ("lent by its constructor", Reason::Unnumbered),
            &kept
        ),
        None
    );

    // A constructor that runs on one path only: the number is written
    // where the program runs, and is not shown to be on every path.
    let (mut program, entry) = shapes();
    let expected = outcome(&program, &entry);
    assert!(expected.is_some());
    let main = function(&program, &entry);
    let body = &mut program.functions[main].body;
    let made = body
        .iter()
        .position(|s| calls(s, "Square_Square"))
        .expect("the constructor is called");
    let constructor = body.remove(made);
    body.insert(
        made,
        S::If {
            condition: Expression::new(
                K::Binary {
                    op: uast_semantic::BinaryOp::Equal,
                    left: Box::new(one.clone()),
                    right: Box::new(one),
                },
                Span::EMPTY,
            ),
            then_body: vec![constructor],
            else_body: vec![],
        },
    );
    assert_eq!(
        declined(
            program,
            &entry,
            ("made on one path", Reason::Unnumbered),
            &kept
        ),
        expected
    );
}

/// What a parameter reaches is lent as the interface where every call
/// of its function gives it an object whose constructor has run: a
/// variable made by one, or what a parameter of the caller reaches of
/// which the same holds. A function that may be called from where the
/// calls are not seen, or one given an object no constructor has run
/// on, leaves the methods written out.
#[test]
fn what_a_parameter_reaches_is_shown_by_every_call() {
    use uast_semantic::{ExpressionKind as K, Place, Statement as S};
    let source = include_str!("classes/interface_chain.cc");
    let (main, fallbacks) = translated("interface_chain", source);
    assert_eq!(fallbacks, Vec::<String>::new());
    has(
        &main,
        &[
            "pub trait Shape { fn area ( & self ) -> i32 ; }",
            "fn inner ( mut q__1 : & mut Square , mut by__2 : i32 ) -> i32 { q__1 . grow ( by__2 ) ; \
             let mut t__3 : i32 = measure ( & * q__1 ) ;",
            "fn outer ( mut q__1 : & mut Square ) -> i32",
            "fn shared ( mut q__1 : & Square ) -> i32",
            "outer ( & mut q__1 )",
        ],
    );
    assert!(!main.contains("virtual_"), "{main}");
    let kept = ["virtual_Shape_area", "virtual_Square_grow"];

    // A function that lends what it is given, called from where the
    // calls are not seen.
    let (mut program, entry) = lowered(source);
    program.claims.exported.insert("shared".into());
    let expected = outcome(&program, &entry);
    assert!(expected.is_some());
    assert_eq!(
        declined(program, &entry, ("exported", Reason::Exposed), &kept),
        expected
    );

    // An object no constructor has run on, given to the function that
    // gives it on to the one that lends it.
    let (mut program, entry) = lowered(source);
    let main = function(&program, &entry);
    let body = &mut program.functions[main].body;
    let (object, ty) = body
        .iter()
        .find_map(|s| match s {
            S::Let {
                name,
                value_type: Some(ty),
                value,
                ..
            } if matches!(value.kind, K::Zero(_)) => Some((name.clone(), *ty)),
            _ => None,
        })
        .expect("an object");
    let last = body
        .iter()
        .position(|s| calls(s, "outer"))
        .expect("the object is given");
    let bare = |name: &str, value_type, kind| S::Let {
        name: name.into(),
        value_type: Some(value_type),
        value: Expression::new(kind, Span::EMPTY),
        span: Span::EMPTY,
    };
    assert_ne!(object, "bare__");
    body.splice(
        last..last,
        [
            bare("bare__", ty, K::Zero(ty)),
            bare(
                "at_bare__",
                uast_semantic::ValueType::Pointer,
                K::Address(Place {
                    root: "bare__".into(),
                    path: vec![],
                }),
            ),
            S::Evaluate {
                value: Expression::new(
                    K::Call {
                        function: "outer".into(),
                        arguments: vec![Expression::new(K::Name("at_bare__".into()), Span::EMPTY)],
                    },
                    Span::EMPTY,
                ),
            },
        ],
    );
    assert_eq!(
        declined(
            program,
            &entry,
            ("not constructed", Reason::Unnumbered),
            &kept
        ),
        None
    );
}

/// A base that is an interface has nothing to make, but what a
/// constructor's initializer of it evaluates still runs, once, with its
/// temporaries ended where the initializer ends: an argument with an
/// effect, and a temporary object with a destructor.
#[test]
fn what_an_interface_base_s_initializer_evaluates_runs() {
    let (main, fallbacks) = translated(
        "interface_base_initialized",
        include_str!("classes/interface_base_initialized.cc"),
    );
    // What runs before a constructor writes what its object is leaves
    // the class a `struct` that implements the `trait`.
    assert_eq!(fallbacks, Vec::<String>::new());
    has(
        &main,
        &[
            "pub trait Shape { fn area ( & self ) -> i32 ; }",
            "impl Shape for Square { fn area ( & self ) -> i32 { Square :: area ( self ) } }",
            // The temporary is made and ended before the object is.
            "let mut t__4 : Square = Square :: new ( from__1 . side . wrapping_add ( more__2 ) ) ; \
             unsafe { t__4 . destroy ( ) } self . tag__ = 1u64 ;",
        ],
    );
    assert!(!main.contains("virtual_"), "{main}");
}

/// A base that is an interface is copied from an object given in
/// braces as from one given bare: the list of one item is what the
/// copy constructor's reference is bound to, and the item is evaluated
/// once, as the base's full-expression, whose temporaries end before
/// the members are initialized.
#[test]
fn an_interface_base_is_copied_from_an_object_in_braces() {
    let (main, fallbacks) = translated(
        "interface_base_braced",
        include_str!("classes/interface_base_braced.cc"),
    );
    assert_eq!(fallbacks, Vec::<String>::new());
    has(
        &main,
        &[
            "pub trait Shape { fn area ( & self ) -> i32 ; }",
            "impl Shape for Square { fn area ( & self ) -> i32 { Square :: area ( self ) } }",
        ],
    );
    // The one item with an effect is evaluated once, before the object
    // is made.
    assert_eq!(
        main.matches(". wrapping_add ( 1i32 ) . to_le_bytes ( )")
            .count(),
        1,
        "{main}"
    );
    has(
        &main,
        &[
            ". wrapping_add ( 1i32 ) . to_le_bytes ( ) ) } self . tag__ = 1u64 ;",
            // A temporary the item makes ends with the base's
            // full-expression, before the members are made.
            "let mut t__6 : Tracker = Tracker :: new ( ) ; unsafe { t__6 . destroy ( ) } \
             self . tag__ = 1u64 ; self . side = from__1 . side . wrapping_add (",
        ],
    );
    assert!(!main.contains("virtual_"), "{main}");
}

/// An initializer of an interface base that would run more than its
/// arguments, a conversion function of another class, leaves the class
/// as bytes, with the lowering's own dispatch, and the lowering says so:
/// the base is then made as it is without the classes kept, by the
/// conversion. A class that holds it as a member is left as bytes with
/// it, and one that holds an array of those too, and the lowering says
/// so of each, after the class it is for; the rest of the program keeps
/// its classes.
#[test]
fn an_interface_base_made_by_a_conversion_leaves_the_class_bytes() {
    let (main, reports) = translated(
        "interface_converted",
        "struct Shape { virtual int area() const = 0; };\n\
         static int asked = 0;\n\
         struct Other {\n    const Shape* shape;\n\
         \x20   operator const Shape&() const { asked++; return *shape; }\n};\n\
         struct Square : Shape {\n    int side;\n    Square(int s) : side(s) {}\n\
         \x20   Square(const Other& o) : Shape(o), side(1) {}\n\
         \x20   int area() const override { return side; }\n};\n\
         struct Box {\n    Square s;\n    int k;\n    Box() : s(1), k(1) {}\n\
         \x20   Box(int v) : s(v), k(v) {}\n    int get() const { return k; }\n};\n\
         struct Tray {\n    Box b[2];\n    int n;\n    Tray(int v) : n(v) {}\n};\n\
         struct Pair { int a; int b; };\n\
         static int sum(const Pair& p) { return p.a + p.b; }\n\
         static int total(const Box& b) { return b.get() + b.k; }\n\
         static int count(const Tray& t) { return t.n + t.b[1].k; }\n\
         int main() { Square a(3); Other o{&a}; Square b(o); Pair p{1, 2}; \
         Box x(2); Tray y(3); \
         return b.area() + asked + sum(p) + total(x) + count(y) - 3; }\n",
    );
    assert_eq!(
        reports.get(..3),
        Some(
            &[
                "`Square` stays bytes: its base `Shape`, stated as an interface, is initialized \
                 from what is no object of it, by a conversion that runs where the base is made"
                    .to_string(),
                "`Box` stays bytes: it holds `Square`, which stays bytes".to_string(),
                "`Tray` stays bytes: it holds `Box`, which stays bytes".to_string(),
            ][..]
        ),
        "{reports:?}"
    );
    assert!(!main.contains("pub struct Square"), "{main}");
    assert!(!main.contains("pub struct Box"), "{main}");
    assert!(!main.contains("pub struct Tray"), "{main}");
    has(
        &main,
        &["pub struct Pair {", "fn sum ( mut p__1 : & Pair ) -> i32"],
    );
}

/// A function given another name has it wherever the program names it:
/// where it is stated to be a method written out, where it is the
/// function a record implements a method by, and where it is the name a
/// method is called by.
#[test]
fn a_renamed_function_is_renamed_where_it_is_stated() {
    // Before the interfaces are made: a method written out and a
    // function it calls. Both are still what they were stated to be.
    let (mut program, entry) = shapes();
    let expected = evaluated(&program, &entry);
    program.rename_function("virtual_Shape_area", "find_area");
    program.rename_function("Square_area", "square_surface");
    program.check().expect("checks renamed");
    assert!(program.claims.dispatchers.contains_key("find_area"));
    assert!(
        !program
            .claims
            .dispatchers
            .contains_key("virtual_Shape_area")
    );
    assert_eq!(evaluated(&program, &entry), expected);
    program.infer_references();
    program.check().expect("checks with references");
    assert_eq!(methods(&program), ["area", "grow"]);
    assert_eq!(program.implementations.len(), 2);
    assert!(
        program
            .implementations
            .iter()
            .any(|i| i.functions.iter().any(|f| f == "square_surface"))
    );
    assert_eq!(evaluated(&program, &entry), expected);

    // Once they are made: the function a record implements a method by,
    // and the name a method is called by.
    let (mut program, entry) = shapes();
    program.infer_references();
    program.rename_function("Rect_grow", "widen");
    program.rename_function("virtual_Shape_grow", "enlarge");
    program
        .check()
        .unwrap_or_else(|e| panic!("checks renamed with references: {e:?}"));
    assert!(
        program
            .implementations
            .iter()
            .any(|i| i.functions.iter().any(|f| f == "widen"))
    );
    assert_eq!(
        program.interface_method("enlarge").map(|(_, at)| at),
        Some(1)
    );
    // Read once for every name and every pair, what a backend looks
    // them up by says the same.
    let called = program.interface_methods();
    assert_eq!(
        called.get("enlarge"),
        program.interface_method("enlarge").as_ref()
    );
    assert_eq!(called.get("virtual_Shape_grow"), None);
    let index = program.implementation_index();
    for (at, i) in program.implementations.iter().enumerate() {
        assert_eq!(index.get(&(i.interface, i.of)), Some(&at));
        assert_eq!(
            program.implementation(i.interface, i.of).map(|(k, _)| k),
            Some(at)
        );
    }
    assert_eq!(evaluated(&program, &entry), expected);
    let (status, main) = compiled(&program, &entry, "renamed");
    assert_eq!(status, expected, "{main}");
}

/// A parameter of a virtual function named as something the program
/// calls is a parameter still: as a function the lowering declares for
/// itself (`abort`, which a method written out calls where no class has
/// the number), as a function of the program, or, where the virtual
/// function leaves it unnamed, as a function named as the lowering
/// would name it (`p0`). So is a local named as a function. The
/// method's parameter has a name of its own.
#[test]
fn a_parameter_has_no_function_s_name() {
    let (main, fallbacks) = translated("named_abort", include_str!("classes/named_abort.cc"));
    assert_eq!(fallbacks, Vec::<String>::new());
    has(
        &main,
        &[
            "pub trait Stopper { fn stop ( & self , abort_ : bool ) -> i32 ; }",
            "fn stop ( & self , mut abort__1 : bool ) -> i32",
        ],
    );
    let (main, fallbacks) = translated(
        "named_parameters",
        include_str!("classes/named_parameters.cc"),
    );
    assert_eq!(fallbacks, Vec::<String>::new());
    has(
        &main,
        &[
            "pub trait Shape { fn grow ( & mut self , total_ : i32 , by_ : i32 ) -> i32 ; }",
            "fn total ( mut a__1 : i32 ) -> i32",
            "fn by ( mut a__1 : i32 ) -> i32",
        ],
    );
    translated("named_p0", include_str!("classes/named_p0.cc"));
    translated("named_locals", include_str!("classes/named_locals.cc"));
}

/// Three interfaces, each with a class that holds an object of a class
/// of the next. The first is not made, since the object lent as it is
/// made by a conditional and not shown to hold its number; where it is
/// not made its methods take an address, and the objects of its classes
/// would be passed as one, with the numbers of what they hold. So the
/// interfaces of what those hold, and of what those hold in turn, are
/// left with it at once, each reported with why: the references are
/// inferred twice in all, and not once more for each interface. The
/// program does what it did.
#[test]
fn an_interface_not_made_leaves_those_its_classes_hold_in_one_more_inference() {
    let source = include_str!("classes/interface_cascade.cc");
    let expected = built("interface_cascade", source);
    let (mut program, entry) = lowered(source);
    let before = Program::inferences();
    let fallbacks = program.infer_references();
    assert_eq!(Program::inferences() - before, 2, "{fallbacks:?}");
    let reported: Vec<(&str, Reason)> = fallbacks
        .iter()
        .filter(|f| {
            matches!(
                f.reason,
                Reason::InterfaceReached | Reason::Unnumbered | Reason::Exposed
            )
        })
        .map(|f| (f.name.as_str(), f.reason))
        .collect();
    assert_eq!(
        reported,
        [
            ("t__7", Reason::Unnumbered),
            ("I2", Reason::InterfaceReached),
            ("I3", Reason::InterfaceReached),
        ],
        "{fallbacks:?}"
    );
    assert_eq!(
        fallbacks
            .iter()
            .find(|f| f.reason == Reason::InterfaceReached)
            .map(ToString::to_string),
        Some(
            "`I2` stays written out as the functions that find a record by its number: where \
             an interface whose methods take an address is not made, an address reaches one \
             of its records"
                .to_string()
        )
    );
    program.check().expect("checks with references");
    assert!(program.implementations.is_empty());
    assert_eq!(evaluated(&program, &entry), expected);
    let (status, main) = compiled(&program, &entry, "interface_cascade");
    assert_eq!(status, expected, "{main}");
}

/// Two interfaces whose classes are lent by `const int&` to one
/// function, and held together by a variable that is never lent. The
/// first is not made, since the object lent as it is made by a
/// conditional; where it is not made, its methods take an address and
/// the object lent as it is passed as one, which holds nothing of the
/// second. So the second is made: no address reaches its classes in
/// the next inference, though a reference of the type that reaches a
/// part of them reaches a part of the first's, and a variable holds one
/// of each. The references are inferred twice, and the program does
/// what it did.
#[test]
fn an_interface_not_made_leaves_made_one_no_address_reaches() {
    let shared = "struct I1 { virtual int f() const = 0; };\n\
         struct I2 { virtual int g() const = 0; };\n\
         struct A : I1 { int n; A(int v) : n(v) {} int f() const override { return n; } };\n\
         struct B : I2 { int k; B() : k(2) {} int g() const override { return k; } };\n\
         static int use1(const I1& s) { return s.f(); }\n\
         static int use2(const I2& s) { return s.g(); }\n\
         static int twice(const int& v) { return 2 * v; }\n\
         static int pick() { return 0; }\n";
    let cases = [
        (
            "interface_apart_shared",
            "int main() { A a(1); B b; \
             return use1(pick() > 1 ? A(1) : A(10)) + use2(b) + twice(a.n) + twice(b.k) - 18; }\n",
        ),
        (
            "interface_apart_held",
            "struct Pair { A a; B b; Pair() : a(1) {} };\n\
             int main() { Pair p; B b; \
             return use1(pick() > 1 ? A(1) : A(10)) + use2(b) + p.a.n + p.b.k - 13; }\n",
        ),
    ];
    for (name, main) in cases {
        let source = format!("{shared}{main}");
        let expected = built(name, &source);
        let (mut program, entry) = lowered(&source);
        let before = Program::inferences();
        let fallbacks = program.infer_references();
        assert_eq!(Program::inferences() - before, 2, "{name}: {fallbacks:?}");
        let reported: Vec<Reason> = fallbacks
            .iter()
            .filter(|f| {
                matches!(
                    f.reason,
                    Reason::InterfaceReached | Reason::Unnumbered | Reason::Exposed
                )
            })
            .map(|f| f.reason)
            .collect();
        assert_eq!(reported, [Reason::Unnumbered], "{name}: {fallbacks:?}");
        program.check().expect("checks with references");
        assert_eq!(evaluated(&program, &entry), expected, "{name}");
        let (status, main) = compiled(&program, &entry, name);
        assert_eq!(status, expected, "{name}: {main}");
        has(
            &main,
            &[
                "pub trait I2 { fn g ( & self ) -> i32 ; }",
                "impl I2 for B {",
                "fn use2 ( mut s__1 : & dyn I2 ) -> i32",
                "unsafe fn virtual_I1_f (",
            ],
        );
        assert!(!main.contains("dyn I1"), "{name}: {main}");
    }

    // The same with `interface_two.cc`'s two interfaces, one not made
    // for a function called from where the calls are not seen, and a
    // part of an object of each passed to one function by its address.
    let source = include_str!("classes/interface_two.cc").replace(
        "    bump(&k);\n",
        "    bump(&k);\n    bump(&q.side);\n    bump(&l.letters);\n",
    );
    let expected = built("interface_two_bumped", &source);
    let (mut program, entry) = lowered(&source);
    program.claims.exported.insert("measure".into());
    let fallbacks = program.infer_references();
    let reported: Vec<(&str, Reason)> = fallbacks
        .iter()
        .filter(|f| {
            matches!(
                f.reason,
                Reason::InterfaceReached | Reason::Unnumbered | Reason::Exposed
            )
        })
        .map(|f| (f.name.as_str(), f.reason))
        .collect();
    assert_eq!(reported, [("s__1", Reason::Exposed)], "{fallbacks:?}");
    program.check().expect("checks with references");
    assert_eq!(evaluated(&program, &entry), expected);
    let (status, main) = compiled(&program, &entry, "interface_two_bumped");
    assert_eq!(status, expected, "{main}");
    has(
        &main,
        &[
            "pub trait Named { fn length ( & self ) -> i32 ; }",
            "impl Named for Label {",
            "fn count ( mut n__1 : & dyn Named ) -> i32",
            "fn bump ( mut k__1 : & mut i32 )",
        ],
    );
}

/// Two interfaces whose classes are lent by `const int&` to one
/// function, as in [`an_interface_not_made_leaves_made_one_no_address_reaches`],
/// where the object of the first's class whose part is lent so is a
/// function's parameter, which it lends as the first. The first is not
/// made, and where it is not made the parameter takes an address, and
/// so does the function it passes its part to, at each call of it: the
/// one that passes a part of an object of the second's class among
/// them. So the second is left out with the first, as the next
/// inference would leave it, and the references are inferred twice.
/// The program does what it did.
#[test]
fn an_interface_not_made_leaves_out_one_whose_part_goes_where_a_parameter_s_does() {
    let source = "struct I1 { virtual int f() const = 0; };\n\
         struct I2 { virtual int g() const = 0; };\n\
         struct A : I1 { int n; A(int v) : n(v) {} int f() const override { return n; } };\n\
         struct B : I2 { int k; B() : k(2) {} int g() const override { return k; } };\n\
         static int use1(const I1& s) { return s.f(); }\n\
         static int use2(const I2& s) { return s.g(); }\n\
         static int twice(const int& v) { return 2 * v; }\n\
         static int pick() { return 0; }\n\
         static int both(const A& x) { return use1(x) + twice(x.n); }\n\
         int main() { A a(1); B b; \
         return use1(pick() > 1 ? A(1) : A(10)) + both(a) + twice(b.k) + use2(b) - 9; }\n";
    let expected = built("interface_apart_passed", source);
    assert_eq!(expected, 10);
    let (mut program, entry) = lowered(source);
    let before = Program::inferences();
    let fallbacks = program.infer_references();
    assert_eq!(Program::inferences() - before, 2, "{fallbacks:?}");
    let reported: Vec<(&str, Reason)> = fallbacks
        .iter()
        .filter(|f| {
            matches!(
                f.reason,
                Reason::InterfaceReached | Reason::Unnumbered | Reason::Exposed
            )
        })
        .map(|f| (f.name.as_str(), f.reason))
        .collect();
    assert_eq!(
        reported,
        [
            ("t__6", Reason::Unnumbered),
            ("I2", Reason::InterfaceReached)
        ],
        "{fallbacks:?}"
    );
    program.check().expect("checks with references");
    assert!(program.implementations.is_empty());
    assert_eq!(evaluated(&program, &entry), expected);
    let (status, main) = compiled(&program, &entry, "interface_apart_passed");
    assert_eq!(status, expected, "{main}");
}

/// Two interfaces, an object of a class of each passed by its address
/// to one function, which lends the first's as the first where it is
/// not null and gives whether either is: the first is not made, since
/// an object lent as it is made by a conditional, and where it is not
/// made the function's first parameter takes an address. What the
/// function gives is a number, made of null tests of both, which no
/// address is: so its second parameter takes none, and the second
/// interface is made. The references are inferred twice, and the
/// program does what it did.
#[test]
fn an_interface_not_made_leaves_made_one_whose_object_a_null_test_reads() {
    let source = "struct I1 { virtual int f() const = 0; };\n\
         struct I2 { virtual int g() const = 0; };\n\
         struct A : I1 { int n; A(int v) : n(v) {} int f() const override { return n; } };\n\
         struct B : I2 { int k; B() : k(2) {} int g() const override { return k; } };\n\
         static int use1(const I1& s) { return s.f(); }\n\
         static int use2(const I2& s) { return s.g(); }\n\
         static int pick() { return 0; }\n\
         static int both(const A* a, const B* b) { int r = 0; if (a) r = use1(*a); \
         return r + ((a != nullptr) | (b != nullptr)); }\n\
         int main() { A a(1); B b; \
         return use1(pick() > 1 ? A(1) : A(10)) + both(&a, &b) + use2(b) - 14; }\n";
    let expected = built("interface_apart_tested", source);
    let (mut program, entry) = lowered(source);
    let before = Program::inferences();
    let fallbacks = program.infer_references();
    assert_eq!(Program::inferences() - before, 2, "{fallbacks:?}");
    let reported: Vec<Reason> = fallbacks
        .iter()
        .filter(|f| {
            matches!(
                f.reason,
                Reason::InterfaceReached | Reason::Unnumbered | Reason::Exposed
            )
        })
        .map(|f| f.reason)
        .collect();
    assert_eq!(reported, [Reason::Unnumbered], "{fallbacks:?}");
    program.check().expect("checks with references");
    assert_eq!(evaluated(&program, &entry), expected);
    let (status, main) = compiled(&program, &entry, "interface_apart_tested");
    assert_eq!(status, expected, "{main}");
    has(
        &main,
        &[
            "pub trait I2 { fn g ( & self ) -> i32 ; }",
            "impl I2 for B {",
            "fn use2 ( mut s__1 : & dyn I2 ) -> i32",
            "unsafe fn virtual_I1_f (",
        ],
    );
    assert!(!main.contains("dyn I1"), "{main}");
}

/// Three interfaces: a class of the first holds an object of a class
/// of the second that holds nothing, and another class of the second
/// holds an object of a class of the third. A function lends an object
/// of the first class of the second as it, and passes a part of it to a
/// function that takes a `const int&`, which is also given a reference
/// bound to a part of an object of the other class. The first is not
/// made, and where it is not made the object lent as it is passed as an
/// address, with the number of what it holds, so the second is not made
/// either. Where the second is not made, the function that lends it
/// takes an address, and passes one on to the function that takes the
/// `const int&`, which each call of it then gives: so the reference
/// passed there is one, and so is what it is bound to, with the number
/// of what that holds. The third is reached only so, through the
/// parameter and the calls of its function. So all three are left out
/// at once, and the references are inferred twice.
#[test]
fn an_interface_not_made_leaves_those_lent_through_a_parameter_in_one_more_inference() {
    let source = "struct I1 { virtual int f() const = 0; };\n\
         struct I2 { virtual int g() const = 0; };\n\
         struct I3 { virtual int h() const = 0; };\n\
         struct D : I3 { int m; D() : m(3) {} int h() const override { return m; } };\n\
         struct BD : I2 { D d; int k; BD() : k(5) {} \
         int g() const override { return k + d.m; } };\n\
         struct BX : I2 { int k; BX() : k(7) {} int g() const override { return k; } };\n\
         struct AB : I1 { BX b; int n; AB(int v) : n(v) {} \
         int f() const override { return n + b.k; } };\n\
         static int use1(const I1& s) { return s.f(); }\n\
         static int use2(const I2& s) { return s.g(); }\n\
         static int use3(const I3& s) { return s.h(); }\n\
         static int twice(const int& v) { return 2 * v; }\n\
         static int via(const BX& x) { return use2(x) + twice(x.k); }\n\
         static int pick() { return 0; }\n\
         int main() { BD w; const int& r = w.k; BX z; D d; \
         return use1(pick() > 1 ? AB(1) : AB(10)) + via(z) + twice(r) + use3(d) - 30; }\n";
    let expected = built("interface_cascade_passed", source);
    assert_eq!(expected, 21);
    let (mut program, entry) = lowered(source);
    let before = Program::inferences();
    let fallbacks = program.infer_references();
    assert_eq!(Program::inferences() - before, 2, "{fallbacks:?}");
    let reported: Vec<Reason> = fallbacks
        .iter()
        .filter(|f| {
            matches!(
                f.reason,
                Reason::InterfaceReached | Reason::Unnumbered | Reason::Exposed
            )
        })
        .map(|f| f.reason)
        .collect();
    assert_eq!(
        reported,
        [
            Reason::Unnumbered,
            Reason::InterfaceReached,
            Reason::InterfaceReached
        ],
        "{fallbacks:?}"
    );
    program.check().expect("checks with references");
    assert!(program.implementations.is_empty());
    assert_eq!(evaluated(&program, &entry), expected);
    let (status, main) = compiled(&program, &entry, "interface_cascade_passed");
    assert_eq!(status, expected, "{main}");
}

/// A chain of `links` interfaces, each with a class whose object one
/// function lends as it, through a method of another interface that two
/// classes implement: one class's version lends what it is given as the
/// interface, and the other's passes a part of it to a function that
/// takes a `const int&`, which is also given a part of an object of the
/// next interface's class; the last link's is given a part of an object
/// of a class of one more interface.
fn chained(links: usize) -> String {
    let mut source = String::new();
    let mut main = String::from("int main() { int r = use1(pick() > 1 ? A1(1) : A1(10)); ");
    for k in 1..=links {
        let next = k + 1;
        source.push_str(&format!(
            "struct I{k} {{ virtual int f() const = 0; }};\n\
             struct A{k} : I{k} {{ int n; A{k}(int v) : n(v) {{}} \
             int f() const override {{ return n; }} }};\n\
             static int use{k}(const I{k}& s) {{ return s.f(); }}\n\
             static int twice{k}(const int& v) {{ return 2 * v; }}\n\
             struct J{k} {{ virtual int h(const A{k}& p) const = 0; }};\n\
             struct R{k} : J{k} {{ int h(const A{k}& p) const override {{ return use{k}(p); }} }};\n\
             struct T{k} : J{k} {{ int h(const A{k}& p) const override {{ return twice{k}(p.n); }} }};\n\
             static int via{k}(const J{k}& j) {{ A{k} a(1); return j.h(a); }}\n"
        ));
        main.push_str(&format!(
            "R{k} r{k}; T{k} t{k}; A{next} x{next}(1); \
             r += via{k}(r{k}) + via{k}(t{k}) + twice{k}(x{next}.n); "
        ));
    }
    let last = links + 1;
    source.push_str(&format!(
        "struct I{last} {{ virtual int f() const = 0; }};\n\
         struct A{last} : I{last} {{ int n; A{last}(int v) : n(v) {{}} \
         int f() const override {{ return n; }} }};\n\
         static int use{last}(const I{last}& s) {{ return s.f(); }}\n"
    ));
    format!(
        "{source}static int pick() {{ return 0; }}\n{main}A{last} y(2); return r + use{last}(y); }}\n"
    )
}

/// Where the first interface of [`chained`] is not made, its methods
/// take an address, so the function that lends what it is given as it
/// takes one, and so does every other class's version of that method,
/// which a call of it may be: the function the other version passes a
/// part of what it is given to takes one too, and so does each call of
/// it, the part of the next interface's object among them. So every
/// interface of the chain is left out at once, and the references are
/// inferred twice, however long the chain. The program does what it
/// did.
#[test]
fn an_interface_not_made_leaves_those_a_method_s_other_versions_reach_in_one_more_inference() {
    for links in [2, 4] {
        let source = chained(links);
        let name = format!("interface_chain_{links}");
        let expected = built(&name, &source);
        let (mut program, entry) = lowered(&source);
        let before = Program::inferences();
        let fallbacks = program.infer_references();
        assert_eq!(Program::inferences() - before, 2, "{links}: {fallbacks:?}");
        let reached: Vec<&str> = fallbacks
            .iter()
            .filter(|f| f.reason == Reason::InterfaceReached)
            .map(|f| f.name.as_str())
            .collect();
        let interfaces: Vec<String> = (2..=links + 1).map(|k| format!("I{k}")).collect();
        assert_eq!(reached, interfaces, "{links}: {fallbacks:?}");
        program.check().expect("checks with references");
        assert_eq!(evaluated(&program, &entry), expected, "{links}");
        let (status, main) = compiled(&program, &entry, &name);
        assert_eq!(status, expected, "{links}: {main}");
    }
}

/// An object declared `extern` before it is defined is one global, made
/// once where it is defined: what reads it through the first declaration
/// and what writes it after the definition reach the same object.
#[test]
fn an_object_declared_before_it_is_defined_is_one_global() {
    let source = include_str!("classes/extern_global.cc");
    let (program, _) = lowered(source);
    let squares: Vec<&str> = program
        .globals
        .iter()
        .filter(|g| matches!(g.value_type, uast_semantic::ValueType::Aggregate(_)))
        .map(|g| g.name.as_str())
        .collect();
    assert_eq!(squares.len(), 1, "{:?}", program.globals);
    // The object is made once, by the one initializer of the one global.
    let (main, _) = translated("extern_global", source);
    assert_eq!(main.matches("fn g_initializer").count(), 1, "{main}");
    assert!(!main.contains("g_2"), "{main}");
}

/// A program that includes standard headers, which no file of the input
/// holds, reads uast's models of them: `int32_t`, `size_t`, `uint8_t` and
/// the limits are declared as the LP64 data model has them, in `std` too,
/// and the program computes as the C++ compiler's build of it does.
#[test]
fn standard_headers_declare_the_standard_types() {
    translated(
        "standard_headers",
        "#include <cstdint>\n#include <cstddef>\n#include <climits>\n#include <stdint.h>\n#include <wchar.h>\n\
         static uint32_t hash(const uint8_t* d, size_t n) {\n\
             uint32_t h = 2166136261u;\n\
             for (size_t i = 0; i < n; i++) { h ^= d[i]; h *= 16777619u; }\n\
             return h;\n\
         }\n\
         int main() {\n\
             std::uint8_t data[4] = {1, 2, 3, 4};\n\
             std::int64_t wide = INT64_MAX;\n\
             std::size_t bits = sizeof(wide) * CHAR_BIT;\n\
             wint_t end = WEOF;\n\
             return (int)((hash(data, 4) & 0x3f) + bits + (INT32_MAX == 2147483647) + (SIZE_MAX > 0) + (end == 0xffffffffu));\n\
         }\n",
    );
}

/// A floating literal is the binary64 it spells, written in Rust as the
/// shortest spelling that reads back as the same value; a `float` one is
/// that value rounded once to binary32. Both compute as the C++ does.
#[test]
fn floating_literals_are_rust_floats() {
    let (main, _) = translated(
        "floating_literals",
        "double half(double x) { return x * 0.5; }\n\
         int main() {\n\
             double d = 1.5 * 2;\n\
             float f = 2.5f;\n\
             double tiny = 1e-3;\n\
             double neg = -0.25;\n\
             return (int)(d + f * 2 + half(9.0) + tiny * 1000 + neg * 4);\n\
         }\n",
    );
    has(&main, &["1.5f64", "0.5f64", "0.001f64", "0.25f64"]);
}

/// The models' C++ overloads: `float` and `long double` forms of the
/// `<cmath>` functions, integral arguments computed as `double`, `long`
/// forms of `std::abs`, and `max_align_t` as x86-64 Linux lays it out.
#[test]
fn standard_headers_overload_as_cxx_does() {
    translated(
        "standard_overloads",
        "#include <cmath>\n#include <cstdlib>\n#include <cstddef>\n\
         int main() {\n\
             return (int)(sizeof(std::sqrt(1.0f)) + sizeof(std::sqrt(9)) + sizeof(std::pow(2.0f, 1.0f))\n\
                 + sizeof(std::pow(2, 3)) + sizeof(std::abs(1L)) + sizeof(std::abs(1.0f))\n\
                 + sizeof(max_align_t) + alignof(max_align_t));\n\
         }\n",
    );
}

/// Each header alone gives every `std::abs`, and math on a `long double`
/// and an integer is computed in `long double`.
#[test]
fn each_standard_header_gives_its_overloads_alone() {
    // Which overload a call chose, read from its result's type alone.
    let kinds = "struct I { char c[1]; };\nstruct L { char c[2]; };\nstruct F { char c[3]; };\n\
                 struct D { char c[4]; };\nI kind(int);\nL kind(long);\nF kind(float);\nD kind(double);\n";
    translated(
        "cmath_alone",
        &format!(
            "#include <cmath>\n{kinds}\
             enum {{ AbsI = sizeof(kind(std::abs(-1))), AbsL = sizeof(kind(std::abs(-1L))),\n\
                     PowLd = sizeof(std::pow(2.0L, 3)), MaxLd = sizeof(std::fmax(1, 2.0L)),\n\
                     PowF = sizeof(kind(std::pow(2.0f, 3))) }};\n\
             int main() {{\n\
                 return (AbsI == 1) + (AbsL == 2) * 2 + (PowLd == 16) * 4 + (MaxLd == 16) * 8\n\
                     + (PowF == 4) * 16;\n\
             }}\n"
        ),
    );
    translated(
        "cstdlib_alone",
        &format!(
            "#include <cstdlib>\n{kinds}\
             enum {{ AbsI = sizeof(kind(std::abs(-1))), AbsD = sizeof(kind(std::abs(1.5))),\n\
                     AbsF = sizeof(kind(std::abs(1.5f))), AbsLd = sizeof(std::abs(1.5L)) }};\n\
             int main() {{\n\
                 return (AbsI == 1) + (AbsD == 4) * 2 + (AbsF == 3) * 4 + (AbsLd == 16) * 8;\n\
             }}\n"
        ),
    );
}

/// Mixed floating arguments are computed in the wider type; `ldexp`,
/// `frexp` and `modf` have `float` forms; the string searches give a
/// const result for a const argument; `offsetof`, `HUGE_VAL`, `INFINITY`
/// and `NAN` are values; and `assert` calls the global `abort`.
#[test]
fn standard_header_models_follow_cxx() {
    translated(
        "standard_models",
        "#include <cmath>\n#include <cstring>\n#include <cstddef>\n#include <cassert>\n\
         struct I { char c[1]; };\nstruct L { char c[2]; };\nstruct F { char c[3]; };\n\
         I kind(const char*);\nL kind(char*);\nF kind(float);\n\
         extern const char* cs;\nextern char* ms;\nextern float fi;\nextern int ex;\n\
         enum { MaxFL = sizeof(std::fmax(1.0f, 2.0L)), MaxLF = sizeof(std::fmax(2.0L, 1.0f)),\n\
                Ldexp = sizeof(kind(std::ldexp(1.0f, 2))), Frexp = sizeof(kind(std::frexp(1.0f, &ex))),\n\
                Modf = sizeof(kind(std::modf(1.25f, &fi))), Const = sizeof(kind(std::strchr(cs, 'b'))),\n\
                Mut = sizeof(kind(std::strchr(ms, 'b'))) };\n\
         struct S { int a; int b; };\n\
         static const double huge = HUGE_VAL;\n\
         float limit() { return INFINITY; }\n\
         float nan() { return NAN; }\n\
         namespace app { void abort() {} int run() { assert(1 + 1 == 2); return 1; } }\n\
         struct Items { int previous; int items[4]; };\nenum { Third = 2 };\nconstexpr int second = 1;\nnamespace ns { constexpr int index = 1; }\n\
         char buf[8];\nconst char cbuf[4] = \"ab\";\n\
         I vkind(const void*);\nL vkind(void*);\nconst char grid[2][4] = {};\nvolatile char vgrid[2][4];\n\
         I wkind(const volatile void*);\nL wkind(void*);\n\
         unsigned bits_of(float f) { return *(unsigned*)&f; }\n\
         unsigned long long bits_of(double d) { return *(unsigned long long*)&d; }\n\
         enum { BufS = sizeof(kind(std::strchr(buf, ':'))), CbufS = sizeof(kind(std::strchr(cbuf, ':'))),\n\
                BufM = sizeof(vkind(std::memchr(buf, 0, 8))), CbufM = sizeof(vkind(std::memchr(cbuf, 0, 4))),\n\
                Grid = sizeof(vkind(grid)), Vgrid = sizeof(wkind(vgrid)) };\n\
         int arrays() { return (BufS == 2) + (CbufS == 1) * 2 + (BufM == 2) * 4 + (CbufM == 1) * 8 + (Grid == 1) * 16 + (Vgrid == 1) * 32; }\n\
         int nonfinite() {\n\
             return (bits_of(NAN) == 0x7fc00000u) + (bits_of(INFINITY) == 0x7f800000u) * 2\n\
                 + (bits_of(HUGE_VAL) == 0x7ff0000000000000ull) * 4\n\
                 + (bits_of(__builtin_nan(\"\")) == 0x7ff8000000000000ull) * 8;\n\
         }\n\
         int main() {\n\
             float n = nan();\n\
             return (MaxFL == 16) + (MaxLF == 16) * 2 + (Ldexp == 3) * 4 + (Frexp == 3) * 8\n\
                 + (Modf == 3) * 16 + (Const == 1) * 32 + (Mut == 2) * 64\n\
                 + (offsetof(S, b) == 4) + (huge > 1e300) + (limit() > 1e30f) + (n != n) + app::run()\n\
                 + (offsetof(Items, items[-1]) == 0) + (offsetof(Items, items[Third]) == 12)\n\
                 + (offsetof(Items, items[second]) == 8) + (offsetof(Items, items[ns::index]) == 8)\n\
                 + (offsetof(Items, items[true]) == 8) + (offsetof(Items, items[sizeof(char)]) == 8) + arrays() + nonfinite();\n\
         }\n",
    );
}

/// An `offsetof` index read at run time is refused, not folded to its
/// variable's initial value.
#[test]
fn offsetof_indices_read_at_run_time_are_refused() {
    for source in [
        "#include <cstddef>\nint i = 0;\nstruct S { int a[2]; };\n\
         int main() { i = 1; return (int)offsetof(S, a[i]); }\n",
        // A `const` whose initializer reads a mutable global.
        "#include <cstddef>\nint state = 1;\nnamespace N { const int index = state; }\n\
         struct A { char data[16]; };\nint main() { return (int)offsetof(A, data[N::index]); }\n",
        // `sizeof` of a local that hides a global of another size.
        "#include <cstddef>\nchar width;\nstruct A { char data[16]; };\n\
         int main() { int width = 0; return (int)offsetof(A, data[sizeof(width)]); }\n",
    ] {
        refused_offsetof(Memory(HashMap::from([(
            PathBuf::from("main.cc"),
            source.to_string(),
        )])));
    }
}

fn refused_offsetof(mut files: Memory) {
    let config = Config {
        cplusplus: true,
        standard_headers: true,
        ..Default::default()
    };
    let unit = uast_cxx::parse(&preprocess(Path::new("main.cc"), &config, &mut files).unwrap());
    let mut sema = uast_cxx::sema::Sema::new(unit);
    let error = uast_cxx::lower::lower_classes(&mut sema, "main")
        .map(|_| ())
        .unwrap_err();
    assert!(error.to_string().contains("offsetof index"), "{error}");
}

/// The standard streams are objects of the C library that a translated
/// program cannot name yet: a program that names one is refused, not
/// given a null stand-in.
#[test]
fn the_standard_streams_are_refused() {
    let mut files = Memory(HashMap::from([(
        PathBuf::from("main.cc"),
        "#include <cstdio>\nint main() { return fputs(\"x\", stderr); }\n".to_string(),
    )]));
    let config = Config {
        cplusplus: true,
        standard_headers: true,
        ..Default::default()
    };
    let unit = uast_cxx::parse(&preprocess(Path::new("main.cc"), &config, &mut files).unwrap());
    let mut sema = uast_cxx::sema::Sema::new(unit);
    let error = match uast_cxx::lower::lower_classes(&mut sema, "main") {
        Ok(_) => panic!("stderr was lowered"),
        Err(e) => e.to_string(),
    };
    assert!(error.contains("stderr"), "{error}");
}

/// A class over a buffer it grows with `realloc` and frees in its
/// destructor: the field is a `Vec`, as it is for a C struct.
#[test]
fn a_class_field_owns_a_run() {
    let (main, reports) = translated(
        "class_owned_run",
        "#include <cstdlib>\n#include <cstddef>\n\
         struct IntVec {\n\
           int* data; size_t len;\n\
           IntVec() : data(nullptr), len(0) {}\n\
           ~IntVec() { free(data); }\n\
           void push(int v) { data = (int*)realloc(data, (len + 1) * sizeof(int)); data[len] = v; len++; }\n\
           int at(size_t i) const { return data[i]; }\n\
         };\n\
         int main() { IntVec v; v.push(3); v.push(4); return v.at(0) + v.at(1) + (int)v.len; }\n",
    );
    assert!(reports.is_empty(), "{reports:?}");
    for expected in [
        "pub struct IntVec { pub data : Vec < i32 > , pub len : u64 }",
        "fn push ( & mut self , mut v__1 : i32 ) { self . data . resize (",
        "self . data [ ( self . len as i64 ) as usize ] = v__1 ;",
        "let mut t__2 : i32 = self . data [ ( i__1 as i64 ) as usize ] ;",
        // Freed in the destructor: the empty run.
        "self . data = std :: vec :: Vec :: new ( ) ;",
    ] {
        assert!(main.contains(expected), "missing `{expected}` in:\n{main}");
    }
    assert!(!main.contains("unsafe fn"), "{main}");
}

/// The program `source` lowered with classes kept, checked to give what
/// the C++ compiler's build of it gives in the evaluator, before and
/// after its references are inferred: with what the inference reports.
fn evaluated_both(name: &str, source: &str) -> (Program, String, Vec<String>) {
    evaluated_as(name, source, built(name, source))
}

/// As [`evaluated_both`], checked against `expected` in place of the C++
/// compiler's build, for where its library departs from the standard.
fn evaluated_as(name: &str, source: &str, expected: i32) -> (Program, String, Vec<String>) {
    let mut files = Memory(HashMap::from([(
        PathBuf::from("main.cc"),
        source.to_string(),
    )]));
    let config = Config {
        cplusplus: true,
        standard_headers: true,
        ..Default::default()
    };
    let unit = uast_cxx::parse(&preprocess(Path::new("main.cc"), &config, &mut files).unwrap());
    assert!(unit.errors.is_empty(), "{:?}", unit.errors);
    let mut sema = uast_cxx::sema::Sema::new(unit);
    let lowered =
        uast_cxx::lower::lower_classes(&mut sema, "main").unwrap_or_else(|e| panic!("{name}: {e}"));
    let mut program = lowered.program;
    program
        .check()
        .unwrap_or_else(|e| panic!("{name} checks: {e:?}"));
    assert_eq!(evaluated(&program, &lowered.entry), expected, "{name}");
    let fallbacks = program.infer_references();
    program
        .check()
        .unwrap_or_else(|e| panic!("{name} checks with references: {e:?}"));
    assert_eq!(
        evaluated(&program, &lowered.entry),
        expected,
        "{name} with references"
    );
    let reports = fallbacks.iter().map(ToString::to_string).collect();
    (program, lowered.entry, reports)
}

/// A `std::vector` of uast's model is pushed to, indexed, counted,
/// popped, resized and copied as the C++ compiler's own library does it,
/// and is a `Vec`: `operator[]` and `back()` lend an element of the run,
/// a Rust function that takes one reference and returns a borrow into
/// it.
#[test]
fn a_vector_runs_as_the_standard_library_does() {
    let (main, reports) = translated(
        "std_vector",
        "#include <vector>\n\
         int total(const std::vector<int>& v) { int t = 0; for (size_t i = 0; i < v.size(); ++i) t += v[i]; return t; }\n\
         int main() {\n\
           std::vector<int> v;\n\
           v.push_back(3); v.push_back(4); v.push_back(5);\n\
           v.pop_back();\n\
           std::vector<int> w(v);\n\
           w.push_back(10);\n\
           v.resize(4, 1);\n\
           v[1] = 6;\n\
           return total(v) * 10 + (int)w.size() + w.back();\n\
         }\n",
    );
    assert_eq!(reports, Vec::<String>::new());
    has(
        &main,
        &["pub __run : Vec < i32 >", "-> & mut i32", "-> & i32"],
    );
    assert!(!main.contains("unsafe fn"), "{main}");
}

/// One element of a vector assigned another: the element read is read
/// before the one written is lent (C++17 orders the right side of `=`
/// first), so no two borrows of the vector overlap.
#[test]
fn a_vector_element_is_assigned_another() {
    let (main, reports) = translated(
        "std_vector_assign",
        "#include <vector>\n\
         int main() {\n\
           std::vector<int> v;\n\
           v.push_back(1); v.push_back(2);\n\
           v[0] = v[1] + v[0];\n\
           v.back() += 4;\n\
           return v[0] * 10 + v[1];\n\
         }\n",
    );
    assert_eq!(reports, Vec::<String>::new());
    has(&main, &["pub __run : Vec < i32 >"]);
}

/// An element written only by a helper it is passed to is a mutable
/// borrow: the helper's writing parameter makes the lent borrow one.
#[test]
fn a_vector_element_a_helper_writes_is_lent_mutably() {
    let (main, reports) = translated(
        "std_vector_helper_writes",
        "#include <vector>\n\
         void set(int& x) { x = 7; }\n\
         int main() {\n\
           std::vector<int> v;\n\
           v.push_back(1); v.push_back(2);\n\
           set(v[0]);\n\
           return v[0] * 10 + v[1];\n\
         }\n",
    );
    assert_eq!(reports, Vec::<String>::new());
    has(
        &main,
        &["pub __run : Vec < i32 >", "fn set ( mut x__1 : & mut i32 )"],
    );
}

/// A member function that returns a pointer, not a reference, may give
/// one past the end, so it lends nothing: the run it reaches stays an
/// address, and a caller that never reads that end runs as it does in
/// C++.
#[test]
fn a_pointer_one_past_the_end_is_not_lent() {
    let (_, reports) = translated(
        "end_pointer_not_lent",
        "#include <cstdlib>\n#include <cstddef>\n\
         struct IntVec {\n\
           int* data; size_t len;\n\
           IntVec() : data(nullptr), len(0) {}\n\
           ~IntVec() { free(data); }\n\
           void push(int v) { data = (int*)realloc(data, (len + 1) * sizeof(int)); data[len] = v; len++; }\n\
           int* position(size_t i) { return &data[i]; }\n\
         };\n\
         int main() {\n\
           IntVec v; v.push(5);\n\
           int* p = v.position(1);\n\
           if (v.len == 1) return 3;\n\
           return *p;\n\
         }\n",
    );
    assert_eq!(
        reports,
        ["`data` in `IntVec` stays an address: it is used as an address in its own right"]
    );
}

/// Temporaries of both sides of a built-in assignment end in the
/// reverse of the order they were made: the right side's, made first,
/// end last.
#[test]
fn an_assignment_s_temporaries_end_in_reverse() {
    evaluated_both(
        "assignment_temporaries",
        "int next = 0;\n\
         int log = 0;\n\
         struct Ticket {\n\
           int id;\n\
           Ticket() : id(++next) {}\n\
           ~Ticket() { log = log * 10 + id; }\n\
           int index() const { return 0; }\n\
         };\n\
         int main() {\n\
           int a[2] = {0, 0};\n\
           a[Ticket{}.index()] = Ticket{}.index() + 3;\n\
           return log * 10 + a[0];\n\
         }\n",
    );
}

/// An array assigned to a pointer an assignment's left side finds by
/// evaluating something is its first element's address.
#[test]
fn an_array_assigned_to_a_found_pointer_decays() {
    evaluated_both(
        "array_assigned_decays",
        "int main() {\n\
           int items[3] = {4, 5, 6};\n\
           int* slots[2] = {nullptr, nullptr};\n\
           int i = 0;\n\
           slots[i++] = items;\n\
           return slots[0][2] + i * 10;\n\
         }\n",
    );
}

/// C++17 reads the right side of an assignment before it finds the
/// left: `a[i++] = i` writes the `i` from before the increment. (A
/// compound assignment is ordered the same way by the standard, which
/// GCC does not follow for scalars, so it is not compared here.)
#[test]
fn the_right_side_of_an_assignment_is_read_first() {
    // g++, the evaluator and the Rust agree (the array stays memory).
    translated(
        "assigned_right_first",
        "int main() {\n\
           int a[3] = {5, 6, 7};\n\
           int i = 0;\n\
           a[i++] = i + 10;\n\
           a[i++] = i;\n\
           return a[0] * 100 + a[1] * 10 + i;\n\
         }\n",
    );
}

/// A vector pushed one of its own elements reads it before it grows; one
/// cut shorter keeps its elements where they were, so a reference to
/// one it keeps still reads it; and what `reserve` asks for, `capacity`
/// gives at least.
#[test]
fn a_vector_keeps_what_refers_into_it() {
    evaluated_both(
        "std_vector_aliases",
        "#include <vector>\n\
         int main() {\n\
           std::vector<int> v;\n\
           v.push_back(7);\n\
           v.push_back(v[0]);\n\
           v.resize(4, v[1]);\n\
           int& first = v.front();\n\
           v.pop_back();\n\
           v.resize(2);\n\
           std::vector<int> w;\n\
           w.reserve(8);\n\
           int reserved = w.capacity() >= 8 && w.empty();\n\
           return first * 10 + (int)v.size() + reserved * 100;\n\
         }\n",
    );
}

/// A push within what reserve() asked for keeps the elements where they
/// are: a reference taken before it still reads the element after.
#[test]
fn a_vector_grows_in_place_within_its_capacity() {
    evaluated_both(
        "std_vector_reserved",
        "#include <vector>\n\
         int main() {\n\
           std::vector<int> v;\n\
           v.reserve(8);\n\
           for (int i = 0; i < 7; ++i) v.push_back(7 - i);\n\
           int& first = v.front();\n\
           if (v.size() < v.capacity()) v.push_back(1);\n\
           v.reserve(4);\n\
           std::vector<int> w(10);\n\
           w.reserve(5);\n\
           w.clear();\n\
           int& kept = v[1];\n\
           for (int i = 0; i < 10; ++i) w.push_back(i);\n\
           return first * 10 + (int)v.size() + (v.capacity() >= 8) * 100\n\
             + (w.capacity() >= 10) * 200 + kept;\n\
         }\n",
    );
}

/// uast's vector copies its elements as bytes and never destroys them,
/// so one of elements with a destructor is refused where it is made: by
/// a call nothing defines, which the evaluator stops at and Rust
/// generation names.
#[test]
fn a_vector_of_elements_with_a_destructor_is_refused() {
    let source = "#include <vector>\nstruct D { int x; ~D() {} };\nint main() { std::vector<D> v; return (int)v.size(); }\n";
    let mut files = Memory(HashMap::from([(
        PathBuf::from("main.cc"),
        source.to_string(),
    )]));
    let config = Config {
        cplusplus: true,
        standard_headers: true,
        ..Default::default()
    };
    let unit = uast_cxx::parse(&preprocess(Path::new("main.cc"), &config, &mut files).unwrap());
    let mut sema = uast_cxx::sema::Sema::new(unit);
    let lowered = uast_cxx::lower::lower_classes(&mut sema, "main").unwrap();
    let mut program = lowered.program;
    program.body.push(Statement::Evaluate {
        value: Expression::new(
            ExpressionKind::Call {
                function: lowered.entry.clone(),
                arguments: vec![],
            },
            Span::EMPTY,
        ),
    });
    let error = uast_eval::Interpreter::new(uast_eval::BareHost)
        .run(program)
        .expect_err("a vector of elements with a destructor");
    assert!(
        format!("{:?}", error.value).contains("__uast_run_elements_not_trivial"),
        "{:?}",
        error.value
    );
}

/// uast's `<string>`, run by the evaluator and translated: the same
/// result as g++ with libstdc++. The characters are a `Vec` the string
/// owns, the text a literal gives is a `&str` (a `const char *` given
/// only literals), and `operator+=` and `append`, whose `*this` no call
/// reads, give nothing.
#[test]
fn a_string_runs_as_the_standard_library_does() {
    let (main, reports) = translated(
        "std_string",
        "#include <string>\n\
         int main() {\n\
           std::string s(\"ab\");\n\
           s += \"cd\";\n\
           s.push_back('e');\n\
           std::string t = s + \"!\";\n\
           std::string u = t.substr(1, 3);\n\
           int found = (int)t.find('d') + (int)t.find(std::string(\"cd\")) * 10;\n\
           int same = (u == std::string(\"bcd\")) + (s < t) * 2;\n\
           return (int)t.size() * 10 + found + same * 100 + t[5] - '!';\n\
         }\n",
    );
    has(
        &main,
        &[
            "pub __run : Vec < i8 >",
            "fn add_assign ( & mut self , mut text__1 : & str )",
            "fn append ( & mut self , mut text__1 : & str )",
            "fn compare ( & self , mut other__1 : & std__string ) -> i32",
        ],
    );
    // A temporary ends where its full expression does, before its scope
    // does, so the destructor stays a method called there and the
    // constructor from text an initializer.
    assert_eq!(reports.len(), 1, "{reports:#?}");
    assert!(reports[0].contains("init_3"), "{reports:#?}");
}

/// A string whose `c_str()` is read: the run is lent as an address,
/// which the inference does not follow yet, so its storage stays an
/// address and Rust generation refuses the model's builtins by name. The
/// evaluator still runs it as g++ does.
#[test]
fn a_string_read_as_c_text_runs() {
    evaluated_both(
        "std_string_c_str",
        "#include <string>\n\
         #include <cstring>\n\
         int main() { std::string s(\"abc\"); return (int)strlen(s.c_str()) + s.c_str()[1]; }\n",
    );
}

/// A member function that gives back `*this`, which no call reads, gives
/// nothing: its object is a borrow it takes, not an address that
/// escapes. (One whose result a call reads, as a chain does, keeps it,
/// and its object stays an address.)
#[test]
fn a_this_no_call_reads_is_not_given() {
    let (main, reports) = translated(
        "unread_this",
        "struct Sum {\n\
           int n = 0;\n\
           Sum& add(int x) { n += x; return *this; }\n\
           Sum& more(int x) { return add(x); }\n\
         };\n\
         int main() { Sum s; s.add(1); s.more(2); return s.n; }\n",
    );
    assert_eq!(reports, Vec::<String>::new());
    has(&main, &["fn more ( & mut self , mut x__1 : i32 ) {"]);
    assert!(!main.contains("unsafe fn more"), "{main}");
}

/// The standard library's string streams (spec 0006 tranche 5) run as
/// g++'s: `<<` formats numbers, characters and strings, `>>` reads words
/// and numbers, `getline` splits lines, and `<< rdbuf()` copies what is
/// left.
#[test]
fn string_streams_run_as_the_standard_library_does() {
    evaluated_both(
        "std_string_streams",
        r#"#include <sstream>
#include <string>
#include <iostream>
int main() {
    std::ostringstream out;
    out << "v=" << 42 << ' ' << -7L << " " << std::string("ok") << std::endl;
    std::string s = out.str();
    std::istringstream in(s);
    std::string word;
    in >> word;
    int n = 0;
    in >> n;
    std::istringstream lines("a\nbb\nccc");
    std::string line;
    int total = 0;
    while (std::getline(lines, line)) total += (int)line.size();
    std::stringstream buffer;
    buffer << in.rdbuf();
    std::cout << "out " << s.size() << std::endl;
    return (int)s.size() + (int)word.size() * 10 + n + total * 3 + (int)buffer.str().size();
}
"#,
    );
}

/// Edges of the `<regex>` model as the C++ library has them: `\D`, `\W`
/// and `\S` inside a bracket class, `[]` and `[^]`, a default-constructed
/// regex, where an unmatched group is, and a long line through `.*`
/// (each a bit of the result).
#[test]
fn regex_edges_are_as_the_standard_library_has_them() {
    evaluated_both(
        "std_regex_edges",
        r##"#include <regex>
#include <string>
int main() {
    int r = 0;
    std::regex not_digit("[\\D_]");
    std::regex trailing("[\\D-]");
    std::regex escaped("[\\D\\-0]");
    if (std::regex_match("x", not_digit) && std::regex_match("_", not_digit) &&
        !std::regex_match("5", not_digit) && std::regex_match("-", trailing) &&
        !std::regex_match("5", trailing) && std::regex_match("0", escaped) &&
        std::regex_match("-", escaped) && !std::regex_match("5", escaped)) r |= 1;
    std::regex word("[^\\W]");
    if (std::regex_match("_", word) && !std::regex_match(" ", word)) r |= 2;
    std::regex not_space("[\\S]");
    if (std::regex_match("a", not_space) && !std::regex_match("\t", not_space) &&
        !std::regex_match(" ", not_space)) r |= 4;
    if (!std::regex_search("xay", std::regex("[]"))) r |= 8;
    if (std::regex_search("xay", std::regex("[^]"))) r |= 16;
    std::regex none;
    if (!std::regex_search("xay", none)) r |= 32;
    std::smatch m;
    std::string t = "xay";
    if (std::regex_search(t, m, std::regex("(a)|(b)")) && m.position(2) == 3 && m.position(1) == 1)
        r |= 64;
    std::string line(20000, 'x');
    if (std::regex_match(line, std::regex(".*"))) r |= 128;
    return r == 255 ? 7 : r;
}
"##,
    );
}

/// A range that starts with a class escape, as `[\D-0]` or `[\w-z]`,
/// is not a pattern: the C++ library throws `regex_error`, and the model
/// refuses it where the regex is made.
#[test]
fn a_range_from_a_class_escape_is_refused() {
    for pattern in ["[\\\\D-0]", "[\\\\w-z]"] {
        let source =
            format!("#include <regex>\nint main() {{ std::regex r(\"{pattern}\"); return 0; }}\n");
        let mut files = Memory(HashMap::from([(PathBuf::from("main.cc"), source)]));
        let config = Config {
            cplusplus: true,
            standard_headers: true,
            ..Default::default()
        };
        let unit = uast_cxx::parse(&preprocess(Path::new("main.cc"), &config, &mut files).unwrap());
        let mut sema = uast_cxx::sema::Sema::new(unit);
        let lowered = uast_cxx::lower::lower_classes(&mut sema, "main").unwrap();
        let mut program = lowered.program;
        program.body.push(Statement::Evaluate {
            value: Expression::new(
                ExpressionKind::Call {
                    function: lowered.entry.clone(),
                    arguments: vec![],
                },
                Span::EMPTY,
            ),
        });
        let error = uast_eval::Interpreter::new(uast_eval::BareHost)
            .run(program)
            .expect_err(pattern);
        assert!(
            format!("{:?}", error.value).contains("abort"),
            "{pattern}: {:?}",
            error.value
        );
    }
}

/// uast's `<regex>` model finds what the C++ library finds: the first
/// match, leftmost and in ECMAScript's order of alternatives and
/// repetitions, its groups, and whole matches.
#[test]
fn a_regex_matches_as_the_standard_library_does() {
    evaluated_both(
        "std_regex",
        r##"#include <regex>
#include <string>
int score(const char *pattern, const char *text) {
    std::regex r(pattern);
    std::smatch m;
    std::string t(text);
    int s = 0;
    if (std::regex_search(t, m, r)) {
        s = 1;
        for (size_t i = 0; i < m.size(); i++) {
            s = s * 7 + (m[i].matched ? (int)m.position(i) * 3 + (int)m[i].length() : 5);
        }
    }
    return (s + (std::regex_match(t, r) ? 11 : 0)) % 251;
}
int main() {
    int total = 0;
    total += score(R"#("version"\s*:\s*"([^"]+)")#", "{\n  \"version\" : \"3.21.4\",\n}");
    total += score("(a|ab)(c|bcd)(d*)", "abcd");
    total += score("x{2,3}", "xxxxx");
    total += score("x{2,}?", "xxxx");
    total += score("(\\w+)@(\\w+)\\.com", "mail bob@ex.com now");
    total += score("(a)|(b)", "b");
    total += score("(.*?)(\\d+)", "abc123");
    total += score("(\\w)\\1", "abccd");
    total += score("\\bfoo\\b", "a foo b");
    total += score("^ab$", "ab");
    total += score("[-a]+", "--a-b");
    total += score("(a+|b+)*c", "aabbaac");
    return total % 256;
}
"##,
    );
}

/// Where the GNU library departs from ECMAScript, the model keeps to
/// ECMAScript, as libc++ (Chromium's) does: a repeated group's captures
/// are cleared as each iteration starts, and an iteration that matches
/// nothing ends the repetition.
#[test]
fn a_regex_repeats_groups_as_ecmascript_does() {
    // ECMAScript gives 3 + 10 + 20; the GNU library 0 + 100 + 100.
    evaluated_as(
        "std_regex_ecmascript",
        r#"#include <regex>
#include <string>
int main() {
    std::smatch m;
    std::string a = "aaab", b = "ab", c = "zaacbbbcac";
    int s = 0;
    if (std::regex_search(a, m, std::regex("(a*)*b"))) s += (int)m[1].length();
    if (std::regex_search(b, m, std::regex("((a)|b)+"))) s += m[2].matched ? 100 : 10;
    if (std::regex_search(c, m, std::regex("(z)((a+)?(b+)?(c))*"))) s += m[4].matched ? 100 : 20;
    return s;
}
"#,
        33,
    );
}

/// Strings order their characters as `char_traits<char>` does, by their
/// unsigned values, so UTF-8 text sorts after ASCII.
#[test]
fn strings_order_bytes_unsigned() {
    evaluated_both(
        "std_string_unsigned_order",
        "#include <string>\n\
         int main() {\n\
           std::string e(\"\\xc3\\xa9\"), z(\"z\");\n\
           return (e < z ? 1 : 0) + (z.compare(e) < 0 ? 10 : 0) + (e.compare(z) > 0 ? 100 : 0);\n\
         }\n",
    );
}

/// A braced list of characters or elements is what the string or vector
/// holds, not a count and a value to repeat.
#[test]
fn braced_lists_are_the_elements() {
    evaluated_both(
        "std_braced_lists",
        "#include <string>\n#include <vector>\n\
         int main() {\n\
           std::string s{'a', 'b'};\n\
           std::string f(3, 'x');\n\
           std::vector<int> v{7, 9};\n\
           std::vector<int> w(7, 9);\n\
           return (int)s.size() + (int)f.size() * 10 + (int)v.size() * 100 + v[1] + (int)w.size() + s[1];\n\
         }\n",
    );
}

/// Text from inside the same string is copied before the string is
/// resized: assigning a suffix, appending itself, and appending with
/// its terminator counted.
#[test]
fn a_string_assigned_or_appended_from_itself_keeps_the_text() {
    evaluated_both(
        "std_string_self_text",
        "#include <string>\n\
         int main() {\n\
           std::string s(\"abcd\");\n\
           s = s.c_str() + 1;\n\
           std::string t(\"ab\");\n\
           t.append(t.c_str());\n\
           std::string u(\"xy\");\n\
           u.append(u.c_str(), 3);\n\
           return (s == \"bcd\" ? 1 : 0) + (t == \"abab\" ? 10 : 0) + (int)u.size() * 100 + u[0] - 'x';\n\
         }\n",
    );
}

/// A function whose pointer result no call reads, but whose returned
/// local is given another value before it is returned, keeps its
/// binding: what it returns is not what the binding was made from.
#[test]
fn a_returned_local_given_another_value_stays_bound() {
    evaluated_both(
        "returned_local_reassigned",
        "int* id(int* p) { return p; }\n\
         int* redirect(int* p, int* q) { int* result = id(p); result = q; return result; }\n\
         int main() { int a = 1, b = 2; redirect(&a, &b); return a * 10 + b; }\n",
    );
}

/// A named `std::initializer_list` made from braces is over the array
/// the braces make, which lives as long as the variable: read in later
/// statements, and given to a vector.
#[test]
fn a_named_initializer_list_holds_its_elements() {
    evaluated_both(
        "named_initializer_list",
        "#include <initializer_list>\n#include <vector>\n\
         int main() {\n\
           std::initializer_list<int> items{7, 9};\n\
           std::initializer_list<int> more = {1, 2, 3};\n\
           std::vector<int> v(items);\n\
           int s = 0;\n\
           for (int x : more) s += x;\n\
           return (int)items.size() * 100 + v[1] * 10 + s + (int)more.size();\n\
         }\n",
    );
}

/// Character types other than `char` compare by their own values:
/// `signed char` with its sign, and `char8_t` as itself.
#[test]
fn other_character_strings_compare_by_their_values() {
    evaluated_both(
        "other_character_strings",
        "#include <string>\n\
         int main() {\n\
           signed char low[] = {-5, 0}, high[] = {5, 0};\n\
           std::basic_string<signed char> a(low), b(high);\n\
           char8_t text[] = {1, 0};\n\
           std::basic_string<char8_t> c(text), d(text);\n\
           return (a.compare(b) < 0 ? 1 : 0) + (c.compare(d) == 0 ? 10 : 0);\n\
         }\n",
    );
}

/// A class-scope alias is not a complete-class context: a hidden friend
/// declared after the alias is not visible in its `decltype`, so `T` is
/// `int` (4 bytes), not `long` (8 bytes), as g++ and clang give.
#[test]
fn a_class_scope_alias_does_not_see_a_later_hidden_friend() {
    let source = "\
template <class T> struct Tmpl {\n\
  operator int() const { return 1; }\n\
};\n\
struct A {\n\
  using T = decltype(Tmpl<A>{} + 1);\n\
  friend long operator+(Tmpl<A>, int) { return 5; }\n\
  int f() { return sizeof(T); }\n\
};\n\
int main() { A a; return a.f(); }\n";
    assert_eq!(built("class_scope_alias_later_friend", source), 4);
    evaluated_as("class_scope_alias_later_friend", source, 4);
}

/// An operator declared after the expression that uses it is not a
/// candidate, even through argument-dependent lookup in the operand's
/// namespace: the built-in operator is used, as the C++ compilers do.
#[test]
fn an_operator_declared_later_is_not_called_through_adl() {
    evaluated_both(
        "adl_later_global_operator",
        "struct Arg { operator int() const { return 4; } };\n\
         int f() { return Arg{} + 1; }\n\
         char operator+(Arg, int) { return 9; }\n\
         int main() { return f(); }\n",
    );
    evaluated_both(
        "adl_later_namespace_operator",
        "namespace N { struct Arg { operator int() const { return 4; } }; }\n\
         int f() { return N::Arg{} + 1; }\n\
         namespace N { char operator+(Arg, int) { return 9; } }\n\
         int main() { return f(); }\n",
    );
}

/// A friend operator declared in its class is found by argument-dependent
/// lookup where it is used and takes the body of the namespace-scope
/// definition written later, as the C++ compilers accept it.
#[test]
fn a_friend_operator_declared_before_its_definition_is_called() {
    evaluated_as(
        "adl_friend_declared_before_defined_later",
        "struct A{int x; friend int operator+(A,int);};\n\
         int f(){A a{1}; return a+2;}\n\
         int operator+(A a,int b){return a.x+b;}\n\
         int main(){return f();}\n",
        3,
    );
}

/// A friend definition written at namespace scope reads names in that
/// scope, not in the class that declares it.
#[test]
fn a_friend_definition_body_is_read_in_namespace_scope() {
    evaluated_as(
        "friend_definition_namespace_scope",
        "int value = 3;\n\
         struct A {\n\
           static constexpr int value = 7;\n\
           int x;\n\
           friend int operator+(A, int);\n\
         };\n\
         int f() { A a{0}; return a + 0; }\n\
         int operator+(A a, int) { return value; }\n\
         int main() { return f(); }\n",
        3,
    );
}

/// A friend declaration and its namespace-scope definition are one
/// function, sharing the static locals of its body.
#[test]
fn a_friend_declaration_and_definition_share_one_function() {
    evaluated_as(
        "friend_declaration_definition_identity",
        "struct A { int x; friend int operator+(A, int); };\n\
         int operator+(A a, int b) { static int n = 0; n++; return n; }\n\
         int f() { A a{1}; return a + 1; }\n\
         int g() { A a{1}; return a + 1; }\n\
         int main() { return f()*10 + g(); }\n",
        12,
    );
}

/// A friend declaration made by a class template specialization is
/// linked to its namespace-scope definition after substitution.
#[test]
fn a_class_template_friend_links_after_substitution() {
    evaluated_as(
        "class_template_friend_definition",
        "template <class T> struct A {\n\
           T x;\n\
           friend int operator+(A, int);\n\
         };\n\
         int f() { A<int> a{1}; return a + 2; }\n\
         int operator+(A<int> a, int b) { return a.x + b; }\n\
         int main() { return f(); }\n",
        3,
    );
}

/// The friend of a class defined after the expression is not a
/// candidate there.
#[test]
fn a_friend_of_a_class_defined_later_is_not_found() {
    evaluated_as(
        "friend_of_later_class",
        "struct A;\n\
         int operator+(A&, long) { return 1; }\n\
         int f(A& a) { return a + 2; }\n\
         struct A { int x; friend char operator+(A&, int) { return 9; } };\n\
         int main() { A a; return f(a); }\n",
        1,
    );
}

/// A local class inside a member function's body is in the complete-class
/// context of its enclosing class: an alias in it sees a hidden friend
/// declared later, so `decltype(A{} + 1)` is `long` (8 bytes), not `int`
/// (4 bytes), as g++ and clang give.
#[test]
fn a_local_class_alias_sees_a_later_hidden_friend() {
    evaluated_both(
        "local_class_alias_later_friend",
        "struct A{\n\
         operator int()const{return 1;}\n\
         int f(){struct Local{using T=decltype(A{}+1);}; return sizeof(Local::T);}\n\
         friend long operator+(A,int){return 5;}\n\
         };\n\
         int main(){A a;return a.f();}\n",
    );
}

/// A function template instantiated for two classes in different inline
/// namespaces of `N` lowers a body for each, though both classes spell
/// `N::X` without their inline namespaces: the template cache keeps the
/// linkage spelling, so `N::I::X::v` (1) and `N::J::X::v` (2) are distinct.
#[test]
fn a_template_for_inline_namespace_classes_lowers_each_body() {
    evaluated_both(
        "inline_namespace_template_instantiations",
        "template<class T> int value(){return T::v;}\n\
         namespace N{inline namespace I{}}\n\
         namespace N{namespace I{struct X{static constexpr int v=1;};}}\n\
         namespace N{inline namespace J{struct X{static constexpr int v=2;};}}\n\
         int main(){return value<N::I::X>()*10+value<N::J::X>();}\n",
    );
}

/// A friend declared later in a class is visible in an inline member
/// body's complete-class context.
#[test]
fn a_later_friend_is_visible_in_an_inline_member_body() {
    evaluated_both(
        "friend_declared_later_in_class",
        "struct A{int x; int f(){return *this+1;} friend int operator+(A a,int b){return a.x+b;}};\n\
         int main(){A a{3}; return a.f();}\n",
    );
}

/// Argument-dependent lookup ignores using-directives in an associated
/// namespace ([basic.lookup.argdep]/4.1): `using namespace U` in `N` does
/// not make `U::operator+` a candidate for `N::Arg{} + 1`, so the
/// built-in operator applies through the conversion to `int`.
#[test]
fn adl_ignores_using_directives_in_associated_namespaces() {
    evaluated_as(
        "adl_ignores_using_directive",
        "namespace N { struct Arg { operator int() const { return 1; } }; }\n\
         namespace U { char operator+(N::Arg, int) { return 'x'; } }\n\
         namespace N { using namespace U; }\n\
         int f() { return N::Arg{} + 1; }\n\
         int main() { return f(); }\n",
        2,
    );
    evaluated_as(
        "adl_ignores_using_directive_type",
        "namespace N { struct Arg { operator int() const { return 1; } }; }\n\
         namespace U { char operator+(N::Arg, int) { return 'x'; } }\n\
         namespace N { using namespace U; }\n\
         template <class T, class V> struct same { static constexpr bool value = false; };\n\
         template <class T> struct same<T, T> { static constexpr bool value = true; };\n\
         int main() { return same<decltype(N::Arg{} + 1), int>::value ? 1 : 0; }\n",
        1,
    );
}

/// A named `std::initializer_list` whose elements are computed with
/// temporaries keeps only the elements; one of static duration, whose
/// array a frame would free, is refused by name.
#[test]
fn a_named_initializer_list_keeps_scalars_and_refuses_static_ones() {
    evaluated_both(
        "named_initializer_list_temporaries",
        "#include <initializer_list>\n#include <string>\n\
         int main() {\n\
           std::initializer_list<unsigned long> lengths{std::string(\"hi\").size(), 5};\n\
           return (int)*lengths.begin() * 10 + (int)lengths.size();\n\
         }\n",
    );
    for source in [
        "#include <initializer_list>\n\
         int f(int n) { static std::initializer_list<int> xs{n}; return *xs.begin(); }\n\
         int main() { return f(6) + f(7); }\n",
        "#include <initializer_list>\n\
         std::initializer_list<int> xs{4, 5};\n\
         int main() { return *xs.begin(); }\n",
    ] {
        let mut files = Memory(HashMap::from([(
            PathBuf::from("main.cc"),
            source.to_string(),
        )]));
        let config = Config {
            cplusplus: true,
            standard_headers: true,
            ..Default::default()
        };
        let unit = uast_cxx::parse(&preprocess(Path::new("main.cc"), &config, &mut files).unwrap());
        let mut sema = uast_cxx::sema::Sema::new(unit);
        let error = match uast_cxx::lower::lower_classes(&mut sema, "main") {
            Ok(_) => panic!("a static list was lowered"),
            Err(e) => e.to_string(),
        };
        assert!(
            error.contains("a global or static `initializer_list`"),
            "{error}"
        );
    }
}

/// [over.built] has only `bool operator&&(bool, bool)` and `bool
/// operator||(bool, bool)`: a declared `long operator&&(B, void*)` wins
/// over the operands converted to `B` and `int*`, and `decltype(A{} &&
/// p)` is `long`.
#[test]
fn logical_operators_have_only_the_builtin_bool_candidate() {
    for (name, op) in [("logical_builtin_and", "&&"), ("logical_builtin_or", "||")] {
        let source = format!(
            "struct B {{}};\n\
             struct A {{\n\
               operator B() const {{ return B{{}}; }}\n\
               operator int*() const {{ return nullptr; }}\n\
             }};\n\
             long operator{op}(B, void*) {{ return 9; }}\n\
             template <class T, class U> struct same {{ static constexpr bool value = false; }};\n\
             template <class T> struct same<T, T> {{ static constexpr bool value = true; }};\n\
             int* p;\n\
             int main() {{\n\
               long r = A{{}} {op} p;\n\
               return same<decltype(A{{}} {op} p), long>::value ? (int)r : 0;\n\
             }}\n"
        );
        evaluated_as(name, &source, 9);
    }
}

/// A compound assignment whose built-in candidate wins converts the
/// object by its conversion function and applies the operation through
/// the reference it gives.
#[test]
fn a_builtin_compound_assignment_runs_the_conversion_function() {
    evaluated_as(
        "builtin_compound_assignment_conversion",
        "struct A {\n\
           int x;\n\
           operator int&() { return x; }\n\
         };\n\
         int main() {\n\
           A a;\n\
           a.x = 3;\n\
           a += 4;\n\
           return a.x;\n\
         }\n",
        7,
    );
}

/// A built-in compound assignment through a conversion function evaluates
/// its right operand before the left side's effects, as C++17 [expr.ass]/1
/// sequences it: `next() += read()` reads `k` before `next()` sets it.
#[test]
fn a_builtin_compound_assignment_evaluates_the_right_operand_first() {
    evaluated_as(
        "builtin_compound_assignment_right_first",
        "struct A {\n\
           int x;\n\
           operator int&() { return x; }\n\
         };\n\
         int k = 0;\n\
         int read() { return k; }\n\
         A a;\n\
         A& next() { a.x = 5; k = 7; return a; }\n\
         int main() {\n\
           a.x = 0;\n\
           next() += read();\n\
           return a.x;\n\
         }\n",
        5,
    );
}

/// A user-declared `operator+=` wins over the built-in candidate and keeps
/// the left-to-right operand order of the call.
#[test]
fn a_user_declared_compound_assignment_keeps_its_operand_order() {
    evaluated_as(
        "user_compound_assignment_operand_order",
        "struct A {\n\
           int x;\n\
           A& operator+=(int v) { x = x * 10 + v; return *this; }\n\
         };\n\
         int k = 0;\n\
         int read() { return k; }\n\
         A a;\n\
         A& next() { a.x = 5; k = 7; return a; }\n\
         int main() {\n\
           a.x = 0;\n\
           next() += read();\n\
           return a.x;\n\
         }\n",
        57,
    );
}

/// A built-in class compound assignment whose right operand returns from an
/// enclosing statement expression: the right side runs first, so the left
/// temporary is never constructed and is not destroyed on that path.
#[test]
fn a_builtin_compound_assignment_right_return_destroys_no_left_temporary() {
    evaluated_as(
        "builtin_compound_assignment_right_return",
        "struct T {\n\
           int v;\n\
           T(int x) : v(x) {}\n\
           operator int&() { return v; }\n\
           ~T() {}\n\
         };\n\
         T& pick(T&& t) { return t; }\n\
         int main() {\n\
           pick(T(3)) += ({ return 5; 1; });\n\
           return 0;\n\
         }\n",
        5,
    );
}

/// A built-in class compound assignment whose left operand returns from an
/// enclosing statement expression: the right side ran first, so the
/// temporary it constructed is destroyed on the way out.
#[test]
fn a_builtin_compound_assignment_left_return_destroys_the_right_temporary() {
    evaluated_as(
        "builtin_compound_assignment_left_return",
        "static int destroyed = 0;\n\
         struct T {\n\
           int v;\n\
           T(int x) : v(x) {}\n\
           operator int&() { return v; }\n\
           ~T() { destroyed += v; }\n\
         };\n\
         int taker(T t) { return t.v; }\n\
         T& pick(T&& t) { return t; }\n\
         int f() {\n\
           pick(({ return 4; 0; })) += taker(T(3));\n\
           return 0;\n\
         }\n\
         int main() {\n\
           return f() + destroyed * 10;\n\
         }\n",
        34,
    );
}

/// A built-in class compound assignment whose left statement-expression
/// returns early: the statement-expression local was constructed after
/// the right operand's temporary, so it is destroyed first, then the
/// right temporary (g++/clang: 1 then 3, giving 13).
#[test]
fn a_builtin_compound_assignment_left_return_destroys_local_before_right_temporary() {
    evaluated_as(
        "builtin_compound_assignment_left_return_local_order",
        "static int seq = 0;\n\
         struct T {\n\
           int v;\n\
           T(int x) : v(x) {}\n\
           operator int&() { return v; }\n\
           ~T() { seq = seq * 10 + v; }\n\
         };\n\
         int taker(T t) { return t.v; }\n\
         T& pick(T&& t) { return t; }\n\
         int f() {\n\
           pick(({ T local(1); return 4; 0; })) += taker(T(3));\n\
           return 0;\n\
         }\n\
         int main() {\n\
           f();\n\
           return seq;\n\
         }\n",
        13,
    );
}

/// A scalar built-in assignment constructs its right operand before its
/// left (C++17 [expr.ass]/1), so a return after it destroys the left
/// operand's temporary first, then the right's: 1 then 2, giving 12.
#[test]
fn a_scalar_assignment_left_temporary_is_destroyed_before_the_right() {
    let source = "static int seq = 0;\n\
         struct T {\n\
           int v;\n\
           T(int x) : v(x) {}\n\
           operator int() { return v; }\n\
           ~T() { seq = seq * 10 + v; }\n\
         };\n\
         int idx(T) { return 0; }\n\
         int f() {\n\
           int a[2] = {0, 0};\n\
           a[idx(T(1))] = T(2), ({ return 5; });\n\
           return 0;\n\
         }\n\
         int main() {\n\
           f();\n\
           return seq;\n\
         }\n";
    assert_eq!(built("scalar_assignment_temporary_order_cc", source), 12);
    evaluated_both("scalar_assignment_temporary_order", source);
}

/// A `return` inside a statement expression in a `sizeof` operand is not
/// evaluated and must not leave a deferred-return cleanup behind; the
/// `sizeof` is the width of the statement expression's value.
#[test]
fn an_unevaluated_statement_expression_return_is_not_deferred() {
    evaluated_as(
        "sizeof_statement_expression_return",
        "int f() {\n\
           int x = 0;\n\
           x = sizeof(({ return 5; 1; }));\n\
           return x;\n\
         }\n\
         int main() { return f(); }\n",
        4,
    );
}
