use crate::RustAst;
use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RustParser;

impl RustParser {
    pub fn parse(source: &str) -> syn::Result<RustAst> {
        syn::parse_file(source).map(|file| RustAst { file })
    }
}

#[cfg(test)]
mod tests {
    use super::RustParser;

    #[test]
    fn parse_builds_a_syn_file() {
        let ast = RustParser::parse("fn demo() {}").expect("expected valid Rust");
        assert_eq!(ast.file.items.len(), 1);
    }
}
