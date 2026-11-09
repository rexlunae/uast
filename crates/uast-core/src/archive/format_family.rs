use serde::{Deserialize, Serialize};

/// How a file's bytes are laid out, which is what a reader has to deal with
/// before the content reads as anything else.
///
/// The families are the ones the checkpoints in `/tank/share/models` show: a
/// container that lists named parts, a header that describes a payload, and
/// plain text. The two the checkpoints are themselves written in — GGUF and
/// safetensors — are both a header over a payload, which is
/// [`FormatFamily::Weights`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FormatFamily {
    /// A set of named entries, which UAST represents as an
    /// [`Archive`](crate::Archive).
    Container,
    /// One stream that has to be decompressed before it reads as anything else.
    Compressed,
    /// Text that decodes and parses into a tree, such as a JSON document.
    Text,
    /// A page description, parsed as a document rather than decoded as text.
    Document,
    /// Pixels.
    Raster,
    /// Sampled sound.
    Audio,
    /// Moving pictures, with or without sound.
    Video,
    /// A tensor table over a payload, as in a model checkpoint.
    Weights,
    /// A disk: a layout that partitions one, or an image that maps one onto a
    /// file.
    Disk,
    /// Features and geometry in a coordinate reference system, in a binary layout
    /// of its own: a shapefile, a GeoPackage, a FlatGeobuf, a tile archive. The
    /// geospatial formats written as JSON or XML are [`FormatFamily::Text`].
    Geospatial,
    /// Network traffic recorded as it crossed an interface: packets with their
    /// timestamps, each read by the protocol of the link it came from.
    Capture,
    /// Machine code in an object-file container: an executable, a shared library, an
    /// object file, or an archive of object files.
    Executable,
    /// A geometric model whose geometry may be binary: a header over vertex
    /// and face data, as in STL, PLY and GLB.
    Model,
}
