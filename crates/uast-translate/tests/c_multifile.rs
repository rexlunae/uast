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
