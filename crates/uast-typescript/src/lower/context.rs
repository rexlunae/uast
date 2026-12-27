use super::*;
use std::collections::{BTreeMap, HashMap};
use swc_common::Span as SwcSpan;
use uast_semantic::{FunctionMeta, ValueType};

/// The state of lowering one TypeScript module.
pub(super) struct Context<'a> {
    pub(super) source: &'a str,
    pub(super) types: Vec<uast_semantic::TypeDefinition>,
    pub(super) aliases: HashMap<String, ValueType>,
    /// For each discriminated union alias, the field naming its variant.
    pub(super) discriminants: HashMap<String, String>,
    pub(super) functions: Vec<Function>,
    /// Parameter types, return type and thrown type of every function.
    pub(super) signatures: HashMap<String, (Vec<ValueType>, ValueType, Option<ValueType>)>,
    pub(super) function_metas: BTreeMap<String, FunctionMeta>,
    /// Local name -> imported function name.
    pub(super) imports: HashMap<String, String>,
    /// Names the static lowering gives a function to avoid Rust keeps.
    pub(super) renames: HashMap<String, String>,
    pub(super) scopes: Vec<HashMap<String, ValueType>>,
    pub(super) type_params: Vec<String>,
    pub(super) current_return: ValueType,
    pub(super) current_throws: Option<ValueType>,
    /// Fields of a discriminated union destructured by the enclosing match
    /// arm: the variable name, and each field bound by name.
    pub(super) denatured: Vec<HashMap<String, Vec<(String, ValueType)>>>,
    counter: usize,
}

impl<'a> Context<'a> {
    pub(super) fn new(source: &'a str) -> Self {
        Self {
            source,
            types: Vec::new(),
            aliases: HashMap::new(),
            discriminants: HashMap::new(),
            functions: Vec::new(),
            signatures: HashMap::new(),
            function_metas: BTreeMap::new(),
            imports: HashMap::new(),
            renames: HashMap::new(),
            scopes: vec![HashMap::new()],
            type_params: Vec::new(),
            current_return: ValueType::Unit,
            current_throws: None,
            denatured: Vec::new(),
            counter: 0,
        }
    }

    pub(super) fn fresh(&mut self, base: &str) -> String {
        let clean: String = base
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        let id = self.counter;
        self.counter += 1;
        format!("__ts_{id}_{clean}")
    }

    pub(super) fn location(&self, span: SwcSpan) -> (usize, usize) {
        let offset = (span.lo.0 as usize).min(self.source.len());
        let before = &self.source[..offset];
        let line = 1 + before.matches('\n').count();
        let line_start = before.rfind('\n').map_or(0, |at| at + 1);
        let column = before[line_start..].chars().count() + 1;
        (line, column)
    }

    pub(super) fn error(
        &self,
        span: SwcSpan,
        construct: &str,
        message: impl Into<String>,
    ) -> TypeScriptLowerError {
        let (line, column) = self.location(span);
        TypeScriptLowerError::located(construct, message, line, column)
    }

    pub(super) fn unsupported(
        &self,
        span: SwcSpan,
        construct: &str,
        message: impl Into<String>,
    ) -> TypeScriptLowerError {
        self.error(span, construct, message)
    }

    pub(super) fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    pub(super) fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    pub(super) fn declare(&mut self, name: &str, ty: ValueType) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name.to_string(), ty);
        }
    }

    pub(super) fn lookup(&self, name: &str) -> Option<ValueType> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).copied())
    }

    pub(super) fn discriminant(&self, enum_name: &str) -> Option<&str> {
        self.discriminants.get(enum_name).map(String::as_str)
    }
}
