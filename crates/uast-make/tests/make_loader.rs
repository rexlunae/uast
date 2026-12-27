use std::path::{Path, PathBuf};
use uast_build::{BuildLoader, BuildSelection, BuildSystem, TargetKind};
use uast_core::NullProgress;
use uast_make::MakeLoader;

fn temp_dir(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("uast-make-{name}-{}", std::process::id()))
}

fn write(root: &Path, relative: &str, contents: &str) {
    let path = root.join(relative);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, contents).unwrap();
}

#[test]
fn declarative_makefile_builds_an_executable_from_pattern_rules() {
    let root = temp_dir("declarative");
    let _ = std::fs::remove_dir_all(&root);
    write(
        &root,
        "Makefile",
        "CC ?= cc\n\
CFLAGS = -Wall -Iinclude -DAPP=1\n\
SOURCES = main.c lib.c\n\
OBJECTS = $(SOURCES:.c=.o)\n\
\n\
app: $(OBJECTS)\n\
\t$(CC) $(CFLAGS) -o $@ $^\n\
\n\
%.o: %.c\n\
\t$(CC) $(CFLAGS) -c $< -o $@\n\
\n\
clean:\n\
\trm -f $(OBJECTS) app\n",
    );
    write(&root, "main.c", "int main(void) { return 0; }\n");
    write(&root, "lib.c", "int lib(void) { return 1; }\n");

    let loader = MakeLoader::new();
    assert!(loader.detect_root(&root));
    assert!(!loader.detect_root(Path::new("/definitely/not/a/make/root")));
    assert_eq!(loader.system(), BuildSystem::Make);

    let graph = loader
        .load(&root, &BuildSelection::default(), &NullProgress)
        .expect("declarative Makefile loads");
    assert_eq!(graph.system, BuildSystem::Make);
    assert_eq!(graph.default_targets, ["//:app"]);

    let app = &graph.targets["//:app"];
    assert_eq!(app.kind, TargetKind::Executable);
    assert_eq!(app.sources, ["main.c", "lib.c"]);
    assert_eq!(app.include_dirs, ["include"]);
    assert_eq!(app.defines, ["APP=1"]);
    assert!(
        app.cflags.iter().any(|flag| flag == "-Wall"),
        "{:?}",
        app.cflags
    );
    assert_eq!(app.outputs, ["app"]);
    assert!(!graph.targets.contains_key("//:clean"));
    assert!(!graph.targets.contains_key("//:main.o"));

    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_static_archive_target_is_a_dependency() {
    let root = temp_dir("archive");
    let _ = std::fs::remove_dir_all(&root);
    write(
        &root,
        "Makefile",
        "libfoo.a: foo.o\n\
\tar rcs $@ $^\n\
\n\
app: main.o libfoo.a\n\
\t$(CC) -o $@ $^\n",
    );
    write(&root, "foo.c", "int foo(void) { return 2; }\n");
    write(&root, "main.c", "int main(void) { return 0; }\n");

    let loader = MakeLoader::new();
    let graph = loader
        .load(&root, &BuildSelection::default(), &NullProgress)
        .expect("Makefile with an archive loads");

    let library = &graph.targets["//:libfoo.a"];
    assert_eq!(library.kind, TargetKind::StaticLibrary);
    assert_eq!(library.sources, ["foo.c"]);
    assert_eq!(library.outputs, ["libfoo.a"]);

    let app = &graph.targets["//:app"];
    assert_eq!(app.kind, TargetKind::Executable);
    assert_eq!(app.sources, ["main.c"]);
    assert_eq!(app.deps, ["//:libfoo.a"]);
    assert_eq!(app.outputs, ["app"]);

    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn opaque_shell_recipes_are_refused_with_a_diagnosis() {
    let root = temp_dir("opaque-recipe");
    let _ = std::fs::remove_dir_all(&root);
    write(&root, "Makefile", "all:\n\t./generate.sh > generated.c\n");
    let loader = MakeLoader::new();
    let error = loader
        .load(&root, &BuildSelection::default(), &NullProgress)
        .expect_err("an opaque shell recipe must be refused");
    let text = error.to_string();
    assert!(text.contains("opaque shell recipe"), "{text}");
    assert!(text.contains("Makefile"), "{text}");
    assert!(text.contains("generate.sh"), "{text}");
    std::fs::remove_dir_all(&root).unwrap();

    let shell_root = temp_dir("opaque-shell-var");
    let _ = std::fs::remove_dir_all(&shell_root);
    write(
        &shell_root,
        "Makefile",
        "SOURCES = $(shell find . -name '*.c')\nall:\n\t$(CC) $(SOURCES) -o app\n",
    );
    let error = loader
        .load(&shell_root, &BuildSelection::default(), &NullProgress)
        .expect_err("$(shell ...) must be refused");
    let text = error.to_string();
    assert!(text.contains("opaque"), "{text}");
    assert!(text.contains("shell"), "{text}");
    std::fs::remove_dir_all(&shell_root).unwrap();
}

#[test]
fn compile_commands_enriches_a_make_target_and_refuses_in_tree_compilers() {
    let root = temp_dir("compile-commands");
    let _ = std::fs::remove_dir_all(&root);
    write(&root, "main.c", "int main(void) { return 0; }\n");
    write(
        &root,
        "build/compile_commands.json",
        &format!(
            r#"[{{"directory": "{root}/build", "file": "../main.c",
                 "arguments": ["/usr/bin/cc", "-DFOO=1", "-I../include", "-Wall",
                               "-c", "../main.c", "-o", "main.o"],
                 "output": "main.o"}}]"#,
            root = root.display()
        ),
    );

    let loader = MakeLoader::new();
    assert!(loader.detect_root(&root));
    let graph = loader
        .load(&root, &BuildSelection::default(), &NullProgress)
        .expect("compile_commands-only Make project loads");
    let target = &graph.targets["//:compile_commands"];
    assert_eq!(target.kind, TargetKind::SourceSet);
    assert_eq!(target.sources, ["main.c"]);
    assert_eq!(target.defines, ["FOO=1"]);
    assert_eq!(target.include_dirs, ["include"]);
    assert_eq!(target.cflags, ["-Wall"]);
    std::fs::remove_dir_all(&root).unwrap();

    let evil = temp_dir("evil-compiler");
    let _ = std::fs::remove_dir_all(&evil);
    write(&evil, "Makefile", "all:\n\tcc -o app main.c\n");
    write(&evil, "main.c", "");
    write(&evil, "tools/evil-cc", "#!/bin/sh\n");
    write(
        &evil,
        "compile_commands.json",
        &format!(
            r#"[{{"directory": "{root}", "file": "main.c",
                 "arguments": ["{root}/tools/evil-cc", "-c", "main.c", "-o", "main.o"]}}]"#,
            root = evil.display()
        ),
    );
    let error = loader
        .load(&evil, &BuildSelection::default(), &NullProgress)
        .expect_err("a compiler inside the tree must be refused");
    assert!(error.message().contains("inside the tree"), "{error}");
    assert!(error.message().contains("evil-cc"), "{error}");
    std::fs::remove_dir_all(&evil).unwrap();
}
