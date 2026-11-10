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
        .map(|((path, source), tree)| CSource { path, source, tree })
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
    let error = refusal("s.c", "struct p { int x; };\nint f(void) { return 0; }\n");
    assert!(
        error.contains("s.c:1:1: cannot translate a struct"),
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
    let error = refusal("u.c", "int g(int);\nint f(void) { return g(1); }\n");
    assert!(
        error.contains("u.c:2:22: calls `g`, which the input declares but does not define"),
        "{error}"
    );
    let error = refusal("t.c", "int f(int a, int b) { return a && (b ? 1 : 2); }\n");
    assert!(error.contains("t.c:1:36: cannot translate `?:`"), "{error}");
    let error = refusal("x.c", "int f(int a) { int *p = &a; return *p; }\n");
    assert!(
        error.contains("taking the address of a variable"),
        "{error}"
    );
}
