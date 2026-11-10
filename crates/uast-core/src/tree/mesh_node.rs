//! The node vocabulary of the mesh dialect.

use super::{DialectId, NodeType};
use serde::{Deserialize, Serialize};

/// One node kind of a polygon mesh.
///
/// Mesh formats differ in syntax and agree in shape: vertices, faces that
/// join them, normals, and groups of faces. One vocabulary serves STL, OBJ,
/// PLY, OFF and glTF, and the `language` attribute of the tree (`code:stl`,
/// `code:ply`) says which syntax it was read from.
///
/// The numbers are core `Token`s of kind `number`. A text format is lossless
/// by token: every byte is in exactly one token. A binary format is lossless
/// by byte span: every byte is still in exactly one token, and a number's
/// token carries the `value` it decodes to, because its bytes are not its
/// text. The byte order of a binary mesh is the `byte_order` attribute
/// (spec 0001 §4.4) of its `Mesh`.
///
/// A mesh has no unit unless its format states one: STL, OBJ, PLY and OFF do
/// not, so a `Mesh` read from them carries no `unit` rather than an assumed
/// millimetre.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MeshNode {
    /// One mesh file: an optional `Header`, then its geometry.
    Mesh,
    /// The part of a file that describes the rest: STL's 80-byte header and facet count, PLY's header up to `end_header`, OFF's counts.
    Header,
    /// A declared element of a PLY header, `element vertex 8`, with its `Property` children.
    Element,
    /// A declared property of an element, `property float x` or `property list uchar int vertex_indices`.
    Property,
    /// The values of one element, in the order its header declares them: a PLY data block, carrying `element`.
    Data,
    /// One position, with whatever else the format gives it: a normal, a texture coordinate, a colour.
    Vertex,
    /// One polygon: by index into the vertices (OBJ, PLY, OFF) or by value as `Vertex` children (STL).
    Face,
    /// A normal the file declares, kept apart from one computed from the face.
    Normal,
    /// A texture coordinate, OBJ's `vt`.
    TextureCoordinate,
    /// A named run of faces: an OBJ group or object, an STL `solid`.
    Group,
    /// An instance of a PLY element that is neither a vertex nor a face.
    Record,
    /// A line that is not geometry: OBJ's `mtllib`, `usemtl`, `s` and `l`, PLY's `format` and `comment`. Carries `keyword`.
    Statement,
    /// One glTF asset: a `.gltf` document's top-level object, or a whole GLB file. Carries `binary`.
    Asset,
    /// One GLB chunk: its length and type tokens, then its data. Carries `chunk_type`.
    Chunk,
    /// A glTF scene, the roots of a node hierarchy. Carries `index`.
    Scene,
    /// A glTF node: a transform with an optional mesh, camera or children. Carries `index`.
    SceneNode,
    /// One primitive of a glTF mesh: attributes naming accessors, and the topology. Carries `index`.
    Primitive,
    /// A glTF accessor: a typed view of a buffer view. Carries `index` and `bounds_ok`.
    Accessor,
    /// A glTF buffer view: a byte range of a buffer. Carries `index` and `bounds_ok`.
    BufferView,
    /// A glTF buffer: a run of bytes, by URI or as a GLB's binary chunk. Carries `index`.
    Buffer,
}

impl MeshNode {
    /// Every kind, in type-id order.
    pub const ALL: [Self; 20] = [
        Self::Mesh,
        Self::Header,
        Self::Element,
        Self::Property,
        Self::Data,
        Self::Vertex,
        Self::Face,
        Self::Normal,
        Self::TextureCoordinate,
        Self::Group,
        Self::Record,
        Self::Statement,
        Self::Asset,
        Self::Chunk,
        Self::Scene,
        Self::SceneNode,
        Self::Primitive,
        Self::Accessor,
        Self::BufferView,
        Self::Buffer,
    ];

    /// The spec name of this kind, for tooling and for the notation.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Mesh => "Mesh",
            Self::Header => "Header",
            Self::Element => "Element",
            Self::Property => "Property",
            Self::Data => "Data",
            Self::Vertex => "Vertex",
            Self::Face => "Face",
            Self::Normal => "Normal",
            Self::TextureCoordinate => "TextureCoordinate",
            Self::Group => "Group",
            Self::Record => "Record",
            Self::Statement => "Statement",
            Self::Asset => "Asset",
            Self::Chunk => "Chunk",
            Self::Scene => "Scene",
            Self::SceneNode => "SceneNode",
            Self::Primitive => "Primitive",
            Self::Accessor => "Accessor",
            Self::BufferView => "BufferView",
            Self::Buffer => "Buffer",
        }
    }

    /// The kind a spec name names, the inverse of [`MeshNode::name`].
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// The (dialect, type) pair this kind serializes as (spec 0001 §4.2).
    pub const fn node_type(self) -> NodeType {
        let type_id = match self {
            Self::Mesh => 0x01,
            Self::Header => 0x02,
            Self::Element => 0x03,
            Self::Property => 0x04,
            Self::Data => 0x05,
            Self::Vertex => 0x06,
            Self::Face => 0x07,
            Self::Normal => 0x08,
            Self::TextureCoordinate => 0x09,
            Self::Group => 0x0A,
            Self::Record => 0x0B,
            Self::Statement => 0x0C,
            Self::Asset => 0x0D,
            Self::Chunk => 0x0E,
            Self::Scene => 0x0F,
            Self::SceneNode => 0x10,
            Self::Primitive => 0x11,
            Self::Accessor => 0x12,
            Self::BufferView => 0x13,
            Self::Buffer => 0x14,
        };
        NodeType::dialect(DialectId::MESH, type_id)
    }

    /// The kind a type id names, when the type belongs to this dialect.
    pub fn from_type(node_type: NodeType) -> Option<Self> {
        if node_type.dialect != DialectId::MESH {
            return None;
        }
        Self::ALL
            .into_iter()
            .find(|kind| kind.node_type().type_id == node_type.type_id)
    }
}

#[cfg(test)]
mod tests {
    use super::MeshNode;
    use crate::{DialectId, NodeType};

    #[test]
    fn kinds_round_trip_through_names_and_types() {
        for kind in MeshNode::ALL {
            let node_type = kind.node_type();
            assert_eq!(node_type.dialect, DialectId::MESH);
            assert_eq!(MeshNode::from_type(node_type), Some(kind), "{kind:?}");
            assert_eq!(MeshNode::from_name(kind.name()), Some(kind), "{kind:?}");
        }
        assert_eq!(
            MeshNode::from_type(NodeType::dialect(DialectId::MESH, 0x7F)),
            None
        );
        assert_eq!(
            MeshNode::from_type(NodeType::dialect(DialectId::XML, 0x01)),
            None
        );
    }
}
