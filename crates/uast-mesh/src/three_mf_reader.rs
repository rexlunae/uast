//! Re-types a 3MF model part's XML into the mesh dialect.

use std::collections::HashSet;

use uast_core::{Decimal, LengthUnit, MeshNode, NodeId};
use uast_xml::XmlDocument;

use crate::xml_mesh::{XmlMesh, flag, text};
use crate::{
    ThreeMfComponent, ThreeMfDocument, ThreeMfError, ThreeMfIssue, ThreeMfItem, ThreeMfObject,
    ThreeMfObjectType,
};

/// The namespace of 3MF Core's elements.
const CORE: &str = "http://schemas.microsoft.com/3dmanufacturing/core/2015/02";

/// The unit a 3MF `unit` names.
fn length_unit(name: &str) -> Option<LengthUnit> {
    Some(match name {
        "micron" => LengthUnit::Micron,
        "millimeter" => LengthUnit::Millimetre,
        "centimeter" => LengthUnit::Centimetre,
        "inch" => LengthUnit::Inch,
        "foot" => LengthUnit::Foot,
        "meter" => LengthUnit::Metre,
        _ => return None,
    })
}

/// The state of one read.
pub(crate) struct ThreeMfReader<'a> {
    mesh: XmlMesh<'a>,
    issues: Vec<ThreeMfIssue>,
}

impl<'a> ThreeMfReader<'a> {
    pub(crate) fn new(xml: XmlDocument<'a>) -> Result<Self, ThreeMfError> {
        let mesh = XmlMesh::new(xml, Some(CORE));
        let root = mesh.xml.root_element();
        if !mesh.native(root) || mesh.local(root) != "model" {
            return Err(ThreeMfError::NotModel);
        }
        Ok(Self {
            mesh,
            issues: Vec::new(),
        })
    }

    fn invalid(&mut self, element: NodeId, name: &str) {
        let offset = self.mesh.at(element, name);
        self.issues.push(ThreeMfIssue::InvalidValue { offset });
    }

    /// A required whole-number attribute; an issue when it is missing or is
    /// not one.
    fn number(&mut self, element: NodeId, name: &str) -> Option<u64> {
        let parsed = self
            .mesh
            .value(element, name)
            .and_then(|value| value.parse().ok());
        if parsed.is_none() {
            self.invalid(element, name);
        }
        parsed
    }

    /// A `transform`: twelve numbers.
    fn transform(&mut self, element: NodeId) -> Option<Vec<Decimal>> {
        let value = self.mesh.value(element, "transform")?;
        let numbers: Option<Vec<Decimal>> = value
            .split_ascii_whitespace()
            .map(|number| number.parse().ok())
            .collect();
        match numbers {
            Some(numbers) if numbers.len() == 12 => Some(numbers),
            _ => {
                self.invalid(element, "transform");
                None
            }
        }
    }

    pub(crate) fn read(mut self) -> Result<ThreeMfDocument, ThreeMfError> {
        let root = self.mesh.xml.root_element();
        let unit_name = self.mesh.value(root, "unit");
        let length = match unit_name.as_deref() {
            None => LengthUnit::Millimetre,
            Some(name) => length_unit(name).unwrap_or_else(|| {
                self.invalid(root, "unit");
                LengthUnit::Millimetre
            }),
        };
        let unit = length.unit();
        self.mesh
            .mark(root, MeshNode::Mesh, vec![text("unit", length.ucum())]);

        let mut objects = Vec::new();
        let mut defined = HashSet::new();
        let resources = self.mesh.element(root, "resources");
        for object in resources.map_or_else(Vec::new, |r| self.mesh.elements(r, "object")) {
            if let Some(read) = self.object(object, &defined) {
                if !defined.insert(read.id) {
                    self.issues.push(ThreeMfIssue::DuplicateId {
                        offset: self.mesh.at(object, "id"),
                        id: read.id,
                    });
                }
                objects.push(read);
            }
        }

        let mut items = Vec::new();
        if let Some(build) = self.mesh.element(root, "build") {
            self.mesh.mark(build, MeshNode::Scene, Vec::new());
            for item in self.mesh.elements(build, "item") {
                let Some(object_id) = self.number(item, "objectid") else {
                    continue;
                };
                let ok = defined.contains(&object_id);
                if !ok {
                    self.issues.push(ThreeMfIssue::DanglingReference {
                        offset: self.mesh.at(item, "objectid"),
                        id: object_id,
                    });
                }
                let transform = self.transform(item);
                self.mesh
                    .mark(item, MeshNode::SceneNode, vec![flag("reference_ok", ok)]);
                items.push(ThreeMfItem {
                    offset: self.mesh.offset(item),
                    object_id,
                    transform,
                    node: item,
                });
            }
        }

        // The copy pushes nodes in the order the XML tree was built, so a
        // node keeps its id and the tables' ids hold in the new tree.
        let tree = self.mesh.build("code:3mf")?;
        self.issues.sort_by_key(ThreeMfIssue::offset);
        Ok(ThreeMfDocument {
            tree,
            part: None,
            unit,
            objects,
            items,
            issues: self.issues,
        })
    }

    /// One `object`, its mesh or its components; `None` without a usable id.
    fn object(&mut self, object: NodeId, defined: &HashSet<u64>) -> Option<ThreeMfObject> {
        let id = self.number(object, "id")?;
        let object_type = match self.mesh.value(object, "type") {
            None => ThreeMfObjectType::Model,
            Some(name) => ThreeMfObjectType::from_name(&name).unwrap_or_else(|| {
                self.invalid(object, "type");
                ThreeMfObjectType::Model
            }),
        };
        let name = self.mesh.value(object, "name");
        self.mesh.mark(
            object,
            MeshNode::Group,
            vec![
                text("id", id.to_string()),
                text("object_type", object_type.name()),
            ],
        );
        let (mut vertices, mut triangles) = (0, 0);
        if let Some(mesh) = self.mesh.element(object, "mesh") {
            for vertex in self.mesh.listed(mesh, "vertices", "vertex") {
                for axis in ["x", "y", "z"] {
                    let value = self.mesh.value(vertex, axis);
                    if value.and_then(|v| v.parse::<Decimal>().ok()).is_none() {
                        self.invalid(vertex, axis);
                    }
                }
                self.mesh.mark(vertex, MeshNode::Vertex, Vec::new());
                vertices += 1;
            }
            for triangle in self.mesh.listed(mesh, "triangles", "triangle") {
                let corners: Vec<Option<u64>> = ["v1", "v2", "v3"]
                    .into_iter()
                    .map(|corner| self.number(triangle, corner))
                    .collect();
                let mut ok = corners.iter().all(Option::is_some);
                for (corner, index) in ["v1", "v2", "v3"].into_iter().zip(&corners) {
                    if let Some(index) = *index
                        && index >= vertices as u64
                    {
                        ok = false;
                        self.issues.push(ThreeMfIssue::VertexIndexOutOfRange {
                            offset: self.mesh.at(triangle, corner),
                            index,
                        });
                    }
                }
                if let [Some(a), Some(b), Some(c)] = corners[..]
                    && (a == b || b == c || a == c)
                {
                    ok = false;
                    self.issues.push(ThreeMfIssue::DegenerateTriangle {
                        offset: self.mesh.offset(triangle),
                    });
                }
                self.mesh
                    .mark(triangle, MeshNode::Face, vec![flag("indices_ok", ok)]);
                triangles += 1;
            }
        }
        let mut components = Vec::new();
        for component in self.mesh.listed(object, "components", "component") {
            let Some(target) = self.number(component, "objectid") else {
                continue;
            };
            // A component may only place an object defined before it.
            let ok = defined.contains(&target);
            if !ok {
                self.issues.push(ThreeMfIssue::DanglingReference {
                    offset: self.mesh.at(component, "objectid"),
                    id: target,
                });
            }
            let transform = self.transform(component);
            self.mesh.mark(
                component,
                MeshNode::SceneNode,
                vec![flag("reference_ok", ok)],
            );
            components.push(ThreeMfComponent {
                offset: self.mesh.offset(component),
                object_id: target,
                transform,
                node: component,
            });
        }
        Some(ThreeMfObject {
            offset: self.mesh.offset(object),
            id,
            object_type,
            name,
            vertices,
            triangles,
            components,
            node: object,
        })
    }
}
