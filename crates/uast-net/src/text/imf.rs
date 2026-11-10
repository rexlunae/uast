use super::{header_fields, tokens};
use crate::{Dissector, FieldValue, Handoff, NetError, UnitWriter};
use std::ops::Range;
use uast_core::{GrammarName, NodeId, WireNode};

/// The Internet Message Format (RFC 5322): header fields to a blank line,
/// then a body of lines, kept as tokens. It is what SMTP carries after
/// `DATA`, what POP3 and IMAP fetch, and what an NNTP article is.
pub struct Imf;

impl Dissector for Imf {
    fn protocol(&self) -> GrammarName {
        "imf".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let message = message(unit, 0..unit.len())?;
        unit.message(message);
        Ok(Handoff::none())
    }
}

/// A message over `range`, which must begin with a header field and hold
/// the blank line that ends them.
pub(crate) fn message(unit: &mut UnitWriter<'_>, range: Range<usize>) -> Result<NodeId, NetError> {
    let block = header_fields(unit, range.start)?;
    let (mut children, headers, body) = (block.nodes, block.fields, block.end);
    if headers.is_empty() || body > range.end {
        return Err(NetError::Malformed(format!(
            "no header fields end at {}",
            range.start
        )));
    }
    if body < range.end {
        let lines = tokens(unit, body..range.end)?;
        children.push(unit.node(WireNode::Body, body..range.end, Vec::new(), &lines)?);
    }
    unit.node(
        WireNode::Message,
        range,
        vec![("language", FieldValue::Text("code:imf".to_string()))],
        &children,
    )
}
