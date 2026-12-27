//! Multi-file C and C++ trees lower through the pipeline's merge, and a C
//! library's functions are emitted public.
use uast_core::NullProgress;
use uast_translate::{
    BuildLoaderRegistry, CxxFrontend, FileContext, Frontend, FrontendInput, FrontendRegistry,
    TranslateOptions, TranslateRequest, TranslationOutcome, translate,
};

fn translate_tree_result(
    name: &str,
    files: &[(&str, &str)],
    package: &str,
) -> Result<TranslationOutcome, String> {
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
    let outcome =
        translate(&request, &frontends, &loaders, &NullProgress).map_err(|e| e.to_string());
    let _ = std::fs::remove_dir_all(&base);
    outcome
}

fn translate_tree(name: &str, files: &[(&str, &str)], package: &str) -> TranslationOutcome {
    translate_tree_result(name, files, package).expect("translates")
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
fn a_cpp_library_lowers_when_its_path_begins_with_dot_slash() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let source = "int answer() { return 42; }\n";
    std::fs::write(root.join("lib.cpp"), source).unwrap();
    let context = FileContext::whole_tree(root);
    let options = TranslateOptions::default();
    let input = FrontendInput::new(
        std::path::Path::new("./lib.cpp"),
        source,
        &context,
        &options,
    );
    let unit = CxxFrontend
        .lower(&input, &NullProgress)
        .expect("a ./lib.cpp library lowers");
    assert!(unit.entry.is_none(), "a library has no entry");
    assert!(unit.exported.contains("answer"), "{:?}", unit.exported);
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
fn a_static_prototype_keeps_a_later_definition_internal_across_units() {
    let outcome = translate_tree(
        "c-static-prototype",
        &[
            (
                "a.c",
                "static int h(int);\nint h(int x) { return x + 10; }\nint a(void) { return h(1); }\n",
            ),
            (
                "b.c",
                "static int h(int);\nint h(int x) { return x + 20; }\nint b(void) { return h(2); }\n",
            ),
            (
                "main.c",
                "int a(void);\nint b(void);\nint main(void) { return a() + b(); }\n",
            ),
        ],
        "c-static-prototype",
    );
    let main_rs = outcome
        .contents("src/main.rs")
        .expect("src/main.rs emitted");
    assert_eq!(run_main_rs("c-static-prototype", main_rs), 33, "{main_rs}");
}

#[test]
fn an_undefined_cpp_linkage_call_is_refused_after_the_merge() {
    let error = translate_tree_result(
        "cpp-undefined",
        &[
            ("only.hpp", "int missing(int x);\n"),
            (
                "main.cpp",
                "#include \"only.hpp\"\nint main() { return missing(1); }\n",
            ),
        ],
        "cpp-undefined",
    )
    .expect_err("an undefined C++-linkage call must be refused");
    assert!(error.contains("missing"), "{error}");
    assert!(error.contains("C++ linkage"), "{error}");
}

#[test]
fn declared_c_linkage_and_asm_label_cpp_functions_still_emit_extern_c() {
    let outcome = translate_tree(
        "cpp-host-declarations",
        &[(
            "main.cpp",
            "extern \"C\" int host_c(int x);\n\
             extern int host_asm(int x) asm(\"host_asm_symbol\");\n\
             int main() { return host_c(1) + host_asm(2); }\n",
        )],
        "cpp-host-declarations",
    );
    let main_rs = outcome
        .contents("src/main.rs")
        .expect("src/main.rs emitted");
    assert!(main_rs.contains("unsafe extern \"C\""), "{main_rs}");
    assert!(main_rs.contains("fn host_c"), "{main_rs}");
    assert!(main_rs.contains("fn host_asm_symbol"), "{main_rs}");
}

#[test]
fn cross_file_c_linkage_definition_still_matches_its_declaration() {
    let outcome = translate_tree(
        "cpp-cross-file-extern-c",
        &[
            (
                "lib.cpp",
                "extern \"C\" int c_square(int x) { return x * x; }\n",
            ),
            (
                "main.cpp",
                "extern \"C\" int c_square(int x);\nint main() { return c_square(3); }\n",
            ),
        ],
        "cpp-cross-file-extern-c",
    );
    let main_rs = outcome
        .contents("src/main.rs")
        .expect("src/main.rs emitted");
    assert_eq!(
        run_main_rs("cpp-cross-file-extern-c", main_rs),
        9,
        "{main_rs}"
    );
    assert!(!main_rs.contains("mod sys"), "{main_rs}");
}

#[test]
fn an_undefined_extern_c_global_is_refused_not_emitted_as_libc() {
    let error = translate_tree_result(
        "c-undefined-extern-global",
        &[(
            "main.c",
            "extern int ext_lib_global;\n\
             int main(void) { ext_lib_global += 1; return ext_lib_global; }\n",
        )],
        "c-undefined-extern-global",
    )
    .expect_err("an extern global defined in no translated unit must be refused");
    assert!(error.contains("ext_lib_global"), "{error}");
    assert!(!error.contains("pub use libc"), "{error}");
}

#[test]
fn mixed_c_and_cpp_units_link_across_languages_in_both_orders() {
    let c_main_declaring_cpp = (
        "a_main.c",
        "int both(int value);\nint main(void) { return both(21); }\n",
    );
    let cpp_defining = (
        "z_lib.cpp",
        "extern \"C\" int both(int value) { return value * 2; }\n",
    );
    let cpp_main_declaring_c = (
        "a_main.cpp",
        "extern \"C\" int from_c(int value);\nint main() { return from_c(21); }\n",
    );
    let c_defining = ("z_lib.c", "int from_c(int value) { return value * 2; }\n");
    let cpp_add_main = (
        "a_main.cpp",
        "int cpp_add(int a, int b);\nextern \"C\" int c_double(int value);\n\
         int main() { return cpp_add(c_double(10), 22); }\n",
    );
    let cpp_add_defining = ("z_add.cpp", "int cpp_add(int a, int b) { return a + b; }\n");
    let c_double_defining = (
        "m_double.c",
        "int c_double(int value) { return value * 2; }\n",
    );
    let cpp_add_defining_first = ("a_add.cpp", "int cpp_add(int a, int b) { return a + b; }\n");
    let cpp_add_main_late = (
        "z_main.cpp",
        "int cpp_add(int a, int b);\nextern \"C\" int c_double(int value);\n\
         int main() { return cpp_add(c_double(10), 22); }\n",
    );
    let cases: [(&str, Vec<(&str, &str)>); 6] = [
        (
            "mixed-cpp-definition-after-c-declaration",
            vec![c_main_declaring_cpp, cpp_defining],
        ),
        (
            "mixed-cpp-definition-before-c-declaration",
            vec![cpp_defining, c_main_declaring_cpp],
        ),
        (
            "mixed-c-definition-after-cpp-declaration",
            vec![cpp_main_declaring_c, c_defining],
        ),
        (
            "mixed-c-definition-before-cpp-declaration",
            vec![c_defining, cpp_main_declaring_c],
        ),
        (
            "mixed-cpp-declaration-before-cpp-definition",
            vec![cpp_add_main, c_double_defining, cpp_add_defining],
        ),
        (
            "mixed-cpp-definition-before-cpp-declaration",
            vec![cpp_add_defining_first, c_double_defining, cpp_add_main_late],
        ),
    ];
    for (name, files) in cases {
        let outcome = translate_tree(name, &files, name);
        let main_rs = outcome
            .contents("src/main.rs")
            .expect("src/main.rs emitted");
        assert_eq!(run_main_rs(name, main_rs), 42, "{name}: {main_rs}");
    }
}

#[test]
fn a_redeclaration_outside_extern_c_links_to_a_c_definition() {
    let outcome = translate_tree(
        "cpp-redeclaration-c-definition",
        &[
            (
                "main.cpp",
                "extern \"C\" int f(int);\nint f(int x = 5);\nint main() { return f(); }\n",
            ),
            ("lib.c", "int f(int x) { return x + 10; }\n"),
        ],
        "cpp-redeclaration-c-definition",
    );
    let main_rs = outcome
        .contents("src/main.rs")
        .expect("src/main.rs emitted");
    assert_eq!(
        run_main_rs("cpp-redeclaration-c-definition", main_rs),
        15,
        "{main_rs}"
    );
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
