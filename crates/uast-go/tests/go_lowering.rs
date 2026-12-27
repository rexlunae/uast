use uast_go::{lower_source, parse};
use uast_treesitter::leaf_text;

#[test]
fn parse_keeps_every_byte_of_the_source() {
    let source = r#"// comment
package main

import "fmt"

func main() {
	items := []int{1, 2, 3}
	for i, v := range items {
		fmt.Println(i, v)
	}
}
"#;
    let tree = parse(source).expect("parses");
    tree.check().expect("well formed");
    assert_eq!(leaf_text(&tree, source), source);
}

#[test]
fn unsupported_imports_are_located_errors() {
    for (import, needle) in [("unsafe", "unsafe"), ("reflect", "reflect"), ("C", "cgo")] {
        let source = format!("package main\n\nimport \"{import}\"\n\nfunc main() {{}}\n");
        let error = lower_source(&source).expect_err("unsupported import is refused");
        assert_eq!(error.line, 3, "error: {error}");
        assert!(
            error.message.contains(needle),
            "error {error:?} should mention {needle:?}"
        );
    }
}

#[test]
fn generic_functions_are_located_errors() {
    let source = "package main\n\nfunc Identity[T any](value T) T { return value }\n";
    let error = lower_source(source).expect_err("generics are refused");
    assert_eq!(error.line, 3, "error: {error}");
    assert!(
        error.message.contains("generic"),
        "error {error:?} should explain generics"
    );
}

#[test]
fn parses_and_lowers_a_simple_program() {
    let source = r#"package main

import "fmt"

func add(a int, b int) int {
    return a + b
}

func main() {
    x := add(2, 3)
    fmt.Println("sum", x)
}
"#;
    let tree = parse(source).expect("parses into a lossless tree");
    tree.check().expect("well formed tree");
    let program = lower_source(source).expect("lowers");
    assert!(
        program.functions.iter().any(|f| f.name == "__go_main")
            && program.functions.iter().any(|f| f.name == "__go_entry"),
        "functions: {:?}",
        program
            .functions
            .iter()
            .map(|f| f.name.as_str())
            .collect::<Vec<_>>()
    );
}
