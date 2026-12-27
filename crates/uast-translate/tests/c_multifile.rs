//! Multi-file C and C++ trees lower through the pipeline's merge, and a C
//! library's functions are emitted public.
use uast_core::NullProgress;
use uast_translate::{
    BuildLoaderRegistry, FrontendRegistry, TranslateOptions, TranslateRequest, TranslationOutcome,
    translate,
};

fn translate_tree(name: &str, files: &[(&str, &str)], package: &str) -> TranslationOutcome {
    let base = std::env::temp_dir().join(format!("uast-translate-{name}-{}", std::process::id()));
    let root = base.join("root");
    let output = base.join("out");
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&root).unwrap();
    for (path, text) in files {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let frontends = FrontendRegistry::builtin();
    let loaders = BuildLoaderRegistry::empty();
    let request = TranslateRequest::new(&root, &output, package)
        .with_options(TranslateOptions::default().with_whole_tree(true));
    let outcome = translate(&request, &frontends, &loaders, &NullProgress).expect("translates");
    let _ = std::fs::remove_dir_all(&base);
    outcome
}

/// Compiles generated `main.rs` with `rustc` and returns its exit status.
fn run_main_rs(name: &str, main_rs: &str) -> i32 {
    let dir = std::env::temp_dir().join(format!(
        "uast-translate-multifile-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let source = dir.join("main.rs");
    let binary = dir.join("prog");
    std::fs::write(&source, main_rs).unwrap();
    let built = std::process::Command::new("rustc")
        .arg("--edition=2024")
        .arg(&source)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("rustc runs");
    assert!(
        built.status.success(),
        "rustc failed:\n{}\n--- generated Rust ---\n{main_rs}",
        String::from_utf8_lossy(&built.stderr)
    );
    let run = std::process::Command::new(&binary)
        .output()
        .expect("run generated binary");
    let _ = std::fs::remove_dir_all(&dir);
    run.status.code().expect("exit status")
}

#[test]
fn multi_file_c_units_lower_through_the_merge() {
    let outcome = translate_tree(
        "multi-c",
        &[
            ("lib.h", "int twice(int value);\n"),
            (
                "lib.c",
                "#include \"lib.h\"\nint twice(int value) { return value * 2; }\n",
            ),
            (
                "main.c",
                "#include \"lib.h\"\nint main(void) { return twice(21); }\n",
            ),
        ],
        "multi-c",
    );
    let main_rs = outcome
        .contents("src/main.rs")
        .expect("src/main.rs emitted");
    assert!(main_rs.contains("fn twice"), "{main_rs}");
    assert!(main_rs.contains("fn main"), "{main_rs}");
    assert!(!main_rs.contains("mod sys"), "{main_rs}");
}

#[test]
fn multi_file_cpp_units_lower_through_the_merge() {
    let outcome = translate_tree(
        "multi-cpp",
        &[
            ("lib.hpp", "int twice(int value);\n"),
            (
                "lib.cpp",
                "#include \"lib.hpp\"\nint twice(int value) { return value * 2; }\n",
            ),
            (
                "main.cpp",
                "#include \"lib.hpp\"\nint main() { return twice(21); }\n",
            ),
        ],
        "multi-cpp",
    );
    let main_rs = outcome
        .contents("src/main.rs")
        .expect("src/main.rs emitted");
    assert!(main_rs.contains("fn twice"), "{main_rs}");
    assert!(main_rs.contains("fn main"), "{main_rs}");
    assert!(!main_rs.contains("mod sys"), "{main_rs}");
}

#[test]
fn a_c_library_function_is_emitted_public() {
    let outcome = translate_tree(
        "c-library",
        &[("answer.c", "int answer(void) { return 42; }\n")],
        "c-library",
    );
    let lib_rs = outcome.contents("src/lib.rs").expect("src/lib.rs emitted");
    assert!(lib_rs.contains("pub fn answer"), "{lib_rs}");
}

#[test]
fn cross_file_cpp_overloads_match_by_signature() {
    // The defining unit's overload names follow its own fresh() order, not
    // the caller's: reversed definitions in one unit, and definitions split
    // across two units, must still bind each call to its signature.
    let header = "int pick(int x);\nint pick(double x);\n";
    let main = "#include \"pick.hpp\"\nint main() { return pick(1) + pick(1.5); }\n";
    for (name, files) in [
        (
            "cpp-overloads-one-unit",
            vec![
                ("pick.hpp", header),
                (
                    "lib.cpp",
                    "#include \"pick.hpp\"\nint pick(double x) { return 3; }\nint pick(int x) { return 4; }\n",
                ),
                ("main.cpp", main),
            ],
        ),
        (
            "cpp-overloads-split",
            vec![
                ("pick.hpp", header),
                (
                    "lib_a.cpp",
                    "#include \"pick.hpp\"\nint pick(double x) { return 3; }\n",
                ),
                (
                    "lib_b.cpp",
                    "#include \"pick.hpp\"\nint pick(int x) { return 4; }\n",
                ),
                ("main.cpp", main),
            ],
        ),
    ] {
        let outcome = translate_tree(name, &files, name);
        let main_rs = outcome
            .contents("src/main.rs")
            .expect("src/main.rs emitted");
        assert_eq!(run_main_rs(name, main_rs), 7, "{main_rs}");
    }
}

#[test]
fn cross_file_cpp_pointer_overload_binds_by_const_signature() {
    // `&n` is `const int *`: picking the `int *` overload would return 1,
    // while the matching `const int *` overload returns 2.
    let outcome = translate_tree(
        "cpp-pointer-overload",
        &[
            ("pick.hpp", "int pick(int *p);\nint pick(const int *p);\n"),
            (
                "lib.cpp",
                "#include \"pick.hpp\"\nint pick(int *p) { return 1; }\nint pick(const int *p) { return 2; }\n",
            ),
            (
                "main.cpp",
                "#include \"pick.hpp\"\nint main() { const int n = 0; return pick(&n); }\n",
            ),
        ],
        "cpp-pointer-overload",
    );
    let main_rs = outcome
        .contents("src/main.rs")
        .expect("src/main.rs emitted");
    assert_eq!(run_main_rs("cpp-pointer-overload", main_rs), 2, "{main_rs}");
}

#[test]
fn multi_file_c_shared_extern_global_lowers_and_runs() {
    let outcome = translate_tree(
        "c-global",
        &[
            ("total.h", "extern int total;\nint add(int x);\n"),
            (
                "lib.c",
                "#include \"total.h\"\nint total = 5;\nint add(int x) { return total + x; }\n",
            ),
            (
                "main.c",
                "#include \"total.h\"\nint main(void) { total += 1; return total + add(2); }\n",
            ),
        ],
        "c-global",
    );
    let main_rs = outcome
        .contents("src/main.rs")
        .expect("src/main.rs emitted");
    assert_eq!(run_main_rs("c-global", main_rs), 14, "{main_rs}");
}
