//! Builds compiled programs with cargo and checks what they print against
//! Python's output for the same program. Needs `num-bigint` in the local
//! cargo cache (it is a workspace dependency), so it runs offline.

use std::path::Path;
use std::process::Command;

fn num(text: &str) -> String {
    format!("(Literal kind=\"number\" text=\"{text}\")")
}

fn string(text: &str) -> String {
    format!("(Literal kind=\"string\" text=\"'{text}'\")")
}

fn name(n: &str) -> String {
    format!("(Name identifier=\"{n}\")")
}

fn op(role: &str, operands: &[String]) -> String {
    format!("(Group role=\"{role}\" {})", operands.join(" "))
}

fn call(function: &str, arguments: &[String]) -> String {
    let arguments: Vec<String> = arguments
        .iter()
        .map(|a| format!("(Argument {a})"))
        .collect();
    format!("(Call {} {})", name(function), arguments.join(" "))
}

fn print(arguments: &[String]) -> String {
    format!("(ExpressionStatement {})", call("print", arguments))
}

fn ret(value: &str) -> String {
    format!("(Return {value})")
}

fn run(name: &str, notation: &str) -> String {
    let (program, output) = build_and_run(name, notation);
    assert!(
        output.status.success(),
        "generated program failed:\n{}\n{}",
        String::from_utf8_lossy(&output.stderr),
        program.main_rs
    );
    String::from_utf8(output.stdout).expect("utf-8 output")
}

fn build_and_run(name: &str, notation: &str) -> (uast_rustgen::RustProgram, std::process::Output) {
    let program = uast_rustgen::compile_notation(notation).expect("compiles");
    let scratch = Path::new(env!("CARGO_TARGET_TMPDIR")).join("uast-rustgen-run");
    let package = scratch.join(name);
    std::fs::create_dir_all(package.join("src")).expect("creates the package");
    // Under this repository's target directory, so detach it from the workspace.
    let manifest = format!("{}\n[workspace]\n", program.cargo_toml(name));
    std::fs::write(package.join("Cargo.toml"), manifest).expect("writes");
    std::fs::write(package.join("src/main.rs"), &program.main_rs).expect("writes");
    let output = Command::new(env!("CARGO"))
        .args(["run", "--quiet", "--offline", "--manifest-path"])
        .arg(package.join("Cargo.toml"))
        .env("CARGO_TARGET_DIR", scratch.join("target"))
        .output()
        .expect("runs cargo");
    (program, output)
}

#[test]
fn compiled_programs_print_what_python_prints() {
    let fact = format!(
        "(FunctionDef name=\"fact\" (Parameter name=\"n\") (Block (If {} (Block {})) {}))",
        op("binop:<=", &[name("n"), num("1")]),
        ret(&num("1")),
        ret(&op(
            "binop:*",
            &[
                name("n"),
                call("fact", &[op("binop:-", &[name("n"), num("1")])])
            ]
        )),
    );
    let sign = format!(
        "(FunctionDef name=\"sign\" (Parameter name=\"x\") (Block (If {} (Block {}) (If {} (Block {}) (Block {})))))",
        op("binop:<", &[name("x"), num("0")]),
        ret(&string("neg")),
        op("binop:==", &[name("x"), num("0")]),
        ret(&string("zero")),
        ret(&string("pos")),
    );
    let division: Vec<String> = [("7", "2"), ("-7", "2"), ("7", "-2"), ("-7", "-2")]
        .into_iter()
        .flat_map(|(a, b)| {
            let operand = |v: &str| match v.strip_prefix('-') {
                Some(v) => op("unop:-", &[num(v)]),
                None => num(v),
            };
            vec![
                ("binop://", operand(a), operand(b)),
                ("binop:%", operand(a), operand(b)),
            ]
        })
        .map(|(role, a, b)| op(role, &[a, b]))
        .collect();
    let (quotients, remainders): (Vec<_>, Vec<_>) = division
        .into_iter()
        .enumerate()
        .partition(|(i, _)| i % 2 == 0);
    let division: Vec<String> = quotients
        .into_iter()
        .chain(remainders)
        .map(|(_, e)| e)
        .collect();
    let floats: Vec<String> = [
        num("0.1"),
        num("100.0"),
        num("1e16"),
        num("1e-05"),
        num("0.0001"),
        op("unop:-", &[num("0.0")]),
        num("123456789.125"),
        num("2.5e-300"),
        num("1e22"),
        op("binop:+", &[num("0.1"), num("0.2")]),
    ]
    .into_iter()
    .map(|f| print(&[f]))
    .collect();
    let body = [
        fact,
        sign,
        print(&[
            call("fact", &[num("25")]),
            op(
                "binop:+",
                &[num("123456789012345678901234567890"), num("1")],
            ),
        ]),
        print(&division),
        floats.join(" "),
        print(&[
            op("binop:+", &[string("ab"), string("c")]),
            op("binop:<", &[string("a"), string("b")]),
            call("sign", &[op("unop:-", &[num("3")])]),
            call("sign", &[num("0")]),
            call("sign", &[num("5")]),
            "(Literal kind=\"none\")".into(),
            op(
                "binop:and",
                &[
                    "(Literal kind=\"boolean\" text=\"True\")".into(),
                    "(Literal kind=\"boolean\" text=\"False\")".into(),
                ],
            ),
            op(
                "unop:not",
                &["(Literal kind=\"boolean\" text=\"False\")".into()],
            ),
        ]),
        print(&[]),
    ];
    let notation = format!(
        "(Root language=\"code:python\" (Module {}))",
        body.join(" ")
    );
    let expected = "\
15511210043330985984000000 123456789012345678901234567891
3 -4 -4 3 1 1 -1 -1
0.1
100.0
1e+16
1e-05
0.0001
-0.0
123456789.125
2.5e-300
1e+22
0.30000000000000004
abc True neg zero pos None False True

";
    assert_eq!(run("semantics", &notation), expected);
}

#[test]
fn the_example_program_runs() {
    let output = run("fib", include_str!("../examples/fib.uast"));
    assert_eq!(
        output,
        "fib(100) = 354224848179261915075\nodd 0.3333333333333333 -4 False\n"
    );
}

#[test]
fn integer_division_by_zero_fails_at_run_time() {
    let notation = format!(
        "(Root language=\"code:python\" (Module {}))",
        print(&[op("binop://", &[num("1"), num("0")])])
    );
    let (_, output) = build_and_run("divide_by_zero", &notation);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("integer division or modulo by zero"));
}
