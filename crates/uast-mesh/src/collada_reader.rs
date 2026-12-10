//! Re-types a COLLADA document's XML into the mesh dialect.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use uast_core::{Decimal, LengthUnit, MeshNode, NodeId, Unit, XmlNode};
use uast_xml::XmlDocument;

use crate::xml_mesh::{XmlMesh, flag, text};
use crate::{
    ColladaDocument, ColladaError, ColladaGeometry, ColladaIssue, ColladaPrimitive,
    ColladaPrimitiveKind, ColladaSource, UpAxis,
};

/// The namespaces of COLLADA 1.4 and 1.5.
const NAMESPACES: [&str; 2] = [
    "http://www.collada.org/2005/11/COLLADASchema",
    "http://www.collada.org/2008/03/COLLADASchema",
];

/// The attributes whose `#id` values name an element of the document.
const REFERENCES: [&str; 3] = ["url", "source", "target"];

/// The unit a `meter` value is, when it is one.
fn length_unit(meter: Decimal) -> Option<LengthUnit> {
    [
        (Decimal::new(1, 0), LengthUnit::Metre),
        (Decimal::new(1, -2), LengthUnit::Centimetre),
        (Decimal::new(1, -3), LengthUnit::Millimetre),
        (Decimal::new(1, -6), LengthUnit::Micron),
        (Decimal::new(1, 3), LengthUnit::Kilometre),
        (Decimal::new(254, -4), LengthUnit::Inch),
        (Decimal::new(3048, -4), LengthUnit::Foot),
        (Decimal::new(9144, -4), LengthUnit::Yard),
    ]
    .into_iter()
    .find(|(value, _)| meter.cmp_value(value) == Ordering::Equal)
    .map(|(_, length)| length)
}

/// The whitespace-separated values of a list.
fn words(text: &str) -> Vec<&str> {
    text.split_ascii_whitespace().collect()
}

/// The state of one read.
pub(crate) struct ColladaReader<'a> {
    mesh: XmlMesh<'a>,
    issues: Vec<ColladaIssue>,
    /// The `id` of every element.
    ids: HashSet<String>,
    /// The elements a source or `vertices` element gives to an index, by id.
    sizes: HashMap<String, u64>,
}

impl<'a> ColladaReader<'a> {
    pub(crate) fn new(xml: XmlDocument<'a>) -> Result<Self, ColladaError> {
        let root = xml.root_element();
        let namespace = xml.namespace(root).map(str::to_string);
        if xml.local_name(root) != Some("COLLADA")
            || namespace
                .as_deref()
                .is_some_and(|namespace| !NAMESPACES.contains(&namespace))
        {
            return Err(ColladaError::NotCollada);
        }
        Ok(Self {
            mesh: XmlMesh::new(xml, namespace.as_deref()),
            issues: Vec::new(),
            ids: HashSet::new(),
            sizes: HashMap::new(),
        })
    }

    fn invalid(&mut self, element: NodeId, name: &str) {
        let offset = self.mesh.at(element, name);
        self.issues.push(ColladaIssue::InvalidValue { offset });
    }

    fn mismatch(&mut self, element: NodeId, name: &str) {
        let offset = self.mesh.at(element, name);
        self.issues.push(ColladaIssue::CountMismatch { offset });
    }

    /// A whole-number attribute: `default` when missing, an issue when it
    /// is not one.
    fn number(&mut self, element: NodeId, name: &str, default: Option<u64>) -> Option<u64> {
        let Some(value) = self.mesh.value(element, name) else {
            if default.is_none() {
                self.invalid(element, name);
            }
            return default;
        };
        let parsed = value.parse().ok();
        if parsed.is_none() {
            self.invalid(element, name);
        }
        parsed
    }

    /// An element's text as whole numbers; an issue when one is not.
    fn numbers(&mut self, element: NodeId) -> Option<Vec<u64>> {
        let text = self.mesh.xml.text(element);
        let parsed: Option<Vec<u64>> = words(&text).iter().map(|word| word.parse().ok()).collect();
        if parsed.is_none() {
            let offset = self.mesh.offset(element);
            self.issues.push(ColladaIssue::InvalidValue { offset });
        }
        parsed
    }

    /// The id a `#id` reference names; `None` for a reference outside the
    /// document or a value that is not one.
    fn fragment(&self, element: NodeId, name: &str) -> Option<String> {
        self.mesh
            .value(element, name)
            .and_then(|value| value.strip_prefix('#').map(str::to_string))
    }

    pub(crate) fn read(mut self) -> Result<ColladaDocument, ColladaError> {
        self.index_ids();
        self.check_references();

        let root = self.mesh.xml.root_element();
        let version = self.mesh.value(root, "version");
        self.check_version(root, version.as_deref());
        self.mesh.mark(root, MeshNode::Asset, Vec::new());
        let (meter, unit, up_axis) = self.asset(root);

        let mut geometries = Vec::new();
        for library in self.mesh.elements(root, "library_geometries") {
            for geometry in self.mesh.elements(library, "geometry") {
                geometries.push(self.geometry(geometry));
            }
        }

        for library in self.mesh.elements(root, "library_visual_scenes") {
            for scene in self.mesh.elements(library, "visual_scene") {
                self.mesh.mark(scene, MeshNode::Scene, Vec::new());
                self.nodes(scene);
            }
        }
        for library in self.mesh.elements(root, "library_nodes") {
            self.nodes(library);
        }
        let scene = self
            .mesh
            .element(root, "scene")
            .and_then(|scene| self.mesh.element(scene, "instance_visual_scene"))
            .and_then(|instance| self.fragment(instance, "url"));

        let tree = self.mesh.build("code:collada")?;
        self.issues.sort_by_key(ColladaIssue::offset);
        Ok(ColladaDocument {
            tree,
            version,
            meter,
            unit,
            up_axis,
            geometries,
            scene,
            issues: self.issues,
        })
    }

    /// An issue when the `version` is not one the namespace's schema is:
    /// 1.4 for the 2005 namespace, 1.5 for the 2008 one.
    fn check_version(&mut self, root: NodeId, version: Option<&str>) {
        let Some(version) = version else {
            return;
        };
        let family = match self.mesh.xml.namespace(root) {
            Some(namespace) if namespace == NAMESPACES[0] => "1.4",
            Some(_) => "1.5",
            None => return,
        };
        let ok = version == family
            || version
                .strip_prefix(family)
                .and_then(|rest| rest.strip_prefix('.'))
                .is_some_and(|patch| {
                    !patch.is_empty() && patch.bytes().all(|b| b.is_ascii_digit())
                });
        if !ok {
            self.invalid(root, "version");
        }
    }

    /// Records every element's `id`, and an issue for each repeated one.
    fn index_ids(&mut self) {
        for id in self.mesh.xml.tree().pre_order_ids() {
            if self.mesh.xml.kind(id) != Some(XmlNode::Element) {
                continue;
            }
            let Some(value) = self.mesh.value(id, "id") else {
                continue;
            };
            if !self.ids.insert(value.clone()) {
                self.issues.push(ColladaIssue::DuplicateId {
                    offset: self.mesh.at(id, "id"),
                    id: value,
                });
            }
        }
    }

    /// An issue for each `#id` reference to no element of the document.
    fn check_references(&mut self) {
        for id in self.mesh.xml.tree().pre_order_ids() {
            if self.mesh.xml.kind(id) != Some(XmlNode::Element) || !self.mesh.native(id) {
                continue;
            }
            for name in REFERENCES {
                if let Some(target) = self.fragment(id, name)
                    && !self.ids.contains(&target)
                {
                    self.issues.push(ColladaIssue::DanglingReference {
                        offset: self.mesh.at(id, name),
                        id: target,
                    });
                }
            }
        }
    }

    /// The `asset`'s unit and up axis, with COLLADA's defaults.
    fn asset(&mut self, root: NodeId) -> (Decimal, Option<Unit>, UpAxis) {
        let one = Decimal::from_integer(1);
        let Some(asset) = self.mesh.element(root, "asset") else {
            return (one, Some(LengthUnit::Metre.unit()), UpAxis::Y);
        };
        let mut meter = one;
        if let Some(unit) = self.mesh.element(asset, "unit")
            && let Some(value) = self.mesh.value(unit, "meter")
        {
            match value.parse::<Decimal>() {
                Ok(value) if value.significand() > 0 => meter = value,
                _ => self.invalid(unit, "meter"),
            }
        }
        let mut up_axis = UpAxis::Y;
        if let Some(element) = self.mesh.element(asset, "up_axis") {
            let name = self.mesh.xml.text(element);
            match UpAxis::from_name(name.trim()) {
                Some(axis) => up_axis = axis,
                None => {
                    let offset = self.mesh.offset(element);
                    self.issues.push(ColladaIssue::InvalidValue { offset });
                }
            }
        }
        let length = length_unit(meter);
        let mut attributes = vec![
            text("meter", meter.to_string()),
            text("up_axis", up_axis.name()),
        ];
        if let Some(length) = length {
            attributes.push(text("unit", length.ucum()));
        }
        self.mesh.mark(asset, MeshNode::Header, attributes);
        let unit = length.map(LengthUnit::unit);
        (meter, unit, up_axis)
    }

    /// The `node`s inside `parent`, and theirs, as scene nodes.
    fn nodes(&mut self, parent: NodeId) {
        for node in self.mesh.elements(parent, "node") {
            self.mesh.mark(node, MeshNode::SceneNode, Vec::new());
            self.nodes(node);
        }
    }

    /// One `geometry`: a group, and its `mesh` when it has one.
    fn geometry(&mut self, geometry: NodeId) -> ColladaGeometry {
        let id = self.mesh.value(geometry, "id");
        let name = self.mesh.value(geometry, "name");
        let attributes = id.iter().map(|id| text("id", id.clone())).collect();
        self.mesh.mark(geometry, MeshNode::Group, attributes);
        let mut sources = Vec::new();
        let mut primitives = Vec::new();
        if let Some(mesh) = self.mesh.element(geometry, "mesh") {
            self.mesh.mark(mesh, MeshNode::Mesh, Vec::new());
            for source in self.mesh.elements(mesh, "source") {
                sources.push(self.source(source));
            }
            if let Some(vertices) = self.mesh.element(mesh, "vertices") {
                self.vertices(vertices);
            }
            for child in self.mesh.xml.child_elements(mesh) {
                if !self.mesh.native(child) {
                    continue;
                }
                if let Some(kind) = ColladaPrimitiveKind::from_name(self.mesh.local(child))
                    && let Some(primitive) = self.primitive(child, kind)
                {
                    primitives.push(primitive);
                }
            }
        }
        ColladaGeometry {
            offset: self.mesh.offset(geometry),
            id,
            name,
            sources,
            primitives,
            node: geometry,
        }
    }

    /// One `source`: its array's count against its values, and its
    /// accessor's reach against the array.
    fn source(&mut self, source: NodeId) -> ColladaSource {
        let before = self.issues.len();
        let id = self.mesh.value(source, "id");
        let mut ok = true;
        let array = self
            .mesh
            .xml
            .child_elements(source)
            .into_iter()
            .find(|&child| self.mesh.native(child) && self.mesh.local(child).ends_with("_array"));
        let mut values = None;
        if let Some(array) = array {
            let held = words(&self.mesh.xml.text(array)).len() as u64;
            if let Some(count) = self.number(array, "count", None)
                && count != held
            {
                ok = false;
                self.mismatch(array, "count");
            }
            values = Some(held);
        }
        let accessor = self
            .mesh
            .element(source, "technique_common")
            .and_then(|technique| self.mesh.element(technique, "accessor"));
        let (mut count, mut stride) = (None, 1);
        if let Some(accessor) = accessor {
            count = self.number(accessor, "count", None);
            stride = self.number(accessor, "stride", Some(1)).unwrap_or(1);
            let start = self.number(accessor, "offset", Some(0)).unwrap_or(0);
            let params = self.mesh.elements(accessor, "param").len() as u64;
            // The last element needs only the values its params read.
            if let (Some(count), Some(values)) = (count, values)
                && count > 0
            {
                let end = (count - 1)
                    .checked_mul(stride)
                    .and_then(|n| n.checked_add(start))
                    .and_then(|n| n.checked_add(params.max(1)));
                if end.is_none_or(|end| end > values) {
                    ok = false;
                    self.mismatch(accessor, "count");
                }
            }
        }
        // A count, stride or offset that is not a number leaves the source
        // unchecked.
        ok &= self.issues.len() == before;
        if let (Some(id), Some(count)) = (&id, count) {
            self.sizes.insert(id.clone(), count);
        }
        self.mesh
            .mark(source, MeshNode::Accessor, vec![flag("count_ok", ok)]);
        ColladaSource {
            offset: self.mesh.offset(source),
            id,
            count,
            stride,
            node: source,
        }
    }

    /// A `vertices` element gives an index the elements of the sources its
    /// inputs read.
    fn vertices(&mut self, vertices: NodeId) {
        let Some(id) = self.mesh.value(vertices, "id") else {
            return;
        };
        let size = self
            .mesh
            .elements(vertices, "input")
            .into_iter()
            .filter_map(|input| self.fragment(input, "source"))
            .filter_map(|source| self.sizes.get(&source).copied())
            .min();
        if let Some(size) = size {
            self.sizes.insert(id, size);
        }
    }

    /// One primitive: its declared count against its indices, and each
    /// index against the source its input reads.
    fn primitive(
        &mut self,
        element: NodeId,
        kind: ColladaPrimitiveKind,
    ) -> Option<ColladaPrimitive> {
        let before = self.issues.len();
        let count = self.number(element, "count", None)?;
        let material = self.mesh.value(element, "material");

        // The inputs by offset, with the elements each may index.
        let mut stride = 0;
        let mut limits: HashMap<u64, u64> = HashMap::new();
        for input in self.mesh.elements(element, "input") {
            let Some(offset) = self.number(input, "offset", None) else {
                continue;
            };
            let Some(next) = offset.checked_add(1) else {
                self.invalid(input, "offset");
                continue;
            };
            stride = stride.max(next);
            if let Some(size) = self
                .fragment(input, "source")
                .and_then(|source| self.sizes.get(&source).copied())
            {
                let limit = limits.entry(offset).or_insert(size);
                *limit = (*limit).min(size);
            }
        }
        let stride = stride.max(1);

        // The index lists: each `<p>`, and a polygon-with-holes' outline
        // and holes.
        let ps = self.mesh.elements(element, "p");
        let phs = if kind == ColladaPrimitiveKind::Polygons {
            self.mesh.elements(element, "ph")
        } else {
            Vec::new()
        };
        let mut lists = Vec::new();
        for &p in &ps {
            lists.push((p, self.numbers(p)));
        }
        for &ph in &phs {
            let mut parts = self.mesh.elements(ph, "p");
            parts.extend(self.mesh.elements(ph, "h"));
            for part in parts {
                lists.push((part, self.numbers(part)));
            }
        }
        let sides = match kind {
            ColladaPrimitiveKind::Polylist => match self.mesh.element(element, "vcount") {
                Some(vcount) => self.numbers(vcount),
                None => Some(Vec::new()),
            },
            _ => None,
        };
        // A value that is not a number leaves the counts unchecked.
        let mut count_ok = self.issues.len() == before;
        let held: u64 = lists
            .iter()
            .map(|(_, list)| list.as_ref().map_or(0, |l| l.len() as u64))
            .sum();

        if let Some(each) = kind.fixed_vertices() {
            let expected = count.checked_mul(each).and_then(|n| n.checked_mul(stride));
            if ps.len() > 1 || expected != Some(held) {
                count_ok = false;
                self.mismatch(element, "count");
            }
        } else if let Some(sides) = sides {
            let total = sides.iter().try_fold(0u64, |sum, &n| sum.checked_add(n));
            if sides.len() as u64 != count
                || ps.len() > 1
                || sides.iter().any(|&n| n < kind.least_vertices())
                || total.and_then(|t| t.checked_mul(stride)) != Some(held)
            {
                count_ok = false;
                self.mismatch(element, "count");
            }
        } else if kind != ColladaPrimitiveKind::Polylist {
            if (ps.len() + phs.len()) as u64 != count {
                count_ok = false;
                self.mismatch(element, "count");
            }
            for (p, list) in &lists {
                if let Some(list) = list {
                    let n = list.len() as u64;
                    if !n.is_multiple_of(stride) || n / stride < kind.least_vertices() {
                        count_ok = false;
                        let offset = self.mesh.offset(*p);
                        self.issues.push(ColladaIssue::CountMismatch { offset });
                    }
                }
            }
        }

        let mut indices_ok = true;
        for (p, list) in &lists {
            let Some(list) = list else {
                indices_ok = false;
                continue;
            };
            let past = list.iter().enumerate().find_map(|(at, &index)| {
                let limit = limits.get(&(at as u64 % stride))?;
                (index >= *limit).then_some(index)
            });
            if let Some(index) = past {
                indices_ok = false;
                let offset = self.mesh.offset(*p);
                self.issues
                    .push(ColladaIssue::IndexOutOfRange { offset, index });
            }
        }

        self.mesh.mark(
            element,
            MeshNode::Primitive,
            vec![
                text("kind", kind.name()),
                flag("count_ok", count_ok),
                flag("indices_ok", indices_ok),
            ],
        );
        Some(ColladaPrimitive {
            offset: self.mesh.offset(element),
            kind,
            count,
            material,
            node: element,
        })
    }
}
