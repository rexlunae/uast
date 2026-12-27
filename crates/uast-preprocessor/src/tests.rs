use super::*;
use uast_core::NodeId;

struct Memory(HashMap<PathBuf, &'static str>);

impl Files for Memory {
    fn read(&mut self, path: &Path) -> std::io::Result<Option<Vec<u8>>> {
        Ok(self.0.get(path).map(|s| s.as_bytes().to_vec()))
    }
}

fn run_with(files: &[(&str, &'static str)], config: &Config) -> Result<Preprocessed, Error> {
    let mut memory = Memory(files.iter().map(|(p, s)| (PathBuf::from(p), *s)).collect());
    preprocess(Path::new(files[0].0), config, &mut memory)
}

fn run(source: &'static str) -> String {
    run_with(&[("main.c", source)], &Config::default())
        .unwrap()
        .text
}

fn error(source: &'static str) -> String {
    run_with(&[("main.c", source)], &Config::default())
        .unwrap_err()
        .to_string()
}

#[test]
fn object_and_function_macros() {
    assert_eq!(run("#define N 3\nint a = N;\n"), "int a = 3;");
    assert_eq!(
        run("#define F(x, y) ((x) + (y))\nF(1, F(2, 3))\n"),
        "((1) + (((2) + (3))))"
    );
    assert_eq!(
        run("#define CONCAT_LOG(x) LOG(x)\nCONCAT_LOG(a)\n"),
        "LOG(a)"
    );
    assert_eq!(run("#define F(x) x\nF\n(1) F + 2\n"), "1 F + 2");
}

#[test]
fn rescanning_stops_at_the_macro_being_expanded() {
    assert_eq!(run("#define x x + 1\nx\n"), "x + 1");
    // C11 6.10.3.5 example 3, in part.
    assert_eq!(
        run(
            "#define x 3\n#define f(a) f(x * (a))\n#undef x\n#define x 2\n#define g f\n#define z z[0]\nf(y+1) + f(f(z)) % g(z)\n"
        ),
        "f(2 * (y+1)) + f(2 * (f(2 * (z[0])))) % f(2 * (z[0]))"
    );
}

#[test]
fn stringizing_and_pasting() {
    assert_eq!(
        run("#define S(x) #x\nS(a  \"b\\n\" c)\n"),
        "\"a \\\"b\\\\n\\\" c\""
    );
    assert_eq!(
        run("#define P(a, b) a ## b\nP(x, 1) P(, y) P(+, =)\n"),
        "x1 y +="
    );
    assert!(error("#define P(a, b) a ## b\nP(+, -)\n").contains("does not make one token"));
}

#[test]
fn variadic_macros() {
    assert_eq!(
        run("#define V(f, ...) f(__VA_ARGS__)\nV(g, 1, 2) V(h)\n"),
        "g(1, 2) h()"
    );
    assert_eq!(
        run("#define V(f, ...) f(0, ## __VA_ARGS__)\nV(g, 1) V(h)\n"),
        "g(0, 1) h(0)"
    );
    assert_eq!(
        run("#define V(f, ...) f(0 __VA_OPT__(,) __VA_ARGS__)\nV(g, 1) V(h)\n"),
        "g(0 , 1) h(0)"
    );
    assert_eq!(run("#define V(args...) f(args)\nV(1, 2)\n"), "f(1, 2)");
}

#[test]
fn conditionals() {
    let source = "#define A 2\n#if A > 1 && defined(A) && !defined B\nyes\n#elif 1\nno\n#else\nno\n#endif\n#ifdef B\nno\n#elifndef C\nc\n#endif\n#if 0\n#if garbage (\n#endif\ndon't\n#endif\n";
    assert_eq!(run(source), "yes\nc");
    assert!(error("#if 1\n").contains("without #endif"));
    assert!(error("#endif\n").contains("without #if"));
    assert!(error("#error stop here\n").contains("main.c:1:1: #error stop here"));
}

#[test]
fn includes_search_the_directories_in_order() {
    let config = Config {
        include_dirs: vec!["inc".into(), "inc2".into()],
        ..Config::default()
    };
    let out = run_with(
        &[
            ("src/main.c", "#include \"local.h\"\n#include <a.h>\nmain\n"),
            ("src/local.h", "#pragma once\nlocal\n#include \"local.h\"\n"),
            ("inc/a.h", "a1\n#include_next <a.h>\n"),
            (
                "inc2/a.h",
                "a2\n#if __has_include(<missing.h>) || !__has_include(\"a.h\")\nno\n#endif\n",
            ),
        ],
        &config,
    )
    .unwrap();
    assert_eq!(out.text, "local\na1\na2\nmain");
    // Each token maps back to where it was written.
    let at = out.text.find("a2").unwrap();
    let (path, line, column) = out.locate(at).unwrap();
    assert_eq!((path, line, column), (Path::new("inc2/a.h"), 1, 1));
    let error = run_with(&[("main.c", "\n  #include <nope.h>\n")], &Config::default()).unwrap_err();
    assert_eq!(
        error.to_string(),
        "main.c:2:3: cannot find the included file nope.h"
    );
}

/// A host like the translator's: a file's canonical identity is relative
/// to the root, while the spelling the include wrote is what `__FILE__`
/// reports.
struct Rooted {
    root: PathBuf,
    files: HashMap<PathBuf, &'static str>,
}

impl Rooted {
    fn relative(&self, path: &Path) -> PathBuf {
        path.strip_prefix(&self.root).unwrap_or(path).to_path_buf()
    }
}

impl Files for Rooted {
    fn read(&mut self, path: &Path) -> std::io::Result<Option<Vec<u8>>> {
        let key = self.relative(path);
        Ok(self.files.get(&key).map(|s| s.as_bytes().to_vec()))
    }

    fn canonical(&self, path: &Path) -> PathBuf {
        self.relative(path)
    }
}

#[test]
fn the_file_macro_keeps_the_spelling_of_an_absolute_in_tree_include() {
    let root = PathBuf::from("/work/project");
    let files = HashMap::from([
        (
            PathBuf::from("main.c"),
            "#include \"/work/project/pkg/location.h\"\n\
             #include \"pkg/location.h\"\n\
             after __FILE__\n",
        ),
        (
            PathBuf::from("pkg/location.h"),
            "#pragma once\nlocation __FILE__\n",
        ),
    ]);
    let mut host = Rooted { root, files };
    let unit = preprocess(Path::new("main.c"), &Config::default(), &mut host).unwrap();
    assert_eq!(
        unit.text,
        "location \"/work/project/pkg/location.h\"\nafter \"main.c\""
    );
    assert_eq!(unit.paths().count(), 3, "{:?}", unit.files);
    assert!(
        unit.paths().any(|path| path == Path::new("pkg/location.h")),
        "{:?}",
        unit.files
    );
}

#[test]
fn predefined_macros_and_queries() {
    let config = Config {
        defines: vec!["__cplusplus=201703L".into(), "NDEBUG".into()],
        cplusplus: true,
        queries: [("__has_builtin(__builtin_expect)".to_string(), 1)].into(),
        ..Config::default()
    };
    let out = run_with(
        &[("m.cc", "#if __cplusplus >= 201703L && NDEBUG && __has_builtin(__builtin_expect) && !__has_feature(x) && true\nok __LINE__ __FILE__\n#endif\n")],
        &config,
    )
    .unwrap();
    assert_eq!(out.text, "ok 2 \"m.cc\"");
}

#[test]
fn the_file_name_without_its_directories() {
    let out = run_with(
        &[(
            "src/m.cc",
            "#if defined(__FILE_NAME__)\n__FILE_NAME__ __FILE__\n#endif\n",
        )],
        &Config::default(),
    )
    .unwrap();
    assert_eq!(out.text, "\"m.cc\" \"src/m.cc\"");
}

/// `#line` and line markers renumber and rename the lines after them for
/// `__LINE__`, `__FILE__` and `__FILE_NAME__`, as clang's `-E` gives them;
/// an included file keeps its own numbers.
#[test]
fn line_directives_renumber_the_lines_after_them() {
    let out = run_with(
        &[
            (
                "main.c",
                "a __LINE__ __FILE__\n#line 100\nb __LINE__ __FILE__\n\
                 #line 200 \"gen/x.c\"\nc __LINE__ __FILE__ __FILE_NAME__\n\
                 #define N 300\n#define F \"y.c\"\n#line N F\nd __LINE__ __FILE__\n\
                 # 7 \"z.c\" 1\ne __LINE__ __FILE__\n#include \"h.h\"\nf __LINE__ __FILE__\n\
                 #line 50\ng __LINE__ __FILE__\n",
            ),
            ("h.h", "h __LINE__ __FILE__\n"),
        ],
        &Config::default(),
    )
    .unwrap();
    assert_eq!(
        out.text,
        "a 1 \"main.c\"\nb 100 \"main.c\"\nc 200 \"gen/x.c\" \"x.c\"\nd 300 \"y.c\"\n\
         e 7 \"z.c\"\nh 1 \"h.h\"\nf 9 \"z.c\"\ng 50 \"z.c\""
    );
    assert_eq!(out.line_marks.len(), 5);
}

#[test]
fn a_line_directive_name_has_its_hex_escapes_decoded() {
    assert_eq!(
        run("#line 1 \"dir/foo\\x41\"\n__FILE__ __FILE_NAME__\n"),
        "\"dir/fooA\" \"fooA\""
    );
}

/// A function-like macro's name ending an included file is no call, as
/// in clang and gcc, and keeps the position its file's `#line` gave it.
#[test]
fn a_macro_name_ending_a_file_keeps_its_presumed_position() {
    let out = run_with(
        &[
            ("m.c", "#include \"m.h\"\n(1)\nF(2)\n"),
            (
                "m.h",
                "#line 100 \"virtual.h\"\n#define F(x) __LINE__ __FILE__\nF\n",
            ),
        ],
        &Config::default(),
    )
    .unwrap();
    assert_eq!(out.text, "F\n(1)\n3 \"m.c\"");
    let tree = &out.tree;
    let body = tree.body().unwrap();
    let first = tree.node(tree.node(body).children[0]);
    assert_eq!(first.attribute("line"), Some(&AttributeValue::Integer(101)));
    assert_eq!(
        first.attribute("line_name"),
        Some(&AttributeValue::Text("virtual.h".into()))
    );
}

/// Each reading of a file numbers its lines by its own directives: a
/// header read twice with a different `N`, and with a `#line` only the
/// second reading takes. A `#line` made by macros, and directives that
/// go on to more lines, counted from their first line as clang counts
/// (gcc gives 10, 20 and 30 for `a`, `b` and `c`). A name's escapes are
/// decoded. All as clang's `-E` gives them.
#[test]
fn each_reading_of_a_file_follows_its_own_line_directives() {
    let out = run_with(
        &[
            (
                "main.c",
                "#define N 10\n#include \"h.h\"\n#undef N\n#define N 20\n#include \"h.h\"\n\
                 #define F \"virt.c\"\n#line 10 F\nv __LINE__ __FILE__\n\
                 #line 10 \\\n\na __LINE__\n#line 2\\\n0\nb __LINE__\n\
                 #line 30 /* a\n b */\nc __LINE__\n\
                 #line 5 \"a\\tb\\040c\\\\d.c\"\nd __FILE__ __LINE__\n",
            ),
            (
                "h.h",
                "#line N\nh __LINE__\n#if N == 20\n#line 70 \"late.h\"\n#endif\n\
                 i __LINE__ __FILE__\n",
            ),
        ],
        &Config::default(),
    )
    .unwrap();
    assert_eq!(
        out.text,
        "h 10\ni 14 \"h.h\"\nh 20\ni 71 \"late.h\"\nv 10 \"virt.c\"\na 11\nb 21\nc 31\n\
         d \"a\\011b c\\\\d.c\" 5"
    );
}

#[test]
fn a_line_directive_needs_a_line_number() {
    assert!(error("#line x\n").contains("without a line number"));
    assert!(error("#line 4 5\n").contains("not a string"));
}

#[test]
fn tokens_made_adjacent_by_a_macro_are_kept_apart() {
    assert_eq!(run("#define NEG -\nNEG-1 a>>b\n"), "- -1 a>>b");
    assert_eq!(run("#define E\nx E y\n"), "x y");
}

#[test]
fn pragmas_that_change_the_program_are_refused() {
    assert_eq!(
        run("#pragma GCC diagnostic push\n_Pragma(\"clang diagnostic pop\") x\n"),
        "x"
    );
    // Regions the compiler's warnings look at, from a macro as Chromium's
    // partition_alloc writes them, and from its own plugin.
    assert_eq!(
        run("#define B _Pragma(\"clang unsafe_buffer_usage begin\")\n\
             #define E _Pragma(\"clang unsafe_buffer_usage end\")\n\
             B x E\n#pragma allow_unsafe_buffers\n#pragma allow_unsafe_libc_calls\n\
             #pragma clang assume_nonnull begin\ny\n#pragma clang assume_nonnull end\n\
             #pragma clang max_tokens_here 100\n#pragma clang max_tokens_total 1000\n"),
        "x\ny"
    );
    assert!(error("#pragma weak f\n").contains("not supported yet"));
    assert!(error("__DATE__\n").contains("when it is built"));
    // An attribute that changes what the program does is not applied
    // silently.
    assert!(
        error("#pragma clang attribute push(__attribute__((packed)), apply_to = record)\n")
            .contains("not supported yet")
    );
    assert!(error("#pragma pack(3)\n").contains("malformed"));
    // A form not understood whole is refused, not skipped (nor a crash).
    for malformed in [
        "#pragma clang attribute push(__attribute__)\n",
        "#pragma clang attribute push(__attribute__((visibility(\"hidden\")\n",
        "#pragma clang attribute push(__attribute__((visibility(\"hidden\"))))\n",
        "#pragma clang attribute push(__attribute__((visibility(\"hidden\"))), apply_to = function\n",
        "#pragma clang attribute push(__attribute__((visibility(\"hidden\")) x), apply_to = function)\n",
        "#pragma clang attribute push(__attribute__((visibility(\"hidden\"))), apply_to = function) x\n",
    ] {
        assert!(
            error(malformed).contains("not supported yet"),
            "{malformed}"
        );
    }
}

#[test]
fn a_layout_pragma_from_a_macro_remembers_the_macro() {
    let out = run_with(
        &[("m.c", "#define PACK _Pragma(\"pack(1)\")\nPACK\n")],
        &Config::default(),
    )
    .unwrap();
    assert_eq!(out.text, "#pragma pack(1)");
    let tree = &out.tree;
    let root = tree.node(tree.root());
    let tokens = &tree.node(root.children[0]).children;
    let macros: Vec<&str> = tokens
        .iter()
        .map(|&id| {
            tree.node(id)
                .attribute("macro")
                .and_then(AttributeValue::as_text)
                .unwrap_or("")
        })
        .collect();
    assert_eq!(macros, ["PACK"; 6]);
}

#[test]
fn layout_pragmas_reach_the_compiler_on_lines_of_their_own() {
    assert_eq!(
        run(
            "#define OBJ _Pragma(\"pack(push)\") _Pragma(\"pack(4)\")\nOBJ struct S { int a; }; _Pragma(\"pack(pop)\") int x;\n"
        ),
        "#pragma pack(push)\n#pragma pack(4)\nstruct S { int a; };\n#pragma pack(pop)\nint x;"
    );
    assert_eq!(
        run("#pragma pack(push, 1)\nint y;\n"),
        "#pragma pack(push, 1)\nint y;"
    );
}

/// A token read where no mark of its reading came before keeps where it
/// was written, even when emitted while another reading of its file, one
/// with a mark, is open.
#[test]
fn a_token_read_without_a_mark_keeps_its_place_in_another_reading() {
    let source = "#ifdef INNER\n#line 100 \"inner.h\"\n;\n#else\n#define F() 0\n#define INNER\nF\n#include \"main.c\"\n#endif\n";
    let out = run_with(&[("main.c", source)], &Config::default()).unwrap();
    assert_eq!(out.text, "F\n;");
    let body = out.tree.body().unwrap();
    let children = &out.tree.node(body).children;
    let f = out.tree.node(children[0]);
    assert_eq!(f.attribute("line"), None);
    assert_eq!(f.attribute("line_name"), None);
    let semicolon = out.tree.node(children[1]);
    assert_eq!(
        semicolon.attribute("line"),
        Some(&AttributeValue::Integer(100))
    );
    assert_eq!(
        semicolon.attribute("line_name"),
        Some(&AttributeValue::Text("inner.h".into()))
    );
}

/// A layout pragma, emitted by its directive and not read as text, has
/// the position a `#line` before it gives.
#[test]
fn a_layout_pragma_after_a_line_directive_has_its_presumed_position() {
    let out = run_with(
        &[(
            "main.c",
            "#line 100 \"virtual.h\"\n#pragma pack(1)\nint x;\n",
        )],
        &Config::default(),
    )
    .unwrap();
    assert_eq!(out.text, "#pragma pack(1)\nint x;");
    let body = out.tree.body().unwrap();
    for &id in &out.tree.node(body).children {
        let node = out.tree.node(id);
        let line = match node.attribute("text") {
            Some(AttributeValue::Text(t)) if ["int", "x", ";"].contains(&t.as_str()) => 101,
            _ => 100,
        };
        assert_eq!(node.attribute("line"), Some(&AttributeValue::Integer(line)));
        assert_eq!(
            node.attribute("line_name"),
            Some(&AttributeValue::Text("virtual.h".into()))
        );
    }
}

#[test]
fn pragmas_that_only_name_or_hint_are_followed() {
    assert_eq!(
        run(concat!(
            "#pragma clang attribute _X.push(__attribute__((__visibility__(\"hidden\"), ",
            "__abi_tag__(\"t\"))), apply_to = function)\n",
            "int f();\n",
            "#pragma clang attribute _X.pop\n",
            "#pragma unroll 1\n",
            "#pragma clang loop vectorize(enable)\n",
            "int g();\n"
        )),
        "int f();\nint g();"
    );
}

#[test]
fn push_macro_and_pop_macro_save_and_restore_a_definition() {
    assert_eq!(
        run(concat!(
            "#define min 1\n",
            "#pragma push_macro(\"min\")\n",
            "#undef min\n",
            "min\n",
            "#define min 2\n",
            "min\n",
            "#pragma pop_macro(\"min\")\n",
            "min\n",
            "#pragma push_macro(\"none\")\n",
            "#define none 3\n",
            "none\n",
            "#pragma pop_macro(\"none\")\n",
            "none\n",
        )),
        "min\n2\n1\n3\nnone"
    );
    assert!(error("#pragma push_macro(min)\n").contains("in quotes"));
}

#[test]
fn queries_the_config_leaves_open_are_asked_of_the_host() {
    struct Asked(Vec<String>);
    impl Files for Asked {
        fn read(&mut self, path: &Path) -> std::io::Result<Option<Vec<u8>>> {
            Ok((path == Path::new("m.c")).then(|| {
                b"#if __has_builtin(__builtin_a) && !__has_builtin(__builtin_b)\nok\n#endif\n"
                    .to_vec()
            }))
        }
        fn query(&mut self, key: &str) -> std::io::Result<Option<i64>> {
            self.0.push(key.to_string());
            Ok(Some((key == "__has_builtin(__builtin_a)") as i64))
        }
    }
    let mut host = Asked(vec![]);
    let out = preprocess(Path::new("m.c"), &Config::default(), &mut host).unwrap();
    assert_eq!(out.text, "ok");
    assert_eq!(
        host.0,
        ["__has_builtin(__builtin_a)", "__has_builtin(__builtin_b)"]
    );
}

#[test]
fn the_unit_is_a_tree_of_tokens_that_remember_where_they_came_from() {
    let out = run_with(
        &[("m.c", "#define TWICE(x) ((x) * 2)\nint y = TWICE(3);\n")],
        &Config::default(),
    )
    .unwrap();
    let tree = &out.tree;
    let root = tree.node(tree.root());
    assert_eq!(
        root.attribute("language").and_then(AttributeValue::as_text),
        Some("code:c")
    );
    let tokens = &tree.node(root.children[0]).children;
    let describe = |&id: &NodeId| {
        let node = tree.node(id);
        let text = |k| {
            node.attribute(k)
                .and_then(AttributeValue::as_text)
                .unwrap_or("")
                .to_string()
        };
        let at = match node.attribute("at") {
            Some(AttributeValue::Integer(at)) => *at,
            _ => -1,
        };
        format!(
            "{}@{at}{}",
            text("text"),
            if text("macro").is_empty() {
                String::new()
            } else {
                format!("<{}", text("macro"))
            }
        )
    };
    let described: Vec<String> = tokens.iter().map(describe).collect();
    assert_eq!(
        described,
        [
            "int@27",
            "y@31",
            "=@33",
            "(@35<TWICE",
            "(@35<TWICE",
            "3@35<TWICE",
            ")@35<TWICE",
            "*@35<TWICE",
            "2@35<TWICE",
            ")@35<TWICE",
            ";@43"
        ]
    );
}

#[test]
fn import_reads_the_file_the_first_time() {
    let out = run_with(
        &[
            (
                "main.c",
                "#import \"a.h\"\n#import \"a.h\"\n#include \"a.h\"\n",
            ),
            ("a.h", "int a;\n"),
        ],
        &Config::default(),
    )
    .unwrap();
    assert_eq!(out.text, "int a;");
}

#[test]
fn an_argument_is_expanded_once_per_use_of_the_macro() {
    assert_eq!(run("#define T(x) x x\nT(__COUNTER__)\n"), "0 0");
    assert_eq!(
        run("#define F(a, ...) __VA_OPT__(a) __VA_ARGS__\nF(1, __COUNTER__)\n"),
        "1 0"
    );
}

#[test]
fn va_opt_as_the_right_operand_of_paste() {
    assert_eq!(
        run("#define F(a, ...) a ## __VA_OPT__(b)\nF(x, 1) F(x)\n"),
        "xb x"
    );
}

#[test]
fn has_include_of_a_macro_is_resolved_after_expansion() {
    let out = run_with(
        &[
            (
                "main.c",
                "#define H \"a.h\"\n#if __has_include(H)\nyes\n#else\nno\n#endif\n",
            ),
            ("a.h", ""),
        ],
        &Config::default(),
    )
    .unwrap();
    assert_eq!(out.text, "yes");
}

#[test]
fn quoted_header_names_keep_backslashes() {
    let out = run_with(
        &[("main.c", "#include \"d\\a.h\"\n"), ("d\\a.h", "int a;\n")],
        &Config::default(),
    )
    .unwrap();
    assert_eq!(out.text, "int a;");
}

#[test]
fn time_macros_are_defined() {
    assert_eq!(
        run(
            "#if defined(__DATE__) && defined __TIME__\nyes\n#endif\n#ifdef __TIMESTAMP__\nyes\n#endif\n"
        ),
        "yes\nyes"
    );
}

#[test]
fn poisoned_identifiers_are_refused_after_the_pragma() {
    assert_eq!(
        run("#define OLD gets\nOLD\n#pragma GCC poison gets\nOLD\nint x;\n"),
        "gets\ngets\nint x;"
    );
    assert!(error("#pragma GCC poison gets\ngets();\n").contains("poisoned"));
    for source in [
        "#pragma GCC poison gets\n#define LATER gets\n",
        "#pragma GCC poison gets\n#ifdef gets\n#endif\n",
        "#pragma GCC poison gets\n#define S(x) #x\nS(gets)\n",
    ] {
        assert!(error(source).contains("poisoned"), "{source}");
    }
}

#[test]
fn a_token_names_the_outermost_macro_use() {
    let out = run_with(
        &[("m.c", "#define A 1\n#define G A\n#define F(x) x G\nF(A)\n")],
        &Config::default(),
    )
    .unwrap();
    let tree = &out.tree;
    let tokens = &tree.node(tree.node(tree.root()).children[0]).children;
    let macros: Vec<&str> = tokens
        .iter()
        .map(|&id| {
            tree.node(id)
                .attribute("macro")
                .and_then(AttributeValue::as_text)
                .unwrap_or("")
        })
        .collect();
    assert_eq!(out.text, "1 1");
    assert_eq!(macros, ["F", "F"]);
}

#[test]
fn branch_order_is_checked_whichever_branch_is_taken() {
    assert!(error("#if 1\nok\n#else\nno\n#else\nno\n#endif\n").contains("#else after #else"));
    assert!(error("#if 1\nok\n#else\nno\n#elif 1\n#endif\n").contains("#elif after #else"));
    // Nothing in an untaken branch is evaluated or read.
    assert_eq!(
        run("#if 0\n#if )(\n#error x\n#endif\n#else\nok\n#endif\n"),
        "ok"
    );
}

/// A host that keeps every tree it is offered.
struct Keeping {
    files: HashMap<PathBuf, &'static str>,
    kept: HashMap<PathBuf, (Rc<[u8]>, Rc<Tree>)>,
    offered: usize,
}

impl Files for Keeping {
    fn read(&mut self, path: &Path) -> std::io::Result<Option<Vec<u8>>> {
        Ok(self.files.get(path).map(|s| s.as_bytes().to_vec()))
    }
    fn tree(&mut self, path: &Path, _: CFamilyLanguage) -> Option<(Rc<[u8]>, Rc<Tree>)> {
        self.kept.get(path).cloned()
    }
    fn keep_tree(&mut self, path: &Path, _: CFamilyLanguage, source: Rc<[u8]>, tree: Rc<Tree>) {
        self.offered += 1;
        self.kept.insert(path.to_path_buf(), (source, tree));
    }
}

#[test]
fn a_host_can_keep_trees_between_units() {
    let mut host = Keeping {
        files: [
            ("a.c", "#include \"h.h\"\nint a = H;\n"),
            ("b.c", "#include \"h.h\"\nint b = H;\n"),
            ("h.h", "#define H 1\nint h;\n"),
        ]
        .into_iter()
        .map(|(p, s)| (PathBuf::from(p), s))
        .collect(),
        kept: HashMap::new(),
        offered: 0,
    };
    let config = Config::default();
    let a = preprocess(Path::new("a.c"), &config, &mut host).unwrap();
    assert_eq!(a.text, "int h;\nint a = 1;");
    // a.c and h.h; never the command line, which differs between units.
    assert_eq!(host.offered, 2);
    let b = preprocess(Path::new("b.c"), &config, &mut host).unwrap();
    assert_eq!(b.text, "int h;\nint b = 1;");
    // h.h came back; only b.c was read anew.
    assert_eq!(host.offered, 3);
    // A kept tree whose bytes are no longer the file's is not used.
    host.files
        .insert(PathBuf::from("h.h"), "#define H 2\nint g;\n");
    let b = preprocess(Path::new("b.c"), &config, &mut host).unwrap();
    assert_eq!(b.text, "int g;\nint b = 2;");
    // b.c came back; h.h was read anew.
    assert_eq!(host.offered, 4);
}

#[test]
fn less_than_before_a_global_name_is_not_a_digraph() {
    assert_eq!(
        run("p<::T> a; b<:::c; d<::>e;\n"),
        "p< ::T> a; b<: ::c; d<: :>e;"
    );
}

/// Assembly preprocessed as C (`.S`): a line beginning with `#` that is no
/// directive is the assembler's comment, kept as written and unexpanded;
/// directives and macros work as in C, and a lone quote in a comment of
/// the assembly is a character like any other.
#[test]
fn assembly_keeps_its_hash_comments() {
    let assembler = Config {
        assembler: true,
        ..Config::default()
    };
    let source = "#define REG %rax\n# This is a comment about REG\n\
                  #if defined(__x86_64__)\nmovq $1, REG\n#else\nmov r0, #1 @ don't\n#endif\n";
    let out = run_with(&[("a.S", source)], &assembler).unwrap();
    assert_eq!(
        out.text,
        "# This is a comment about REG\nmov r0, #1 @ don't"
    );
    let x86 = Config {
        defines: vec!["__x86_64__".into()],
        ..assembler.clone()
    };
    let out = run_with(&[("a.S", source)], &x86).unwrap();
    assert_eq!(out.text, "# This is a comment about REG\nmovq $1, %rax");
    // A poisoned name may be written in a comment of the assembly.
    let poisoned = "#pragma GCC poison REG\n# REG is a comment\nnop\n";
    let out = run_with(&[("a.S", poisoned)], &assembler).unwrap();
    assert_eq!(out.text, "# REG is a comment\nnop");
    // Each word of a comment keeps where it was written.
    let at = out
        .text
        .find("REG")
        .map(|i| {
            out.origins
                .iter()
                .rev()
                .find(|(o, _)| *o as usize <= i)
                .unwrap()
                .1
        })
        .unwrap();
    assert_eq!(at.offset, "#pragma GCC poison REG\n# ".len() as u32);
    // A macro that begins a line and expands to nothing leaves the line
    // break in place.
    let empty = "#define EMPTY\n.byte 1\nEMPTY .byte 2\n";
    let out = run_with(&[("a.S", empty)], &assembler).unwrap();
    assert_eq!(out.text, ".byte 1\n.byte 2");
    // A comment comes out where it was written, even after a function-like
    // macro's name that waited to see whether `(` followed.
    let lookahead = "#define F(x) x\n.byte F\n# explanation\n.byte 1\n";
    let out = run_with(&[("a.S", lookahead)], &assembler).unwrap();
    assert_eq!(out.text, ".byte F\n# explanation\n.byte 1");
    // A comment inside a macro call's arguments separates nothing.
    let call = "#define F(x) 1\nF(\n# note, not an argument\n5)\n";
    let out = run_with(&[("a.S", call)], &assembler).unwrap();
    assert_eq!(out.text, "1");
    // Nor is a comment in a stringized argument, and its tokens keep
    // their kinds.
    let stringized = "#define S(x) #x\nS(\n# \"note\" 42\n5)\n";
    let out = run_with(&[("a.S", stringized)], &assembler).unwrap();
    assert_eq!(out.text, "\"5\"");
    let out = run_with(&[("a.S", "# note 42\n")], &assembler).unwrap();
    let kinds: Vec<String> = out
        .tree
        .pre_order_ids()
        .into_iter()
        .filter(|&id| out.tree.node(id).children.is_empty())
        .filter_map(|id| match out.tree.node(id).attribute("syntax_kind") {
            Some(uast_core::AttributeValue::Text(kind)) => Some(kind.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(kinds, ["punctuator", "identifier", "number"]);
    // In C the same line is a directive that does not exist.
    assert!(error("# This is a comment\n").contains("not supported yet"));
}

/// With `keep_missing_includes`, an `#include` of a file the input does not
/// hold is left as written and listed, and the unit goes on: what the
/// header would declare stays undeclared, and a file the input holds is
/// still read.
#[test]
fn missing_includes_can_be_left_unexpanded() {
    let files = [
        (
            "main.c",
            "#include <windows.h>\n#include \"local.h\"\n  #include \"sdk/gone.h\"\nHANDLE h = LOCAL;\n",
        ),
        ("local.h", "#define LOCAL 1\n"),
    ];
    let config = Config {
        keep_missing_includes: true,
        ..Config::default()
    };
    let unit = run_with(&files, &config).unwrap();
    assert_eq!(unit.text.trim(), "HANDLE h = 1;");
    let listed: Vec<(&str, bool, u32, u32)> = unit
        .unexpanded
        .iter()
        .map(|u| (u.header.as_str(), u.angled, u.file, u.offset))
        .collect();
    assert_eq!(
        listed,
        [("windows.h", true, 1, 0), ("sdk/gone.h", false, 1, 42)]
    );
    // Without it, a missing file stops the unit, as a compiler does.
    let error = run_with(&files, &Config::default())
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("cannot find the included file windows.h"),
        "{error}"
    );
}

fn keeping(source: &'static str) -> Preprocessed {
    let config = Config {
        keep_constants: true,
        ..Config::default()
    };
    run_with(&[("main.c", source)], &config).unwrap()
}

/// With `keep_constants`, a constant macro stays its name where the source
/// used it (Erica, 2026-11-14: "it would make more sense to translate
/// directly from O_RDONLY to a Rust equivalent than it would from a
/// number"), and is listed with its value. Where C needs the value (`#`,
/// `##`, `#if`) it is the value; a macro whose value is not a whole
/// constant (`1+1`, which `* 3` would cut into) is expanded.
#[test]
fn constant_macros_are_kept_by_name() {
    let unit = keeping(
        "#define O_RDONLY 00\n#define __O_CLOEXEC 02000000\n#define O_CLOEXEC __O_CLOEXEC\n\
         #define BUFSIZE (4 * 1024)\n#define TWO 1+1\n#define VERSION 3\n#define NAME \"x\"\n\
         #define STR(x) #x\n#define XSTR(x) STR(x)\n#define CAT(a, b) a##b\n\
         #define XCAT(a, b) CAT(a, b)\n#define MAX(a, b) ((a) > (b) ? (a) : (b))\n\
         int f = O_RDONLY | O_CLOEXEC;\nchar b[BUFSIZE];\nint t = TWO * 3;\n\
         const char *v = XSTR(VERSION);\nint XCAT(v, VERSION);\nint m = MAX(BUFSIZE, 2);\n\
         const char *n = NAME;\n#if BUFSIZE > 100\nint big;\n#endif\n\
         #define CHOICE (1 ? 2 : 3)\nint c = CHOICE;\n",
    );
    let text: String = unit.text.split_whitespace().collect::<Vec<_>>().join(" ");
    for expected in [
        "int f = O_RDONLY | O_CLOEXEC;",
        "char b[BUFSIZE];",
        "int t = 1+1 * 3;",
        "const char *v = \"3\";",
        "int v3;",
        "int m = ((BUFSIZE) > (2) ? (BUFSIZE) : (2));",
        "const char *n = \"x\";",
        "int big;",
        "int c = (1 ? 2 : 3);",
    ] {
        assert!(text.contains(expected), "{expected:?} not in:\n{text}");
    }
    let kept: Vec<(&str, &str)> = unit
        .kept
        .iter()
        .map(|c| (c.name.as_str(), c.value.as_str()))
        .collect();
    assert_eq!(
        kept,
        [
            ("O_RDONLY", "00"),
            ("O_CLOEXEC", "02000000"),
            ("BUFSIZE", "( 4 * 1024 )"),
        ]
    );
    // Each is placed at its `#define`.
    let source = &unit.files[1].1;
    for c in &unit.kept {
        assert!(source[c.offset as usize..].starts_with(c.name.as_bytes()));
    }
}

/// A constant's name the unit also uses as an ordinary name, or defines
/// to two values, is not kept: one name in the unit is one thing.
#[test]
fn a_constant_whose_name_means_more_than_one_thing_is_expanded() {
    let unit = keeping(
        "#define N 4\nint a[N];\n#undef N\nint N = 5;\n\
         #define K 1\nint x = K;\n#undef K\n#define K 2\nint y = K;\n\
         #define M 7\nint z = M;\n",
    );
    let text: String = unit.text.split_whitespace().collect::<Vec<_>>().join(" ");
    for expected in [
        "int a[4];",
        "int N = 5;",
        "int x = 1;",
        "int y = 2;",
        "int z = M;",
    ] {
        assert!(text.contains(expected), "{expected:?} not in:\n{text}");
    }
    let kept: Vec<&str> = unit.kept.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(kept, ["M"]);
}

/// What a constant's value is looked at for is undone when it is no
/// constant (Devin on #251): a `_Pragma` in it is carried out in its place,
/// a `__COUNTER__` counts once, and a name a later call stringizes is not
/// expanded early. A name whose value differs between uses (`__LINE__`)
/// is not kept; one defined twice to the same value is.
#[test]
fn looking_at_a_constants_value_changes_nothing() {
    let unit = keeping(
        "#define DECL struct S { int a; }; _Pragma(\"pack(1)\")\nDECL\n\
         #define NC (__COUNTER__ + x)\nint a = NC;\nint b = __COUNTER__;\n\
         #define S(x) #x\n#define N 1\n#define START S(N\nconst char *s = START);\n\
         #define L __LINE__\nint l1 = L;\nint l2 = L;\n\
         #define K 1\nint k1 = K;\n#undef K\n#define K 1\nint k2 = K;\n",
    );
    let text: String = unit.text.split_whitespace().collect::<Vec<_>>().join(" ");
    for expected in [
        "struct S { int a; }; #pragma pack(1)",
        "int a = (0 + x);",
        "int b = 1;",
        "const char *s = \"N\";",
        "int l1 = 11;",
        "int l2 = 12;",
        "int k1 = K;",
        "int k2 = K;",
    ] {
        assert!(text.contains(expected), "{expected:?} not in:\n{text}");
    }
    let kept: Vec<&str> = unit.kept.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(kept, ["K"]);
}

/// Looking at a value is no shortcut past what reading it does, and costs
/// no more than reading it (Devin on #251): a `_Pragma` in an argument a
/// macro leaves out is still carried out, a long chain of aliases is read
/// in time, and a constant named through an alias whose target was
/// redefined has two values, so is expanded.
#[test]
fn looking_at_a_value_neither_skips_nor_repeats_work() {
    let mut source = String::from(
        "#define G(y) 1\n#define F(x) G(x)\n#define P F(_Pragma(\"pack(1)\"))\nint p = P;\n\
         #define INNER 1\n#define OUTER INNER\nint a = OUTER;\n#undef INNER\n#define INNER 2\n\
         int b = OUTER;\n#define A0 x\n",
    );
    for i in 1..=40 {
        source.push_str(&format!("#define A{i} A{}\n", i - 1));
    }
    source.push_str("int v = A40;\n");
    let source: &'static str = Box::leak(source.into_boxed_str());
    let unit = keeping(source);
    let text: String = unit.text.split_whitespace().collect::<Vec<_>>().join(" ");
    // As it is read with no constants kept.
    let plain = run(source);
    assert_eq!(unit.text, plain);
    for expected in [
        "int p = #pragma pack(1) 1;",
        "int a = 1;",
        "int b = 2;",
        "int v = x;",
    ] {
        assert!(text.contains(expected), "{expected:?} not in:\n{text}");
    }
    assert!(unit.kept.is_empty(), "{:?}", unit.kept);
}

/// A condition on a macro a skipped header may define, or on a header that
/// is not there, is decided for its absence and listed, so that its users
/// know the branch was not the system's to choose (Codex on uast-to-rust
/// #102: `#ifdef _POSIX_VERSION` after `#include <unistd.h>`). A condition
/// before any include is skipped, or on a macro the input defines, is not.
#[test]
fn conditions_decided_without_a_missing_header_are_listed() {
    let files = [(
        "main.c",
        "#if defined(EARLY)\n#endif\n#define OURS 1\n#include <unistd.h>\n\
         #ifdef _POSIX_VERSION\nint posix;\n#else\nint fallback;\n#endif\n\
         #if OURS && __STDC_HOSTED__ + _XOPEN_VERSION\n#endif\n\
         #if defined(OURS) || defined(O_CLOEXEC)\n#endif\n\
         #define CALLED(x) x\n#define SELF SELF\n#if CALLED || SELF\n#endif\n\
         #if _LATE + defined(_EARLY)\n#endif\n\
         #if __has_include(<sys/epoll.h>) || __has_include_next(\"config.h\")\n#endif\n",
    )];
    let config = Config {
        keep_missing_includes: true,
        ..Config::default()
    };
    let unit = run_with(&files, &config).unwrap();
    assert_eq!(unit.text.trim(), "int fallback;");
    let listed: Vec<(&str, bool)> = unit
        .decided_without
        .iter()
        .map(|c| (c.name.as_str(), c.header))
        .collect();
    assert_eq!(
        listed,
        [
            ("_POSIX_VERSION", false),
            ("__STDC_HOSTED__", false),
            ("_XOPEN_VERSION", false),
            ("O_CLOEXEC", false),
            // A defined macro left as it is is not listed: neither a
            // function-like one not called nor one in its own replacement.
            // Within one `#if`, what `defined` asks comes first.
            ("_EARLY", false),
            ("_LATE", false),
            ("sys/epoll.h", true),
            ("config.h", true),
        ]
    );
    assert!(unit.decided_without.iter().all(|c| c.file == 1));
    // Each is placed at its name as written: a header's from its `<` or `"`.
    let source = files[0].1;
    let at: Vec<&str> = unit
        .decided_without
        .iter()
        .map(|c| &source[c.offset as usize..])
        .map(|rest| &rest[..rest.find([' ', ')', '\n']).unwrap()])
        .collect();
    assert_eq!(
        at,
        [
            "_POSIX_VERSION",
            "__STDC_HOSTED__",
            "_XOPEN_VERSION",
            "O_CLOEXEC",
            "_EARLY",
            "_LATE",
            "<sys/epoll.h>",
            "\"config.h\"",
        ]
    );
}

/// A host that reads `#[cxx::bridge]` modules: every `.rs` file holding
/// `cxx::bridge` needs `rust/cxx.h`, then the headers named in its
/// `include!("...")`s.
struct Bridges(Memory);

impl Files for Bridges {
    fn read(&mut self, path: &Path) -> std::io::Result<Option<Vec<u8>>> {
        self.0.read(path)
    }

    fn bridge_headers(&mut self, _: &Path, bytes: &[u8]) -> std::io::Result<Option<Vec<String>>> {
        let text = String::from_utf8_lossy(bytes);
        if !text.contains("cxx::bridge") {
            return Ok(None);
        }
        let mut headers = vec!["rust/cxx.h".to_string()];
        for piece in text.split("include!(").skip(1) {
            let piece = piece.split(')').next().unwrap_or_default();
            headers.push(piece.trim_matches('"').to_string());
        }
        Ok(Some(headers))
    }
}

/// An include of a cxx bridge's header that no step wrote is read as the
/// bridge in the Rust file beside it: the headers it needs come in its
/// place, then a `#pragma uast_bridge` line naming the Rust file, which
/// macros do not touch. A `.rs.h` with no bridge behind it is missing as
/// any other header.
#[test]
fn bridge_headers_are_read_from_their_rust_files() {
    let files = [
        (
            "base/main.cc",
            "#define uast_bridge oops\n#define pragma oops\n\
             #include \"base/json/reader.rs.h\"\n#include \"base/plain.rs.h\"\nint after;\n",
        ),
        (
            "base/json/reader.rs",
            "#[cxx::bridge(namespace = \"base::ffi\")]\nmod ffi {\n    unsafe extern \"C++\" {\n        include!(\"base/json/context.h\");\n    }\n    extern \"Rust\" { fn decode(json: &str) -> bool; }\n}\n",
        ),
        ("base/plain.rs", "fn main() {}\n"),
        (
            "rust/cxx.h",
            "#pragma once\nnamespace rust { class Str; }\n",
        ),
        ("base/json/context.h", "#pragma once\nstruct Context;\n"),
    ];
    let config = Config {
        include_dirs: vec![PathBuf::from("")],
        keep_missing_includes: true,
        cplusplus: true,
        ..Config::default()
    };
    let mut host = Bridges(Memory(
        files.iter().map(|(p, s)| (PathBuf::from(p), *s)).collect(),
    ));
    let unit = preprocess(Path::new(files[0].0), &config, &mut host).unwrap();
    assert_eq!(
        unit.text.trim(),
        "namespace rust { class Str; }\nstruct Context;\n#pragma uast_bridge \"base/json/reader.rs\"\nint after;"
    );
    let bridged: Vec<(&str, &Path)> = unit
        .bridged
        .iter()
        .map(|b| (b.header.as_str(), b.source.as_path()))
        .collect();
    assert_eq!(
        bridged,
        [("base/json/reader.rs.h", Path::new("base/json/reader.rs"))]
    );
    let missing: Vec<&str> = unit.unexpanded.iter().map(|u| u.header.as_str()).collect();
    assert_eq!(missing, ["base/plain.rs.h"]);
}

fn bridged(files: &[(&str, &'static str)], include_dirs: &[&str]) -> Result<Preprocessed, Error> {
    let config = Config {
        include_dirs: include_dirs.iter().map(PathBuf::from).collect(),
        keep_missing_includes: true,
        cplusplus: true,
        ..Config::default()
    };
    bridged_with(files, &config)
}

fn bridged_with(files: &[(&str, &'static str)], config: &Config) -> Result<Preprocessed, Error> {
    let mut host = Bridges(Memory(
        files.iter().map(|(p, s)| (PathBuf::from(p), *s)).collect(),
    ));
    preprocess(Path::new(files[0].0), config, &mut host)
}

/// A bridge's headers are found as its unwritten header would find them:
/// in the configured directories, never beside the file that included the
/// bridge or beside another of the bridge's headers. They are read one
/// after another, so one that an earlier one already read under
/// `#pragma once` is not read again.
#[test]
fn bridge_headers_are_read_in_turn_from_the_search_path() {
    let files = [
        ("app/main.cc", "#include \"glue.rs.h\"\nint after;\n"),
        (
            "src/glue.rs",
            "#[cxx::bridge]\nmod ffi {\n    unsafe extern \"C++\" {\n        include!(\"types/a.h\");\n        include!(\"types/b.h\");\n        include!(<memory>);\n    }\n}\n",
        ),
        ("src/rust/cxx.h", "#pragma once\nint cxx;\n"),
        // Beside the including file and beside `types/a.h`: never read.
        ("app/types/a.h", "int wrong_a;\n"),
        ("src/types/rust/cxx.h", "int wrong_cxx;\n"),
        ("src/types/a.h", "#pragma once\n#include \"b.h\"\nint a;\n"),
        ("src/types/b.h", "#pragma once\nint b;\n"),
        ("sys/memory", "#pragma once\nint memory;\n"),
    ];
    let unit = bridged(&files, &["src", "sys"]).unwrap();
    assert_eq!(
        unit.text.trim(),
        "int cxx;\nint b;\nint a;\nint memory;\n#pragma uast_bridge \"src/glue.rs\"\nint after;"
    );
}

/// A header one bridge needs that is another bridge's unwritten header is
/// read as that bridge, before the first's marker; a bridge included
/// again is not read again; and `__has_include` finds a bridge's header.
#[test]
fn bridges_name_other_bridges_and_are_read_once() {
    let files = [
        (
            "main.cc",
            "#if __has_include(\"a.rs.h\") && !__has_include(\"plain.rs.h\")\n\
             #include \"a.rs.h\"\n#include \"a.rs.h\"\n#endif\nint after;\n",
        ),
        (
            "a.rs",
            "#[cxx::bridge]\nmod ffi {\n    unsafe extern \"C++\" {\n        include!(\"b.rs.h\");\n    }\n}\n",
        ),
        ("b.rs", "#[cxx::bridge]\nmod ffi {}\n"),
        ("plain.rs", "fn main() {}\n"),
        ("rust/cxx.h", "#pragma once\nint cxx;\n"),
    ];
    let unit = bridged(&files, &[""]).unwrap();
    assert_eq!(
        unit.text.trim(),
        "int cxx;\n#pragma uast_bridge \"b.rs\"\n#pragma uast_bridge \"a.rs\"\nint after;"
    );
    let read: Vec<&str> = unit.bridged.iter().map(|b| b.header.as_str()).collect();
    assert_eq!(read, ["a.rs.h", "b.rs.h"]);
}

/// A bridge one bridge's headers name is found as that unwritten header
/// would be, in the configured directories, not beside the file that
/// included the first bridge.
#[test]
fn a_bridge_named_by_a_bridge_is_found_on_the_search_path() {
    let files = [
        ("app/main.cc", "#include \"glue.rs.h\"\nint after;\n"),
        (
            "src/glue.rs",
            "#[cxx::bridge]\nmod ffi {\n    unsafe extern \"C++\" {\n        include!(\"b.rs.h\");\n    }\n}\n",
        ),
        // Beside the including file: never read.
        ("app/b.rs", "#[cxx::bridge]\nmod ffi {}\n"),
        ("src/b.rs", "#[cxx::bridge]\nmod ffi {}\n"),
        ("src/rust/cxx.h", "#pragma once\nint cxx;\n"),
    ];
    let unit = bridged(&files, &["src"]).unwrap();
    assert_eq!(
        unit.text.trim(),
        "int cxx;\n#pragma uast_bridge \"src/b.rs\"\n#pragma uast_bridge \"src/glue.rs\"\nint after;"
    );
    let sources: Vec<&Path> = unit.bridged.iter().map(|b| b.source.as_path()).collect();
    assert_eq!(sources, [Path::new("src/glue.rs"), Path::new("src/b.rs")]);
}

/// The model of `<limits.h>` gives plain `char` the target's signedness:
/// unsigned where `__CHAR_UNSIGNED__` is predefined (`-funsigned-char`),
/// as GCC's and Clang's headers do.
#[test]
fn char_limits_follow_the_target_s_signedness() {
    let files = [(
        "main.cc",
        "#include <climits>\n#if CHAR_MIN < 0\nint is_signed;\n#else\nint is_unsigned;\n#endif\nint top = CHAR_MAX;\n",
    )];
    for (defines, expected, top) in [
        (vec![], "int is_signed;", "int top = 127;"),
        (
            vec!["__CHAR_UNSIGNED__".to_string()],
            "int is_unsigned;",
            "int top = 255;",
        ),
    ] {
        let config = Config {
            cplusplus: true,
            standard_headers: true,
            defines,
            ..Config::default()
        };
        let unit = run_with(&files, &config).unwrap();
        assert!(
            unit.text.contains(expected),
            "no `{expected}` in:\n{}",
            unit.text
        );
        assert!(unit.text.contains(top), "no `{top}` in:\n{}", unit.text);
    }
}

/// With `standard_headers`, an `#include` of a C or C++ standard header that
/// no searched directory holds reads uast's own model of it: the unit sees
/// the standard's types and functions declared, its constants as macros, and
/// `__has_include` finds it. A header the tree holds is still read first,
/// and its `#include_next` reaches the model.
#[test]
fn standard_headers_are_read_from_uast_s_models() {
    let files = [
        (
            "main.cc",
            "#include <cstdio>\n#include <stdint.h>\n#include \"wrap/string.h\"\n\
             #if __has_include(<stdlib.h>)\nint has_stdlib;\n#endif\n\
             int32_t x = EOF; size_t n = INT32_MAX;\n",
        ),
        ("wrap/string.h", "#include_next <string.h>\nint wrapped;\n"),
    ];
    let config = Config {
        cplusplus: true,
        include_dirs: vec![PathBuf::from("wrap")],
        standard_headers: true,
        ..Config::default()
    };
    let unit = run_with(&files, &config).unwrap();
    for declared in [
        "int printf(const char *, ...);",
        "using ::printf;",
        "typedef int int32_t;",
        "typedef unsigned long size_t;",
        "size_t strlen(const char *);",
        "int wrapped;",
        "int has_stdlib;",
        // C++'s forms, though `__cplusplus` is not defined here.
        "extern \"C\" {",
        "int32_t x = (-1); size_t n = (2147483647);",
    ] {
        assert!(
            unit.text.contains(declared),
            "no `{declared}` in:\n{}",
            unit.text
        );
    }
    assert!(unit.unexpanded.is_empty(), "{:?}", unit.unexpanded);
    // A header the standard does not have is still missing.
    let error = run_with(&[("main.c", "#include <unistd.h>\n")], &config)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("cannot find the included file unistd.h"),
        "{error}"
    );
    // Without the flag nothing is modelled.
    let error = run_with(&[("main.c", "#include <stdio.h>\n")], &Config::default())
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("cannot find the included file stdio.h"),
        "{error}"
    );
}

/// With `cxx_library: Models`, a C++ library header is uast's model even
/// where a directory holds a copy (as Chromium's libc++ does), and the copy
/// is never read. One with no model yet is refused by name, and
/// `__has_include` of it is false. C headers are searched for as before.
#[test]
fn the_cxx_library_comes_from_uast_s_models_first() {
    let files = [
        (
            "main.cc",
            "#include <cstdint>\n#include <stdio.h>\n\
             #if __has_include(<thread>)\nint has_thread;\n#endif\n\
             #if __has_include(<cstring>)\nint has_cstring;\n#endif\n",
        ),
        ("libcxx/cstdint", "#error the tree copy was read\n"),
        ("libcxx/cstring", "#error the tree copy was read\n"),
        ("libcxx/stdio.h", "int tree_stdio;\n"),
    ];
    let config = Config {
        cplusplus: true,
        system_dirs: vec![PathBuf::from("libcxx")],
        cxx_library: crate::CxxLibrary::Models,
        ..Config::default()
    };
    let unit = run_with(&files, &config).unwrap();
    for declared in [
        "typedef int int32_t;",
        "int tree_stdio;",
        "int has_cstring;",
    ] {
        assert!(
            unit.text.contains(declared),
            "no `{declared}` in:\n{}",
            unit.text
        );
    }
    assert!(!unit.text.contains("has_thread"), "{}", unit.text);
    let error = run_with(&[("main.cc", "#include <thread>\n")], &config)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("uast has no model of the C++ library header <thread> yet"),
        "{error}"
    );
    // Searched in directories by default.
    let default = Config {
        cplusplus: true,
        system_dirs: vec![PathBuf::from("libcxx")],
        ..Config::default()
    };
    let error = run_with(&files, &default).unwrap_err().to_string();
    assert!(error.contains("the tree copy was read"), "{error}");
    // A C++ library's `<stdlib.h>` wrapper comes first on the search path
    // and includes `<cstdlib>` back: the model of `<cstdlib>` still reads
    // the model of `<stdlib.h>`, never the wrapper, so the C names are
    // declared.
    let wrapped = [
        (
            "main.cc",
            "#include <cstdlib>
int main() { return EXIT_FAILURE; }
",
        ),
        (
            "libcxx/stdlib.h",
            "#ifndef WRAPPER
#define WRAPPER
#include <cstdlib>
#endif
",
        ),
    ];
    let unit = run_with(&wrapped, &config).unwrap();
    assert!(unit.text.contains("void *malloc"), "{}", unit.text);
    assert!(unit.text.contains("return 1;"), "{}", unit.text);
    // A cxx bridge's include of a C++ library header with no model is
    // refused by name too, even where missing includes are kept.
    let bridge = [
        ("main.cc", "#include \"glue.rs.h\"\n"),
        (
            "glue.rs",
            "#[cxx::bridge]\nmod ffi {\n    unsafe extern \"C++\" {\n        include!(<thread>);\n    }\n}\n",
        ),
        ("rust/cxx.h", "#pragma once\nint cxx;\n"),
    ];
    let kept = Config {
        include_dirs: vec![PathBuf::from(".")],
        keep_missing_includes: true,
        ..config.clone()
    };
    let error = bridged_with(&bridge, &kept).unwrap_err().to_string();
    assert!(
        error.contains(
            "uast has no model of the C++ library header <thread> yet, which the cxx bridge"
        ),
        "{error}"
    );
    assert_eq!(
        crate::CxxLibraryHeader::from_name("string_view"),
        Some(crate::CxxLibraryHeader::StringView)
    );
    assert_eq!(crate::CxxLibraryHeader::from_name("stdio.h"), None);
}
