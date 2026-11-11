fn main() {
    let path = std::env::args().nth(1).unwrap();
    let source = std::fs::read_to_string(path).unwrap();
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&tree_sitter_python::LANGUAGE.into())
        .unwrap();
    let tree = parser.parse(&source, None).unwrap();
    let mut cursor = tree.root_node().walk();
    let mut depth = 0;
    loop {
        let n = cursor.node();
        let field = cursor.field_name().unwrap_or("");
        let text = if n.child_count() == 0 {
            &source[n.byte_range()]
        } else {
            ""
        };
        println!(
            "{}{}{} {}{:?}",
            "  ".repeat(depth),
            if field.is_empty() {
                String::new()
            } else {
                format!("{field}: ")
            },
            n.kind(),
            if n.is_named() { "" } else { "(anon) " },
            text
        );
        if cursor.goto_first_child() {
            depth += 1;
            continue;
        }
        loop {
            if cursor.goto_next_sibling() {
                break;
            }
            if !cursor.goto_parent() {
                return;
            }
            depth -= 1;
        }
    }
}
