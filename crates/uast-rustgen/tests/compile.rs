use uast_rustgen::{Error, compile, compile_json, compile_notation};

const FIB: &str = include_str!("../examples/fib.uast");

/// Wraps statements in a Python module tree.
fn module(items: &str) -> String {
    format!("(Root language=\"code:python\" (Module {items}))")
}

fn print(argument: &str) -> String {
    format!("(ExpressionStatement (Call (Name identifier=\"print\") (Argument {argument})))")
}

fn int(text: &str) -> String {
    format!("(Literal kind=\"number\" text=\"{text}\")")
}

fn unsupported(notation: &str) -> String {
    match compile_notation(notation) {
        Err(Error::Unsupported { message, .. }) => message,
        other => panic!("expected an unsupported-node error, got {other:?}"),
    }
}

#[test]
fn compiles_functions_and_infers_their_types_from_calls() {
    let program = compile_notation(FIB).expect("compiles");
    let rust = &program.main_rs;
    assert!(program.needs_bigint);
    assert!(rust.contains("pub fn fib(mut n: ::num_bigint::BigInt) -> ::num_bigint::BigInt {"));
    assert!(
        rust.contains("pub fn describe(mut x: ::num_bigint::BigInt) -> ::std::string::String {")
    );
    assert!(rust.contains("fn main() {"));
    assert!(program.cargo_toml("fib").contains("num-bigint"));
}

#[test]
fn json_trees_compile_against_their_source() {
    let uast = uast_chumsky::ChumskyParser::parse(FIB).expect("parses");
    let json = serde_json::to_string(&uast).expect("serializes");
    assert_eq!(
        compile_json(&json, FIB).expect("compiles"),
        compile(&uast, FIB).expect("compiles")
    );
}

#[test]
fn literal_text_comes_from_the_source_when_not_an_attribute() {
    let notation = module(&print("(Literal kind=\"number\")"));
    // The literal's span covers `(Literal kind="number")`, not a number.
    assert!(compile_notation(&notation).is_err());
    let uast = uast_chumsky::ChumskyParser::parse(&notation).expect("parses");
    assert!(matches!(compile(&uast, ""), Err(Error::Input(_))));
}

#[test]
fn programs_without_integers_need_no_crates() {
    let program = compile_notation(&module(&print("(Literal kind=\"string\" text=\"'hi'\")")))
        .expect("compiles");
    assert!(!program.needs_bigint);
    assert!(!program.cargo_toml("hi").contains("num-bigint"));
}

#[test]
fn rejects_constructs_without_an_exact_translation() {
    let cases = [
        ("(ClassDef name=\"C\" (Block))", "ClassDef"),
        ("(Import module=\"os\" kind=\"module\")", "Import"),
        (
            "(Loop kind=\"for\" (Name identifier=\"i\") (Name identifier=\"xs\") (Block))",
            "for loops",
        ),
        (
            "(ExpressionStatement (Group role=\"binop:**\" (Literal kind=\"number\" text=\"2\") (Literal kind=\"number\" text=\"3\")))",
            "\"**\"",
        ),
        ("(ExpressionStatement (Group role=\"lambda\"))", "lambda"),
        (
            "(ExpressionStatement (Literal kind=\"number\" text=\"1j\"))",
            "complex",
        ),
        (
            "(ExpressionStatement (Literal kind=\"string\" text=\"f'{x}'\"))",
            "formatted",
        ),
        (
            "(FunctionDef name=\"f\" (Parameter name=\"x\" default=\"1\") (Block))",
            "default value",
        ),
        (
            "(FunctionDef name=\"f\" (Parameter name=\"xs\" kind=\"vararg\") (Block))",
            "vararg",
        ),
        (
            "(FunctionDef name=\"f\" (Decorator (Name identifier=\"d\")) (Block))",
            "decorators",
        ),
        (
            "(ExpressionStatement (Call (Name identifier=\"print\") (Argument keyword=\"end\" (Literal kind=\"string\" text=\"''\"))))",
            "keyword argument",
        ),
        (
            "(Assignment (Name identifier=\"self\") (Literal kind=\"number\" text=\"1\"))",
            "self",
        ),
    ];
    for (item, expected) in cases {
        let message = unsupported(&module(item));
        assert!(message.contains(expected), "{item}: {message}");
    }
}

#[test]
fn rejects_holes_error_regions_and_non_code_envelopes() {
    assert!(matches!(
        compile_notation(&module("(ExpressionStatement _)")),
        Err(Error::Malformed(_))
    ));
    assert!(unsupported(&module("(Error \"???\")")).contains("Error node"));
    assert!(matches!(
        compile_notation("\"just text\""),
        Err(Error::Input(_))
    ));
    let json = "(Root language=\"code:json\" (Object))";
    assert!(unsupported(json).contains("Module"));
}

#[test]
fn rejects_programs_that_do_not_type_check() {
    let mixed = module(&print(&format!(
        "(Group role=\"binop:+\" {} (Literal kind=\"string\" text=\"'a'\"))",
        int("1")
    )));
    assert!(matches!(compile_notation(&mixed), Err(Error::Semantic(_))));
    // Integer `/` would need a conversion the IR does not have.
    let divide = module(&print(&format!(
        "(Group role=\"binop:/\" {} {})",
        int("1"),
        int("2")
    )));
    assert!(matches!(compile_notation(&divide), Err(Error::Semantic(_))));
}

#[test]
fn a_name_bound_only_inside_a_closed_block_is_an_error() {
    let notation = module(&format!(
        "(If (Literal kind=\"boolean\" text=\"True\") (Block (Assignment (Name identifier=\"x\") {}))) {}",
        int("1"),
        print("(Name identifier=\"x\")")
    ));
    assert!(matches!(
        compile_notation(&notation),
        Err(Error::Semantic(_))
    ));
}

#[test]
fn an_uncalled_function_needs_stated_types() {
    let untyped = module(
        "(FunctionDef name=\"id\" (Parameter name=\"x\") (Block (Return (Name identifier=\"x\"))))",
    );
    assert!(unsupported(&untyped).contains("cannot determine the type of parameter"));
    let typed = module(
        "(FunctionDef name=\"id\" returns=\"float\" (Parameter name=\"x\" type=\"float\") (Block (Return (Name identifier=\"x\"))))",
    );
    let program = compile_notation(&typed).expect("compiles");
    assert!(program.main_rs.contains("pub fn id(mut x: f64) -> f64 {"));
}

#[test]
fn print_is_a_statement_not_a_value() {
    let notation =
        module("(Assignment (Name identifier=\"x\") (Call (Name identifier=\"print\")))");
    assert!(unsupported(&notation).contains("print"));
}

#[test]
fn rust_keywords_become_raw_identifiers() {
    let notation = module(&format!(
        "(Assignment (Name identifier=\"match\") {}) {}",
        int("1"),
        print("(Name identifier=\"match\")")
    ));
    let program = compile_notation(&notation).expect("compiles");
    assert!(
        program
            .main_rs
            .contains("let mut r#match: ::num_bigint::BigInt")
    );
}
