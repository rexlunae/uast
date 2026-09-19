use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypeScriptAst {
    pub module: swc_ecma_ast::Module,
}

#[cfg(test)]
mod tests {
    use super::TypeScriptAst;
    use crate::TypeScriptParser;

    #[test]
    fn modules_roundtrip_through_serde() {
        let ast =
            TypeScriptParser::parse("const answer: number = 42;").expect("expected valid source");

        let json = serde_json::to_string(&ast).expect("expected serialization");
        let decoded: TypeScriptAst = serde_json::from_str(&json).expect("expected deserialization");

        assert_eq!(decoded.module.body.len(), 1);
        assert_eq!(
            serde_json::to_string(&decoded).expect("expected re-serialization"),
            json
        );
    }
}
