use std::fmt;

use super::{NodeId, Span};

/// Everything that can go wrong while building, checking, or revising a
/// tree spine. Operations are `Result`-based; the spine does not panic
/// on malformed input (uast AGENTS.md, Result-based APIs).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TreeError {
    InvalidLanguage {
        id: NodeId,
        error: crate::LanguageError,
    },
    /// A `byte_order` attribute is not the text `little` or `big` (spec 0001 §4.4).
    InvalidByteOrder { id: NodeId },
    /// An identifier does not belong to this tree.
    UnknownNode { id: NodeId },
    /// A hole operation targeted a node that is not a `Hole`.
    NotAHole { id: NodeId },
    /// The root cannot be replaced or removed.
    CannotReplaceRoot { id: NodeId },
    /// A hole's `expect` attribute rejects the replacement root type.
    TypeMismatch { expected: String, found: String },
    /// A node carries the same attribute key twice.
    DuplicateAttribute { key: String },
    /// A child was pushed before its parent (pre-order discipline).
    ChildrenBeforeParent { parent: NodeId, child: NodeId },
    /// A span has `start > end`.
    SpanOrder { span: Span },
    /// A parsed child's span escapes its parsed parent's span (INV-4).
    SpanViolation { parent: NodeId, child: NodeId },
    /// A recorded subtree size disagrees with the child sizes.
    SizeMismatch {
        id: NodeId,
        recorded: u32,
        computed: u32,
    },
    /// The subtree of one node exceeds the arena's id space.
    TreeTooLarge { id: NodeId },
    /// The root is not a `Root` with exactly one body child (PR-1).
    InvalidRoot { id: NodeId },
    /// A `Barrier` is not a direct child of a `Stream` (PR-4).
    BarrierOutsideStream { id: NodeId },
    /// An `Error` node is nested inside another `Error` (PR-3).
    NestedError { parent: NodeId, child: NodeId },
    /// An arena entry is not reachable from the root (a tree must be one
    /// rooted structure; spec 0001 §4.1).
    Unreachable { id: NodeId },
    /// The same identifier is reachable from the root more than once — a
    /// shared child or a cycle in a deserialized graph.
    SharedChild { id: NodeId },
    /// The builder was asked to give an already-claimed child a second
    /// parent, or to place the same child twice in one list.
    MultipleParents { child: NodeId, existing: NodeId },
    /// A node's children violate the type's production rule of spec 0001
    /// §5.2: wrong count (including "leaf" for leaf types).
    UnexpectedArity {
        id: NodeId,
        node: String,
        expected: String,
        found: u32,
    },
    /// A `Member` node's first child is not a `String` key.
    MemberKeyNotString { id: NodeId },
    /// A `FunctionDef` or `ClassDef` lacks a trailing `Block` body.
    ExpectedTrailingBlock { id: NodeId, node: String },
    /// The root's body type does not match its `language` attribute.
    BadRootBody {
        id: NodeId,
        expected: String,
        found: String,
    },
    /// A node opening an embedded language is not the body that language
    /// requires (spec 0001 PR-6).
    BadEmbeddedBody {
        id: NodeId,
        expected: String,
        found: String,
    },
    /// A node's attribute names a production rule it cannot have: a math
    /// `Script` carrying a limit's `position`, or the reverse. The rule is
    /// not merely unknown, so `production` reports it rather than `None`.
    InvalidProductionAttribute {
        id: NodeId,
        node: String,
        attribute: String,
        found: String,
    },
}

impl fmt::Display for TreeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidLanguage { id, error } => write!(f, "invalid language at {id:?}: {error}"),
            Self::InvalidByteOrder { id } => {
                write!(f, "byte_order at {id:?} is neither \"little\" nor \"big\"")
            }
            Self::UnknownNode { id } => write!(f, "unknown node {id:?}"),
            Self::NotAHole { id } => write!(f, "node {id:?} is not a Hole"),
            Self::CannotReplaceRoot { id } => write!(f, "cannot replace the root {id:?}"),
            Self::TypeMismatch { expected, found } => {
                write!(f, "hole expects {expected:?}, found {found:?}")
            }
            Self::DuplicateAttribute { key } => write!(f, "duplicate attribute key {key:?}"),
            Self::ChildrenBeforeParent { parent, child } => {
                write!(f, "child {child:?} pushed before parent {parent:?}")
            }
            Self::SpanOrder { span } => write!(f, "inverted span {span:?}"),
            Self::SpanViolation { parent, child } => {
                write!(f, "span of {child:?} escapes span of {parent:?}")
            }
            Self::SizeMismatch {
                id,
                recorded,
                computed,
            } => {
                write!(
                    f,
                    "node {id:?} records size {recorded}, computed {computed}"
                )
            }
            Self::TreeTooLarge { id } => write!(f, "subtree at {id:?} exceeds the id space"),
            Self::InvalidRoot { id } => write!(f, "node {id:?} is not a valid Root"),
            Self::BarrierOutsideStream { id } => {
                write!(f, "Barrier {id:?} is not a direct child of a Stream")
            }
            Self::NestedError { parent, child } => {
                write!(f, "Error {child:?} nested inside Error {parent:?}")
            }
            Self::Unreachable { id } => write!(f, "node {id:?} is not reachable from the root"),
            Self::SharedChild { id } => write!(f, "node {id:?} is reachable more than once"),
            Self::MultipleParents { child, existing } => {
                write!(f, "child {child:?} already has parent {existing:?}")
            }
            Self::UnexpectedArity {
                id,
                node,
                expected,
                found,
            } => write!(
                f,
                "{node} at {id:?} expects {expected}, found {found} children"
            ),
            Self::MemberKeyNotString { id } => {
                write!(f, "Member {id:?} key is not a String")
            }
            Self::ExpectedTrailingBlock { id, node } => {
                write!(f, "{node} at {id:?} lacks a trailing Block body")
            }
            Self::BadRootBody {
                id,
                expected,
                found,
            } => write!(f, "root {id:?} body is {found:?}, expected {expected:?}"),
            Self::BadEmbeddedBody {
                id,
                expected,
                found,
            } => write!(
                f,
                "embedded language at {id:?} opens on {found:?}, expected {expected:?}"
            ),
            Self::InvalidProductionAttribute {
                id,
                node,
                attribute,
                found,
            } => write!(
                f,
                "{node} at {id:?} has {attribute}={found:?}, which names no rule for it"
            ),
        }
    }
}

impl std::error::Error for TreeError {}
