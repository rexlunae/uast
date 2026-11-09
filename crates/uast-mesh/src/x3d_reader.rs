//! Re-types an X3D document's XML into the mesh dialect.

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use uast_core::{MeshNode, NodeId};
use uast_xml::XmlDocument;

use crate::x3d_index_field::INDEX_FIELDS;
use crate::x3d_scope::X3dScope;
use crate::xml_mesh::{XmlMesh, flag};
use crate::{X3dDocument, X3dError, X3dGeometry, X3dGeometryKind, X3dIssue, X3dProfile};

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
        let profile = self.mesh.value(root, "profile").and_then(|name| {
            let profile = X3dProfile::from_name(&name);
            if profile.is_none() {
                let offset = self.mesh.at(root, "profile");
                self.issues.push(X3dIssue::InvalidValue { offset });
            }
            profile
        });
        let version = self.mesh.value(root, "version");
        self.mesh.mark(root, MeshNode::Asset, Vec::new());
        if let Some(head) = self.mesh.element(root, "head") {
            self.mesh.mark(head, MeshNode::Header, Vec::new());
        }
        if let Some(scene) = self.mesh.element(root, "Scene") {
            self.mesh.mark(scene, MeshNode::Scene, Vec::new());
            let mut scope = X3dScope::default();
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
    fn walk(&mut self, parent: NodeId, scope: &mut X3dScope) {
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
                        let mut inner = X3dScope::default();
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
    fn names(&mut self, element: NodeId, local: &str, scope: &mut X3dScope) {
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
    fn finish(&mut self, scope: X3dScope) {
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
    fn child(&self, element: NodeId, names: &[&str], scope: &X3dScope) -> Option<NodeId> {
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

    /// Whether a node inside a prototype takes `field` from the
    /// prototype's interface (`IS`), so that its value is not known until
    /// the prototype is instanced.
    fn connected(&self, node: NodeId, field: &str) -> bool {
        self.mesh.element(node, "IS").is_some_and(|is| {
            self.mesh
                .elements(is, "connect")
                .into_iter()
                .any(|connect| self.mesh.value(connect, "nodeField").as_deref() == Some(field))
        })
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
    fn geometry(&mut self, element: NodeId, kind: X3dGeometryKind, scope: &X3dScope) {
        if self.mesh.value(element, "USE").is_some() {
            self.mesh.mark(element, MeshNode::Primitive, Vec::new());
            return;
        }
        let coordinate = self.child(element, &["Coordinate", "CoordinateDouble"], scope);
        let points = coordinate
            .filter(|&coordinate| !self.connected(coordinate, "point"))
            .map(|coordinate| self.tuples(coordinate, "point", 3));
        let mut attributes = Vec::new();
        if let Some(field) = kind.index_field() {
            // An index list a prototype supplies is not known until the
            // prototype is instanced, so it is not checked and the node
            // gets no verdict; the lists beside it still are.
            let supplied = self.connected(element, field);
            let mut ok = true;
            let coord_index = if supplied {
                None
            } else {
                match self.indices(element, field) {
                    Some(indices) => {
                        ok &= self.range(element, field, &indices, points, kind.separated());
                        Some(indices)
                    }
                    // An absent list is an empty one.
                    None if self.mesh.value(element, field).is_none() => Some(Vec::new()),
                    None => {
                        ok = false;
                        None
                    }
                }
            };
            if matches!(
                kind,
                X3dGeometryKind::IndexedFaceSet | X3dGeometryKind::IndexedLineSet
            ) {
                ok &= self.attached(element, coord_index.as_deref(), scope);
            }
            if !supplied {
                attributes.push(flag("indices_ok", ok));
            }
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
    fn attached(&mut self, element: NodeId, coord_index: Option<&[i64]>, scope: &X3dScope) -> bool {
        let mut ok = true;
        for spec in &INDEX_FIELDS {
            let names: Vec<&str> = spec.nodes.iter().map(|(name, _)| *name).collect();
            let Some(node) = self.child(element, &names, scope) else {
                continue;
            };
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
            let size = (!self.connected(node, field)).then(|| self.tuples(node, field, width));
            if self.connected(element, spec.field) {
                continue;
            }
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
            // Per vertex, the list follows `coordIndex` position by
            // position, with its `-1`s in the same places; per face, it has
            // an index for each face. Neither is known when `coordIndex` is.
            let fits = coord_index.is_none_or(|coord_index| {
                if per_vertex {
                    indices.len() >= coord_index.len()
                        && coord_index
                            .iter()
                            .zip(&indices)
                            .all(|(&coord, &index)| (coord == -1) == (index == -1))
                } else {
                    let runs = coord_index
                        .split(|&index| index == -1)
                        .filter(|run| !run.is_empty())
                        .count();
                    indices.iter().filter(|&&index| index != -1).count() >= runs
                }
            });
            if !fits {
                ok = false;
                let offset = self.mesh.at(element, spec.field);
                self.issues.push(X3dIssue::IndexCountMismatch { offset });
            }
            ok &= self.range(element, spec.field, &indices, size, per_vertex);
        }
        ok
    }
}
