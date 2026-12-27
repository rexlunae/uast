use crate::{StaticProgram, TypeScriptLowerError, TypeScriptParser, lower_static};
use uast_semantic::{Pattern, Statement};

fn lower(source: &str) -> Result<StaticProgram, TypeScriptLowerError> {
    let ast = TypeScriptParser::parse(source).expect("source parses");
    lower_static(&ast, source)
}

#[test]
fn exported_variable_and_class_declarations_are_refused_with_location() {
    for source in [
        "export const answer: number = 1.0;\n",
        "export let count: number = 0.0;\n",
        "export class Box {}\n",
    ] {
        let error = lower(source).expect_err("exported declaration is refused");
        assert_eq!(error.construct(), "export declaration", "{source}");
        assert_eq!(error.line(), 1, "{source}: {error}");
        assert!(error.column() >= 1, "{source}: {error}");
        assert!(
            error.message().contains("not statically lowered"),
            "{source}: {error}"
        );
    }
}

#[test]
fn switch_fallthrough_is_refused_with_location() {
    let source = r#"export type Figure =
  | { kind: "circle"; radius: number }
  | { kind: "square"; side: number };

export function area(fig: Figure): number {
  let result: number = 0.0;
  switch (fig.kind) {
    case "circle":
      result = fig.radius;
    case "square":
      return fig.side;
    default:
      return result;
  }
}
"#;
    let error = lower(source).expect_err("fallthrough is refused");
    assert_eq!(error.construct(), "switch case");
    assert!(error.message().contains("falls through"), "{error}");
    assert_eq!(error.line(), 8, "{error}");
    assert!(error.column() >= 1, "{error}");
}

#[test]
fn switch_default_is_matched_after_case_arms() {
    let source = r#"export type Figure =
  | { kind: "circle"; radius: number }
  | { kind: "square"; side: number };

export function area(fig: Figure): number {
  switch (fig.kind) {
    default:
      return 0.0;
    case "circle":
      return 3.0 * fig.radius * fig.radius;
    case "square":
      return fig.side * fig.side;
  }
}
"#;
    let program = lower(source).expect("switch with default first lowers");
    let area = program
        .program
        .functions
        .iter()
        .find(|function| function.name == "area")
        .expect("area function");
    let Some(Statement::Match { arms, .. }) = area
        .body
        .iter()
        .find(|statement| matches!(statement, Statement::Match { .. }))
    else {
        panic!("area has no match statement: {:?}", area.body);
    };
    assert_eq!(arms.len(), 3);
    assert!(matches!(&arms[0].pattern, Pattern::Variant { variant, .. } if variant == "circle"));
    assert!(matches!(&arms[1].pattern, Pattern::Variant { variant, .. } if variant == "square"));
    assert!(matches!(arms[2].pattern, Pattern::Wildcard));
}
