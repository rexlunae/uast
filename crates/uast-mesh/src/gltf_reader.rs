//! Re-types a glTF asset's JSON tree into the mesh dialect and reads the
//! tables and geometry it describes.

use std::collections::HashMap;

use uast_core::{AttributeValue, MeshNode, NodeId, NodeType, Span, Tree, TreeBuilder};

use crate::buffer_data::BufferData;
use crate::gltf_member::Member;
use crate::primitive_refs::PrimitiveRefs;
use crate::{
    AccessorType, ComponentType, GltfAccessor, GltfBuffer, GltfBufferView, GltfCollection,
    GltfError, GltfIssue, GltfPrimitive, GltfProperty, MeshLimits, PrimitiveMode,
};

type Attributes = Vec<(String, AttributeValue)>;

/// Reads one glTF JSON document, which starts at byte `base` of the file.
pub(crate) struct Reader<'a> {
    text: &'a str,
    json: &'a Tree,
    base: u64,
    bin: Option<&'a [u8]>,
    limits: MeshLimits,
    items: u64,
    retype: HashMap<NodeId, (MeshNode, Attributes)>,
    data: Vec<Option<BufferData<'a>>>,
    /// Per accessor, whether it has no `bufferView` member and so is zeros.
    zero_filled: Vec<bool>,
    pub(crate) builder: TreeBuilder,
    pub(crate) buffers: Vec<GltfBuffer>,
    pub(crate) buffer_views: Vec<GltfBufferView>,
    pub(crate) accessors: Vec<GltfAccessor>,
    pub(crate) primitives: Vec<GltfPrimitive>,
    pub(crate) issues: Vec<GltfIssue>,
}

fn integer(key: &str, value: usize) -> (String, AttributeValue) {
    (key.to_string(), AttributeValue::Integer(value as i64))
}

fn flag(key: &str, value: bool) -> (String, AttributeValue) {
    (key.to_string(), AttributeValue::Flag(value))
}

impl<'a> Reader<'a> {
    pub(crate) fn new(
        text: &'a str,
        json: &'a Tree,
        base: u64,
        bin: Option<&'a [u8]>,
        limits: MeshLimits,
    ) -> Self {
        Self {
            text,
            json,
            base,
            bin,
            limits,
            items: 0,
            retype: HashMap::new(),
            data: Vec::new(),
            zero_filled: Vec::new(),
            builder: TreeBuilder::new(),
            buffers: Vec::new(),
            buffer_views: Vec::new(),
            accessors: Vec::new(),
            primitives: Vec::new(),
            issues: Vec::new(),
        }
    }

    // ----- reading the JSON tree -----

    fn offset(&self, id: NodeId) -> u64 {
        self.base + self.json.node(id).span.start
    }

    fn source(&self, id: NodeId) -> &'a str {
        let span = self.json.node(id).span;
        &self.text[span.start as usize..span.end as usize]
    }

    /// The structural children of a node: everything but tokens.
    fn children(&self, id: NodeId) -> Vec<NodeId> {
        self.json
            .node(id)
            .children
            .iter()
            .copied()
            .filter(|&child| self.json.node(child).node_type != NodeType::TOKEN)
            .collect()
    }

    /// A string node's value, with its escapes decoded.
    fn string(&self, id: NodeId) -> Option<String> {
        if self.json.node(id).node_type != NodeType::STRING {
            return None;
        }
        serde_json::from_str(self.source(id)).ok()
    }

    /// A number node that holds a non-negative integer: `3`, or `3.0`.
    fn unsigned(&self, id: NodeId) -> Option<u64> {
        if self.json.node(id).node_type != NodeType::NUMBER {
            return None;
        }
        let text = self.source(id);
        text.parse::<u64>().ok().or_else(|| {
            let value: f64 = text.parse().ok()?;
            (value >= 0.0 && value.fract() == 0.0 && value < 9.007_199_254_740_992e15)
                .then_some(value as u64)
        })
    }

    fn boolean(&self, id: NodeId) -> Option<bool> {
        if self.json.node(id).node_type != NodeType::BOOLEAN {
            return None;
        }
        Some(self.source(id) == "true")
    }

    fn members(&self, id: NodeId) -> Option<Vec<Member>> {
        if self.json.node(id).node_type != NodeType::OBJECT {
            return None;
        }
        Some(
            self.children(id)
                .into_iter()
                .map(|member| {
                    let parts = self.children(member);
                    Member {
                        key: self.string(parts[0]).unwrap_or_default(),
                        value: parts[1],
                    }
                })
                .collect(),
        )
    }

    fn get(members: &[Member], key: &str) -> Option<NodeId> {
        members.iter().find(|m| m.key == key).map(|m| m.value)
    }

    fn elements(&self, id: NodeId) -> Result<Vec<NodeId>, GltfError> {
        if self.json.node(id).node_type != NodeType::ARRAY {
            return Err(GltfError::Shape {
                offset: self.offset(id),
                expected: "an array",
            });
        }
        Ok(self.children(id))
    }

    fn object(&self, id: NodeId) -> Result<Vec<Member>, GltfError> {
        self.members(id).ok_or(GltfError::Shape {
            offset: self.offset(id),
            expected: "an object",
        })
    }

    /// An optional non-negative integer property; a value of another kind is
    /// an issue and reads as absent.
    fn property(&mut self, members: &[Member], property: GltfProperty) -> Option<u64> {
        let id = Self::get(members, property.key())?;
        let value = self.unsigned(id);
        if value.is_none() {
            self.invalid(id, property);
        }
        value
    }

    fn invalid(&mut self, id: NodeId, property: GltfProperty) {
        self.issues.push(GltfIssue::InvalidValue {
            offset: self.offset(id),
            property,
        });
    }

    /// A reference by index into `collection`, which has `len` elements.
    fn reference(
        &mut self,
        members: &[Member],
        key: &str,
        collection: GltfCollection,
        len: usize,
    ) -> Option<usize> {
        let id = Self::get(members, key)?;
        self.index(id, collection, len)
    }

    fn index(&mut self, id: NodeId, collection: GltfCollection, len: usize) -> Option<usize> {
        let Some(index) = self.unsigned(id) else {
            self.issues.push(GltfIssue::InvalidValue {
                offset: self.offset(id),
                property: GltfProperty::Index,
            });
            return None;
        };
        if index >= len as u64 {
            self.issues.push(GltfIssue::DanglingReference {
                offset: self.offset(id),
                collection,
                index,
            });
            return None;
        }
        Some(index as usize)
    }

    fn count(&mut self, count: u64) -> Result<(), GltfError> {
        let total = self.items.saturating_add(count);
        if total > self.limits.max_items {
            return Err(GltfError::TooLarge {
                declared: total,
                limit: self.limits.max_items,
            });
        }
        self.items = total;
        Ok(())
    }

    // ----- interpreting the asset -----

    /// Reads the tables and the geometry, and decides how each JSON node is
    /// re-typed. `asset` re-types the top-level object as the `Asset`, which a
    /// `.gltf` document does and a GLB, whose `Asset` is the whole file, does
    /// not.
    pub(crate) fn interpret(&mut self, asset: bool) -> Result<(), GltfError> {
        let body = self.json.body().expect("a JSON tree has a body");
        let top = self.object(body)?;
        self.version(&top, body)?;

        let mut lists: HashMap<GltfCollection, Vec<NodeId>> = HashMap::new();
        for collection in GltfCollection::ALL {
            if let Some(id) = Self::get(&top, collection.key()) {
                lists.insert(collection, self.elements(id)?);
            }
        }
        let list = |collection| lists.get(&collection).cloned().unwrap_or_default();
        let (scenes, nodes, meshes) = (
            list(GltfCollection::Scenes),
            list(GltfCollection::Nodes),
            list(GltfCollection::Meshes),
        );
        let (accessors, views, buffers) = (
            list(GltfCollection::Accessors),
            list(GltfCollection::BufferViews),
            list(GltfCollection::Buffers),
        );

        self.read_buffers(&buffers)?;
        self.read_buffer_views(&views)?;
        self.read_accessors(&accessors)?;
        let primitives = self.read_meshes(&meshes, accessors.len())?;
        self.read_nodes(&nodes, meshes.len())?;
        self.read_scenes(&scenes, nodes.len())?;
        self.reference(&top, "scene", GltfCollection::Scenes, scenes.len());

        for refs in primitives {
            self.geometry(refs)?;
        }
        if asset {
            self.retype
                .insert(body, (MeshNode::Asset, vec![flag("binary", false)]));
        }
        Ok(())
    }

    /// Checks `asset.version`: glTF 2 is what this reader reads.
    fn version(&self, top: &[Member], body: NodeId) -> Result<(), GltfError> {
        let missing = GltfError::Shape {
            offset: self.offset(body),
            expected: "an `asset` object with a `version`",
        };
        let asset = Self::get(top, "asset").ok_or(missing.clone())?;
        let asset = self.members(asset).ok_or(missing.clone())?;
        let version = Self::get(&asset, "version").ok_or(missing.clone())?;
        let text = self.string(version).ok_or(missing)?;
        if text.split('.').next() != Some("2") {
            return Err(GltfError::Unsupported {
                offset: self.offset(version),
                what: "a glTF version other than 2",
            });
        }
        Ok(())
    }

    fn read_buffers(&mut self, buffers: &[NodeId]) -> Result<(), GltfError> {
        for (index, &id) in buffers.iter().enumerate() {
            let members = self.object(id)?;
            let byte_length = self.required(&members, id, GltfProperty::ByteLength);
            let uri = match Self::get(&members, "uri") {
                Some(value) => {
                    let uri = self.string(value);
                    if uri.is_none() {
                        self.invalid(value, GltfProperty::Uri);
                    }
                    uri
                }
                None => None,
            };
            // A GLB's binary chunk is buffer 0 when that buffer has no URI.
            let data = match &uri {
                Some(uri) => crate::base64::data_uri(uri).map(BufferData::Owned),
                None if index == 0 => self.bin.map(BufferData::Borrowed),
                None => None,
            };
            let mut attributes = vec![integer("index", index)];
            if let Some(data) = &data {
                let actual = data.bytes().len() as u64;
                // A binary chunk may be padded by up to three bytes.
                let slack = if uri.is_none() { 3 } else { 0 };
                let ok = byte_length <= actual && actual <= byte_length.saturating_add(slack);
                if !ok {
                    self.issues.push(GltfIssue::BufferLength {
                        offset: self.offset(id),
                        buffer: index,
                        declared: byte_length,
                        actual,
                    });
                }
                attributes.push(flag("length_ok", ok));
            }
            self.buffers.push(GltfBuffer {
                offset: self.offset(id),
                byte_length,
                uri,
                loaded: data.is_some(),
            });
            self.data.push(data);
            self.retype.insert(id, (MeshNode::Buffer, attributes));
        }
        Ok(())
    }

    /// A property glTF requires; its absence is an issue and reads as zero.
    fn required(&mut self, members: &[Member], id: NodeId, property: GltfProperty) -> u64 {
        if Self::get(members, property.key()).is_none() {
            self.invalid(id, property);
            return 0;
        }
        self.property(members, property).unwrap_or(0)
    }

    fn read_buffer_views(&mut self, views: &[NodeId]) -> Result<(), GltfError> {
        for (index, &id) in views.iter().enumerate() {
            let members = self.object(id)?;
            let buffer = match Self::get(&members, "buffer") {
                Some(value) => self.index(value, GltfCollection::Buffers, self.buffers.len()),
                None => {
                    self.invalid(id, GltfProperty::Buffer);
                    None
                }
            };
            let byte_offset = self
                .property(&members, GltfProperty::ByteOffset)
                .unwrap_or(0);
            let byte_length = self.required(&members, id, GltfProperty::ByteLength);
            let byte_stride = self.property(&members, GltfProperty::ByteStride);
            if let Some(stride) = byte_stride
                && (!(4..=252).contains(&stride) || !stride.is_multiple_of(4))
            {
                let value = Self::get(&members, "byteStride").expect("it was read");
                self.invalid(value, GltfProperty::ByteStride);
            }
            let bounds_ok = buffer.map(|buffer| {
                byte_offset
                    .checked_add(byte_length)
                    .is_some_and(|end| end <= self.buffers[buffer].byte_length)
            });
            if bounds_ok == Some(false) {
                self.issues.push(GltfIssue::BufferViewOutOfBounds {
                    offset: self.offset(id),
                    buffer_view: index,
                });
            }
            let mut attributes = vec![integer("index", index)];
            if let Some(ok) = bounds_ok {
                attributes.push(flag("bounds_ok", ok));
            }
            self.buffer_views.push(GltfBufferView {
                offset: self.offset(id),
                buffer,
                byte_offset,
                byte_length,
                byte_stride,
                bounds_ok,
            });
            self.retype.insert(id, (MeshNode::BufferView, attributes));
        }
        Ok(())
    }

    fn read_accessors(&mut self, accessors: &[NodeId]) -> Result<(), GltfError> {
        for (index, &id) in accessors.iter().enumerate() {
            let members = self.object(id)?;
            self.zero_filled
                .push(Self::get(&members, "bufferView").is_none());
            let buffer_view = self.reference(
                &members,
                "bufferView",
                GltfCollection::BufferViews,
                self.buffer_views.len(),
            );
            let byte_offset = self
                .property(&members, GltfProperty::ByteOffset)
                .unwrap_or(0);
            let code = self.required(&members, id, GltfProperty::ComponentType);
            let component_type = ComponentType::from_code(code);
            if component_type.is_none()
                && let Some(value) = Self::get(&members, "componentType")
            {
                self.invalid(value, GltfProperty::ComponentType);
            }
            let accessor_type = match Self::get(&members, "type") {
                Some(value) => {
                    let kind = self
                        .string(value)
                        .and_then(|name| AccessorType::from_name(&name));
                    if kind.is_none() {
                        self.invalid(value, GltfProperty::Type);
                    }
                    kind
                }
                None => {
                    self.invalid(id, GltfProperty::Type);
                    None
                }
            };
            let count = self.required(&members, id, GltfProperty::Count);
            if count == 0
                && let Some(value) = Self::get(&members, "count")
            {
                self.invalid(value, GltfProperty::Count);
            }
            let normalized = Self::get(&members, "normalized")
                .and_then(|value| self.boolean(value))
                .unwrap_or(false);
            let sparse = Self::get(&members, "sparse").is_some();

            let bounds_ok = match (buffer_view, component_type, accessor_type) {
                (Some(view), Some(component), Some(kind)) => {
                    let element = kind.element_size(component);
                    let view = &self.buffer_views[view];
                    let stride = view.byte_stride.unwrap_or(element);
                    let end = u128::from(byte_offset)
                        + u128::from(stride) * u128::from(count.saturating_sub(1))
                        + u128::from(element);
                    Some(count == 0 || end <= u128::from(view.byte_length))
                }
                _ => None,
            };
            if bounds_ok == Some(false) {
                self.issues.push(GltfIssue::AccessorOutOfBounds {
                    offset: self.offset(id),
                    accessor: index,
                });
            }
            let mut attributes = vec![integer("index", index)];
            if let Some(ok) = bounds_ok {
                attributes.push(flag("bounds_ok", ok));
            }
            self.accessors.push(GltfAccessor {
                offset: self.offset(id),
                buffer_view,
                byte_offset,
                component_type,
                accessor_type,
                count,
                normalized,
                sparse,
                bounds_ok,
            });
            self.retype.insert(id, (MeshNode::Accessor, attributes));
        }
        Ok(())
    }

    fn read_meshes(
        &mut self,
        meshes: &[NodeId],
        accessors: usize,
    ) -> Result<Vec<PrimitiveRefs>, GltfError> {
        let mut refs = Vec::new();
        for (mesh, &id) in meshes.iter().enumerate() {
            let members = self.object(id)?;
            self.retype
                .insert(id, (MeshNode::Mesh, vec![integer("index", mesh)]));
            let Some(list) = Self::get(&members, "primitives") else {
                continue;
            };
            for (index, primitive) in self.elements(list)?.into_iter().enumerate() {
                let fields = self.object(primitive)?;
                let position = match Self::get(&fields, "attributes") {
                    Some(attributes) => {
                        let attributes = self.object(attributes)?;
                        for attribute in &attributes {
                            self.index(attribute.value, GltfCollection::Accessors, accessors);
                        }
                        Self::get(&attributes, "POSITION")
                            .and_then(|value| self.unsigned(value))
                            .filter(|&value| value < accessors as u64)
                            .map(|value| value as usize)
                    }
                    None => None,
                };
                let indices_stated = Self::get(&fields, "indices").is_some();
                let indices =
                    self.reference(&fields, "indices", GltfCollection::Accessors, accessors);
                let mode = match Self::get(&fields, "mode") {
                    None => Some(PrimitiveMode::Triangles),
                    Some(value) => {
                        let mode = self.unsigned(value).and_then(PrimitiveMode::from_code);
                        if mode.is_none() {
                            self.invalid(value, GltfProperty::Mode);
                        }
                        mode
                    }
                };
                self.retype.insert(
                    primitive,
                    (
                        MeshNode::Primitive,
                        vec![integer("index", index), integer("mesh", mesh)],
                    ),
                );
                refs.push(PrimitiveRefs {
                    mesh,
                    index,
                    offset: self.offset(primitive),
                    mode,
                    position,
                    indices,
                    indices_stated,
                });
            }
        }
        Ok(refs)
    }

    fn read_nodes(&mut self, nodes: &[NodeId], meshes: usize) -> Result<(), GltfError> {
        for (index, &id) in nodes.iter().enumerate() {
            let members = self.object(id)?;
            self.reference(&members, "mesh", GltfCollection::Meshes, meshes);
            if let Some(children) = Self::get(&members, "children") {
                for child in self.elements(children)? {
                    self.index(child, GltfCollection::Nodes, nodes.len());
                }
            }
            self.retype
                .insert(id, (MeshNode::SceneNode, vec![integer("index", index)]));
        }
        Ok(())
    }

    fn read_scenes(&mut self, scenes: &[NodeId], nodes: usize) -> Result<(), GltfError> {
        for (index, &id) in scenes.iter().enumerate() {
            let members = self.object(id)?;
            if let Some(roots) = Self::get(&members, "nodes") {
                for root in self.elements(roots)? {
                    self.index(root, GltfCollection::Nodes, nodes);
                }
            }
            self.retype
                .insert(id, (MeshNode::Scene, vec![integer("index", index)]));
        }
        Ok(())
    }

    // ----- geometry -----

    /// The elements of an accessor, each as its components, when its bytes
    /// are at hand and inside their bounds. A sparse accessor is not read.
    fn read_accessor(&mut self, index: usize) -> Result<Option<Vec<Vec<f64>>>, GltfError> {
        let accessor = self.accessors[index].clone();
        // An accessor with no `bufferView` member is zeros (glTF 2.0 §3.6.2.1).
        if self.zero_filled[index]
            && !accessor.sparse
            && let (Some(_), Some(kind)) = (accessor.component_type, accessor.accessor_type)
            && !matches!(
                kind,
                AccessorType::Mat2 | AccessorType::Mat3 | AccessorType::Mat4
            )
        {
            self.count(accessor.count)?;
            let zero = vec![0.0; kind.components() as usize];
            return Ok(Some(vec![zero; accessor.count as usize]));
        }
        let (Some(view), Some(component), Some(kind), Some(true), false) = (
            accessor.buffer_view,
            accessor.component_type,
            accessor.accessor_type,
            accessor.bounds_ok,
            accessor.sparse,
        ) else {
            return Ok(None);
        };
        if matches!(
            kind,
            AccessorType::Mat2 | AccessorType::Mat3 | AccessorType::Mat4
        ) {
            return Ok(None);
        }
        let view = self.buffer_views[view].clone();
        let (Some(buffer), Some(true)) = (view.buffer, view.bounds_ok) else {
            return Ok(None);
        };
        if self.data[buffer].is_none() {
            return Ok(None);
        }
        self.count(accessor.count)?;
        let Some(data) = &self.data[buffer] else {
            return Ok(None);
        };
        let start = view.byte_offset as usize;
        let Some(bytes) = data.bytes().get(start..start + view.byte_length as usize) else {
            return Ok(None);
        };
        let size = component.size() as usize;
        let components = kind.components() as usize;
        let stride = view
            .byte_stride
            .unwrap_or_else(|| kind.element_size(component)) as usize;
        let count = accessor.count;
        let first = accessor.byte_offset as usize;
        let elements = (0..count as usize)
            .map(|i| {
                let at = first + i * stride;
                (0..components)
                    .map(|c| component.read(&bytes[at + c * size..], accessor.normalized))
                    .collect()
            })
            .collect();
        Ok(Some(elements))
    }

    fn geometry(&mut self, refs: PrimitiveRefs) -> Result<(), GltfError> {
        let (Some(mode), Some(position)) = (refs.mode, refs.position) else {
            return Ok(());
        };
        if self.accessors[position].accessor_type != Some(AccessorType::Vec3) {
            return Ok(());
        }
        let Some(positions) = self.read_accessor(position)? else {
            return Ok(());
        };
        let vertices: Vec<[f64; 3]> = positions.iter().map(|p| [p[0], p[1], p[2]]).collect();
        let indices: Vec<usize> = match refs.indices {
            // An `indices` that names no accessor is not an unindexed primitive.
            None if refs.indices_stated => return Ok(()),
            None => (0..vertices.len()).collect(),
            Some(indices) => {
                let accessor = &self.accessors[indices];
                let unsigned = matches!(
                    accessor.component_type,
                    Some(
                        ComponentType::UnsignedByte
                            | ComponentType::UnsignedShort
                            | ComponentType::UnsignedInt
                    )
                );
                if !unsigned || accessor.accessor_type != Some(AccessorType::Scalar) {
                    return Ok(());
                }
                let Some(values) = self.read_accessor(indices)? else {
                    return Ok(());
                };
                values.iter().map(|value| value[0] as usize).collect()
            }
        };
        if let Some(&bad) = indices.iter().find(|&&index| index >= vertices.len()) {
            self.issues.push(GltfIssue::VertexIndexOutOfRange {
                offset: refs.offset,
                index: bad as u64,
            });
            return Ok(());
        }
        self.primitives.push(GltfPrimitive {
            mesh: refs.mesh,
            index: refs.index,
            mode,
            vertices,
            faces: mode.faces(&indices),
        });
        Ok(())
    }

    // ----- building the tree -----

    /// The JSON body, copied into the builder with spans moved to file
    /// offsets and the interpreted objects re-typed.
    pub(crate) fn body(&mut self) -> Result<NodeId, GltfError> {
        let body = self.json.body().expect("a JSON tree has a body");
        self.copy(body)
    }

    fn copy(&mut self, id: NodeId) -> Result<NodeId, GltfError> {
        let children = self.json.node(id).children.clone();
        let mut copied = Vec::with_capacity(children.len());
        for child in children {
            copied.push(self.copy(child)?);
        }
        let node = self.json.node(id);
        let span = Span::new(self.base + node.span.start, self.base + node.span.end)
            .unwrap_or(Span::EMPTY);
        let (node_type, mut attributes) = match self.retype.remove(&id) {
            Some((kind, attributes)) => (kind.node_type(), attributes),
            None => (node.node_type, Vec::new()),
        };
        attributes.extend(node.attributes.iter().cloned());
        Ok(self.builder.push(node_type, span, attributes, &copied)?)
    }
}
