#[derive(Debug, Clone)]
pub struct JavaScriptAst {
    pub module: swc_ecma_ast::Module,
}
