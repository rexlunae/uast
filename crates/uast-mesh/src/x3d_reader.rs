//! Re-types an X3D document's XML into the mesh dialect.

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};

use uast_core::{MeshNode, NodeId};
use uast_xml::XmlDocument;

use crate::xml_mesh::{XmlMesh, flag};
use crate::{X3dDocument, X3dError, X3dGeometry, X3dGeometryKind, X3dIssue};

/// The nodes that group others under a transform, a choice or a level of
/// detail.
const GROUPING: [&str; 21] = [
    "Anchor",
    "Billboard",
    "CADAssembly",
    "CADFace",
    "CADLayer",
    "CADPart",
    "Collision",
    "GeoLOD",
    "GeoLocation",
    "GeoTransform",
    "Group",
    "HAnimHumanoid",
    "HAnimJoint",
    "HAnimSegment",
    "HAnimSite",
    "LOD",
    "LayoutGroup",
    "ScreenGroup",
    "StaticGroup",
    "Switch",
    "Transform",
];

/// The values of a multiple-valued field, split at whitespace and commas.
fn values(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| c.is_ascii_whitespace() || c == ',')
        .filter(|value| !value.is_empty())
}

/// The names one scope defines: the document's scene, or a prototype's body.
#[derive(Default)]
struct Scope {
    /// Each `DEF` name, with the node type and element it defines.
    defs: HashMap<String, (String, NodeId)>,
    /// Names a `ROUTE` may also use: those an `IMPORT` brings in.
    imports: HashSet<String>,
    /// The `ROUTE` ends to check once the scope is read: the element, the
    /// attribute, and the name.
    routes: Vec<(NodeId, &'static str, String)>,
}

/// An index list to check against the node it indexes.
struct IndexField {
    field: &'static str,
    /// The nodes it may index, with the values one of each holds.
    nodes: &'static [(&'static str, usize)],
    /// The field saying whether it gives values per vertex or per face.
    per_vertex: Option<&'static str>,
}

/// The index lists an `IndexedFaceSet` or `IndexedLineSet` has beside
/// `coordIndex`.
const INDEX_FIELDS: [IndexField; 3] = [
    IndexField {
        field: "colorIndex",
        nodes: &[("Color", 3), ("ColorRGBA", 4)],
        per_vertex: Some("colorPerVertex"),
    },
    IndexField {
        field: "normalIndex",
        nodes: &[("Normal", 3)],
        per_vertex: Some("normalPerVertex"),
    },
    IndexField {
        field: "texCoordIndex",
        nodes: &[("TextureCoordinate", 2)],
        per_vertex: None,
    },
];

/// The state of one read.
pub(crate) struct X3dReader<'a> {
    mesh: XmlMesh<'a>,
    issues: Vec<X3dIssue>,
    geometries: Vec<X3dGeometry>,
    /// The tuples each node read so far holds, so that a node reached
    /// again through `USE` is counted, and reported, once.
    counted: HashMap<NodeId, u64>,
}

impl<'a> X3dReader<'a> {
    pub(crate) fn new(xml: XmlDocument<'a>) -> Result<Self, X3dError> {
        let root = xml.root_element();
        if xml.local_name(root) != Some("X3D") {
            return Err(X3dError::NotX3d);
        }
        let namespace = xml.namespace(root).map(str::to_string);
        Ok(Self {
            mesh: XmlMesh::new(xml, namespace.as_deref()),
            issues: Vec::new(),
            geometries: Vec::new(),
            counted: HashMap::new(),
        })
    }

    pub(crate) fn read(mut self) -> Result<X3dDocument, X3dError> {
        let root = self.mesh.xml.root_element();
        let profile = self.mesh.value(root, "profile");
        let version = self.mesh.value(root, "version");
        self.mesh.mark(root, MeshNode::Asset, Vec::new());
        if let Some(head) = self.mesh.element(root, "head") {
            self.mesh.mark(head, MeshNode::Header, Vec::new());
        }
        if let Some(scene) = self.mesh.element(root, "Scene") {
            self.mesh.mark(scene, MeshNode::Scene, Vec::new());
            let mut scope = Scope::default();
            self.walk(scene, &mut scope);
            self.finish(scope);
        }
        let tree = self.mesh.build("code:x3d")?;
        self.issues.sort_by_key(X3dIssue::offset);
        Ok(X3dDocument {
            tree,
            profile,
            version,
            geometries: self.geometries,
            issues: self.issues,
        })
    }

    /// The nodes inside `parent`, in document order, so that a `USE` sees
    /// only the names defined before it.
    fn walk(&mut self, parent: NodeId, scope: &mut Scope) {
        for child in self.mesh.xml.child_elements(parent) {
            if !self.mesh.native(child) {
                continue;
            }
            let local = self.mesh.local(child);
            self.names(child, local, scope);
            match local {
                "ROUTE" => {
                    for end in ["fromNode", "toNode"] {
                        if let Some(name) = self.mesh.value(child, end) {
                            scope.routes.push((child, end, name));
                        }
                    }
                    continue;
                }
                "IMPORT" => {
                    let name = self
                        .mesh
                        .value(child, "AS")
                        .or_else(|| self.mesh.value(child, "exportedDEF"));
                    scope.imports.extend(name);
                    continue;
                }
                "ProtoDeclare" => {
                    // A prototype's body is a scope of its own.
                    if let Some(body) = self.mesh.element(child, "ProtoBody") {
                        let mut inner = Scope::default();
                        self.walk(body, &mut inner);
                        self.finish(inner);
                    }
                    continue;
                }
                "ExternProtoDeclare" | "ProtoInterface" => continue,
                _ => {}
            }
            if GROUPING.contains(&local) {
                self.mesh.mark(child, MeshNode::SceneNode, Vec::new());
            } else {
                let kind = match local {
                    "Shape" => Some(MeshNode::Group),
                    "Coordinate" | "CoordinateDouble" => Some(MeshNode::Accessor),
                    "Normal" => Some(MeshNode::Normal),
                    "TextureCoordinate" => Some(MeshNode::TextureCoordinate),
                    _ => None,
                };
                if let Some(kind) = kind {
                    self.mesh.mark(child, kind, Vec::new());
                }
            }
            self.walk(child, scope);
            if let Some(kind) = X3dGeometryKind::from_name(local) {
                self.geometry(child, kind, scope);
            }
        }
    }

    /// Checks a node's `USE` against the names defined before it, and
    /// defines its `DEF`.
    fn names(&mut self, element: NodeId, local: &str, scope: &mut Scope) {
        if let Some(name) = self.mesh.value(element, "USE") {
            match scope.defs.get(&name) {
                None => self.issues.push(X3dIssue::UndefinedUse {
                    offset: self.mesh.at(element, "USE"),
                    name,
                }),
                Some((defined, _)) if defined != local => {
                    self.issues.push(X3dIssue::UseTypeMismatch {
                        offset: self.mesh.at(element, "USE"),
                        name,
                    });
                }
                Some(_) => {}
            }
        }
        if let Some(name) = self.mesh.value(element, "DEF") {
            match scope.defs.entry(name) {
                Entry::Occupied(entry) => self.issues.push(X3dIssue::DuplicateDef {
                    offset: self.mesh.at(element, "DEF"),
                    name: entry.key().clone(),
                }),
                Entry::Vacant(entry) => {
                    entry.insert((local.to_string(), element));
                }
            }
        }
    }

    /// Checks a scope's routes, which may name any node of the scope.
    fn finish(&mut self, scope: Scope) {
        for (element, end, name) in scope.routes {
            if !scope.defs.contains_key(&name) && !scope.imports.contains(&name) {
                self.issues.push(X3dIssue::UndefinedUse {
                    offset: self.mesh.at(element, end),
                    name,
                });
            }
        }
    }

    /// The first child of `element` named one of `names`, or the node a
    /// `USE` there names.
    fn child(&self, element: NodeId, names: &[&str], scope: &Scope) -> Option<NodeId> {
        let child = self
            .mesh
            .xml
            .child_elements(element)
            .into_iter()
            .find(|&child| self.mesh.native(child) && names.contains(&self.mesh.local(child)))?;
        match self.mesh.value(child, "USE") {
            Some(name) => scope
                .defs
                .get(&name)
                .filter(|(local, _)| local == self.mesh.local(child))
                .map(|&(_, node)| node),
            None => Some(child),
        }
    }

    /// Whether a node inside a prototype takes its fields from the
    /// prototype's interface (`IS`), so that what it holds is not known
    /// until it is instanced.
    fn connected(&self, node: NodeId) -> bool {
        self.mesh.element(node, "IS").is_some()
    }

    /// The tuples of `width` values a field of `node` holds; an issue when
    /// a value is not a number or the values are not whole tuples.
    fn tuples(&mut self, node: NodeId, field: &str, width: usize) -> u64 {
        if let Some(&count) = self.counted.get(&node) {
            return count;
        }
        let count = self.count(node, field, width);
        self.counted.insert(node, count);
        count
    }

    fn count(&mut self, node: NodeId, field: &str, width: usize) -> u64 {
        let Some(text) = self.mesh.value(node, field) else {
            return 0;
        };
        let mut count = 0;
        let mut ok = true;
        for value in values(&text) {
            ok &= value.parse::<f64>().is_ok();
            count += 1;
        }
        if !ok || count % width != 0 {
            let offset = self.mesh.at(node, field);
            self.issues.push(X3dIssue::InvalidValue { offset });
        }
        (count / width) as u64
    }

    /// An index field's values; `None`, with an issue, when one is not an
    /// integer.
    fn indices(&mut self, element: NodeId, field: &str) -> Option<Vec<i64>> {
        let text = self.mesh.value(element, field)?;
        let parsed: Option<Vec<i64>> = values(&text).map(|value| value.parse().ok()).collect();
        if parsed.is_none() {
            let offset = self.mesh.at(element, field);
            self.issues.push(X3dIssue::InvalidValue { offset });
        }
        parsed
    }

    /// The first index of `indices` outside `0..size` (or below `-1`, where
    /// `-1` separates runs), with an issue for it.
    fn range(
        &mut self,
        element: NodeId,
        field: &str,
        indices: &[i64],
        size: Option<u64>,
        separated: bool,
    ) -> bool {
        let past = indices.iter().copied().find(|&index| {
            if index == -1 {
                return !separated;
            }
            index < -1 || size.is_some_and(|size| index as u64 >= size)
        });
        if let Some(index) = past {
            let offset = self.mesh.at(element, field);
            self.issues
                .push(X3dIssue::IndexOutOfRange { offset, index });
        }
        past.is_none()
    }

    /// One geometry node: its points, and its indices against them.
    fn geometry(&mut self, element: NodeId, kind: X3dGeometryKind, scope: &Scope) {
        if self.mesh.value(element, "USE").is_some() {
            self.mesh.mark(element, MeshNode::Primitive, Vec::new());
            return;
        }
        let coordinate = self.child(element, &["Coordinate", "CoordinateDouble"], scope);
        let points = coordinate
            .filter(|&coordinate| !self.connected(coordinate))
            .map(|coordinate| self.tuples(coordinate, "point", 3));
        let mut attributes = Vec::new();
        if let Some(field) = kind.index_field() {
            let mut ok = true;
            if let Some(indices) = self.indices(element, field) {
                ok &= self.range(element, field, &indices, points, kind.separated());
                if matches!(
                    kind,
                    X3dGeometryKind::IndexedFaceSet | X3dGeometryKind::IndexedLineSet
                ) {
                    ok &= self.attached(element, &indices, scope);
                }
            } else {
                ok = self.mesh.value(element, field).is_none();
            }
            attributes.push(flag("indices_ok", ok));
        }
        self.mesh.mark(element, MeshNode::Primitive, attributes);
        self.geometries.push(X3dGeometry {
            offset: self.mesh.offset(element),
            kind,
            def: self.mesh.value(element, "DEF"),
            points,
            node: element,
        });
    }

    /// Checks the colour, normal and texture-coordinate index lists of a
    /// face or line set against `coord_index` and the nodes they index.
    fn attached(&mut self, element: NodeId, coord_index: &[i64], scope: &Scope) -> bool {
        let runs = coord_index
            .split(|&index| index == -1)
            .filter(|run| !run.is_empty())
            .count();
        let mut ok = true;
        for spec in &INDEX_FIELDS {
            let names: Vec<&str> = spec.nodes.iter().map(|(name, _)| *name).collect();
            let Some(node) = self.child(element, &names, scope) else {
                continue;
            };
            let Some(indices) = self.indices(element, spec.field) else {
                ok &= self.mesh.value(element, spec.field).is_none();
                continue;
            };
            if indices.is_empty() {
                continue;
            }
            let per_vertex = spec.per_vertex.is_none_or(|field| {
                self.mesh
                    .value(element, field)
                    .is_none_or(|value| value != "false")
            });
            let fits = if per_vertex {
                indices.len() >= coord_index.len()
            } else {
                indices.iter().filter(|&&index| index != -1).count() >= runs
            };
            if !fits {
                ok = false;
                let offset = self.mesh.at(element, spec.field);
                self.issues.push(X3dIssue::IndexCountMismatch { offset });
            }
            let local = self.mesh.local(node);
            let width = spec
                .nodes
                .iter()
                .find(|(name, _)| *name == local)
                .map_or(3, |&(_, width)| width);
            let field = match local {
                "Normal" => "vector",
                "TextureCoordinate" => "point",
                _ => "color",
            };
            let size = (!self.connected(node)).then(|| self.tuples(node, field, width));
            ok &= self.range(element, spec.field, &indices, size, per_vertex);
        }
        ok
    }
}
