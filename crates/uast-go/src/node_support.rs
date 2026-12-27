use crate::Error;
use tree_sitter::Node;

/// The source text of `node`.
pub(crate) fn text<'a>(node: Node<'_>, source: &'a str) -> &'a str {
    &source[node.start_byte()..node.end_byte()]
}

/// The named children of `node`, without comments.
pub(crate) fn children(node: Node<'_>) -> Vec<Node<'_>> {
    let mut out = Vec::new();
    let mut cursor = node.walk();
    for (index, child) in node.children(&mut cursor).enumerate() {
        let _ = index;
        if child.is_named() && child.kind() != "comment" {
            out.push(child);
        }
    }
    out
}

/// The children of `node` that carry the field `name`.
pub(crate) fn field_children<'tree>(node: Node<'tree>, name: &str) -> Vec<Node<'tree>> {
    let mut out = Vec::new();
    for index in 0..node.child_count() {
        if node.field_name_for_child(index) == Some(name) {
            out.push(node.child(index).expect("child index is in range"));
        }
    }
    out
}

/// An error located at the start of `node`.
pub(crate) fn error(node: Node<'_>, message: impl Into<String>) -> Error {
    let position = node.start_position();
    Error::located(position.row + 1, position.column + 1, message)
}

/// An error located at the start of `node` with a prefix saying what was
/// unsupported.
pub(crate) fn unsupported(node: Node<'_>, what: &str) -> Error {
    error(node, format!("unsupported construct: {what}"))
}

/// The first child of `node` whose kind is `kind`.
pub(crate) fn child_of_kind<'tree>(node: Node<'tree>, kind: &str) -> Option<Node<'tree>> {
    children(node)
        .into_iter()
        .find(|child| child.kind() == kind)
}
