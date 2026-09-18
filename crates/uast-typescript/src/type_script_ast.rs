#[derive(Debug, Clone)]
pub struct TypeScriptAst {
    pub module: swc_ecma_ast::Module,
}
