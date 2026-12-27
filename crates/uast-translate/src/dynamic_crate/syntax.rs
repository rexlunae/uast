use uast_rustgen::RustSyntax as S;

pub(crate) fn tok(text: &str) -> S {
    S::token(text)
}

pub(crate) fn id(name: &str) -> S {
    S::leaf("identifier", name)
}

pub(crate) fn scoped(path: &[&str]) -> S {
    let mut node = id(path[0]);
    for part in &path[1..] {
        node = S::node(
            "scoped_identifier",
            vec![node.at("path"), tok("::"), id(part).at("name")],
        );
    }
    node
}

pub(crate) fn string_literal(text: &str) -> S {
    let mut children = vec![tok("\"")];
    let mut run = String::new();
    for character in text.chars() {
        let plain = matches!(character, ' '..='~') && character != '"' && character != '\\';
        if plain {
            run.push(character);
        } else {
            if !run.is_empty() {
                children.push(S::leaf("string_content", std::mem::take(&mut run)));
            }
            let escape = match character {
                '"' => "\\\"".to_string(),
                '\\' => "\\\\".to_string(),
                '\n' => "\\n".to_string(),
                '\r' => "\\r".to_string(),
                '\t' => "\\t".to_string(),
                other => format!("\\u{{{:x}}}", u32::from(other)),
            };
            children.push(S::leaf("escape_sequence", escape));
        }
    }
    if !run.is_empty() {
        children.push(S::leaf("string_content", run));
    }
    children.push(tok("\""));
    S::node("string_literal", children)
}

pub(crate) fn arguments(args: Vec<S>) -> S {
    let mut children = vec![tok("(")];
    for (at, arg) in args.into_iter().enumerate() {
        if at > 0 {
            children.push(tok(","));
        }
        children.push(arg);
    }
    children.push(tok(")"));
    S::node("arguments", children).at("arguments")
}

pub(crate) fn call(function: S, args: Vec<S>) -> S {
    S::node(
        "call_expression",
        vec![function.at("function"), arguments(args)],
    )
}

pub(crate) fn method(receiver: S, name: &str, args: Vec<S>) -> S {
    let field = S::node(
        "field_expression",
        vec![
            receiver.at("value"),
            tok("."),
            S::leaf("field_identifier", name).at("field"),
        ],
    );
    call(field, args)
}

pub(crate) fn let_mut(name: &str, value: S) -> S {
    S::node(
        "let_declaration",
        vec![
            tok("let"),
            S::leaf("mutable_specifier", "mut"),
            id(name).at("pattern"),
            tok("="),
            value.at("value"),
            tok(";"),
        ],
    )
}

pub(crate) fn block(statements: Vec<S>) -> S {
    let mut children = vec![tok("{")];
    children.extend(statements);
    children.push(tok("}"));
    S::node("block", children)
}

pub(crate) fn statement(expression: S) -> S {
    let block_like = matches!(
        expression.kind.as_str(),
        "if_expression"
            | "while_expression"
            | "for_expression"
            | "match_expression"
            | "unsafe_block"
            | "block"
            | "loop_expression"
    );
    if block_like {
        S::node("expression_statement", vec![expression])
    } else {
        S::node("expression_statement", vec![expression, tok(";")])
    }
}
