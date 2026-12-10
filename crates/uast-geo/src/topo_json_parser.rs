use crate::{GeoJsonError, TopoJson, TopoJsonObject};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uast_core::{
    AttributeKey, AttributeValue, Envelope, GeometryKind, NodeId, NodeType, Position, Tree,
    TreeBuilder, Uast,
};
use uast_json::JsonParser;

/// A reader for TopoJSON, the topology extension of GeoJSON.
///
/// The text is read with `uast-json`'s reader, so the tree is lossless JSON; it
/// is relabelled `code:topojson` and its body carries the arc count and the
/// `arcs_ok` verdict. Arcs are decoded into positions, and each object's arc
/// references are checked: a reference `i` names arc `i`, and `~i` (written
/// `-i - 1`) names arc `i` reversed. A reference past the last arc is a verdict,
/// not a refusal. Errors are [`GeoJsonError`]s, the GeoJSON reader's.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopoJsonParser;

impl TopoJsonParser {
    /// Reads one TopoJSON topology.
    pub fn parse(source: &str) -> Result<TopoJson, GeoJsonError> {
        let Uast::Tree(json) = JsonParser::parse(source)? else {
            unreachable!("the JSON reader returns a tree");
        };
        let body = json.body().expect("a JSON tree has a body");
        let offset = json.node(body).span.start;
        // The JSON reader accepted the text, so serde_json does too.
        let value: Value =
            serde_json::from_str(source).map_err(|_| GeoJsonError::NotGeoJson { offset })?;
        if value.get("type").and_then(Value::as_str) != Some("Topology") {
            return Err(GeoJsonError::NotGeoJson { offset });
        }
        let missing = |member| GeoJsonError::MissingMember { offset, member };
        let bad = |expected| GeoJsonError::BadShape { offset, expected };

        let transform = match value.get("transform") {
            None => None,
            Some(transform) => {
                let pair = |key| -> Option<Position> {
                    match transform.get(key)?.as_array()?.as_slice() {
                        [x, y] => Some(Position::xy(x.as_f64()?, y.as_f64()?)),
                        _ => None,
                    }
                };
                Some(
                    pair("scale")
                        .zip(pair("translate"))
                        .ok_or(bad("a transform with a scale and a translate"))?,
                )
            }
        };
        let bbox = match value.get("bbox") {
            None => None,
            Some(bbox) => Some(envelope(bbox).ok_or(bad("a bounding box of 4 or 6 numbers"))?),
        };

        let mut arcs = Vec::new();
        for arc in value
            .get("arcs")
            .ok_or(missing("arcs"))?
            .as_array()
            .ok_or(bad("an array of arcs"))?
        {
            arcs.push(decode_arc(arc, transform.as_ref()).ok_or(bad("an arc of positions"))?);
        }

        let mut objects = Vec::new();
        for (name, object) in value
            .get("objects")
            .ok_or(missing("objects"))?
            .as_object()
            .ok_or(bad("an object of named geometries"))?
        {
            let kind = match object.get("type") {
                Some(Value::Null) => None,
                Some(Value::String(kind)) => Some(
                    GeometryKind::from_name(kind)
                        .filter(|kind| kind.is_geojson())
                        .ok_or(bad("a GeoJSON geometry type"))?,
                ),
                _ => return Err(bad("a geometry with a type")),
            };
            let mut references = Vec::new();
            collect_references(object, kind, 0, &mut references)
                .ok_or(bad("arc references of the geometry's depth"))?;
            let arcs_ok = references.iter().all(|&reference| {
                let index = if reference < 0 { !reference } else { reference };
                usize::try_from(index).is_ok_and(|index| index < arcs.len())
            });
            objects.push(TopoJsonObject {
                name: name.clone(),
                kind,
                arc_references: references.len(),
                arcs_ok,
            });
        }
        let arcs_ok = objects.iter().all(|object| object.arcs_ok);

        let mut builder = TreeBuilder::new();
        let extra = vec![
            (
                "arc_count".to_string(),
                AttributeValue::Integer(arcs.len() as i64),
            ),
            ("arcs_ok".to_string(), AttributeValue::Flag(arcs_ok)),
        ];
        let copied = copy(&json, body, &mut builder, Some(extra))?;
        let root = json.node(json.root());
        let root = builder.push(
            NodeType::ROOT,
            root.span,
            vec![(
                AttributeKey::Language.into(),
                AttributeValue::Text("code:topojson".to_string()),
            )],
            &[copied],
        )?;
        Ok(TopoJson {
            tree: builder.finish(root)?,
            transform,
            bbox,
            arcs,
            objects,
            arcs_ok,
        })
    }
}

/// Copies a subtree, adding attributes to its top node.
fn copy(
    tree: &Tree,
    id: NodeId,
    builder: &mut TreeBuilder,
    extra: Option<Vec<(String, AttributeValue)>>,
) -> Result<NodeId, GeoJsonError> {
    let node = tree.node(id);
    let mut children = Vec::with_capacity(node.children.len());
    for &child in &node.children {
        children.push(copy(tree, child, builder, None)?);
    }
    let mut attributes = node.attributes.clone();
    if let Some(extra) = extra {
        attributes.extend(extra);
        attributes.sort_by(|a, b| a.0.cmp(&b.0));
    }
    Ok(builder.push(node.node_type, node.span, attributes, &children)?)
}

/// An arc's positions, each of two or three ordinates. With a transform, each
/// position's x and y after the first are a delta from the one before, in
/// quantized units.
fn decode_arc(arc: &Value, transform: Option<&(Position, Position)>) -> Option<Vec<Position>> {
    let mut positions = Vec::new();
    let (mut x, mut y) = (0.0, 0.0);
    for position in arc.as_array()? {
        let numbers: Vec<f64> = position
            .as_array()?
            .iter()
            .map(Value::as_f64)
            .collect::<Option<_>>()?;
        // A third ordinate is a height, kept as written: only the first two
        // are quantized and delta-encoded. More cannot be held, so is refused.
        if !(2..=3).contains(&numbers.len()) {
            return None;
        }
        let (px, py) = match transform {
            None => (numbers[0], numbers[1]),
            Some((scale, translate)) => {
                x += numbers[0];
                y += numbers[1];
                let [sx, sy] = xy(scale);
                let [tx, ty] = xy(translate);
                (x * sx + tx, y * sy + ty)
            }
        };
        positions.push(match numbers.get(2) {
            Some(&z) => Position::xyz(px, py, z),
            None => Position::xy(px, py),
        });
    }
    Some(positions)
}

fn xy(position: &Position) -> [f64; 2] {
    let mut ordinates = position.ordinates().map(|o| o.value());
    [
        ordinates.next().unwrap_or(0.0),
        ordinates.next().unwrap_or(0.0),
    ]
}

/// Gathers a geometry's arc references, checking that `arcs` nests as deep as
/// the kind needs: a line string's is a list of indexes, a polygon's a list of
/// rings, a multipolygon's a list of polygons.
fn collect_references(
    object: &Value,
    kind: Option<GeometryKind>,
    depth: usize,
    references: &mut Vec<i64>,
) -> Option<()> {
    let nesting = match kind {
        None | Some(GeometryKind::Point) | Some(GeometryKind::MultiPoint) => return Some(()),
        Some(GeometryKind::LineString) => 1,
        Some(GeometryKind::MultiLineString) | Some(GeometryKind::Polygon) => 2,
        Some(GeometryKind::MultiPolygon) => 3,
        Some(GeometryKind::GeometryCollection) => {
            if depth > 64 {
                return None;
            }
            for member in object.get("geometries")?.as_array()? {
                let kind = match member.get("type")? {
                    Value::Null => None,
                    Value::String(kind) => {
                        Some(GeometryKind::from_name(kind).filter(|kind| kind.is_geojson())?)
                    }
                    _ => return None,
                };
                collect_references(member, kind, depth + 1, references)?;
            }
            return Some(());
        }
        Some(_) => return None,
    };
    fn walk(value: &Value, nesting: usize, references: &mut Vec<i64>) -> Option<()> {
        for element in value.as_array()? {
            if nesting == 1 {
                references.push(element.as_i64()?);
            } else {
                walk(element, nesting - 1, references)?;
            }
        }
        Some(())
    }
    walk(object.get("arcs")?, nesting, references)
}

/// A `bbox` of four or six numbers, low corner then high.
fn envelope(value: &Value) -> Option<Envelope> {
    let numbers: Vec<f64> = value
        .as_array()?
        .iter()
        .map(Value::as_f64)
        .collect::<Option<_>>()?;
    let (min, max) = match numbers[..] {
        [x0, y0, x1, y1] => (Position::xy(x0, y0), Position::xy(x1, y1)),
        [x0, y0, z0, x1, y1, z1] => (Position::xyz(x0, y0, z0), Position::xyz(x1, y1, z1)),
        _ => return None,
    };
    Envelope::new(min, max)
}

#[cfg(test)]
mod tests {
    use super::TopoJsonParser;
    use crate::GeoJsonError;
    use uast_core::{AttributeValue, GeometryKind, Position};

    /// The example from the TopoJSON specification, §2.
    const EXAMPLE: &str = r#"{
      "type": "Topology",
      "transform": {"scale": [0.0005, 0.0001], "translate": [100, 0]},
      "objects": {
        "example": {
          "type": "GeometryCollection",
          "geometries": [
            {"type": "Point", "properties": {"prop0": "value0"}, "coordinates": [4000, 5000]},
            {"type": "LineString", "properties": {"prop0": "value0", "prop1": 0}, "arcs": [0]},
            {"type": "Polygon", "properties": {"prop0": "value0", "prop1": {"this": "that"}},
             "arcs": [[-2]]}
          ]
        }
      },
      "arcs": [
        [[4000, 0], [1999, 9999], [2000, -9999], [2000, 9999]],
        [[0, 0], [0, 9999], [2000, 0], [0, -9999], [-2000, 0]]
      ]
    }"#;

    #[test]
    fn the_specification_example_is_read() {
        let topology = TopoJsonParser::parse(EXAMPLE).unwrap();
        topology.tree.check().unwrap();
        assert!(topology.arcs_ok);
        assert_eq!(topology.arcs.len(), 2);
        // The first arc starts at (102, 0) and its second point is (102.9995, 0.9999).
        assert!(topology.arcs[0][0].same_place(&Position::xy(102.0, 0.0)));
        let second: Vec<f64> = topology.arcs[0][1].ordinates().map(|o| o.value()).collect();
        assert!((second[0] - 102.9995).abs() < 1e-9 && (second[1] - 0.9999).abs() < 1e-9);
        let object = &topology.objects[0];
        assert_eq!(object.name, "example");
        assert_eq!(object.kind, Some(GeometryKind::GeometryCollection));
        assert_eq!(object.arc_references, 2);
        let body = topology.tree.node(topology.tree.body().unwrap());
        assert_eq!(
            body.attribute("arc_count"),
            Some(&AttributeValue::Integer(2))
        );
        let root = topology.tree.node(topology.tree.root());
        assert_eq!(
            root.attribute(uast_core::AttributeKey::Language),
            Some(&AttributeValue::Text("code:topojson".to_string()))
        );
    }

    #[test]
    fn arcs_keep_their_heights() {
        use super::decode_arc;
        use serde_json::json;
        let plain = json!([[0, 0, 10], [1, 1, 20]]);
        assert_eq!(
            decode_arc(&plain, None),
            Some(vec![
                Position::xyz(0.0, 0.0, 10.0),
                Position::xyz(1.0, 1.0, 20.0)
            ])
        );
        // Quantized: x and y are deltas, the height is as written.
        let transform = (Position::xy(2.0, 2.0), Position::xy(100.0, 0.0));
        let quantized = json!([[1, 1, 5], [1, 0, 7]]);
        assert_eq!(
            decode_arc(&quantized, Some(&transform)),
            Some(vec![
                Position::xyz(102.0, 2.0, 5.0),
                Position::xyz(104.0, 2.0, 7.0)
            ])
        );
        assert_eq!(decode_arc(&json!([[0, 0, 1, 2]]), None), None);
    }

    #[test]
    fn a_reference_past_the_last_arc_is_a_verdict() {
        let source = EXAMPLE.replace("[[-2]]", "[[-3]]");
        let topology = TopoJsonParser::parse(&source).unwrap();
        assert!(!topology.arcs_ok);
        let body = topology.tree.node(topology.tree.body().unwrap());
        assert_eq!(
            body.attribute("arcs_ok"),
            Some(&AttributeValue::Flag(false))
        );
    }

    #[test]
    fn structure_that_cannot_be_a_topology_is_refused() {
        assert!(matches!(
            TopoJsonParser::parse(r#"{"type": "Point", "coordinates": [1, 2]}"#),
            Err(GeoJsonError::NotGeoJson { .. })
        ));
        assert!(matches!(
            TopoJsonParser::parse(r#"{"type": "Topology", "objects": {}}"#),
            Err(GeoJsonError::MissingMember { member: "arcs", .. })
        ));
        assert!(matches!(
            TopoJsonParser::parse(
                r#"{"type": "Topology", "arcs": [], "objects": {"a": {"type": "Polygon", "arcs": [0]}}}"#
            ),
            Err(GeoJsonError::BadShape { .. })
        ));
    }
}
