use std::fmt;

use uast_core::Span;
use uast_semantic::Diagnostic;

/// Why a UAST could not be compiled to Rust.
///
/// Every failure is reported rather than papered over: the compiler never
/// emits Rust for a construct whose meaning it cannot carry over exactly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The input is not a UAST this compiler can read: bad JSON or notation,
    /// a non-tree envelope, or spans that do not index the given source.
    Input(String),
    /// The tree is ill-formed (spec 0001 §6) or not finished (it has holes).
    Malformed(String),
    /// A node has no faithful translation into Rust in this compiler.
    Unsupported { span: Span, message: String },
    /// The program was lowered but does not type-check, so no Rust is emitted.
    Semantic(Vec<Diagnostic>),
    /// A construct in a source file has no faithful translation, at a
    /// 1-based line and column of that file.
    Located {
        path: String,
        line: usize,
        column: usize,
        message: String,
    },
    /// The lowering or rendering could not express something it was given.
    Lowering(String),
}

impl Error {
    pub(crate) fn unsupported(span: Span, message: impl Into<String>) -> Self {
        Self::Unsupported {
            span,
            message: message.into(),
        }
    }

    /// The source spans this error points at, in report order.
    pub fn spans(&self) -> Vec<Span> {
        match self {
            Self::Input(_) | Self::Malformed(_) | Self::Located { .. } | Self::Lowering(_) => {
                Vec::new()
            }
            Self::Unsupported { span, .. } => vec![*span],
            Self::Semantic(diagnostics) => diagnostics.iter().map(|d| d.span).collect(),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Input(message) => write!(f, "invalid input: {message}"),
            Self::Malformed(message) => write!(f, "malformed UAST: {message}"),
            Self::Unsupported { span, message } => {
                write!(
                    f,
                    "cannot translate to Rust (bytes {}..{}): {message}",
                    span.start, span.end
                )
            }
            Self::Located {
                path,
                line,
                column,
                message,
            } => write!(f, "{path}:{line}:{column}: {message}"),
            Self::Lowering(message) => write!(f, "{message}"),
            Self::Semantic(diagnostics) => {
                write!(f, "the program does not type-check:")?;
                for d in diagnostics {
                    write!(
                        f,
                        "\n  bytes {}..{}: {}",
                        d.span.start, d.span.end, d.message
                    )?;
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for Error {}

impl From<uast_core::TreeError> for Error {
    fn from(error: uast_core::TreeError) -> Self {
        Self::Malformed(error.to_string())
    }
}
