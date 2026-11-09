//! Polygon meshes as trees: STL (ASCII and binary), Wavefront OBJ, PLY
//! (ASCII and binary in both byte orders) and OFF, read into the `mesh`
//! dialect.

mod emitter;
mod frame;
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
mod stl;
#[cfg(test)]
mod tests;

pub use mesh_document::MeshDocument;
pub use mesh_error::MeshError;
pub use mesh_format::MeshFormat;
pub use mesh_limits::MeshLimits;
pub use mesh_parser::MeshParser;
