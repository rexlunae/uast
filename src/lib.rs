pub use uast_core::{
    AclAccess, AclEntry, AclRight, AclSubject, Agreement, Archive, ArchiveEntry, Arity,
    AssemblySyntax, AttributeKey, AttributeName, AttributeValue, AxisOrder, BaseDimension,
    BinaryOperator, ByteOrder, CfbNode, Character, CharacterCategory, CharacterOccurrence,
    Component, ComponentRole, ConceptId, CoordinateDimension, CrsAuthority, CrsId, CrsInfo,
    CrsKind, Decimal, DecodeError, DecodeFailure, DependencyAnalysis, DependencyRelation, Dialect,
    DialectId, Dimension, Directory, Document, Emitted, Encoded, Encoding, EntryMetadata, Envelope,
    Ext4Node, ExtendedAttribute, Factor, FatNode, Feature, FeatureName, FeatureValue,
    FileAttribute, FileContent, FileEntry, FileFormat, FileSystemKind, FitTerms, FormatBearing,
    FormatFamily, Fragment, GeoNode, Geohash, Geometry, GeometryIssue, GeometryKind, GgufNode,
    Glottocode, GptNode, GradedLanguageId, Grammar, GrammarName, GrammarVersion,
    GrammaticalCategory, GroupRole, H3Index, HypothesisRationale, Inflection, InstructionSet,
    InstructionWidth, IsaKind, IsaRecord, Iso9660Node, Language, LanguageBearing, LanguageError,
    LanguageFamily, LanguageFit, LanguagePath, LanguageRecord, LanguageRegistry, LanguageScope,
    LanguageTag, Lexeme, LexemeMatch, Line, Linearization, Link, LinkKind, LiteralKind, LoopKind,
    Loss, MachineError, MachineNode, MappingError, MarkupNode, MbrNode, MeshNode, Mgrs, Morpheme,
    MorphemeKind, MultiwordToken, NaturalLanguageAnalysis, Node, NodeId, NodeType, ObjectNode,
    Ordinate, Ownership, ParameterKind, PermissionBits, Permissions, PickleNode, PlusCode,
    Position, Prefix, Qcow2Node, Quantity, Rational, RelationSubtype, RingOrientation, Rule,
    S2CellId, SafetensorsNode, Script, ScriptCode, ScriptKind, ScriptRecord, Side, SourceLanguage,
    Span, Speaker, Special, SpecialKind, Spelling, Spoken, SquashfsNode, Stream, StreamEffect,
    SyntacticWord, Timestamps, TokenKind, Translation, Tree, TreeBuilder, TreeError, UPos, Uast,
    UnaryOperator, Unit, UnitAtom, UnitError, UnitNotation, UnitTerm, UniversalRelation,
    UnixPermissions, Utm, VdiNode, VhdNode, VmdkNode, VocabularyCensus, WordOccurrence,
    WritingSystem, XmlNode, group, is_leaf_only, leaf, literal, name, role_group, structural,
    token,
};

#[cfg(feature = "asm")]
pub use uast_asm::{AsmError, AssemblyReader, Lexicon, RegisterFile};
#[cfg(feature = "cad")]
pub use uast_cad::{
    CadError, CadIssue, IgesDocument, IgesEntry, IgesGlobal, IgesParser, IgesSection, IgesVersion,
    StepDocument, StepHeader, StepHeaderEntity, StepInstance, StepParser, StepSchema,
};
#[cfg(feature = "cfb")]
pub use uast_cfb::{CfbEntry, CfbFile, CfbParser, WordDocument, WordPiece};
#[cfg(feature = "chumsky")]
pub use uast_chumsky::ChumskyParser;
#[cfg(feature = "treesitter")]
pub use uast_contents::ContentParser;
#[cfg(feature = "disk")]
pub use uast_disk::{
    DiskError, EXT4_ROOT_INODE, Ext4Entry, Ext4Extent, Ext4ExtentIndex, Ext4Features, Ext4Group,
    Ext4Inode, Ext4Layout, Ext4Mapping, Ext4Superblock, Ext4Volume, FatAttributes, FatBootSector,
    FatEntry, FatKind, FatRun, FatVolume, FileKind, GptPartition, GptPartitionType, GptTable, Guid,
    Iso9660Image, Iso9660Path, Iso9660Record, Iso9660Volume, MbrPartition, MbrPartitionType,
    MbrRecord, Qcow2Cluster, Qcow2ClusterState, Qcow2Compression, Qcow2Header, Qcow2Image,
    Qcow2Region, SquashfsBlock, SquashfsCompression, SquashfsEntry, SquashfsFlags,
    SquashfsFragment, SquashfsImage, SquashfsInode, SquashfsSuperblock, VdiBlock, VdiBlockState,
    VdiHeader, VdiImage, VdiKind, VhdBlock, VhdBlockState, VhdFooter, VhdHeader, VhdImage, VhdKind,
    VhdxBlock, VhdxBlockState, VhdxHeader, VhdxImage, VhdxMetadata, VhdxRegion, VhdxRegionKind,
    VmdkAccess, VmdkCreateType, VmdkDescriptor, VmdkExtent, VmdkExtentKind, VmdkGrain,
    VmdkGrainState, VmdkGrainTable, VmdkHeader, VmdkImage,
};
#[cfg(feature = "geo")]
pub use uast_geo::{
    Dbf, DbfEncoding, DbfField, DbfFieldType, DbfParser, DbfRecord, FgbColumn, FgbColumnType,
    FgbHeader, FgbParser, GeoJson, GeoJsonError, GeoJsonParser, GeoJsonVersion, GeoKey,
    GeoKeyValue, GeoParquet, GeoParquetColumn, GeoParquetEdges, GeoParquetEncoding,
    GeoParquetGeometryType, GeoParquetParser, GeoTiff, GeoTiffParser, GeoXml, GeoXmlError,
    GeoXmlFormat, GmlParser, GpxParser, HeaderError, IndexMismatch, KmlParser, LocatedIssue,
    MbTilesHeader, MbTilesParser, PmTilesCompression, PmTilesHeader, PmTilesParser,
    PmTilesTileType, RasterType, ShapeType, ShapefileError, Shp, ShpParser, ShpRecord, Shx,
    ShxEntry, SqliteTextEncoding, Tiff, TiffDirectory, TiffEntry, TiffError, TiffFieldType,
    TiffParser, TopoJson, TopoJsonObject, TopoJsonParser, Wkb, WkbError, WkbParser, WkbWriteError,
    WkbWriter, Wkt, WktCrs, WktCrsError, WktCrsParser, WktCrsVersion, WktError, WktParser,
    WktWriteError, WktWriter, WorldFile, WorldFileError, WorldFileParser,
};
#[cfg(feature = "gguf")]
pub use uast_gguf::{
    GgufBlock, GgufError, GgufFile, GgufFileType, GgufLimits, GgufParser, GgufSet, GgufSplit,
    GgufTensor, GgufTensorType, GgufTokenType, GgufValue, GgufValueType,
};
#[cfg(feature = "javascript")]
pub use uast_javascript::{JavaScriptAst, JavaScriptParser};
#[cfg(feature = "json")]
pub use uast_json::{JsonError, JsonParser};
#[cfg(feature = "machine")]
pub use uast_machine::{CapstoneTarget, MachineCodeError, MachineReader};
#[cfg(feature = "math")]
pub use uast_math::{
    Ambiguity, AsciiMathReader, Binding, ContentMathmlReader, ContentMathmlWriter, Conventions,
    EvaluationError, Evaluator, FormulaAnalysis, FormulaEmbedder, Interpretation, LatexReader,
    LatexSymbol, MathDiagnostic, MathExpression, MathExpressionKind, MathSymbol, MathmlReader,
    Monomial, OpenMathReader, OpenMathWriter, OperatorDictionary, Polynomial, PolynomialIdentity,
    Reading, StatementKind, SymbolRole, UnicodeMathReader, Variable,
};
#[cfg(feature = "mesh")]
pub use uast_mesh::{
    ColladaDocument, ColladaError, ColladaIssue, ColladaParser, GltfDocument, GltfError, GltfIssue,
    GltfParser, MeshDocument, MeshError, MeshFormat, MeshLimits, MeshParser, ThreeMfDocument,
    ThreeMfError, ThreeMfIssue, ThreeMfParser, X3dDocument, X3dError, X3dIssue, X3dParser,
};
#[cfg(feature = "model")]
pub use uast_model::{
    CellmlDocument, CellmlError, CellmlParser, CellmlVersion, FlowPrefix, FmiDocument, FmiError,
    FmiIssue, FmiParser, FmiVersion, MjcfParser, ModelEquation, ModelIssue, ModelicaClass,
    ModelicaComponent, ModelicaConnection, ModelicaDocument, ModelicaError, ModelicaParser,
    ModelicaRestriction, RigidBody, RigidJoint, RobotDocument, RobotError, RobotFormat,
    SbmlDocument, SbmlError, SbmlParser, SdformatParser, UrdfParser,
};
#[cfg(feature = "natural-language")]
pub use uast_natural_language::{
    AffixMorphology, AffixRule, ArticleSystem, CaseMarker, CaseMarking, Catalog, Chunker,
    ClauseOrder, DiscourseParser, Embedder, Fusion, JapaneseMorphology, KoreanMorphology,
    LanguagePack, LanguageProfile, LanguageResources, Morphological, Morphology,
    NaturalLanguageParser, NullSubject, Number, NumberFormat, Orthography, PackMetadata, PackStore,
    Piece, RealizationAssumption, Realized, Realizer, SentenceAnalysis, Spacing, TextForm,
    Translator, UnknownTextForm, Value, WordUnits, translation,
};
/// Network protocols: the wire dialect's dissectors, demultiplexing registries and checksums.
#[cfg(feature = "net")]
pub use uast_net as net;
#[cfg(feature = "object")]
pub use uast_object::{ObjectError, ObjectReader};
#[cfg(feature = "pickle")]
pub use uast_pickle::{ParsedPickle, PickleError, PickleGraph, PickleParser, PickleWriter};
#[cfg(feature = "rust")]
pub use uast_rust::{RustAst, RustParser};
#[cfg(feature = "safetensors")]
pub use uast_safetensors::{
    SafetensorsDtype, SafetensorsError, SafetensorsFile, SafetensorsIndex, SafetensorsParser,
    SafetensorsSet, SafetensorsShard, SafetensorsTensor,
};
#[cfg(feature = "text")]
pub use uast_text::TextParser;
#[cfg(feature = "tokenizer")]
pub use uast_tokenizer::{
    TokenizerAddedToken, TokenizerAgreement, TokenizerComponent, TokenizerComponentKind,
    TokenizerDifference, TokenizerError, TokenizerFile, TokenizerLimits, TokenizerMerge,
    TokenizerModelKind, TokenizerToken,
};
#[cfg(feature = "treesitter")]
pub use uast_treesitter::{
    Content, ContentReader, ContentRole, JavaScriptKindMapper, KindMapper, ParseLimits,
    RustKindMapper, TypeScriptKindMapper, YamlKindMapper, comment, javascript_language, leaf_text,
    parse_javascript, parse_rust, parse_tsx, parse_typescript, parse_with, parse_with_contents,
    parse_with_limits, parse_yaml, rust_language, spine_from_cst, spine_from_cst_with_limits,
    token_attributes, tsx_language, typescript_language, yaml_language,
};
#[cfg(feature = "typescript")]
pub use uast_typescript::{TypeScriptAst, TypeScriptParser};
#[cfg(feature = "xml")]
pub use uast_xml::{XmlDocument, XmlError, XmlParser};

#[cfg(feature = "eval")]
pub use uast_eval as eval;
#[cfg(feature = "semantic")]
pub use uast_semantic as semantic;

#[cfg(feature = "preprocessor")]
pub use uast_preprocessor as preprocessor;
/// Compiles a UAST into Rust source, or reports why it cannot.
#[cfg(feature = "rustgen")]
pub use uast_rustgen as rustgen;

#[cfg(feature = "build")]
pub use uast_build as build;
#[cfg(feature = "deps")]
pub use uast_deps as deps;
#[cfg(feature = "gn")]
pub use uast_gn as gn;
#[cfg(feature = "translate")]
pub use uast_translate as translate;

#[cfg(feature = "treesitter")]
pub use uast_treesitter::{
    CFamilyInference, CFamilyLanguage, SyntaxSupport, infer_c_family, infer_c_family_with_limits,
};

// The README's examples are compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme {}
