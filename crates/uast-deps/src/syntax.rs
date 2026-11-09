use crate::{MAX_DEPTH, MAX_NODES, MAX_SOURCE_BYTES};
use anyhow::{Context, Result, bail, ensure};
use tree_sitter::{Node, Parser, Tree};

pub(crate) fn children(node: Node<'_>) -> Vec<Node<'_>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .filter(|child| child.kind() != "comment")
        .collect()
}

pub(crate) fn field<'a>(node: Node<'a>, name: &str) -> Result<Node<'a>> {
    node.child_by_field_name(name)
        .with_context(|| format!("missing {name} on {}", node.kind()))
}

pub(crate) fn text<'a>(node: Node<'_>, source: &'a str) -> &'a str {
    &source[node.byte_range()]
}

pub(crate) fn parse(source: &str) -> Result<Tree> {
    ensure!(
        source.len() <= MAX_SOURCE_BYTES,
        "DEPS expression exceeds source budget"
    );
    let mut parser = Parser::new();
    parser.set_language(&tree_sitter_python::LANGUAGE.into())?;
    let tree = parser.parse(source, None).context("parse DEPS")?;
    ensure!(!tree.root_node().has_error(), "invalid DEPS Python syntax");
    let mut pending = vec![(tree.root_node(), 0)];
    let mut count = 0;
    while let Some((node, depth)) = pending.pop() {
        count += 1;
        ensure!(
            count <= MAX_NODES && depth <= MAX_DEPTH,
            "DEPS syntax exceeds node/depth budget"
        );
        let mut cursor = node.walk();
        pending.extend(node.children(&mut cursor).map(|child| (child, depth + 1)));
    }
    Ok(tree)
}

pub(crate) fn decode(source: &str) -> Result<String> {
    let start = source.find(['\'', '"']).context("invalid string")?;
    let prefix = source[..start].to_ascii_lowercase();
    ensure!(
        ["", "r", "u"].contains(&prefix.as_str()),
        "unsupported DEPS string prefix: {prefix}"
    );
    let quote = source.as_bytes()[start] as char;
    let width = if source[start..].starts_with(&quote.to_string().repeat(3)) {
        3
    } else {
        1
    };
    ensure!(
        source.len() >= start + width * 2,
        "invalid string delimiter"
    );
    let body = source[start + width..source.len() - width]
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    if prefix == "r" {
        return Ok(body);
    }
    let mut chars = body.chars();
    let mut result = String::new();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            result.push(ch);
            continue;
        }
        match chars.next().context("trailing string escape")? {
            '\n' => {}
            '\r' => {
                if chars.clone().next() == Some('\n') {
                    chars.next();
                }
            }
            'n' => result.push('\n'),
            'r' => result.push('\r'),
            't' => result.push('\t'),
            'a' => result.push('\x07'),
            'b' => result.push('\x08'),
            'f' => result.push('\x0c'),
            'v' => result.push('\x0b'),
            ch @ ('\\' | '\'' | '"') => result.push(ch),
            ch @ ('x' | 'u' | 'U') => {
                let width = match ch {
                    'x' => 2,
                    'u' => 4,
                    _ => 8,
                };
                let digits: String = chars.by_ref().take(width).collect();
                ensure!(digits.len() == width, "short string escape");
                result.push(
                    char::from_u32(u32::from_str_radix(&digits, 16)?)
                        .context("non-scalar string escape")?,
                );
            }
            ch @ '0'..='7' => {
                let mut digits = ch.to_string();
                for _ in 0..2 {
                    if chars
                        .clone()
                        .next()
                        .is_some_and(|ch| matches!(ch, '0'..='7'))
                    {
                        digits.push(chars.next().unwrap());
                    } else {
                        break;
                    }
                }
                result.push(
                    char::from_u32(u32::from_str_radix(&digits, 8)?)
                        .context("invalid octal escape")?,
                );
            }
            'N' => bail!("named Unicode escapes are unsupported"),
            ch => {
                result.push('\\');
                result.push(ch);
            }
        }
    }
    Ok(result)
}

pub(crate) fn decode_literal(node: Node<'_>, source: &str) -> Result<String> {
    match node.kind() {
        "string" => decode(text(node, source)),
        "concatenated_string" => children(node)
            .into_iter()
            .map(|child| decode_literal(child, source))
            .collect::<Result<Vec<_>>>()
            .map(|parts| parts.concat()),
        _ => bail!("expected a literal string"),
    }
}
