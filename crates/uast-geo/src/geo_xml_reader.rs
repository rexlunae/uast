//! What the KML, GPX and GML readers share: re-typing XML elements into the
//! geo dialect, and reading coordinate text.

use crate::{GeoXml, GeoXmlError, GeoXmlFormat, LocatedIssue};
use std::collections::HashMap;
use uast_core::{
    AttributeKey, AttributeValue, CrsId, GeoNode, Geometry, GeometryIssue, NodeId, NodeType,
    Position, RingOrientation, TreeBuilder,
};
use uast_xml::XmlDocument;

type Attributes = Vec<(String, AttributeValue)>;

/// A document being read: the XML view, the elements re-typed so far, and the
/// geometries found, all by their node in the XML tree.
pub(crate) struct GeoXmlReader<'a> {
    pub(crate) document: XmlDocument<'a>,
    retyped: HashMap<NodeId, (NodeType, Attributes)>,
    geometries: Vec<(NodeId, Geometry, Vec<GeometryIssue>)>,
}

impl<'a> GeoXmlReader<'a> {
    pub(crate) fn new(document: XmlDocument<'a>) -> Self {
        Self {
            document,
            retyped: HashMap::new(),
            geometries: Vec::new(),
        }
    }

    pub(crate) fn offset(&self, id: NodeId) -> u64 {
        self.document.tree().node(id).span.start
    }

    pub(crate) fn local(&self, id: NodeId) -> &'a str {
        self.document.local_name(id).unwrap_or_default()
    }

    /// Re-types an element, adding attributes to those it has.
    pub(crate) fn retype(&mut self, element: NodeId, node: GeoNode, extra: Attributes) {
        self.retyped.insert(element, (node.node_type(), extra));
    }

    /// Re-types a ring's element, with `closed` and `orientation`.
    pub(crate) fn ring(&mut self, element: NodeId, positions: &[Position]) {
        let mut extra = Vec::new();
        if let (Some(first), Some(last)) = (positions.first(), positions.last()) {
            extra.push((
                "closed".to_string(),
                AttributeValue::Flag(first.same_place(last)),
            ));
            extra.push((
                "orientation".to_string(),
                AttributeValue::Text(RingOrientation::of(positions).name().to_string()),
            ));
        }
        self.retype(element, GeoNode::Ring, extra);
    }

    /// Records a top-level geometry, re-typing its element. `pending` holds
    /// issues the format adds to the model's own.
    pub(crate) fn geometry(
        &mut self,
        element: NodeId,
        geometry: Geometry,
        extra: Attributes,
        pending: Vec<GeometryIssue>,
    ) {
        self.retype(element, GeoNode::Geometry(geometry.kind()), extra);
        self.geometries.push((element, geometry, pending));
    }

    /// Builds the result: the XML tree copied with its re-typed elements, under
    /// a root labelled with the format's language.
    pub(crate) fn finish(
        self,
        format: GeoXmlFormat,
        version: Option<String>,
        crs: Option<CrsId>,
    ) -> Result<GeoXml, GeoXmlError> {
        let tree = self.document.tree();
        let mut builder = TreeBuilder::new();
        let mut map = HashMap::new();
        let body = tree.body().expect("an XML tree has a body");
        let body = self.copy(body, &mut builder, &mut map)?;
        let root = tree.node(tree.root());
        let root = builder.push(
            NodeType::ROOT,
            root.span,
            vec![(
                AttributeKey::Language.into(),
                AttributeValue::Text(format.language().to_string()),
            )],
            &[body],
        )?;
        let mut geometries = Vec::new();
        let mut issues = Vec::new();
        for (element, geometry, pending) in self.geometries {
            let node = map[&element];
            for issue in geometry.issues().into_iter().chain(pending) {
                issues.push(LocatedIssue {
                    geometry: node,
                    issue,
                });
            }
            geometries.push((node, geometry));
        }
        Ok(GeoXml {
            tree: builder.finish(root)?,
            format,
            version,
            crs,
            geometries,
            issues,
        })
    }

    fn copy(
        &self,
        id: NodeId,
        builder: &mut TreeBuilder,
        map: &mut HashMap<NodeId, NodeId>,
    ) -> Result<NodeId, GeoXmlError> {
        let node = self.document.tree().node(id);
        let mut children = Vec::with_capacity(node.children.len());
        for &child in &node.children {
            children.push(self.copy(child, builder, map)?);
        }
        let (node_type, attributes) = match self.retyped.get(&id) {
            None => (node.node_type, node.attributes.clone()),
            Some((node_type, extra)) => {
                let mut attributes = node.attributes.clone();
                if let Some(name) = self.document.name(id) {
                    attributes.push((
                        "element".to_string(),
                        AttributeValue::Text(name.to_string()),
                    ));
                }
                attributes.extend(extra.iter().cloned());
                attributes.sort_by(|a, b| a.0.cmp(&b.0));
                (*node_type, attributes)
            }
        };
        let copied = builder.push(node_type, node.span, attributes, &children)?;
        map.insert(id, copied);
        Ok(copied)
    }

    /// The numbers in an element's text, grouped into tuples. With a
    /// separator, the numbers in a tuple are split on it and the tuples on
    /// whitespace, or on the tuple separator when one is given, as KML and
    /// GML 2 write them; without, the numbers are split on whitespace and
    /// grouped `dimension` at a time (all of them in one tuple with `None`).
    pub(crate) fn tuples(
        &self,
        element: NodeId,
        separator: Option<(char, Option<char>)>,
        dimension: Option<usize>,
    ) -> Result<Vec<Position>, GeoXmlError> {
        let bad = || GeoXmlError::BadCoordinates {
            offset: self.offset(element),
        };
        let text = self.document.text(element);
        let mut positions = Vec::new();
        match (separator, dimension) {
            (Some((separator, tuple_separator)), _) => {
                // KML writes `lon,lat[,alt]`; a space after a comma is tolerated
                // by joining it back on.
                let text = text.replace(&format!("{separator} "), &separator.to_string());
                let tuples: Vec<&str> = match tuple_separator {
                    Some(ts) if !ts.is_whitespace() => text
                        .split(ts)
                        .map(str::trim)
                        .filter(|tuple| !tuple.is_empty())
                        .collect(),
                    _ => text.split_whitespace().collect(),
                };
                for tuple in tuples {
                    let numbers = tuple
                        .split(separator)
                        .map(|n| finite(n).ok_or_else(bad))
                        .collect::<Result<Vec<_>, _>>()?;
                    positions.push(position(&numbers).ok_or_else(bad)?);
                }
            }
            (None, dimension) => {
                let numbers = text
                    .split_whitespace()
                    .map(|n| finite(n).ok_or_else(bad))
                    .collect::<Result<Vec<_>, _>>()?;
                let dimension = dimension.unwrap_or(numbers.len()).max(1);
                if !numbers.len().is_multiple_of(dimension) {
                    return Err(bad());
                }
                for chunk in numbers.chunks(dimension) {
                    positions.push(position(chunk).ok_or_else(bad)?);
                }
            }
        }
        Ok(positions)
    }
}

/// A finite number from text, or `None`: `NaN` and the infinities parse as
/// floats but name no place.
pub(crate) fn finite(text: &str) -> Option<f64> {
    text.trim()
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
}

/// A position from two or three numbers.
pub(crate) fn position(numbers: &[f64]) -> Option<Position> {
    match *numbers {
        [x, y] => Some(Position::xy(x, y)),
        [x, y, z] => Some(Position::xyz(x, y, z)),
        _ => None,
    }
}
