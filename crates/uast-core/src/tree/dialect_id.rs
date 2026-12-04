//! Dialect identity from the dialect registry.

use serde::{Deserialize, Serialize};

/// A grammar dialect, named by its registry id (spec 0001 §7.3, dialect
/// registry).
///
/// Dialects are a closed set assigned by the registry, so this is a type
/// rather than a name: a `DialectId` is what a node's [`NodeType`] already
/// carries, and it is what selection APIs take instead of a bare string.
/// Text appears only at the boundaries — a file extension, a corpus config, a
/// CLI flag — and is parsed there through `FromStr`.
///
/// [`NodeType`]: crate::NodeType
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DialectId(u16);

impl DialectId {
    /// The core vocabulary fixed by spec 0001 §5.2, permanently id 0.
    pub const CORE: Self = Self(0);
    /// Rust, registry id 1.
    pub const RUST: Self = Self(1);
    /// TypeScript, registry id 2.
    pub const TYPESCRIPT: Self = Self(2);
    /// JavaScript, registry id 3.
    pub const JAVASCRIPT: Self = Self(3);
    /// JSON, registry id 4.
    pub const JSON: Self = Self(4);
    /// Python, registry id 5.
    pub const PYTHON: Self = Self(5);
    /// YAML, registry id 6.
    pub const YAML: Self = Self(6);
    /// TSX, registry id 7. A distinct grammar from TypeScript, because `.tsx`
    /// accepts JSX that the plain TypeScript grammar rejects.
    pub const TSX: Self = Self(7);
    /// Java, registry id 8; identity reserved before parser integration.
    pub const JAVA: Self = Self(8);
    /// Ada, registry id 9; identity reserved before parser integration.
    pub const ADA: Self = Self(9);
    /// Chat markup, registry id 10: the turn/role/block grammar that the
    /// checkpoints under `/tank/share/models` spell in their special tokens.
    pub const CHAT: Self = Self(10);
    /// GGUF, registry id 11: the container the checkpoints are written in.
    pub const GGUF: Self = Self(11);
    /// safetensors, registry id 12: the other container the checkpoints are
    /// written in, and the one the sharded releases use.
    pub const SAFETENSORS: Self = Self(12);
    /// The GUID partition table, registry id 13: the layout a disk declares.
    pub const GPT: Self = Self(13);
    /// The master boot record, registry id 14: the layout a disk declares before
    /// the GUID table existed, and the first sector of every modern disk anyway.
    pub const MBR: Self = Self(14);
    /// ISO 9660, registry id 15: a disc image's own filesystem.
    pub const ISO9660: Self = Self(15);
    /// qcow2, registry id 16: a disk image that maps a virtual disk onto a file
    /// through an allocation table.
    pub const QCOW2: Self = Self(16);
    /// VHD, registry id 17: a virtual disk stated in a footer at the end of the
    /// file, with a block allocation table when it is dynamic.
    pub const VHD: Self = Self(17);
    /// VHDX, registry id 18: two headers, a region table and a block allocation table.
    pub const VHDX: Self = Self(18);
    /// The tokenizer, registry id 19: the vocabulary, its merges and its pipeline, as a
    /// checkpoint ships them in `tokenizer.json`.
    pub const TOKENIZER: Self = Self(19);
    /// VDI, registry id 20: a virtual disk that states itself after a comment line, and maps
    /// its blocks through a table of 32-bit entries.
    pub const VDI: Self = Self(20);
    /// VMDK, registry id 21: a virtual disk described in text and stored in extents, of which
    /// the sparse ones map grains through a directory of grain tables.
    pub const VMDK: Self = Self(21);
    /// squashfs, registry id 22: a compressed read-only filesystem whose own metadata is
    /// compressed, so reading its structure means decompressing it.
    pub const SQUASHFS: Self = Self(22);
    /// ext4, registry id 23: the Linux filesystem, read through its group descriptors, inodes
    /// and extent trees. ext2 and ext3 volumes are the same structure with fewer features.
    pub const EXT4: Self = Self(23);
    /// FAT, registry id 24: FAT12, FAT16 and FAT32, where a file is a chain of clusters.
    pub const FAT: Self = Self(24);
    /// Machine code and assembly language, registry id 25: one vocabulary of programs,
    /// sections, labels, instructions and operands, shared by every instruction set and by
    /// both the binary and the text form, so a disassembly and its source can be compared.
    pub const MACHINE: Self = Self(25);
    /// The math dialect, registry id 26: a formula's layout — fractions, scripts,
    /// radicals, fences, tables and operators — whatever notation wrote it.
    pub const MATH: Self = Self(26);
    /// The geospatial dialect, registry id 27: the Simple Features geometry model as
    /// a tree, shared by GeoJSON, WKT, WKB, the shapefile and the XML formats.
    pub const GEO: Self = Self(27);
    /// The wire vocabulary, registry id 28: captures, packets and the protocol data units
    /// nested in them, shared by every network protocol, binary or text.
    pub const WIRE: Self = Self(28);
    /// XML, registry id 29: elements, attributes, text and references, the syntax
    /// MathML, SVG and the XML model and map formats are written in.
    pub const XML: Self = Self(29);
    /// Polygon meshes, registry id 30: vertices, faces, normals and groups, one
    /// vocabulary for STL, OBJ, PLY and OFF.
    pub const MESH: Self = Self(30);
    /// The object dialect, registry id 31: executables, libraries and object files in
    /// ELF, PE/COFF, Mach-O and XCOFF, and the archives that collect them.
    pub const OBJECT: Self = Self(31);

    /// Equation-based models, registry id 32: components, typed variables with
    /// causality, variability and units, equations and connections, one
    /// vocabulary for FMI, Modelica, SBML and CellML.
    pub const MODEL: Self = Self(32);

    /// Exact CAD and BIM exchange, registry id 33: STEP and IFC instances that
    /// reference each other by number, and IGES files read by their sections.
    pub const CAD: Self = Self(33);

    /// Pickle, registry id 34: Python's object serialization, read as the
    /// object graph its opcodes build.
    pub const PICKLE: Self = Self(34);
    /// Microsoft Compound File Binary structured storage, registry id 35.
    pub const CFB: Self = Self(35);

    /// The dialect of a raw registry id.
    ///
    /// Only the id is carried, not the name: the registry is the authority,
    /// and an unknown id is still a well-formed dialect identity.
    pub const fn from_registry_id(id: u16) -> Self {
        Self(id)
    }

    /// The registry id.
    pub const fn registry_id(self) -> u16 {
        self.0
    }

    /// Whether this is the core vocabulary.
    pub const fn is_core(self) -> bool {
        self.0 == Self::CORE.0
    }

    /// The registry name, for messages and for writing a config back out.
    pub const fn name(self) -> Option<&'static str> {
        Some(match self.0 {
            0 => "core",
            1 => "rust",
            2 => "typescript",
            3 => "javascript",
            4 => "json",
            5 => "python",
            6 => "yaml",
            7 => "tsx",
            8 => "java",
            9 => "ada",
            10 => "chat",
            11 => "gguf",
            12 => "safetensors",
            13 => "gpt",
            14 => "mbr",
            15 => "iso9660",
            16 => "qcow2",
            17 => "vhd",
            18 => "vhdx",
            19 => "tokenizer",
            20 => "vdi",
            21 => "vmdk",
            22 => "squashfs",
            23 => "ext4",
            24 => "fat",
            25 => "machine",
            26 => "math",
            27 => "geo",
            28 => "wire",
            29 => "xml",
            30 => "mesh",
            31 => "object",
            32 => "model",
            33 => "cad",
            34 => "pickle",
            35 => "cfb",
            _ => return None,
        })
    }

    /// Whether this dialect names a grammar rather than a natural language:
    /// every assigned id except core.
    pub const fn is_grammar(self) -> bool {
        !self.is_core() && self.name().is_some()
    }

    /// Every id the registry has assigned, core first. Ids are assigned in
    /// order and never reused, so the assigned ids are a prefix of the space.
    pub fn registered() -> impl Iterator<Item = Self> {
        (0..=u16::MAX)
            .map(Self)
            .take_while(|id| id.name().is_some())
    }
}

impl std::str::FromStr for DialectId {
    type Err = crate::LanguageError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        // The registry is the authority on its own names, so a name is looked up here first:
        // a dialect this repository assigned an id to round-trips through its own name even
        // when no *parser* knows it, which is the case for every container and disk dialect
        // — `vhd` is a grammar in this registry and nothing in the language model.
        if let Some(id) = Self::registered().find(|id| id.name() == Some(value)) {
            return Ok(id);
        }

        value
            .parse::<crate::SourceLanguage>()?
            .grammar()
            .ok_or_else(|| {
                crate::LanguageError(format!(
                    "{value:?} is a human language, not a grammar dialect"
                ))
            })
    }
}

impl std::fmt::Display for DialectId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.name() {
            Some(name) => f.write_str(name),
            None => write!(f, "dialect#{}", self.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::DialectId;

    #[test]
    fn names_round_trip_through_the_registry() {
        // Every id this registry assigns answers to its own name — including the container
        // and disk dialects, which no language model has a grammar case for.
        for id in DialectId::registered() {
            let name = id.name().expect("registered dialect has a name");
            assert_eq!(name.parse::<DialectId>().ok(), Some(id), "{name}");
        }
        assert_eq!("vhd".parse::<DialectId>().ok(), Some(DialectId::VHD));
        assert_eq!(
            "qcow2".parse::<DialectId>().ok(),
            Some(DialectId::QCOW2),
            "the disk dialects round-trip too"
        );
    }

    #[test]
    fn source_names_are_canonical_and_extensions_are_not_aliases() {
        assert_eq!("python".parse::<DialectId>().unwrap(), DialectId::PYTHON);
        assert!("rs".parse::<DialectId>().is_err());
        assert!("ts".parse::<DialectId>().is_err());
        assert!("en".parse::<DialectId>().is_err());
    }

    #[test]
    fn grammar_dialects_are_distinct_from_core() {
        for id in [
            DialectId::JSON,
            DialectId::PYTHON,
            DialectId::YAML,
            DialectId::RUST,
            // The container dialects are grammars too: a checkpoint's structure is
            // as much a grammar as a source file's.
            DialectId::GGUF,
            DialectId::SAFETENSORS,
        ] {
            assert!(id.is_grammar(), "{id}");
            assert_ne!(id, DialectId::CORE);
        }
        assert!(!DialectId::CORE.is_grammar());
        assert!(!DialectId::from_registry_id(200).is_grammar());
        assert!(DialectId::registered().count() > 19);
    }

    #[test]
    fn ids_are_wider_than_a_byte() {
        let far = DialectId::from_registry_id(4096);
        assert_eq!(far.registry_id(), 4096);
        assert_eq!(serde_json::to_string(&far).unwrap(), "4096");
        assert!(!far.is_grammar());
    }

    #[test]
    fn unknown_ids_stay_typed_and_display_as_numbers() {
        let unknown = DialectId::from_registry_id(200);
        assert_eq!(unknown.name(), None);
        assert_eq!(unknown.to_string(), "dialect#200");
        assert!(!unknown.is_core());
    }
}
