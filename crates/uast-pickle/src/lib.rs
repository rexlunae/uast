//! Python's pickle format as a dialect of the UAST.
//!
//! [`PickleParser`] runs a pickle's opcodes and gives the object graph they
//! build as a tree of [`uast_core::PickleNode`]s, and [`PickleWriter`]
//! writes such a tree back as opcodes, choosing them as CPython's pickler
//! does. [`PickleGraph`] is how a tree is made from objects: a frontend
//! that holds objects (an interpreter pickling its values) adds them as
//! vertices, shared ones once, and the graph gives the tree.

mod batch;
mod big_int;
mod framer;
mod opcode;
mod opcode_writer;
mod parsed_pickle;
mod pickle_error;
mod pickle_graph;
mod pickle_machine;
mod pickle_parser;
mod pickle_writer;
mod planned;
mod protocol;
mod vertex;
mod vertex_id;

pub use batch::Batch;
pub use opcode::Opcode;
pub use parsed_pickle::ParsedPickle;
pub use pickle_error::PickleError;
pub use pickle_graph::PickleGraph;
pub use pickle_machine::python3_global;
pub use pickle_parser::PickleParser;
pub use pickle_writer::PickleWriter;
pub use protocol::Protocol;
pub use vertex::Vertex;
pub use vertex_id::VertexId;

/// The bytes as the code points U+0000 to U+00FF, one each: how a `Bytes`
/// node holds its value in a text attribute.
pub fn latin1_text(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| char::from(b)).collect()
}

/// The bytes a `latin1` attribute holds, or `None` when a character is past
/// U+00FF.
pub fn latin1_bytes(text: &str) -> Option<Vec<u8>> {
    text.chars()
        .map(|c| u8::try_from(u32::from(c)).ok())
        .collect()
}

// The README's examples are compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme {}
