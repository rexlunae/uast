use super::element::Element;
use super::kind::canonical;
use super::{Component, Kind, Schema, Tag};
use crate::{FieldValue, NetError, UnitWriter};
use uast_core::{NodeId, WireNode};

/// Reads BER or DER elements from a unit into fields, naming them by a
/// [`Schema`]. Each element is one field over its bytes, with its tag's
/// `class` and `tag` number; a primitive's contents become its `value` (or
/// its `bytes`), and a constructed one's elements become its fields.
pub(crate) struct BerReader<'u, 'a> {
    unit: &'u mut UnitWriter<'a>,
    der: bool,
}

impl<'u, 'a> BerReader<'u, 'a> {
    /// A reader that takes BER, or with `der` only DER's definite, shortest
    /// lengths.
    pub(crate) fn new(unit: &'u mut UnitWriter<'a>, der: bool) -> Self {
        Self { unit, der }
    }

    /// The element at `at`, ending by `limit`, read as `schema` under `name`;
    /// returns its field and where it ends.
    pub(crate) fn read(
        &mut self,
        at: usize,
        limit: usize,
        schema: &Schema,
        name: Option<&str>,
    ) -> Result<(NodeId, usize), NetError> {
        let element = self.element(at, limit, 0)?;
        let end = element.end;
        Ok((self.build(&element, None, schema, name, 0)?, end))
    }

    fn element(&self, at: usize, limit: usize, depth: usize) -> Result<Element, NetError> {
        Element::parse(self.unit.bytes(), at, limit, self.der, depth)
    }

    /// One node for `element`, or for `outer` and the element its explicit
    /// tag holds.
    fn build(
        &mut self,
        element: &Element,
        outer: Option<&Element>,
        schema: &Schema,
        name: Option<&str>,
        depth: usize,
    ) -> Result<NodeId, NetError> {
        let mut facts: Vec<(&str, FieldValue)> = Vec::new();
        let mut children = Vec::new();
        match (schema, element.constructed) {
            (Schema::Choice(alternatives), _) => {
                if let Some(alternative) = pick(alternatives, element.tag) {
                    let name = Some(alternative.name);
                    return self.build(element, outer, alternative.schema, name, depth);
                }
                self.any(element, &mut facts, &mut children, depth)?;
            }
            (Schema::Explicit(inner), true) => {
                let held = self.element(element.contents.start, element.contents.end, depth + 1)?;
                if held.end == element.contents.end {
                    return self.build(
                        &held,
                        Some(outer.unwrap_or(element)),
                        inner,
                        name,
                        depth + 1,
                    );
                }
                self.any(element, &mut facts, &mut children, depth)?;
            }
            (Schema::Value(kind), false) => {
                let contents = self.contents(element);
                if self.der && !canonical(*kind, element.tag, contents) {
                    return Err(NetError::Malformed(format!(
                        "DER value at {} is not in its canonical form",
                        element.start
                    )));
                }
                facts.extend(kind.facts(element.tag, contents));
            }
            (Schema::Sequence(components), true) => {
                children = self.sequence(element, components, depth)?;
            }
            (Schema::SequenceOf(item, schema), true) => {
                let mut at = element.contents.start;
                while at < element.contents.end {
                    let child = self.element(at, element.contents.end, depth + 1)?;
                    children.push(self.build(&child, None, schema, Some(item), depth + 1)?);
                    at = child.end;
                }
            }
            (Schema::Encapsulated(inner), false) => {
                match self.encapsulated(element, inner, depth)? {
                    Some(held) => children.push(held),
                    None => facts.extend(Kind::Octets.facts(element.tag, self.contents(element))),
                }
            }
            _ => self.any(element, &mut facts, &mut children, depth)?,
        }
        let shell = outer.unwrap_or(element);
        let mut attributes: Vec<(&str, FieldValue)> = vec![
            (
                "name",
                FieldValue::Text(
                    name.or(element.tag.universal_name())
                        .unwrap_or("element")
                        .to_string(),
                ),
            ),
            (
                "class",
                FieldValue::Text(shell.tag.class.name().to_string()),
            ),
            ("tag", FieldValue::Unsigned(shell.tag.number.into())),
        ];
        if let Some(universal) = element.tag.universal_name() {
            attributes.push(("type", FieldValue::Text(universal.to_string())));
        }
        attributes.extend(facts);
        self.unit.node(
            WireNode::Field,
            shell.start..shell.end,
            attributes,
            &children,
        )
    }

    /// The elements of a SEQUENCE or SET, each matched to the next component
    /// that takes its tag, skipping optional ones; an element no component
    /// takes is read by its type.
    fn sequence(
        &mut self,
        element: &Element,
        components: &[Component],
        depth: usize,
    ) -> Result<Vec<NodeId>, NetError> {
        let mut children = Vec::new();
        let mut next = 0;
        let mut at = element.contents.start;
        while at < element.contents.end {
            let child = self.element(at, element.contents.end, depth + 1)?;
            let found = components[next.min(components.len())..]
                .iter()
                .enumerate()
                .take_while(|(index, _)| *index == 0 || components[next + index - 1].optional)
                .find(|(_, component)| component.takes(child.tag));
            let node = match found {
                Some((offset, component)) => {
                    next += offset + 1;
                    self.build(
                        &child,
                        None,
                        component.schema,
                        Some(component.name),
                        depth + 1,
                    )?
                }
                None => self.build(&child, None, &Schema::Any, None, depth + 1)?,
            };
            children.push(node);
            at = child.end;
        }
        Ok(children)
    }

    /// An element no schema describes: a universal primitive by its type,
    /// other primitives as bytes, and a constructed element's elements.
    fn any(
        &mut self,
        element: &Element,
        facts: &mut Vec<(&'static str, FieldValue)>,
        children: &mut Vec<NodeId>,
        depth: usize,
    ) -> Result<(), NetError> {
        if !element.constructed {
            let contents = self.contents(element);
            if self.der && !canonical(Kind::Universal, element.tag, contents) {
                return Err(NetError::Malformed(format!(
                    "DER value at {} is not in its canonical form",
                    element.start
                )));
            }
            facts.extend(Kind::Universal.facts(element.tag, contents));
            return Ok(());
        }
        let mut at = element.contents.start;
        while at < element.contents.end {
            let child = self.element(at, element.contents.end, depth + 1)?;
            children.push(self.build(&child, None, &Schema::Any, None, depth + 1)?);
            at = child.end;
        }
        Ok(())
    }

    /// The element an OCTET STRING or BIT STRING holds, when its contents
    /// are exactly one; otherwise nothing is written and `None` returned.
    fn encapsulated(
        &mut self,
        element: &Element,
        inner: &Schema,
        depth: usize,
    ) -> Result<Option<NodeId>, NetError> {
        let mut start = element.contents.start;
        if element.tag == Tag::universal(3) {
            // A BIT STRING's first octet counts unused bits, none here.
            if self.unit.bytes().get(start) != Some(&0) {
                return Ok(None);
            }
            start += 1;
        }
        if start >= element.contents.end {
            return Ok(None);
        }
        let mark = self.unit.mark();
        let held = self
            .element(start, element.contents.end, depth + 1)
            .and_then(|held| {
                if held.end != element.contents.end {
                    return Err(NetError::Malformed("trailing octets".into()));
                }
                self.build(&held, None, inner, None, depth + 1)
            });
        match held {
            Ok(node) => Ok(Some(node)),
            Err(NetError::Tree(error)) => Err(NetError::Tree(error)),
            Err(_) => {
                self.unit.rollback(mark);
                Ok(None)
            }
        }
    }

    fn contents(&self, element: &Element) -> &'a [u8] {
        &self.unit.bytes()[element.contents.clone()]
    }
}

/// The alternative of a CHOICE an element tagged `tag` is.
fn pick(alternatives: &[Component], tag: Tag) -> Option<&Component> {
    alternatives
        .iter()
        .find(|alternative| alternative.takes(tag))
}
