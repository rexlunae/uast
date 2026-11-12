//! `_xmlparse`, what the `xml` package builds on: a document read by
//! uast's own XML reader, as plain values.
//!
//! `parse(text)` gives the document's top-level nodes. An element is a
//! list `[name, attributes, children]`, with its attributes as
//! `(name, value)` pairs in the order written; text (references and CDATA
//! sections resolved, adjacent pieces joined) is a string; a comment is
//! `('#comment', text)` and a processing instruction
//! `('#pi', target, data)`. A document that is not well formed raises
//! `ValueError` whose message is `line:column:what is wrong`.
//!
//! `parse(text, True)` gives the text in the pieces expat reports it in
//! instead, one string each: a reference is a piece of its own, a line
//! break (`\r\n` and `\r` read as `\n`) is a `\n` of its own, and in a
//! CDATA section a `]` begins a new piece. A reader such as `xml.sax`
//! hands its handler these pieces one by one, as CPython's does.

use crate::library::helpers::{Outcome, arg, fail, native, opt};
use crate::library::modules::module_of;
use uast_core::{NodeId, XmlNode};
use uast_eval::{ErrorKind, Map, Value};
use uast_xml::{XmlDocument, XmlError, XmlParser};

pub(crate) fn module() -> Map {
    module_of(
        "_xmlparse",
        vec![("parse", native("parse", |i, a| parse(i, &a)))],
    )
}

fn parse(i: &mut uast_eval::Interpreter, a: &uast_eval::Arguments) -> Outcome {
    let text = match arg(i, a, 0, "text")? {
        Value::Str(s) => s,
        Value::Bytes(b) => String::from_utf8_lossy(&b).into(),
        other => {
            return Err(fail(
                i,
                ErrorKind::Type,
                format!("parse() takes str or bytes, not {}", other.kind_name()),
            ));
        }
    };
    let pieces = opt(a, 1, "pieces").is_some_and(|v| v.truthy());
    let document = match XmlParser::read(&text) {
        Ok(document) => document,
        Err(e) => {
            let (line, column) = position(&text, offset(&e));
            return Err(fail(i, ErrorKind::Value, format!("{line}:{column}:{e}")));
        }
    };
    let tree = document.tree();
    let body = tree.body().expect("an XML tree has a document body");
    let children = tree.node(body).children.clone();
    Ok(Value::list(nodes(&document, &children, pieces)))
}

/// The nodes `ids` stand for, text pieces joined unless `pieces` asks for
/// them as expat reports them.
fn nodes(document: &XmlDocument<'_>, ids: &[NodeId], pieces: bool) -> Vec<Value> {
    let mut out = vec![];
    let mut text = String::new();
    let flush = |text: &mut String, out: &mut Vec<Value>| {
        if !text.is_empty() {
            out.push(Value::str(std::mem::take(text)));
        }
    };
    for &id in ids {
        match document.kind(id) {
            Some(kind @ (XmlNode::Text | XmlNode::Reference | XmlNode::CData)) if pieces => {
                let value = document.value(id);
                match kind {
                    XmlNode::Reference => out.push(Value::str(value)),
                    XmlNode::CData => split(&value, true, &mut out),
                    // Text holds its references decoded; they are read
                    // again from what was written, to report each alone.
                    _ => match references(document.slice(id)) {
                        Some(parts) => {
                            for (part, reference) in parts {
                                if reference {
                                    out.push(Value::str(part));
                                } else {
                                    split(&part, false, &mut out);
                                }
                            }
                        }
                        None => split(&value, false, &mut out),
                    },
                }
            }
            Some(XmlNode::Text | XmlNode::Reference | XmlNode::CData) => {
                text.push_str(&document.value(id));
            }
            Some(XmlNode::Element) => {
                flush(&mut text, &mut out);
                out.push(element(document, id, pieces));
            }
            Some(XmlNode::Comment) => {
                flush(&mut text, &mut out);
                let s = document.slice(id);
                let body = s
                    .strip_prefix("<!--")
                    .and_then(|s| s.strip_suffix("-->"))
                    .unwrap_or(s);
                out.push(Value::tuple(vec![Value::str("#comment"), Value::str(body)]));
            }
            Some(XmlNode::ProcessingInstruction) => {
                flush(&mut text, &mut out);
                let s = document.slice(id);
                let body = s
                    .strip_prefix("<?")
                    .and_then(|s| s.strip_suffix("?>"))
                    .unwrap_or(s);
                let (target, data) = body
                    .split_once(|c: char| c.is_whitespace())
                    .map(|(t, d)| (t, d.trim_start()))
                    .unwrap_or((body, ""));
                out.push(Value::tuple(vec![
                    Value::str("#pi"),
                    Value::str(target),
                    Value::str(data),
                ]));
            }
            _ => {}
        }
    }
    flush(&mut text, &mut out);
    out
}

/// Character data as expat reports it: each line break a `\n` of its own
/// and the text between in one piece, and in a CDATA section a new piece
/// at each `]`.
fn split(text: &str, cdata: bool, out: &mut Vec<Value>) {
    let mut piece = String::new();
    let flush = |piece: &mut String, out: &mut Vec<Value>| {
        if !piece.is_empty() {
            out.push(Value::str(std::mem::take(piece)));
        }
    };
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\r' | '\n' => {
                if c == '\r' && chars.peek() == Some(&'\n') {
                    chars.next();
                }
                flush(&mut piece, out);
                out.push(Value::str("\n"));
            }
            ']' if cdata => {
                flush(&mut piece, out);
                piece.push(c);
            }
            _ => piece.push(c),
        }
    }
    flush(&mut piece, out);
}

/// Written text cut at its references: each part, and whether it is a
/// reference (decoded). `None` when a reference is not one of XML's own
/// entities or a character reference.
fn references(raw: &str) -> Option<Vec<(String, bool)>> {
    let mut parts = vec![];
    let mut rest = raw;
    while let Some(at) = rest.find('&') {
        if at > 0 {
            parts.push((rest[..at].to_string(), false));
        }
        let end = rest[at..].find(';')? + at;
        let name = &rest[at + 1..end];
        let decoded = match name {
            "lt" => '<',
            "gt" => '>',
            "amp" => '&',
            "quot" => '"',
            "apos" => '\'',
            _ => {
                let number = name.strip_prefix('#')?;
                let code = match number.strip_prefix('x') {
                    Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                    None => number.parse().ok()?,
                };
                char::from_u32(code)?
            }
        };
        parts.push((decoded.to_string(), true));
        rest = &rest[end + 1..];
    }
    if !rest.is_empty() {
        parts.push((rest.to_string(), false));
    }
    Some(parts)
}

fn element(document: &XmlDocument<'_>, id: NodeId, pieces: bool) -> Value {
    let name = document.name(id).unwrap_or("");
    let attributes: Vec<Value> = document
        .attributes(id)
        .into_iter()
        .map(|a| {
            Value::tuple(vec![
                Value::str(document.name(a).unwrap_or("")),
                Value::str(document.value(a)),
            ])
        })
        .collect();
    let content: Vec<NodeId> = document.tree().node(id).children.clone();
    Value::list(vec![
        Value::str(name),
        Value::list(attributes),
        Value::list(nodes(document, &content, pieces)),
    ])
}

fn offset(e: &XmlError) -> Option<usize> {
    match e {
        XmlError::Syntax { offset, .. }
        | XmlError::MismatchedTag { offset }
        | XmlError::DuplicateAttribute { offset }
        | XmlError::UndeclaredPrefix { offset }
        | XmlError::ReservedNamespace { offset }
        | XmlError::InvalidCharacterReference { offset }
        | XmlError::IllegalCharacter { offset }
        | XmlError::EntityExpansion { offset } => Some(*offset),
        _ => None,
    }
}

/// The 1-based line and 0-based column of byte `offset`, as expat counts.
fn position(text: &str, offset: Option<usize>) -> (usize, usize) {
    let at = offset.unwrap_or(text.len()).min(text.len());
    let before = &text[..text.floor_char_boundary(at)];
    let line = before.matches('\n').count() + 1;
    let column = before.rsplit('\n').next().map_or(0, |l| l.chars().count());
    (line, column)
}
