//! Polygon meshes as trees: STL (ASCII and binary), Wavefront OBJ, PLY
//! (ASCII and binary in both byte orders), OFF, glTF 2.0 (`.gltf` and
//! GLB), the 3D model of a 3MF package, COLLADA documents and X3D scenes, read into the `mesh` dialect.

mod accessor_type;
mod base64;
mod buffer_data;
mod collada_document;
mod collada_error;
mod collada_geometry;
mod collada_issue;
mod collada_parser;
mod collada_primitive;
mod collada_primitive_kind;
mod collada_reader;
mod collada_source;
#[cfg(test)]
mod collada_tests;
mod component_type;
mod emitter;
mod frame;
mod glb_chunk;
mod glb_chunk_type;
mod gltf;
mod gltf_accessor;
mod gltf_buffer;
mod gltf_buffer_view;
mod gltf_collection;
mod gltf_document;
mod gltf_error;
mod gltf_issue;
mod gltf_member;
mod gltf_parser;
mod gltf_primitive;
mod gltf_property;
mod gltf_reader;
#[cfg(test)]
mod gltf_tests;
mod lexeme;
mod lexeme_kind;
mod line_lexer;
mod mesh_document;
mod mesh_error;
mod mesh_format;
mod mesh_limits;
mod mesh_parser;
mod obj;
mod off;
mod ply;
mod ply_element;
mod ply_encoding;
mod ply_property;
mod ply_scalar;
mod primitive_mode;
mod primitive_refs;
mod stl;
#[cfg(test)]
mod tests;
mod three_mf_component;
mod three_mf_document;
mod three_mf_error;
mod three_mf_issue;
mod three_mf_item;
mod three_mf_object;
mod three_mf_object_type;
mod three_mf_parser;
mod three_mf_reader;
#[cfg(test)]
mod three_mf_tests;
mod up_axis;
mod x3d_document;
mod x3d_error;
mod x3d_geometry;
mod x3d_geometry_kind;
mod x3d_index_field;
mod x3d_issue;
mod x3d_parser;
mod x3d_profile;
mod x3d_reader;
mod x3d_scope;
#[cfg(test)]
mod x3d_tests;
mod xml_mesh;
mod zip_archive;
mod zip_entry;

pub use accessor_type::AccessorType;
pub use collada_document::ColladaDocument;
pub use collada_error::ColladaError;
pub use collada_geometry::ColladaGeometry;
pub use collada_issue::ColladaIssue;
pub use collada_parser::ColladaParser;
pub use collada_primitive::ColladaPrimitive;
pub use collada_primitive_kind::ColladaPrimitiveKind;
pub use collada_source::ColladaSource;
pub use component_type::ComponentType;
pub use glb_chunk_type::GlbChunkType;
pub use gltf_accessor::GltfAccessor;
pub use gltf_buffer::GltfBuffer;
pub use gltf_buffer_view::GltfBufferView;
pub use gltf_collection::GltfCollection;
pub use gltf_document::GltfDocument;
pub use gltf_error::GltfError;
pub use gltf_issue::GltfIssue;
pub use gltf_parser::GltfParser;
pub use gltf_primitive::GltfPrimitive;
pub use gltf_property::GltfProperty;
pub use mesh_document::MeshDocument;
pub use mesh_error::MeshError;
pub use mesh_format::MeshFormat;
pub use mesh_limits::MeshLimits;
pub use mesh_parser::MeshParser;
pub use primitive_mode::PrimitiveMode;
pub use three_mf_component::ThreeMfComponent;
pub use three_mf_document::ThreeMfDocument;
pub use three_mf_error::ThreeMfError;
pub use three_mf_issue::ThreeMfIssue;
pub use three_mf_item::ThreeMfItem;
pub use three_mf_object::ThreeMfObject;
pub use three_mf_object_type::ThreeMfObjectType;
pub use three_mf_parser::ThreeMfParser;
pub use up_axis::UpAxis;
pub use x3d_document::X3dDocument;
pub use x3d_error::X3dError;
pub use x3d_geometry::X3dGeometry;
pub use x3d_geometry_kind::X3dGeometryKind;
pub use x3d_issue::X3dIssue;
pub use x3d_parser::X3dParser;
pub use x3d_profile::X3dProfile;

// The README's examples are compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme {}
