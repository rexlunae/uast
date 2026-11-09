use crate::{CFamilyLanguage, ParseLimits, SyntaxSupport};
use serde::{Deserialize, Serialize};

/// Independent syntax evidence plus a weak filename hint.
/// Conditional C++ branches make raw, unpreprocessed syntax inconclusive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CFamilyInference {
    pub c: SyntaxSupport,
    pub cpp: SyntaxSupport,
    pub extension_hint: Option<CFamilyLanguage>,
    pub conditional_cpp: bool,
}
impl CFamilyInference {
    /// The preferred syntax interpretation, or None for ambiguity/no valid grammar.
    /// A single accepting grammar overrides the filename. Shared .h syntax stays
    /// ambiguous; a .c/.cpp hint breaks ties only when both grammars accept.
    pub fn preferred(&self) -> Option<CFamilyLanguage> {
        if self.conditional_cpp {
            return None;
        }
        match (self.c.is_accepted(), self.cpp.is_accepted()) {
            (true, false) => Some(CFamilyLanguage::C),
            (false, true) => Some(CFamilyLanguage::Cpp),
            (true, true) => self.extension_hint,
            (false, false) => None,
        }
    }
}

/// Infer C versus C++ using both grammars. `filename` is an optional hint only;
/// it is never opened. The .h suffix is shared, so supplies no language vote.
/// This does not run a preprocessor, resolve headers, or perform type checking.
pub fn infer_c_family(source: &str, filename: Option<&str>) -> CFamilyInference {
    infer_c_family_with_limits(source, filename, ParseLimits::default())
}

pub fn infer_c_family_with_limits(
    source: &str,
    filename: Option<&str>,
    limits: ParseLimits,
) -> CFamilyInference {
    let extension = filename
        .and_then(|f| std::path::Path::new(f).extension())
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let extension_hint = match extension.as_str() {
        "c" => Some(CFamilyLanguage::C),
        "cc" | "cpp" | "cxx" | "c++" | "hpp" | "hh" | "hxx" => Some(CFamilyLanguage::Cpp),
        _ => None,
    };
    let conditional_cpp = source.lines().any(|line| {
        let Some(directive) = line.trim_start().strip_prefix('#') else {
            return false;
        };
        let directive = directive.trim_start();
        let word = directive
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .next()
            .unwrap_or("");
        matches!(word, "if" | "ifdef" | "ifndef" | "elif")
            && directive
                .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .any(|s| s == "__cplusplus")
    });
    CFamilyInference {
        c: supports(CFamilyLanguage::C, source, limits),
        cpp: supports(CFamilyLanguage::Cpp, source, limits),
        extension_hint,
        conditional_cpp,
    }
}
fn supports(language: CFamilyLanguage, source: &str, limits: ParseLimits) -> SyntaxSupport {
    let result = (|| -> Result<(), String> {
        let mut parser = tree_sitter::Parser::new();
        parser
            .set_language(&language.grammar())
            .map_err(|e| e.to_string())?;
        let cst = parser
            .parse(source, None)
            .ok_or("parser returned no tree")?;
        crate::spine::preflight(cst.root_node(), source, limits)?;
        if !cst.root_node().has_error() {
            return Ok(());
        }
        let mut cursor = cst.walk();
        loop {
            let node = cursor.node();
            if node.is_error() || node.is_missing() {
                let p = node.start_position();
                return Err(format!(
                    "line {}, column {}, byte {}: {} {}",
                    p.row + 1,
                    p.column + 1,
                    node.start_byte(),
                    if node.is_missing() {
                        "missing"
                    } else {
                        "unexpected"
                    },
                    node.kind()
                ));
            }
            if cursor.goto_first_child() {
                continue;
            }
            loop {
                if cursor.goto_next_sibling() {
                    break;
                }
                if !cursor.goto_parent() {
                    return Err("syntax errors".into());
                }
            }
        }
    })();
    match result {
        Ok(()) => SyntaxSupport::Accepted,
        Err(diagnostic) => SyntaxSupport::Rejected { diagnostic },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cpp_syntax_overrides_a_c_suffix() {
        for name in ["thing.h", "thing.c", "thing.cpp"] {
            let i = infer_c_family(
                "namespace x { template<class T> T id(T t) { return t; } }",
                Some(name),
            );
            assert_eq!(i.preferred(), Some(CFamilyLanguage::Cpp), "{name}: {i:?}");
        }
    }
    #[test]
    fn c_syntax_overrides_a_cpp_suffix() {
        let i = infer_c_family("int f(a) int a; { return a; }", Some("thing.hpp"));
        assert_eq!(i.preferred(), Some(CFamilyLanguage::C), "{i:?}");
    }
    #[test]
    fn shared_headers_are_ambiguous_and_extensions_only_break_ties() {
        let source = "int add(int a, int b) { return a + b; }";
        assert_eq!(infer_c_family(source, Some("api.h")).preferred(), None);
        assert_eq!(infer_c_family(source, None).preferred(), None);
        assert_eq!(
            infer_c_family(source, Some("api.c")).preferred(),
            Some(CFamilyLanguage::C)
        );
        assert_eq!(
            infer_c_family(source, Some("api.cpp")).preferred(),
            Some(CFamilyLanguage::Cpp)
        );
    }
    #[test]
    fn guarded_dual_use_header_does_not_claim_one_language() {
        let source = "#ifdef __cplusplus\nextern \"C\" {\n#endif\nint f(void);\n#ifdef __cplusplus\n}\n#endif\n";
        let i = infer_c_family(source, Some("api.h"));
        assert!(i.conditional_cpp);
        assert_eq!(i.preferred(), None);
    }
    #[test]
    fn malformed_source_is_not_rescued_by_an_extension() {
        let i = infer_c_family("int f( {", Some("api.c"));
        assert!(!i.c.is_accepted() && !i.cpp.is_accepted());
        assert_eq!(i.preferred(), None);
    }
}
