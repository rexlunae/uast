//! The mesh formats this crate reads.

use serde::{Deserialize, Serialize};
use uast_core::{FileFormat, Grammar, SourceLanguage};

use crate::lexeme_kind::LexemeKind;
use crate::line_lexer::LineLexer;

/// A mesh format, named as its grammar is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MeshFormat {
    /// STL, ASCII or binary.
    Stl,
    /// Wavefront OBJ.
    Obj,
    /// PLY, ASCII or binary in either byte order.
    Ply,
    /// OFF and its variants (`COFF`, `NOFF`, `STOFF`).
    Off,
    /// glTF 2.0, as a `.gltf` JSON document or a GLB file.
    Gltf,
}

/// The keywords an OBJ file's first statement may open with.
const OBJ_KEYWORDS: [&str; 11] = [
    "v", "vn", "vt", "vp", "f", "o", "g", "s", "l", "mtllib", "usemtl",
];

impl MeshFormat {
    /// The grammar name: `stl`, `obj`, `ply`, `off` or `gltf`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Stl => "stl",
            Self::Obj => "obj",
            Self::Ply => "ply",
            Self::Off => "off",
            Self::Gltf => "gltf",
        }
    }

    /// The language a tree read from this format is in, `code:stl`.
    pub fn language(self) -> SourceLanguage {
        let grammar: Grammar = self
            .name()
            .parse()
            .expect("every mesh format is a listed grammar");
        SourceLanguage::Grammar(grammar)
    }

    /// The format a file format names, when it is a mesh this crate reads.
    pub fn of_file_format(format: FileFormat) -> Option<Self> {
        Some(match format {
            FileFormat::Stl => Self::Stl,
            FileFormat::Obj => Self::Obj,
            FileFormat::Ply => Self::Ply,
            FileFormat::Off => Self::Off,
            FileFormat::Gltf | FileFormat::Glb => Self::Gltf,
            _ => return None,
        })
    }

    /// The format `bytes` are in, judged from their content.
    ///
    /// PLY opens with `ply` on a line of its own. OFF opens with a keyword
    /// ending in `OFF`. A binary STL's length is its facet count times 50
    /// plus 84, which is checked before an ASCII STL's `solid`, because
    /// binary headers often open with `solid` too. OBJ has no signature and is
    /// named when its first statement is an OBJ keyword. A `.gltf` document is
    /// a JSON object, which no other mesh format opens with. A GLB file opens
    /// with `glTF`, which a binary STL's free-form header may too, so the
    /// magic wins over an STL's length only when a GLB header and JSON chunk
    /// header follow it and fit the file.
    pub fn detect(bytes: &[u8]) -> Option<Self> {
        if crate::gltf::glb_header_matches(bytes)
            || bytes
                .iter()
                .find(|byte| !byte.is_ascii_whitespace())
                .is_some_and(|&byte| byte == b'{')
        {
            return Some(Self::Gltf);
        }
        if bytes.starts_with(b"ply\n") || bytes.starts_with(b"ply\r\n") {
            return Some(Self::Ply);
        }
        if crate::stl::binary_length_matches(bytes) {
            return Some(Self::Stl);
        }
        if bytes.starts_with(crate::gltf::MAGIC) {
            return Some(Self::Gltf);
        }
        let mut lexer = LineLexer::new(bytes, 0).with_comments(b'#');
        let first =
            std::iter::from_fn(|| lexer.lexeme()).find(|lexeme| lexeme.kind == LexemeKind::Word)?;
        let word = first.bytes(bytes);
        if word == b"solid" {
            return Some(Self::Stl);
        }
        if word.ends_with(b"OFF") {
            return Some(Self::Off);
        }
        OBJ_KEYWORDS
            .iter()
            .any(|keyword| keyword.as_bytes() == word)
            .then_some(Self::Obj)
    }
}
