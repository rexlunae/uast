use crate::TypeScriptAst;
use serde::{Deserialize, Serialize};
use swc_common::{FileName, SourceMap, sync::Lrc};
use swc_ecma_parser::{Parser, StringInput, Syntax, TsSyntax, lexer::Lexer};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypeScriptParser;

impl TypeScriptParser {
    pub fn parse(source: &str) -> Result<TypeScriptAst, String> {
        let source_map: Lrc<SourceMap> = Default::default();
        let file = source_map.new_source_file(
            FileName::Custom("input.ts".into()).into(),
            source.to_string(),
        );
        let lexer = Lexer::new(
            Syntax::Typescript(TsSyntax {
                tsx: true,
                ..Default::default()
            }),
            Default::default(),
            StringInput::from(&*file),
            None,
        );
        let mut parser = Parser::new_from(lexer);
        let module = parser
            .parse_module()
            .map_err(|error| format!("{error:?}"))?;
        let errors = parser
            .take_errors()
            .into_iter()
            .map(|error| format!("{error:?}"))
            .collect::<Vec<_>>();

        if errors.is_empty() {
            Ok(TypeScriptAst { module })
        } else {
            Err(errors.join("\n"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::TypeScriptParser;

    #[test]
    fn parse_builds_a_module() {
        let ast = TypeScriptParser::parse("const answer: number = 42;")
            .expect("expected valid TypeScript");
        assert_eq!(ast.module.body.len(), 1);
    }
}
