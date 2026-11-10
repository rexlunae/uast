use super::Syntax;

/// A file of the crate.
#[derive(Debug, Clone)]
pub enum FileContent {
    Rust(Syntax),
    Text(String),
}
