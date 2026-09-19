use crate::JavaScriptAst;
use serde::{Deserialize, Serialize};
use swc_common::{FileName, SourceMap, sync::Lrc};
use swc_ecma_parser::{EsSyntax, Parser, StringInput, Syntax, lexer::Lexer};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct JavaScriptParser;

impl JavaScriptParser {
    pub fn parse(source: &str) -> Result<JavaScriptAst, String> {
        let source_map: Lrc<SourceMap> = Default::default();
        let file = source_map.new_source_file(
            FileName::Custom("input.js".into()).into(),
            source.to_string(),
        );
        let lexer = Lexer::new(
            Syntax::Es(EsSyntax {
                jsx: true,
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
            Ok(JavaScriptAst { module })
        } else {
            Err(errors.join("\n"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::JavaScriptParser;

    #[test]
    fn parse_builds_a_module() {
        let ast = JavaScriptParser::parse("const answer = 42;").expect("expected valid JavaScript");
        assert_eq!(ast.module.body.len(), 1);
    }
}
