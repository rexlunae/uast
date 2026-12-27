use crate::Error;
use crate::node_support::{children, error, text};
use tree_sitter::Node;

/// Parses a Go integer literal to its value.
pub(crate) fn int_literal(node: Node<'_>, source: &str) -> Result<i64, Error> {
    let raw = text(node, source).replace('_', "");
    let (digits, radix, negative) = parse_int_parts(&raw);
    let mut value = i64::from_str_radix(digits, radix)
        .map_err(|_| error(node, format!("integer literal {raw:?} is out of range")))?;
    if negative {
        value = value
            .checked_neg()
            .ok_or_else(|| error(node, "integer literal is out of range"))?;
    }
    Ok(value)
}

fn parse_int_parts(raw: &str) -> (&str, u32, bool) {
    let (negative, body) = match raw.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, raw.trim_start_matches('+')),
    };
    if let Some(rest) = body.strip_prefix("0x").or_else(|| body.strip_prefix("0X")) {
        (rest, 16, negative)
    } else if let Some(rest) = body.strip_prefix("0b").or_else(|| body.strip_prefix("0B")) {
        (rest, 2, negative)
    } else if let Some(rest) = body.strip_prefix("0o").or_else(|| body.strip_prefix("0O")) {
        (rest, 8, negative)
    } else if body.len() > 1 && body.starts_with('0') {
        (body, 8, negative)
    } else {
        (body, 10, negative)
    }
}

/// Normalizes a Go float literal to a decimal spelling Rust parses.
pub(crate) fn float_literal(node: Node<'_>, source: &str) -> Result<String, Error> {
    let raw = text(node, source).replace('_', "");
    if raw.starts_with("0x")
        || raw.starts_with("0X")
        || raw.starts_with("-0x")
        || raw.starts_with("-0X")
    {
        return Err(error(node, "hexadecimal float literals are not supported"));
    }
    raw.parse::<f64>()
        .map_err(|_| error(node, format!("invalid float literal {raw:?}")))?;
    Ok(raw)
}

/// Evaluates a constant integer expression, resolving names in `values`.
pub(crate) fn const_int(
    node: Node<'_>,
    source: &str,
    values: &std::collections::BTreeMap<String, i64>,
) -> Option<i64> {
    let kind = node.kind();
    if kind == "int_literal" {
        return int_literal(node, source).ok();
    }
    if kind == "identifier" {
        return values.get(text(node, source)).copied();
    }
    if kind == "parenthesized_expression" {
        let inner = children(node).into_iter().next()?;
        return const_int(inner, source, values);
    }
    if kind == "unary_expression" {
        let op = node.child_by_field_name("operator")?;
        let operand = node.child_by_field_name("operand")?;
        let value = const_int(operand, source, values)?;
        return match text(op, source) {
            "-" => value.checked_neg(),
            "+" => Some(value),
            _ => None,
        };
    }
    if kind == "binary_expression" {
        let op = node.child_by_field_name("operator")?;
        let left = node.child_by_field_name("left")?;
        let right = node.child_by_field_name("right")?;
        let l = const_int(left, source, values)?;
        let r = const_int(right, source, values)?;
        return match text(op, source) {
            "+" => l.checked_add(r),
            "-" => l.checked_sub(r),
            "*" => l.checked_mul(r),
            "/" if r != 0 => l.checked_div(r),
            "%" if r != 0 => l.checked_rem(r),
            "<<" if (0..64).contains(&r) => l.checked_shl(r as u32),
            ">>" if (0..64).contains(&r) => l.checked_shr(r as u32),
            "|" => Some(l | r),
            "&" => Some(l & r),
            "^" => Some(l ^ r),
            _ => None,
        };
    }
    None
}
