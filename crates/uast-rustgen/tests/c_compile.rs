//! The C frontend compiles C to Rust deterministically. Compiled programs are
//! checked against the C compiler's build of the same source.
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
    let dialect: SourceLanguage = "code:c".parse().expect("dialect");
    parse_with(tree_sitter_c::LANGUAGE.into(), &dialect, &Lossless, source).expect("parses")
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
        .join("uast-rustgen-c")
        .join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// Writes a rendered crate under `dir`, detached from this workspace.
fn write_crate(dir: &Path, files: &[(String, String)]) {
    for (path, contents) in files {
        let target = dir.join(path);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        let contents = if path == "Cargo.toml" {
            format!("{contents}\n[workspace]\n")
        } else {
            contents.clone()
        };
        fs::write(target, contents).unwrap();
    }
}

fn cargo_run(manifest: &Path) -> std::process::Output {
    Command::new(env!("CARGO"))
        .args(["run", "--quiet", "--offline", "--manifest-path"])
        .arg(manifest)
        .output()
        .unwrap()
}

/// Compiles a C program and its translation, and compares exit statuses.
fn same_exit_status(name: &str, source: &str) {
    let dir = scratch(name);
    let files = compile(&[(&format!("{name}.c"), source)], name).unwrap();
    let rs = dir.join("rs");
    write_crate(&rs, &files);
    let main = fs::read_to_string(rs.join("src/main.rs")).unwrap();
    assert!(main.contains("fn main ("));
    let c_source = dir.join(format!("{name}.c"));
    fs::write(&c_source, source).unwrap();
    let c = dir.join("c-program");
    assert!(
        Command::new("cc")
            .arg("-O1")
            .arg("-o")
            .arg(&c)
            .arg(&c_source)
            .status()
            .unwrap()
            .success()
    );
    let expected = Command::new(&c).output().unwrap().status.code().unwrap();
    let output = cargo_run(&rs.join("Cargo.toml"));
    assert!(
        output.status.code().is_some(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        output.status.code().unwrap(),
        expected,
        "exit status differs for {name}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn integer_programs_match_the_c_compiler() {
    same_exit_status("program", include_str!("c/program.c"));
}

#[test]
fn control_flow_and_conversions_match_the_c_compiler() {
    same_exit_status("control", include_str!("c/control.c"));
}

/// The translated library and the C library, linked into one harness, agree
/// on many inputs.
#[test]
fn pointer_library_matches_the_c_compiler() {
    let dir = scratch("hash");
    let source = include_str!("c/hash.c");
    let files = compile(&[("hash.c", source)], "hash").unwrap();
    write_crate(&dir.join("hash"), &files);
    let lib = fs::read_to_string(dir.join("hash/src/lib.rs")).unwrap();
    assert!(lib.contains("pub unsafe fn murmur3_32"));
    assert!(
        !lib.contains("pub fn rotl32"),
        "static functions stay private"
    );
    let c_source = dir.join("hash.c");
    fs::write(&c_source, source).unwrap();
    let object = dir.join("hash.o");
    assert!(
        Command::new("cc")
            .args(["-O1", "-fPIC", "-c", "-o"])
            .arg(&object)
            .arg(&c_source)
            .status()
            .unwrap()
            .success()
    );
    assert!(
        Command::new("ar")
            .arg("rcs")
            .arg(dir.join("libchash.a"))
            .arg(&object)
            .status()
            .unwrap()
            .success()
    );
    let harness = dir.join("harness");
    fs::create_dir_all(harness.join("src")).unwrap();
    fs::write(
        harness.join("Cargo.toml"),
        "[package]\nname = \"harness\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\n[dependencies]\nhash = { path = \"../hash\" }\n\n[workspace]\n",
    )
    .unwrap();
    fs::write(
        harness.join("build.rs"),
        format!(
            "fn main() {{ println!(\"cargo:rustc-link-search=native={}\"); println!(\"cargo:rustc-link-lib=static=chash\"); }}",
            dir.display()
        ),
    )
    .unwrap();
    fs::write(harness.join("src/main.rs"), HARNESS).unwrap();
    let output = cargo_run(&harness.join("Cargo.toml"));
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

const HARNESS: &str = r#"
mod c {
    unsafe extern "C" {
        pub fn murmur3_32(data: *const u8, len: usize, seed: u32) -> u32;
        pub fn fill(out: *mut u8, n: usize, v: u8);
        pub fn sum64(p: *const i64, n: usize) -> i64;
        pub fn index_of(p: *const u8, n: usize, c: u8) -> isize;
    }
}
fn main() {
    let mut state = 0x9e3779b97f4a7c15u64;
    let mut next = || { state ^= state << 13; state ^= state >> 7; state ^= state << 17; state };
    for round in 0..2000 {
        let len = (next() % 67) as usize;
        let data: Vec<u8> = (0..len).map(|_| next() as u8).collect();
        let seed = next() as u32;
        let p = data.as_ptr();
        unsafe {
            assert_eq!(hash::murmur3_32(p as *mut u8, len as u64, seed), c::murmur3_32(p, len, seed), "murmur round {round}");
            let needle = next() as u8;
            assert_eq!(hash::index_of(p as *mut u8, len as u64, needle), c::index_of(p, len, needle) as i64);
            let words: Vec<i64> = (0..len).map(|_| next() as i64).collect();
            assert_eq!(hash::sum64(words.as_ptr() as *mut u8, len as u64), c::sum64(words.as_ptr(), len));
            let mut a = vec![0u8; len];
            let mut b = vec![0u8; len];
            hash::fill(a.as_mut_ptr(), len as u64, needle);
            c::fill(b.as_mut_ptr(), len, needle);
            assert_eq!(a, b);
        }
    }
}
"#;

fn refusal(file: &str, source: &str) -> String {
    compile(&[(file, source)], "refused").expect_err("must be refused")
}

#[test]
fn unsupported_constructs_are_errors_with_their_location() {
    let error = refusal(
        "s.c",
        "struct p { int x : 3; };\nint f(void) { return 0; }\n",
    );
    assert!(
        error.contains("s.c:1:18: cannot translate a bit-field"),
        "{error}"
    );
    let error = refusal("f.c", "struct p { int n; int items[]; };\n");
    assert!(
        error.contains("f.c:1:23: cannot translate a flexible array member"),
        "{error}"
    );
    let error = refusal("e.c", "enum color { red };\n");
    assert!(
        error.contains("e.c:1:1: cannot translate an enum type"),
        "{error}"
    );
    let error = refusal("i.c", "int g(void);\nint x = g();\n");
    assert!(
        error.contains("i.c:2:9: cannot translate an initializer of a global or static variable that is not a constant"),
        "{error}"
    );
    let error = refusal("v.c", "int f(int n) { int a[n]; return 0; }\n");
    assert!(
        error.contains("v.c:1:22: cannot translate an array length that is not a constant"),
        "{error}"
    );
    let error = refusal(
        "x.c",
        "extern int missing;\nint f(void) { return missing; }\n",
    );
    assert!(
        error.contains(
            "x.c:2:22: uses the global `missing`, which the input declares but does not define"
        ),
        "{error}"
    );
    let error = refusal(
        "g.c",
        "int f(int x) {\n  again: x--;\n  if (x) goto again;\n  return x;\n}\n",
    );
    assert!(error.contains("g.c:2:3: cannot translate goto"), "{error}");
    let error = refusal("p.c", "int printf(const char *, ...);\n");
    assert!(
        error.contains("p.c:1:26: cannot translate a variadic function"),
        "{error}"
    );
    let error = refusal("u.c", "int f(void) { return g(1); }\n");
    assert!(
        error.contains("u.c:1:22: calls `g`, which is not declared in the input"),
        "{error}"
    );
    let error = refusal("t.c", "int f(int a, int b) { return a && (b ? 1 : 2); }\n");
    assert!(error.contains("t.c:1:36: cannot translate `?:`"), "{error}");
    let error = refusal(
        "b.c",
        "struct p { int x; };\nint f(struct p a, struct p b) { return a == b; }\n",
    );
    assert!(
        error.contains("b.c:2:40: compares a struct or union with a struct or union"),
        "{error}"
    );
}

#[test]
fn aggregates_and_globals_match_the_c_compiler() {
    same_exit_status("aggregates", include_str!("c/aggregates.c"));
}

#[test]
fn objects_reached_through_pointers_match_the_c_compiler() {
    same_exit_status("memory", include_str!("c/memory.c"));
}

/// A global declared `extern` in a header is the one another file defines.
#[test]
fn globals_are_shared_across_files() {
    let header =
        "struct counter { int hits; };\nextern struct counter shared;\nextern int limits[];\n";
    let a = "#include \"c.h\"\nstruct counter shared = {2};\nint limits[3] = {4, 5, 6};\n";
    let b =
        "#include \"c.h\"\nint total(void) { shared.hits++; return shared.hits + limits[2]; }\n";
    let files = compile(&[("c.h", header), ("a.c", a), ("b.c", b)], "shared").unwrap();
    let lib = &files
        .iter()
        .find(|(path, _)| path == "src/lib.rs")
        .unwrap()
        .1;
    assert_eq!(lib.matches("static mut shared").count(), 1, "{lib}");
    assert!(lib.contains("static mut limits"), "{lib}");
}

/// A `static` prototype in one file does not make another file's external
/// function of the same name internal.
#[test]
fn a_static_prototype_does_not_hide_another_files_external_function() {
    let files = compile(
        &[
            ("a.c", "static int h(int);\nint a(void) { return 1; }\n"),
            ("b.c", "int h(int x) { return x + 1; }\n"),
        ],
        "static-prototype-scope",
    )
    .unwrap();
    let lib = &files
        .iter()
        .find(|(path, _)| path == "src/lib.rs")
        .unwrap()
        .1;
    assert!(lib.contains("pub fn h"), "{lib}");
}

/// A `static` prototype in a header supplied as its own input tree keeps
/// the definition in a file that includes it internal, though the
/// definition omits `static`, and does not hide an unrelated file's
/// external function.
#[test]
fn a_header_static_prototype_keeps_the_including_files_definition_private() {
    let files = compile(
        &[
            ("api.h", "static int helper(void);\n"),
            (
                "lib.c",
                "#include \"api.h\"\nint helper(void) { return 1; }\nint api(void) { return helper(); }\n",
            ),
        ],
        "header-static",
    )
    .unwrap();
    let lib = &files
        .iter()
        .find(|(path, _)| path == "src/lib.rs")
        .unwrap()
        .1;
    assert!(lib.contains("pub fn api"), "{lib}");
    assert!(!lib.contains("pub fn helper"), "{lib}");
    assert!(lib.contains("fn helper"), "{lib}");

    let files = compile(
        &[
            ("scope.h", "static int hidden(void);\n"),
            (
                "lib.c",
                "#include \"scope.h\"\nint public_fn(void) { return 0; }\n",
            ),
            ("other.c", "int hidden(void) { return 2; }\n"),
        ],
        "header-static-scope",
    )
    .unwrap();
    let lib = &files
        .iter()
        .find(|(path, _)| path == "src/lib.rs")
        .unwrap()
        .1;
    assert!(lib.contains("pub fn hidden"), "{lib}");
    assert!(lib.contains("pub fn public_fn"), "{lib}");
}

/// A quoted include resolves beside the including source before the input
/// root, whichever file was supplied first: a root header's `static`
/// prototype cannot hide the sibling header's public function.
#[test]
fn a_quoted_include_prefers_the_header_beside_the_source() {
    let cases = [
        (
            "sibling-first",
            [
                ("src/api.h", "int answer(void);\n"),
                ("api.h", "static int answer(void);\n"),
                (
                    "src/lib.c",
                    "#include \"api.h\"\nint answer(void) { return 42; }\n",
                ),
            ],
        ),
        (
            "root-first",
            [
                ("api.h", "static int answer(void);\n"),
                ("src/api.h", "int answer(void);\n"),
                (
                    "src/lib.c",
                    "#include \"api.h\"\nint answer(void) { return 42; }\n",
                ),
            ],
        ),
    ];
    for (name, sources) in cases {
        let files = compile(&sources, name).unwrap();
        let lib = &files
            .iter()
            .find(|(path, _)| path == "src/lib.rs")
            .unwrap()
            .1;
        assert!(lib.contains("pub fn answer"), "{name}: {lib}");
    }
}

/// An identical body that is private in one file and public in another keeps
/// the public export, whichever file is supplied first. Linkage differs by
/// the file's own `static` or by a header it includes.
#[test]
fn identical_definitions_keep_each_files_linkage() {
    let body = "int answer(void) { return 42; }\n";
    let cases = [
        (
            "header-private-first",
            vec![
                ("private.h", "static int answer(void);\n"),
                (
                    "a.c",
                    "#include \"private.h\"\nint answer(void) { return 42; }\n",
                ),
                ("b.c", body),
            ],
        ),
        (
            "header-public-first",
            vec![
                ("private.h", "static int answer(void);\n"),
                ("b.c", body),
                (
                    "a.c",
                    "#include \"private.h\"\nint answer(void) { return 42; }\n",
                ),
            ],
        ),
        (
            "static-private-first",
            vec![
                (
                    "a.c",
                    "static int answer(void);\nint answer(void) { return 42; }\n",
                ),
                ("b.c", body),
            ],
        ),
        (
            "static-public-first",
            vec![
                ("b.c", body),
                (
                    "a.c",
                    "static int answer(void);\nint answer(void) { return 42; }\n",
                ),
            ],
        ),
    ];
    for (name, sources) in cases {
        let files = compile(&sources, name).unwrap();
        let lib = &files
            .iter()
            .find(|(path, _)| path == "src/lib.rs")
            .unwrap()
            .1;
        assert!(lib.contains("pub fn answer"), "{name}: {lib}");
    }
}

/// A header read into several preprocessed units repeats its inline
/// functions and constants word for word; each is kept once. The same name
/// defined differently in two files is still refused.
#[test]
fn definitions_repeated_word_for_word_across_units_are_kept_once() {
    let header = "struct p { int x; };\nstatic const int scale = 3;\nstatic inline int twice(int v) { return v * 2; }\nint f(struct p a);\n";
    let a = format!(
        "{header}int main(void) {{ struct p a = {{ 3 }}; return f(a) - twice(scale) - 6; }}\n"
    );
    let b = format!("{header}int f(struct p a) {{ return twice(a.x)  +  scale * 2; }}\n");
    let files = compile(&[("a.c", &a), ("b.c", &b)], "repeated").unwrap();
    let main = &files
        .iter()
        .find(|(path, _)| path == "src/main.rs")
        .unwrap()
        .1;
    assert_eq!(main.matches("fn twice").count(), 1, "{main}");
    let dir = scratch("repeated");
    write_crate(&dir, &files);
    let output = cargo_run(&dir.join("Cargo.toml"));
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let error = compile(
        &[
            (
                "a.c",
                "static int g(void) { return 1; }\nint main(void) { return g(); }\n",
            ),
            ("b.c", "static int g(void) { return 2; }\n"),
        ],
        "different",
    )
    .unwrap_err();
    assert!(error.contains("defined more than once"), "{error}");
}

fn compile_with_externs(
    sources: &[(&str, &str)],
    name: &str,
) -> Result<Vec<(String, String)>, String> {
    let trees: Vec<Tree> = sources.iter().map(|(_, s)| parse(s)).collect();
    let mut files: Vec<CSource<'_>> = sources
        .iter()
        .zip(&trees)
        .map(|((path, source), tree)| CSource {
            path,
            source,
            tree,
            constants: &[],
        })
        .collect();
    let options = uast_rustgen::COptions {
        externs_from_use: true,
        separate_units: false,
    };
    uast_rustgen::compile_c_set_crate_with(files.as_mut_slice(), name, &options)
        .and_then(|k| uast_rustgen::render_crate(&k.tree()?))
        .map_err(|e| e.to_string())
}

/// With `externs_from_use`, functions and constants of headers the input
/// does not have are the system's: functions are declared `extern "C"` as
/// their calls use them (variadic where calls pass different numbers of
/// arguments), and constants are kept by name and re-exported from `libc`.
/// The translation then runs as the C program built with the real headers
/// does.
#[test]
fn names_of_headers_the_input_lacks_are_the_systems() {
    let body = r#"
int main(void) {
    int fd = open("/dev/null", O_WRONLY);
    if (fd < 0) {
        return 2;
    }
    long n = write(fd, "hello", 5);
    close(fd);
    printf("%d %d\n", (int)n, O_WRONLY == 1);
    printf("done\n");
    if (n != 5) {
        return 3;
    }
    /* An undeclared function returns `int`, whatever it is stored in. */
    long r = atoi("-1");
    if (r >= 0) {
        return 4;
    }
    /* A constant keeps its value for each use, whatever another reads it as. */
    unsigned char low = O_CLOEXEC;
    int flags = O_CLOEXEC;
    printf("%d %d\n", low, flags == 0);
    /* Arguments of another kind at the same place go as `...`. */
    printf("%s %d\n", "hi", 1);
    /* A use as a pointer makes the result a pointer for every call. */
    if (getenv("UAST_SURELY_UNSET")) {
        return 5;
    }
    char *path = getenv("UAST_SURELY_UNSET");
    if (path != 0) {
        return 6;
    }
    /* A pointer result points to what the uses that say agree on; a cast
       says only that it is a pointer. */
    int *unused = (int *)strchr("abcd", 'a');
    char *first = strchr("ab", 'a');
    if (strchr("ab", 'b')[0] != 'b') {
        return 8;
    }
    if (first[1] != 'b' || unused == 0) {
        return 9;
    }
    /* Uses that disagree make it `void *`, which each converts. */
    char *bytes = malloc(4);
    int *words = malloc(8);
    bytes[0] = 1;
    words[1] = 2;
    free(bytes);
    free(words);
    return 7;
}
"#;
    let files = compile_with_externs(&[("io.c", body)], "io").unwrap();
    let main = &files.iter().find(|(p, _)| p == "src/main.rs").unwrap().1;
    for expected in [
        "pub mod sys",
        "unsafe extern \"C\"",
        "pub fn printf ( a0 : * mut u8 , ... ) ;",
        // The functions Rust's runtime relies on keep their standard
        // prototypes, which rustc holds declarations of them to.
        "pub fn close ( a0 : i32 ) -> i32 ;",
        "pub fn write ( a0 : i32 , a1 : * mut u8 , a2 : u64 ) -> i64 ;",
        "pub fn open ( a0 : * mut u8 , a1 : i32 , ... ) -> i32 ;",
        "pub fn malloc ( a0 : u64 ) -> * mut u8 ;",
        "pub fn free ( a0 : * mut u8 ) ;",
        "pub fn atoi ( a0 : * mut u8 ) -> i32 ;",
        "pub fn getenv ( a0 : * mut u8 ) -> * mut u8 ;",
        "pub use libc :: O_WRONLY ;",
        "sys :: O_WRONLY as i64",
    ] {
        assert!(main.contains(expected), "{expected:?} not in\n{main}");
    }
    let manifest = &files.iter().find(|(p, _)| p == "Cargo.toml").unwrap().1;
    assert!(manifest.contains("libc = \"0.2\""), "{manifest}");
    // Where nothing says what a pointer result points to, or uses
    // disagree, a use that needs to know is refused, not guessed.
    for (refused_body, why) in [
        (
            "int main(void) { int *u = (int *)lookup(1); return lookup(2)[0]; }",
            "void",
        ),
        // Known only from a use after it: refused, not read as that.
        (
            "int main(void) { int a = find(2)[0]; char *c = find(1); return a + c[0]; }",
            "subscript needs a pointer",
        ),
        (
            "int main(void) { char *c = grab(1); int *w = grab(4); return grab(2)[0] + c[0] + w[0]; }",
            "void",
        ),
    ] {
        let refused = compile_with_externs(&[("r.c", refused_body)], "r").unwrap_err();
        assert!(refused.contains(why), "{refused}");
    }
    // Without it, an undeclared function is an error, as before.
    let refused = compile(&[("io.c", body)], "io").unwrap_err();
    assert!(
        refused.contains("which is not declared in the input"),
        "{refused}"
    );

    let dir = scratch("externs");
    let rs = dir.join("rs");
    write_crate(&rs, &files);
    let c_source = dir.join("io.c");
    fs::write(
        &c_source,
        format!("#include <fcntl.h>\n#include <stdio.h>\n#include <stdlib.h>\n#include <string.h>\n#include <unistd.h>\n{body}"),
    )
    .unwrap();
    let c = dir.join("c-program");
    assert!(
        Command::new("cc")
            .arg("-o")
            .arg(&c)
            .arg(&c_source)
            .status()
            .unwrap()
            .success()
    );
    let expected = Command::new(&c).output().unwrap();
    let output = cargo_run(&rs.join("Cargo.toml"));
    assert_eq!(
        (
            output.status.code(),
            String::from_utf8_lossy(&output.stdout)
        ),
        (
            expected.status.code(),
            String::from_utf8_lossy(&expected.stdout)
        ),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// The input's constants the preprocessor kept by name are the program's
/// named constants: a Rust `const` of the value's C type, read by name in
/// expressions, array lengths, initializers and case labels, while the
/// system's (`O_WRONLY`) stay the system's. The translation runs as the C
/// program built with the macros defined does.
#[test]
fn constants_kept_by_name_are_rust_constants() {
    let body = r#"
static int table[BUFSIZE];
static int start = BUFSIZE * 2;
int main(void) {
    for (int i = 0; i < BUFSIZE; i++) {
        table[i] = i;
    }
    int sum = 0;
    switch (SMALL) {
    case SMALL:
        sum += 1;
        break;
    default:
        return 9;
    }
    int fd = open("/dev/null", O_WRONLY);
    close(fd);
    if (MASK != 0x0f || BIG >> 32 != 1) {
        return 3;
    }
    if (start != 2 * BUFSIZE || sum != 1) {
        return 4;
    }
    return table[BUFSIZE - 1] == BUFSIZE - 1 ? 7 : 5;
}
"#;
    let constants = [
        ("BUFSIZE", "( 4 * 16 )"),
        ("SMALL", "2"),
        ("MASK", "0x0f"),
        ("BIG", "0x100000000ULL"),
    ]
    .map(|(name, value)| uast_rustgen::CConstant {
        name: name.into(),
        value: value.into(),
    });
    let tree = parse(body);
    let mut files = [CSource {
        path: "kept.c",
        source: body,
        tree: &tree,
        constants: &constants,
    }];
    let options = uast_rustgen::COptions {
        externs_from_use: true,
        separate_units: false,
    };
    let files = uast_rustgen::compile_c_set_crate_with(files.as_mut_slice(), "kept", &options)
        .and_then(|k| uast_rustgen::render_crate(&k.tree()?))
        .unwrap();
    let main = &files.iter().find(|(p, _)| p == "src/main.rs").unwrap().1;
    for expected in [
        "const BUFSIZE : i32 =",
        "const SMALL : i32 = 2",
        "const BIG : u64 =",
        "pub use libc :: O_WRONLY ;",
    ] {
        assert!(main.contains(expected), "{expected:?} not in\n{main}");
    }
    let dir = scratch("kept");
    let rs = dir.join("rs");
    write_crate(&rs, &files);
    let output = cargo_run(&rs.join("Cargo.toml"));
    assert_eq!(
        output.status.code(),
        Some(7),
        "{}\n{main}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// A macro two files define to different values is two constants, each
/// file reading its own (Devin and Codex on #252); a kept zero is still a
/// null pointer constant, and `sizeof` takes a kept constant's value with
/// or without parentheses. A local, parameter or later file's global of a
/// constant's name is that, not the constant, and the constant's reads
/// stay its own.
#[test]
fn each_files_kept_constants_are_its_own() {
    let other = r#"
static int NIL = 1;
int other_global(void) {
    return NIL;
}
int other_limit(void) {
    return LIMIT;
}
int other_shadow(void) {
    int LIMIT_2 = 99;
    int NIL = 1;
    return LIMIT + ((int *)NIL != (int *)0) + LIMIT_2 - 99 + other_global() - 1;
}
"#;
    let body = r#"
int other_limit(void);
int other_shadow(void);
static int total = 5;
static int shadow(int LIMIT_2) {
    int total = 1;
    return LIMIT + total + LIMIT_2;
}
static int *nothing = NIL;
int main(void) {
    int *p = NIL;
    if (p != NIL || nothing != NIL || NIL != p) {
        return 2;
    }
    int *q = LIMIT > 0 ? NIL : p;
    if (q) {
        return 3;
    }
    if (sizeof LIMIT != sizeof(int) || sizeof (LIMIT) != sizeof(int)) {
        return 4;
    }
    if (other_shadow() != 5 || shadow(10) != 19 || total != 5) {
        return 6;
    }
    return other_limit() == 4 && LIMIT == 8 ? 7 : 5;
}
"#;
    let constant = |name: &str, value: &str| uast_rustgen::CConstant {
        name: name.into(),
        value: value.into(),
    };
    let other_constants = [constant("LIMIT", "4")];
    let constants = [constant("LIMIT", "8"), constant("NIL", "0")];
    let other_tree = parse(other);
    let tree = parse(body);
    let mut files = [
        CSource {
            path: "main.c",
            source: body,
            tree: &tree,
            constants: &constants,
        },
        CSource {
            path: "other.c",
            source: other,
            tree: &other_tree,
            constants: &other_constants,
        },
    ];
    let options = uast_rustgen::COptions {
        externs_from_use: true,
        separate_units: false,
    };
    let files = uast_rustgen::compile_c_set_crate_with(files.as_mut_slice(), "kept", &options)
        .and_then(|k| uast_rustgen::render_crate(&k.tree()?))
        .unwrap();
    let main = &files.iter().find(|(p, _)| p == "src/main.rs").unwrap().1;
    for expected in ["const LIMIT : i32 = 8", "const LIMIT_2_ : i32 = 4"] {
        assert!(main.contains(expected), "{expected:?} not in\n{main}");
    }
    let dir = scratch("kept_per_file");
    let rs = dir.join("rs");
    write_crate(&rs, &files);
    let output = cargo_run(&rs.join("Cargo.toml"));
    assert_eq!(
        output.status.code(),
        Some(7),
        "{}\n{main}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// Devin on #252: an input's constant and the system's of one name are two
/// things, whichever file comes first; a variable defined after a tentative
/// definition may read a constant; and `sizeof` of a kept constant is its
/// value's size though another unit has a typedef of that name.
#[test]
fn kept_constants_beside_system_names_typedefs_and_tentative_definitions() {
    let other = r#"
typedef long WIDE;
WIDE other_wide(void) {
    return 1;
}
int other_exit(void) {
    return EXIT_SUCCESS;
}
"#;
    let body = r#"
int other_exit(void);
long other_wide(void);
int x;
int x = LIMIT;
int main(void) {
    if (sizeof (WIDE) != sizeof(int) || other_wide() != 1) {
        return 2;
    }
    if (x != 3 || EXIT_SUCCESS != 0) {
        return 3;
    }
    return other_exit();
}
"#;
    let constant = |name: &str, value: &str| uast_rustgen::CConstant {
        name: name.into(),
        value: value.into(),
    };
    let other_constants = [constant("EXIT_SUCCESS", "7")];
    let constants = [constant("LIMIT", "3"), constant("WIDE", "5")];
    let other_tree = parse(other);
    let tree = parse(body);
    for first in [false, true] {
        let main_file = CSource {
            path: "main.c",
            source: body,
            tree: &tree,
            constants: &constants,
        };
        let other_file = CSource {
            path: "other.c",
            source: other,
            tree: &other_tree,
            constants: &other_constants,
        };
        let mut files = if first {
            vec![other_file, main_file]
        } else {
            vec![main_file, other_file]
        };
        let options = uast_rustgen::COptions {
            externs_from_use: true,
            separate_units: false,
        };
        let files = uast_rustgen::compile_c_set_crate_with(files.as_mut_slice(), "kept", &options)
            .and_then(|k| uast_rustgen::render_crate(&k.tree()?))
            .unwrap();
        let main = &files.iter().find(|(p, _)| p == "src/main.rs").unwrap().1;
        assert!(main.contains("libc :: EXIT_SUCCESS"), "{main}");
        let dir = scratch(if first {
            "kept_beside_1"
        } else {
            "kept_beside_2"
        });
        let rs = dir.join("rs");
        write_crate(&rs, &files);
        let output = cargo_run(&rs.join("Cargo.toml"));
        assert_eq!(
            output.status.code(),
            Some(7),
            "{}\n{main}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

/// A definition two files hold word for word, whose kept constants stand
/// for different values in each, is two definitions, not one repeated
/// (Devin on #252).
#[test]
fn a_definition_repeated_with_other_constant_values_is_not_a_repeat() {
    let source = "int pick(void) { return K; }\n";
    let main = "int pick(void);\nint main(void) { return pick(); }\n";
    let constant = |value: &str| {
        [uast_rustgen::CConstant {
            name: "K".into(),
            value: value.into(),
        }]
    };
    let (one, two) = (constant("1"), constant("2"));
    let tree = parse(source);
    let main_tree = parse(main);
    let mut files = [
        CSource {
            path: "a.c",
            source,
            tree: &tree,
            constants: &one,
        },
        CSource {
            path: "b.c",
            source,
            tree: &tree,
            constants: &two,
        },
        CSource {
            path: "main.c",
            source: main,
            tree: &main_tree,
            constants: &[],
        },
    ];
    let options = uast_rustgen::COptions {
        externs_from_use: true,
        separate_units: false,
    };
    let error = uast_rustgen::compile_c_set_crate_with(files.as_mut_slice(), "kept", &options)
        .map(|_| ())
        .expect_err("two definitions of pick")
        .to_string();
    assert!(error.contains("defined more than once"), "{error}");
}

/// A name Rust keeps for itself or for the prelude's values (`self`,
/// `_`, `Some`, `None`, `Ok`, `Err`) is spelled with `_` after it until
/// no other name of the program is spelled so: beside another variable,
/// field, function or global spelled as the first spelling tried, each
/// is still its own, and the program runs as the C program does.
#[test]
fn a_name_rust_keeps_is_spelled_apart_from_every_name_of_the_program() {
    same_exit_status(
        "kept_names",
        r#"
struct pair { int None; int None_; };
static int Err = 40;
static int Err_ = 2;
int Ok(void) { return 1; }
int Ok_(void) { return 2; }
int main(void) {
    int Some = 3;
    int Some_ = 7;
    int self = 5;
    int self_ = 9;
    int _ = 11;
    int __ = 13;
    struct pair p;
    p.None = 17;
    p.None_ = 19;
    return (Some == 3) + (Some_ == 7) * 2 + (self == 5) * 4 + (self_ == 9) * 8
        + (p.None == 17 && p.None_ == 19) * 16 + (Ok() == 1 && Ok_() == 2) * 32
        + (Err == 40 && Err_ == 2) * 64 + (_ == 11 && __ == 13) * 128;
}
"#,
    );
}

/// A function of the system's whose name Rust spells apart (`Some`, as
/// `Some_`) keeps its own symbol, which the library that defines it
/// exports: the call reaches `Some`, not `Some_`, which the library
/// defines too. A constant of the system's so spelled is taken from
/// `libc` by its own name.
#[test]
fn a_system_function_spelled_apart_keeps_its_symbol() {
    let files = compile_with_externs(&[("c.c", "int main(void) { return None; }\n")], "c").unwrap();
    let main = &files.iter().find(|(p, _)| p == "src/main.rs").unwrap().1;
    assert!(main.contains("pub use libc :: None as None_ ;"), "{main}");

    let dir = scratch("kept_symbol");
    let library = dir.join("names.c");
    fs::write(
        &library,
        "int Some(void) { return 3; }\nint Some_(void) { return 7; }\n",
    )
    .unwrap();
    let object = dir.join("names.o");
    assert!(
        Command::new("cc")
            .args(["-O1", "-fPIC", "-c", "-o"])
            .arg(&object)
            .arg(&library)
            .status()
            .unwrap()
            .success()
    );
    assert!(
        Command::new("ar")
            .arg("rcs")
            .arg(dir.join("libnames.a"))
            .arg(&object)
            .status()
            .unwrap()
            .success()
    );
    let files = compile_with_externs(
        &[("main.c", "int main(void) { return Some(); }\n")],
        "kept_symbol",
    )
    .unwrap();
    let main = &files.iter().find(|(p, _)| p == "src/main.rs").unwrap().1;
    assert!(
        main.contains("# [ link_name = \"Some\" ] pub fn Some_ ( ) -> i32 ;"),
        "{main}"
    );
    let rs = dir.join("rs");
    write_crate(&rs, &files);
    fs::write(
        rs.join("build.rs"),
        format!(
            "fn main() {{ println!(\"cargo:rustc-link-search=native={}\"); println!(\"cargo:rustc-link-lib=static=names\"); }}",
            dir.display()
        ),
    )
    .unwrap();
    let output = cargo_run(&rs.join("Cargo.toml"));
    assert_eq!(
        output.status.code(),
        Some(3),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
