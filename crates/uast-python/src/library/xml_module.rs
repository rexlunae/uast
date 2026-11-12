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

use crate::library::helpers::{Outcome, arg, fail, native};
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
    Ok(Value::list(nodes(&document, &children)))
}

/// The nodes `ids` stand for, text pieces joined.
fn nodes(document: &XmlDocument<'_>, ids: &[NodeId]) -> Vec<Value> {
    let mut out = vec![];
    let mut text = String::new();
    let flush = |text: &mut String, out: &mut Vec<Value>| {
        if !text.is_empty() {
            out.push(Value::str(std::mem::take(text)));
        }
    };
    for &id in ids {
        match document.kind(id) {
            Some(XmlNode::Text | XmlNode::Reference | XmlNode::CData) => {
                text.push_str(&document.value(id));
            }
            Some(XmlNode::Element) => {
                flush(&mut text, &mut out);
                out.push(element(document, id));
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

fn element(document: &XmlDocument<'_>, id: NodeId) -> Value {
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
        Value::list(nodes(document, &content)),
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
