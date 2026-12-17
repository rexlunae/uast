//! A C++ parser for declarations. Names are looked up as they are read, so
//! that a type is told from a value and a template's `<` from less-than as
//! the language requires; bodies, initializers and other expressions are
//! kept as the tokens they span, read through with their brackets and
//! template argument lists balanced.

use crate::lookup::{Meaning, ScopeId, ScopeKind, Scopes, TemplateKind};
use crate::syntax::*;
use crate::{FunctionSuffix, ParseError, Suffix};
use crate::{Token, TokenKind};
use std::collections::HashMap;
use std::rc::Rc;

mod bridge;
pub(crate) use bridge::BRIDGE_TARGET;

pub type Result<T> = std::result::Result<T, ParseError>;

const BUILTIN_TYPES: &[&str] = &[
    "void",
    "bool",
    "char",
    "char8_t",
    "char16_t",
    "char32_t",
    "wchar_t",
    "short",
    "int",
    "long",
    "signed",
    "unsigned",
    "float",
    "double",
    "__int128",
    "__int128_t",
    "__uint128_t",
    "_Float16",
    "__fp16",
    "__bf16",
    "__float128",
    "__ibm128",
    "_Bool",
    "_Complex",
    "__signed",
    "__signed__",
    "__unsigned",
    "__builtin_va_list",
    "__SVBool_t",
];

/// Compiler built-ins written like functions that give a type.
const TYPE_TRANSFORMS: &[&str] = &[
    "__underlying_type",
    "__remove_reference_t",
    "__remove_cvref",
    "__remove_cv",
    "__remove_const",
    "__remove_volatile",
    "__remove_pointer",
    "__remove_extent",
    "__remove_all_extents",
    "__add_lvalue_reference",
    "__add_rvalue_reference",
    "__add_pointer",
    "__make_signed",
    "__make_unsigned",
    "__decay",
    "__remove_restrict",
    "__typeof__",
    "typeof",
    "__typeof",
    "__typeof_unqual__",
    "typeof_unqual",
    "_Atomic",
];

/// Compiler built-in class templates.
pub(crate) const BUILTIN_TEMPLATES: &[&str] = &[
    "__make_integer_seq",
    "__type_pack_element",
    "__builtin_common_type",
    "__builtin_dedup_pack",
];

const DECL_SPECIFIER_WORDS: &[&str] = &[
    "typedef",
    "friend",
    "static",
    "extern",
    "inline",
    "__inline",
    "__inline__",
    "virtual",
    "explicit",
    "constexpr",
    "consteval",
    "constinit",
    "mutable",
    "thread_local",
    "__thread",
    "register",
    "const",
    "volatile",
    "__const",
    "__volatile__",
    "__restrict",
    "__restrict__",
    "restrict",
    "_Thread_local",
    "_Noreturn",
    "__extension__",
];

pub struct Parser<'t> {
    pub tokens: &'t [Token],
    pos: usize,
    /// Whether the first `>` of a `>>` at `pos` has been taken, closing a
    /// template argument list.
    half: bool,
    pub scopes: Scopes,
    pub errors: Vec<ParseError>,
    /// The names of the classes being defined, innermost last, for telling
    /// their constructors.
    classes: Vec<Rc<str>>,
    /// Set by `type_id` for its specifiers: a name there that is not known
    /// is a type (`using A = B::C;` needs no `typename`).
    force_type: bool,
    /// While a type is read: a name not known followed by `<` takes
    /// template arguments.
    type_context: bool,
    /// The attributes written after the last declarator's name, which
    /// belong to what it declares.
    declarator_attributes: Vec<Attribute>,
    /// Reading a type alone (`type_in`), with no declarations seen: a
    /// template argument that is a name not known is tried as a type.
    alone: bool,
    /// The next declarator is a type-id's, which names nothing: `(S)`
    /// after its type is parameters, as in `long(S)`.
    abstract_only: bool,
    /// Number of enclosing template-argument lists currently being parsed.
    angle_depth: usize,
    /// The cxx bridges of the Rust files the unit's `#pragma uast_bridge`
    /// lines name, by the path written there.
    pub bridges: HashMap<String, Rc<[uast_semantic::bridge::Bridge]>>,
    /// Tokens no file holds, made for what the bridges declare (an
    /// enumerator's value): they follow the unit's own, so ranges past
    /// [`Parser::tokens`] are into these.
    pub synthetic: Vec<Token>,
    /// Whether a Rust `cfg` condition (`cfg(...)`'s argument) holds for
    /// the platform the unit is read for; none when it is read for no
    /// platform, and a bridge's conditions cannot be decided.
    pub cfg: Option<&'t dyn Fn(&str) -> bool>,
}

impl<'t> Parser<'t> {
    pub fn new(tokens: &'t [Token]) -> Self {
        let mut scopes = Scopes::new();
        for t in BUILTIN_TEMPLATES {
            scopes.declare(&Rc::from(*t), |m| m.template = Some(TemplateKind::Type));
        }
        Self {
            tokens,
            pos: 0,
            half: false,
            scopes,
            errors: vec![],
            classes: vec![],
            force_type: false,
            type_context: false,
            declarator_attributes: vec![],
            alone: false,
            abstract_only: false,
            angle_depth: 0,
            bridges: HashMap::new(),
            synthetic: vec![],
            cfg: None,
        }
    }

    /// Reads the tokens of `range`, all of them, as a type-id. Names not
    /// declared before are taken for types, as in an alias's type.
    pub fn type_in(tokens: &'t [Token], range: Tokens) -> Option<TypeName> {
        let mut p = Parser::new(&tokens[..range.end]);
        p.pos = range.start;
        p.alone = true;
        let ty = p.type_id().ok()?;
        // A last `>>` may close one list here and one outside the range.
        let whole = if p.half {
            p.pos + 1 == range.end
        } else {
            p.pos == range.end
        };
        whole.then_some(ty)
    }

    /// Reads the tokens of `range`, all of them, as one declaration, as a
    /// function body declares a class: names not declared before are taken
    /// for types.
    pub fn declaration_in(tokens: &'t [Token], range: Tokens) -> Option<Declaration> {
        let mut p = Parser::new(&tokens[..range.end]);
        p.pos = range.start;
        p.alone = true;
        let d = p.declaration().ok()?;
        (p.pos == range.end && p.errors.is_empty()).then_some(d)
    }

    /// Reads the lambda-expression starting at the `[` at `at`, within
    /// the tokens before `end`.
    pub fn lambda_in(tokens: &'t [Token], at: usize, end: usize) -> Option<Lambda> {
        let mut p = Parser::new(&tokens[..end]);
        p.pos = at;
        p.alone = true;
        p.lambda().ok()
    }

    fn lambda(&mut self) -> Result<Lambda> {
        let captures = self.balanced()?;
        let mut template_parameters = None;
        if self.at("<") {
            let end = self.pos
                + self
                    .skip_angles_ahead(0)
                    .ok_or_else(|| self.error("expected `>`"))?;
            template_parameters = Some(self.pos + 1..end - 1);
            self.pos = end;
        }
        self.skip_requires_clause()?;
        let (mut ty, mut trailing) = if self.at("(") {
            let suffix = self.function_suffix()?;
            (suffix.ty, suffix.trailing)
        } else {
            let ty = FunctionType {
                result: TypeName::Auto,
                parameters: vec![],
                variadic: false,
                qualifiers: Qualifiers::default(),
                reference: None,
                noexcept: false,
            };
            (ty, None)
        };
        let mut is_static = false;
        let mut mutable = false;
        loop {
            if self.eat("static") {
                is_static = true;
            } else if self.eat("mutable") {
                mutable = true;
            } else if self.eat("constexpr") || self.eat("consteval") {
            } else if self.eat("noexcept") {
                ty.noexcept = true;
                if self.at("(") {
                    self.balanced()?;
                }
            } else if self.at("[") && self.text(1) == "[" || self.at("__attribute__") {
                self.attributes()?;
            } else if self.eat("->") {
                trailing = Some(self.type_id()?);
            } else {
                break;
            }
        }
        self.skip_requires_clause()?;
        ty.result = trailing.unwrap_or(TypeName::Auto);
        ty.qualifiers.constant = !mutable && !is_static;
        if !self.at("{") {
            return Err(self.error("expected a lambda's body"));
        }
        let start = self.pos;
        self.balanced()?;
        Ok(Lambda {
            captures,
            template_parameters,
            ty,
            is_static,
            body: start..self.pos,
        })
    }

    /// Skips a `requires` clause before a lambda's parameters or body.
    fn skip_requires_clause(&mut self) -> Result<()> {
        if self.eat("requires") {
            while !self.at_end() && !self.at("(") && !self.at("{") {
                self.bump();
            }
        }
        Ok(())
    }

    /// The name the one declarator at `range` declares (its
    /// initializer left out), with the token naming it; None when the
    /// tokens are not exactly a declarator.
    pub fn declarator_name_in(tokens: &'t [Token], range: Tokens) -> Option<(Rc<str>, usize)> {
        let mut p = Parser::new(&tokens[..range.end]);
        p.pos = range.start;
        p.alone = true;
        let (name, _) = p.declarator(TypeName::Auto, false).ok()?;
        if p.pos != range.end {
            return None;
        }
        let n = name?;
        let at = n.parts.last()?.at;
        Some((Rc::from(n.identifier()?), at))
    }

    /// Whether the `[` at `at` starts a lambda (not a subscript or an
    /// attribute): it does where an operand starts.
    pub fn lambda_starts_at(tokens: &'t [Token], at: usize) -> bool {
        let mut p = Parser::new(tokens);
        p.pos = at;
        p.lambda_at()
    }

    // ---- tokens ----

    fn text(&self, n: usize) -> &str {
        if n == 0 && self.half {
            return ">";
        }
        self.tokens.get(self.pos + n).map_or("", |t| &t.text)
    }

    fn peek(&self) -> &str {
        self.text(0)
    }

    fn token(&self, n: usize) -> Option<&Token> {
        self.tokens.get(self.pos + n)
    }

    fn at(&self, text: &str) -> bool {
        self.peek() == text
    }

    fn at_end(&self) -> bool {
        self.pos >= self.tokens.len()
    }

    fn is_identifier(&self, n: usize) -> bool {
        !(n == 0 && self.half)
            && self
                .token(n)
                .is_some_and(|t| t.kind == TokenKind::Identifier)
    }

    fn bump(&mut self) {
        if self.half {
            self.half = false;
        }
        self.pos += 1;
    }

    fn eat(&mut self, text: &str) -> bool {
        if self.at(text) {
            self.bump();
            true
        } else {
            false
        }
    }

    /// Takes a `>` closing a template argument list, splitting `>>`.
    fn eat_closing_angle(&mut self) -> bool {
        if self.half {
            self.half = false;
            self.pos += 1;
            return true;
        }
        match self.peek() {
            ">" => {
                self.pos += 1;
                true
            }
            ">>" => {
                self.half = true;
                true
            }
            _ => false,
        }
    }

    fn expect(&mut self, text: &str) -> Result<()> {
        if self.eat(text) {
            Ok(())
        } else {
            Err(self.error(&format!("expected `{text}`")))
        }
    }

    fn error(&self, message: &str) -> ParseError {
        let found = if self.at_end() {
            "the end".to_string()
        } else {
            format!("`{}`", self.peek())
        };
        ParseError {
            at: self.pos.min(self.tokens.len().saturating_sub(1)),
            message: format!("{message}, found {found}"),
        }
    }

    fn identifier(&mut self) -> Result<Rc<str>> {
        if self.is_identifier(0) && !is_keyword(self.peek()) {
            let t = self.tokens[self.pos].text.clone();
            self.bump();
            Ok(t)
        } else {
            Err(self.error("expected a name"))
        }
    }

    /// Skips a bracketed group starting at the current opening bracket,
    /// returning the tokens inside it.
    fn balanced(&mut self) -> Result<Tokens> {
        let open = self.peek().to_string();
        let close = match open.as_str() {
            "(" => ")",
            "[" => "]",
            "{" => "}",
            _ => return Err(self.error("expected a bracket")),
        };
        self.bump();
        let start = self.pos;
        let mut depth = 0usize;
        loop {
            if self.at_end() {
                return Err(self.error(&format!("expected `{close}`")));
            }
            match self.peek() {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" if depth > 0 => depth -= 1,
                t if t == close => {
                    let end = self.pos;
                    self.bump();
                    return Ok(start..end);
                }
                ")" | "]" | "}" => return Err(self.error(&format!("expected `{close}`"))),
                _ => {}
            }
            self.bump();
        }
    }

    // ---- the unit ----

    /// Reads the whole unit. Each top-level declaration that cannot be read
    /// is an error, and reading goes on after it.
    pub fn unit(&mut self) -> Vec<Declaration> {
        let mut out = vec![];
        while !self.at_end() {
            let start = self.pos;
            match self.declaration() {
                Ok(d) => out.push(d),
                Err(e) => {
                    self.errors.push(e);
                    self.recover(start);
                }
            }
        }
        out
    }

    /// Goes on past a declaration that could not be read: to the next `;`
    /// or closing brace at its level.
    fn recover(&mut self, start: usize) {
        self.half = false;
        self.scopes.current = ScopeId::GLOBAL;
        self.scopes.fallback.clear();
        self.classes.clear();
        self.pos = start;
        let mut depth = 0usize;
        while !self.at_end() {
            match self.peek() {
                "{" | "(" | "[" => depth += 1,
                "}" | ")" | "]" => {
                    if depth <= 1 {
                        self.bump();
                        if depth == 1 && self.at(";") {
                            self.bump();
                        }
                        if depth == 1 {
                            return;
                        }
                        continue;
                    }
                    depth -= 1;
                }
                ";" if depth == 0 => {
                    self.bump();
                    return;
                }
                _ => {}
            }
            self.bump();
        }
    }

    /// The declarations of a namespace's or class's body, up to its
    /// closing brace. One that cannot be read is an error, and reading
    /// goes on after it.
    fn declarations_until_close(&mut self) -> Result<Vec<Declaration>> {
        let mut out = vec![];
        let scope = self.scopes.current;
        let fallback = self.scopes.fallback.len();
        let classes = self.classes.len();
        while !self.at("}") {
            if self.at_end() {
                return Err(self.error("expected `}`"));
            }
            let start = self.pos;
            match self.declaration() {
                Ok(d) => out.push(d),
                Err(e) => {
                    self.errors.push(e);
                    self.scopes.current = scope;
                    self.scopes.fallback.truncate(fallback);
                    self.classes.truncate(classes);
                    self.skip_declaration(start);
                }
            }
        }
        self.bump();
        Ok(out)
    }

    /// Goes from `start` past one declaration in a body: to the `;` that
    /// ends it, or past its braces; never past the body's closing brace.
    fn skip_declaration(&mut self, start: usize) {
        self.half = false;
        self.pos = start;
        let mut depth = 0usize;
        while !self.at_end() {
            match self.peek() {
                "(" | "[" | "{" => depth += 1,
                "}" if depth == 0 => return,
                ")" | "]" | "}" => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 && self.at("}") {
                        self.bump();
                        self.eat(";");
                        return;
                    }
                }
                ";" if depth == 0 => {
                    self.bump();
                    return;
                }
                _ => {}
            }
            self.bump();
        }
    }

    // ---- attributes ----

    fn attributes(&mut self) -> Result<Vec<Attribute>> {
        let mut out = vec![];
        loop {
            if self.at("[") && self.text(1) == "[" {
                self.bump();
                self.bump();
                let mut using_ns = None;
                if self.eat("using") {
                    using_ns = Some(self.identifier()?);
                    self.expect(":")?;
                }
                while !self.at("]") {
                    if self.eat(",") {
                        continue;
                    }
                    let mut at = self.pos;
                    let mut name = self.attribute_word()?;
                    let mut namespace = using_ns.clone();
                    if self.eat("::") {
                        namespace = Some(name);
                        at = self.pos;
                        name = self.attribute_word()?;
                    }
                    let arguments = if self.at("(") {
                        Some(self.balanced()?)
                    } else {
                        None
                    };
                    self.eat("...");
                    out.push(Attribute {
                        namespace,
                        name,
                        arguments,
                        at,
                    });
                }
                self.expect("]")?;
                self.expect("]")?;
            } else if self.at("__attribute__") || self.at("__attribute") {
                self.bump();
                self.expect("(")?;
                self.expect("(")?;
                while !self.at(")") {
                    if self.eat(",") {
                        continue;
                    }
                    let at = self.pos;
                    let name = self.attribute_word()?;
                    let arguments = if self.at("(") {
                        Some(self.balanced()?)
                    } else {
                        None
                    };
                    out.push(Attribute {
                        namespace: None,
                        name,
                        arguments,
                        at,
                    });
                }
                self.expect(")")?;
                self.expect(")")?;
            } else if self.at("__declspec") || self.at("alignas") || self.at("_Alignas") {
                let at = self.pos;
                let name: Rc<str> = Rc::from(self.peek());
                self.bump();
                let arguments = Some(self.balanced()?);
                out.push(Attribute {
                    namespace: None,
                    name,
                    arguments,
                    at,
                });
            } else if matches!(
                self.peek(),
                "_Nonnull" | "_Nullable" | "_Null_unspecified" | "_Nullable_result"
            ) {
                // Nullability on a class (`class _Nullable C;`) says what
                // its values may hold, nothing about the class itself.
                self.bump();
            } else {
                return Ok(out);
            }
        }
    }

    /// An attribute's name: any identifier or keyword (`const`, `noreturn`).
    fn attribute_word(&mut self) -> Result<Rc<str>> {
        if self.is_identifier(0) {
            let t = self.tokens[self.pos].text.clone();
            self.bump();
            Ok(t)
        } else {
            Err(self.error("expected an attribute"))
        }
    }

    // ---- declarations ----

    pub fn declaration(&mut self) -> Result<Declaration> {
        self.declaration_with(false)
    }

    fn declaration_with(&mut self, templated: bool) -> Result<Declaration> {
        let at = self.pos;
        while self.eat("__extension__") {}
        let mut attributes = self.attributes()?;
        let kind = match self.peek() {
            ";" => {
                self.bump();
                DeclarationKind::Empty
            }
            "#" if self.text(1) == "pragma" => self.pragma()?,
            "namespace" => self.namespace(false, &mut attributes)?,
            "inline" if self.text(1) == "namespace" => {
                self.bump();
                self.namespace(true, &mut attributes)?
            }
            "extern" if self.token(1).is_some_and(|t| t.kind == TokenKind::String) => {
                self.bump();
                let Some(language) = LinkageLanguage::from_literal(&self.tokens[self.pos].text)
                else {
                    return Err(
                        self.error("expected a linkage language C++ knows, \"C\" or \"C++\"")
                    );
                };
                self.bump();
                let body = if self.eat("{") {
                    self.declarations_until_close()?
                } else {
                    // `extern "C" int x;` declares `x` as `extern int x;` does.
                    let mut one = self.declaration()?;
                    if let DeclarationKind::Simple { specifiers, .. } = &mut one.kind {
                        specifiers.extern_ = true;
                    }
                    vec![one]
                };
                DeclarationKind::Linkage { language, body }
            }
            "extern" if self.text(1) == "template" => {
                self.bump();
                self.bump();
                let declaration = Box::new(self.declaration()?);
                DeclarationKind::Instantiation {
                    extern_: true,
                    declaration,
                }
            }
            "template" if self.text(1) == "<" => self.template()?,
            "template" => {
                self.bump();
                let declaration = Box::new(self.declaration()?);
                DeclarationKind::Instantiation {
                    extern_: false,
                    declaration,
                }
            }
            "export" => {
                self.bump();
                return self.declaration_with(templated);
            }
            "using" => self.using(templated, &mut attributes)?,
            "static_assert" | "_Static_assert" => {
                self.bump();
                let tokens = self.balanced()?;
                self.expect(";")?;
                DeclarationKind::StaticAssert(tokens)
            }
            "public" | "protected" | "private" if self.text(1) == ":" => {
                let access = match self.peek() {
                    "public" => Access::Public,
                    "protected" => Access::Protected,
                    _ => Access::Private,
                };
                self.bump();
                self.bump();
                DeclarationKind::Access(access)
            }
            "concept" => {
                self.bump();
                let name = self.identifier()?;
                self.attributes()?;
                self.expect("=")?;
                let constraint = self.skip_expression(&[";"])?;
                self.expect(";")?;
                self.scopes
                    .declare(&name, |m| m.template = Some(TemplateKind::Concept));
                DeclarationKind::Concept { name, constraint }
            }
            "asm" | "__asm__" | "__asm" => {
                self.bump();
                let tokens = self.balanced()?;
                self.expect(";")?;
                DeclarationKind::Asm(tokens)
            }
            _ => self.simple_declaration(templated, &mut attributes)?,
        };
        Ok(Declaration {
            kind,
            attributes,
            at,
        })
    }

    fn pragma(&mut self) -> Result<DeclarationKind> {
        let at = self.pos;
        self.bump();
        self.bump();
        // Where a cxx bridge's header was included: its items.
        if self.eat("uast_bridge") {
            let path = self.peek().to_string();
            self.bump();
            let path = path.trim_matches('"').replace("\\\\", "\\");
            let Some(bridges) = self.bridges.get(&path).cloned() else {
                return Err(self.error(&format!("no cxx bridge was read from {path}")));
            };
            let body = self.bridge_declarations(&path, &bridges, at);
            return Ok(DeclarationKind::Linkage {
                language: LinkageLanguage::Cxx,
                body,
            });
        }
        if !self.eat("pack") {
            return Err(self.error("expected a pragma the parser knows"));
        }
        let tokens = self.balanced()?;
        Ok(DeclarationKind::Pack(tokens))
    }

    fn namespace(
        &mut self,
        inline: bool,
        attributes: &mut Vec<Attribute>,
    ) -> Result<DeclarationKind> {
        self.expect("namespace")?;
        attributes.extend(self.attributes()?);
        if self.at("{") {
            self.bump();
            // An unnamed namespace's members are members of the one around
            // it, as far as lookup goes.
            let outer = self.scopes.current;
            let id = self
                .scopes
                .enter_named(&Rc::from("<unnamed>"), ScopeKind::Namespace);
            self.scopes[outer].inline.push(id);
            let body = self.declarations_until_close();
            self.scopes.current = outer;
            return Ok(DeclarationKind::Namespace {
                name: None,
                inline,
                body: body?,
            });
        }
        let name = self.identifier()?;
        if self.eat("=") {
            let target = self.name()?;
            self.expect(";")?;
            if let Some(scope) = self.scope_of_name(&target) {
                let current = self.scopes.current;
                self.scopes[current].children.insert(name.clone(), scope);
            }
            return Ok(DeclarationKind::NamespaceAlias { name, target });
        }
        // `namespace a::inline b::c { ... }`
        let outer = self.scopes.current;
        let mut names = vec![(name, inline)];
        while self.eat("::") {
            let inner_inline = self.eat("inline");
            names.push((self.identifier()?, inner_inline));
        }
        attributes.extend(self.attributes()?);
        self.expect("{")?;
        for (n, is_inline) in &names {
            let parent = self.scopes.current;
            let id = self.scopes.enter_named(n, ScopeKind::Namespace);
            if *is_inline && !self.scopes[parent].inline.contains(&id) {
                self.scopes[parent].inline.push(id);
            }
        }
        let body = self.declarations_until_close();
        self.scopes.current = outer;
        let mut body = body?;
        // The nested names, innermost first, each holding the next.
        let mut names = names.into_iter().rev();
        let (innermost, innermost_inline) = names.next().expect("a name");
        let mut kind = DeclarationKind::Namespace {
            name: Some(innermost),
            inline: innermost_inline,
            body: std::mem::take(&mut body),
        };
        for (n, is_inline) in names {
            kind = DeclarationKind::Namespace {
                name: Some(n),
                inline: is_inline,
                body: vec![Declaration {
                    kind,
                    attributes: vec![],
                    at: self.pos,
                }],
            };
        }
        Ok(kind)
    }

    fn template(&mut self) -> Result<DeclarationKind> {
        self.expect("template")?;
        self.expect("<")?;
        self.scopes.push(ScopeKind::Template);
        let result = (|| {
            let parameters = self.template_parameters()?;
            let requires = self.requires_clause()?;
            let declaration = Box::new(self.declaration_with(!parameters.is_empty())?);
            Ok(DeclarationKind::Template {
                parameters,
                requires,
                declaration,
            })
        })();
        self.scopes.pop();
        result
    }

    /// The parameters after `template <`, through the closing `>`,
    /// declared in the current scope.
    fn template_parameters(&mut self) -> Result<Vec<TemplateParameter>> {
        let mut out = vec![];
        while !self.eat_closing_angle() {
            if !out.is_empty() {
                self.expect(",")?;
            }
            out.push(self.template_parameter()?);
        }
        Ok(out)
    }

    fn template_parameter(&mut self) -> Result<TemplateParameter> {
        self.attributes()?;
        if self.at("template") && self.text(1) == "<" {
            self.bump();
            self.bump();
            self.scopes.push(ScopeKind::Template);
            let parameters = self.template_parameters();
            self.scopes.pop();
            let parameters = parameters?;
            self.requires_clause()?;
            if !(self.eat("class") || self.eat("typename")) {
                return Err(self.error("expected `class` or `typename`"));
            }
            let pack = self.eat("...");
            let at = self.pos;
            let name = self.optional_identifier();
            let default = if self.eat("=") {
                Some(self.name()?)
            } else {
                None
            };
            if let Some(n) = &name {
                self.scopes.declare_in(self.scopes.current, n, |m| {
                    m.template = Some(TemplateKind::Type)
                });
            }
            return Ok(TemplateParameter::Template {
                parameters,
                name,
                at,
                pack,
                default,
            });
        }
        let type_parameter = (self.at("class") || self.at("typename"))
            && (matches!(self.text(1), "," | ">" | ">>" | "=" | "...")
                || (self.is_identifier(1) && matches!(self.text(2), "," | ">" | ">>" | "=")));
        // A constrained parameter: `Concept T`, `Concept<U> T`, `ns::C T`.
        let constrained = !type_parameter && self.is_identifier(0) && self.at_concept_name();
        if type_parameter || constrained {
            let constraint = if constrained {
                let start = self.pos;
                self.name()?;
                // `template <C<int>>`: the `>>` whose first half closes the
                // constraint's arguments is part of it.
                let end = if self.half { self.pos + 1 } else { self.pos };
                Some(start..end)
            } else {
                self.bump();
                None
            };
            let pack = self.eat("...");
            let at = self.pos;
            let name = self.optional_identifier();
            let default = if self.eat("=") {
                Some(self.type_id()?)
            } else {
                None
            };
            if let Some(n) = &name {
                self.scopes
                    .declare_in(self.scopes.current, n, |m| m.ty = true);
            }
            return Ok(TemplateParameter::Type {
                name,
                at,
                pack,
                default,
                constraint,
            });
        }
        let (specifiers, base) = self.decl_specifiers(false)?;
        let _ = specifiers;
        let (name, ty) = self.declarator(base, true)?;
        let (pack, ty) = match ty {
            TypeName::Pack(inner) => (true, *inner),
            ty => (false, ty),
        };
        // Unnamed, it is where its name would be.
        let at = name.as_ref().map_or(self.pos, |n| n.last().at);
        let name = name.and_then(|n| n.identifier().map(Rc::from));
        let default = if self.eat("=") {
            Some(self.skip_expression(&[",", ">"])?)
        } else {
            None
        };
        if let Some(n) = &name {
            self.scopes
                .declare_in(self.scopes.current, n, |m| m.value = true);
        }
        Ok(TemplateParameter::Value {
            name,
            at,
            ty,
            pack,
            default,
        })
    }

    fn optional_identifier(&mut self) -> Option<Rc<str>> {
        if self.is_identifier(0) && !is_keyword(self.peek()) {
            let t = self.tokens[self.pos].text.clone();
            self.bump();
            Some(t)
        } else {
            None
        }
    }

    /// Whether a (possibly qualified) concept's name starts here.
    fn at_concept_name(&self) -> bool {
        self.concept_name_at(0)
    }

    /// Whether a concept's name starts `n` tokens ahead.
    fn concept_name_at(&self, mut n: usize) -> bool {
        if self.text(n) == "::" {
            n += 1;
        }
        let mut scope: Option<ScopeId> = None;
        loop {
            if !self.is_identifier(n) {
                return false;
            }
            let word = self.text(n);
            if self.text(n + 1) == "::" {
                scope = match scope {
                    None => self.scopes.lookup_scope(word),
                    Some(s) => self.scopes.child_in(s, word),
                };
                if scope.is_none() {
                    return false;
                }
                n += 2;
                continue;
            }
            let meaning = match scope {
                None => self.scopes.lookup(word).map(|(_, m)| m),
                Some(s) => self.scopes.find_in(s, word),
            };
            return meaning.is_some_and(|m| m.template == Some(TemplateKind::Concept));
        }
    }

    /// `requires constraint` after template parameters or a declarator.
    fn requires_clause(&mut self) -> Result<Option<Tokens>> {
        if !self.eat("requires") {
            return Ok(None);
        }
        let start = self.pos;
        loop {
            self.constraint_primary()?;
            if self.eat("&&") || self.eat("||") {
                continue;
            }
            break;
        }
        Ok(Some(start..self.pos))
    }

    fn constraint_primary(&mut self) -> Result<()> {
        while self.eat("!") {}
        if self.at("(") {
            self.balanced()?;
            return Ok(());
        }
        if self.eat("requires") {
            if self.at("(") {
                self.balanced()?;
            }
            self.balanced()?;
            return Ok(());
        }
        if self.eat("true") || self.eat("false") {
            return Ok(());
        }
        self.name()?;
        // `sizeof(T) == 4` reads as primary `(`..`)` only when parenthesized;
        // a call-like `C<T>::value` is a name.
        Ok(())
    }

    fn using(
        &mut self,
        templated: bool,
        attributes: &mut Vec<Attribute>,
    ) -> Result<DeclarationKind> {
        self.expect("using")?;
        if self.eat("namespace") {
            let name = self.name()?;
            self.expect(";")?;
            if let Some(scope) = self.scope_of_name(&name) {
                let current = self.scopes.declaring_scope();
                self.scopes[current].using.push(scope);
            }
            return Ok(DeclarationKind::UsingDirective { name });
        }
        if self.eat("enum") {
            let name = self.name()?;
            self.expect(";")?;
            // Its enumerators are declared here, hiding outer names.
            if let Some(scope) = self.scope_of_name(&name)
                && self.scopes[scope].kind == ScopeKind::Enum
            {
                let enumerators: Vec<(Rc<str>, Meaning)> = self.scopes[scope]
                    .names
                    .iter()
                    .map(|(n, m)| (n.clone(), *m))
                    .collect();
                for (n, m) in enumerators {
                    self.scopes.declare(&n, |old| *old = m);
                }
            }
            return Ok(DeclarationKind::UsingEnum { name });
        }
        if self.is_identifier(0)
            && matches!(self.text(1), "=" | "[" | "__attribute__")
            && self.alias_follows()
        {
            let name = self.identifier()?;
            attributes.extend(self.attributes()?);
            self.expect("=")?;
            let ty = self.type_id()?;
            self.expect(";")?;
            self.scopes.declare(&name, |m| {
                m.ty = true;
                if templated {
                    m.template = Some(TemplateKind::Type);
                }
            });
            // An alias of a class names its scope too.
            if let TypeName::Named(n) | TypeName::Elaborated(_, n) = &ty
                && let Some(s) = self.scope_of_name(n)
            {
                let at = self.scopes.declaring_scope();
                self.scopes[at].children.insert(name.clone(), s);
            }
            return Ok(DeclarationKind::Alias { name, ty });
        }
        let mut declarators = vec![];
        loop {
            let typename = self.eat("typename");
            let name = self.name()?;
            self.attributes()?;
            let pack = self.eat("...");
            // `using Base::Base;` inherits constructors; it names no member.
            let inherits =
                name.parts.len() >= 2 && name.parts[name.parts.len() - 2].name == name.last().name;
            if !inherits {
                self.bring_in(&name, typename);
            }
            declarators.push(UsingDeclarator {
                name,
                typename,
                pack,
            });
            if !self.eat(",") {
                break;
            }
        }
        self.expect(";")?;
        Ok(DeclarationKind::Using(declarators))
    }

    /// Whether `using X [[attrs]] =` is an alias declaration.
    fn alias_follows(&self) -> bool {
        let mut n = 1;
        loop {
            match self.text(n) {
                "=" => return true,
                "[" if self.text(n + 1) == "[" => {
                    let mut depth = 0;
                    while n < self.tokens.len() {
                        match self.text(n) {
                            "[" => depth += 1,
                            "]" => {
                                depth -= 1;
                                if depth == 0 {
                                    break;
                                }
                            }
                            _ => {}
                        }
                        n += 1;
                    }
                    n += 1;
                }
                "__attribute__" => {
                    n += 1;
                    let mut depth = 0;
                    loop {
                        match self.text(n) {
                            "(" => depth += 1,
                            ")" => {
                                depth -= 1;
                                if depth == 0 {
                                    break;
                                }
                            }
                            "" => return false,
                            _ => {}
                        }
                        n += 1;
                    }
                    n += 1;
                }
                _ => return false,
            }
        }
    }

    /// A using-declaration's name, made known here as what it is there.
    fn bring_in(&mut self, name: &Name, typename: bool) {
        let Some(id) = name.identifier().map(Rc::<str>::from) else {
            return;
        };
        let meaning = self.meaning_of(name);
        if let Some(scope) = self.scope_of_name(name) {
            let current = self.scopes.declaring_scope();
            self.scopes[current].children.insert(id.clone(), scope);
        }
        // A name not known is a value, unless `typename` says it is a type.
        let m = meaning.unwrap_or(Meaning {
            value: !typename,
            ty: typename,
            ..Meaning::default()
        });
        self.scopes.declare(&id, |old| {
            old.ty |= m.ty;
            old.value |= m.value;
            if m.template.is_some() {
                old.template = m.template;
            }
        });
    }

    // ---- names ----

    /// A possibly qualified name: `::a::b<int>::c`, `operator+`, `~X`.
    pub fn name(&mut self) -> Result<Name> {
        let global = self.eat("::");
        let mut parts = vec![];
        // The scope the next part is looked up in: none for unqualified,
        // `Some(None)` once a part could not be resolved (dependent).
        let mut scope: Option<Option<ScopeId>> = if global {
            Some(Some(ScopeId::GLOBAL))
        } else {
            None
        };
        loop {
            let template_keyword = self.eat("template");
            let part_at = self.pos;
            let part_name = self.unqualified_name()?;
            let meaning = match (&part_name, scope) {
                (UnqualifiedName::Identifier(i), None) => self.scopes.lookup(i).map(|(_, m)| m),
                (UnqualifiedName::Identifier(i), Some(Some(s))) => self.scopes.find_in(s, i),
                _ => None,
            };
            let is_template = template_keyword
                || meaning.is_some_and(|m| m.template.is_some())
                || (self.type_context || self.alone)
                    && meaning.is_none()
                    && matches!(&part_name, UnqualifiedName::Identifier(_))
                    && self.at("<")
                    && if self.type_context {
                        self.skip_angles_ahead(0).is_some()
                    } else {
                        self.alone_template_follows(0)
                    }
                || matches!(
                    &part_name,
                    UnqualifiedName::Operator(_) | UnqualifiedName::Literal(_)
                ) && self.at("<")
                    && self.operator_template_follows();
            let arguments = if is_template && self.at("<") {
                self.bump();
                Some(self.template_arguments()?)
            } else {
                None
            };
            let next_scope = match &part_name {
                UnqualifiedName::Identifier(i) => match scope {
                    None => self.scopes.lookup_scope(i),
                    Some(Some(s)) => self.scopes.child_in(s, i),
                    Some(None) => None,
                },
                _ => None,
            };
            parts.push(NamePart {
                name: part_name,
                arguments,
                template_keyword,
                at: part_at,
            });
            let continues = self.at("::")
                && (self.is_identifier(1) || matches!(self.text(1), "template" | "~" | "operator"));
            if continues {
                self.bump();
                scope = Some(next_scope);
                continue;
            }
            break;
        }
        Ok(Name { global, parts })
    }

    /// Whether `operator<<` or the like is followed by template arguments
    /// (`operator()<T>` is rare; only a `<` right after is taken).
    fn operator_template_follows(&self) -> bool {
        self.skip_angles_ahead(0).is_some()
    }

    fn unqualified_name(&mut self) -> Result<UnqualifiedName> {
        if self.at("operator") {
            self.bump();
            return self.operator_name();
        }
        if self.at("~") && self.is_identifier(1) {
            self.bump();
            return Ok(UnqualifiedName::Destructor(self.identifier()?));
        }
        if self.at("decltype") {
            self.bump();
            return Ok(UnqualifiedName::Decltype(self.balanced()?));
        }
        Ok(UnqualifiedName::Identifier(self.identifier()?))
    }

    fn operator_name(&mut self) -> Result<UnqualifiedName> {
        let t = self.peek().to_string();
        let array = self.text(1) == "[" && self.text(2) == "]";
        let (op, tokens) = match (t.as_str(), self.text(1)) {
            ("new", _) if array => (Operator::NewArray, 3),
            ("delete", _) if array => (Operator::DeleteArray, 3),
            ("new", _) => (Operator::New, 1),
            ("delete", _) => (Operator::Delete, 1),
            ("co_await", _) => (Operator::CoAwait, 1),
            ("(", ")") => (Operator::Call, 2),
            ("[", "]") => (Operator::Subscript, 2),
            _ if self.token(0).is_some_and(|t| t.kind == TokenKind::String) => {
                self.bump();
                let suffix = self.identifier()?;
                return Ok(UnqualifiedName::Literal(suffix));
            }
            _ if self
                .token(0)
                .is_some_and(|t| t.kind == TokenKind::Punctuator) =>
            {
                match Operator::from_token(&t) {
                    Some(op) => (op, 1),
                    None => return Err(self.error(&format!("`operator{t}` names no operator"))),
                }
            }
            _ => {
                // A conversion: `operator bool`, `operator T*`.
                let (_, base) = self.decl_specifiers(false)?;
                let ty = self.abstract_pointers(base)?;
                return Ok(UnqualifiedName::Conversion(Box::new(ty)));
            }
        };
        for _ in 0..tokens {
            self.bump();
        }
        Ok(UnqualifiedName::Operator(op))
    }

    /// Pointer and reference operators after a conversion function's type.
    fn abstract_pointers(&mut self, mut ty: TypeName) -> Result<TypeName> {
        loop {
            if self.eat("*") {
                ty = TypeName::Pointer(Box::new(ty));
                let q = self.qualifiers();
                if q != Qualifiers::default() {
                    ty = TypeName::Qualified(q, Box::new(ty));
                }
            } else if self.eat("&") {
                ty = TypeName::LvalueReference(Box::new(ty));
            } else if self.eat("&&") {
                ty = TypeName::RvalueReference(Box::new(ty));
            } else {
                return Ok(ty);
            }
        }
    }

    fn template_arguments(&mut self) -> Result<Vec<TemplateArgument>> {
        self.angle_depth += 1;
        let result = self.template_arguments_inner();
        self.angle_depth -= 1;
        result
    }

    fn template_arguments_inner(&mut self) -> Result<Vec<TemplateArgument>> {
        let mut out = vec![];
        if self.eat_closing_angle() {
            return Ok(out);
        }
        loop {
            let unknown = self.alone
                && self.is_identifier(0)
                && !is_keyword(self.peek())
                && self.scopes.lookup(self.peek()).is_none();
            let argument = if self.at_type_start() || unknown {
                let start = self.pos;
                let half = self.half;
                match self.type_id() {
                    Ok(ty) if matches!(self.peek(), "," | ">" | ">>" | "...") => {
                        TemplateArgument::Type(ty)
                    }
                    _ => {
                        // Not a type after all (`sizeof(T) + 1`, `T::value`):
                        // read it as an expression.
                        self.pos = start;
                        self.half = half;
                        TemplateArgument::Expression(self.skip_expression(&[",", ">"])?)
                    }
                }
            } else {
                TemplateArgument::Expression(self.skip_expression(&[",", ">"])?)
            };
            let argument = if self.eat("...") {
                TemplateArgument::Pack(Box::new(argument))
            } else {
                argument
            };
            out.push(argument);
            if self.eat(",") {
                continue;
            }
            if self.eat_closing_angle() {
                return Ok(out);
            }
            return Err(self.error("expected `,` or `>` in template arguments"));
        }
    }

    /// The meaning of a name already read, as far as it is known.
    fn meaning_of(&self, name: &Name) -> Option<Meaning> {
        let id = name.identifier()?;
        if !name.is_qualified() {
            return self.scopes.lookup(id).map(|(_, m)| m);
        }
        let scope = self.prefix_scope(name)?;
        self.scopes.find_in(scope, id)
    }

    /// The scope a qualified name's last part is looked up in.
    fn prefix_scope(&self, name: &Name) -> Option<ScopeId> {
        let mut scope = if name.global {
            Some(ScopeId::GLOBAL)
        } else {
            None
        };
        for part in &name.parts[..name.parts.len() - 1] {
            scope = Some(self.part_scope(scope, part)?);
        }
        scope
    }

    /// The class or namespace one part of a name names, looked up in
    /// `scope` (unqualified when none): for a template-id, the
    /// specialization for those arguments when there is one, else the
    /// template's own.
    fn part_scope(&self, scope: Option<ScopeId>, part: &NamePart) -> Option<ScopeId> {
        let UnqualifiedName::Identifier(i) = &part.name else {
            return None;
        };
        let find = |name: &str| match scope {
            None => self.scopes.lookup_scope(name),
            Some(s) => self.scopes.child_in(s, name),
        };
        if let Some(arguments) = &part.arguments
            && let Some(s) = find(&self.specialization_key(i, arguments))
        {
            return Some(s);
        }
        find(i)
    }

    /// The name a specialization's scope is kept under: its template's
    /// and its arguments as written.
    fn specialization_key(&self, name: &str, arguments: &[TemplateArgument]) -> String {
        let mut key = format!("{name}<");
        for (n, argument) in arguments.iter().enumerate() {
            if n > 0 {
                key.push(',');
            }
            self.argument_key(argument, &mut key);
        }
        key.push('>');
        key
    }

    fn argument_key(&self, argument: &TemplateArgument, key: &mut String) {
        match argument {
            TemplateArgument::Type(t) => key.push_str(&format!("{t:?}")),
            TemplateArgument::Expression(tokens) => {
                for t in &self.tokens[tokens.clone()] {
                    key.push_str(&t.text);
                }
            }
            TemplateArgument::Pack(inner) => {
                self.argument_key(inner, key);
                key.push_str("...");
            }
        }
    }

    /// The namespace or class a name names.
    fn scope_of_name(&self, name: &Name) -> Option<ScopeId> {
        match self.prefix_scope(name) {
            Some(s) => self.part_scope(Some(s), name.last()),
            None if !name.is_qualified() => self.part_scope(None, name.last()),
            None => None,
        }
    }

    // ---- types ----

    /// Whether a type starts here (as opposed to an expression), as far as
    /// lookup tells.
    fn at_type_start(&self) -> bool {
        let t = self.peek();
        if BUILTIN_TYPES.contains(&t)
            || TYPE_TRANSFORMS.contains(&t)
            || matches!(
                t,
                "const"
                    | "volatile"
                    | "typename"
                    | "class"
                    | "struct"
                    | "union"
                    | "enum"
                    | "auto"
                    | "decltype"
                    | "__typeof__"
                    | "__attribute__"
                    | "_BitInt"
            )
        {
            return t != "decltype" || self.decltype_is_type();
        }
        if !(self.is_identifier(0) || t == "::") {
            return false;
        }
        self.name_at_is_type(0)
    }

    /// Whether the unqualified name `n` tokens ahead is known as a value
    /// and not a type.
    fn name_at_is_value(&self, n: usize) -> bool {
        self.text(n + 1) != "::"
            && self
                .scopes
                .lookup(self.text(n))
                .is_some_and(|(_, m)| m.value && !m.is_type())
    }

    /// Whether `decltype(...)` here is used as a type rather than an
    /// expression: it is, unless `::` follows to name a member value.
    fn decltype_is_type(&self) -> bool {
        true
    }

    /// Whether the (possibly qualified) name starting `n` tokens ahead is a
    /// type, looking it up part by part without reading it.
    fn name_at_is_type(&self, n: usize) -> bool {
        self.name_at_is_type_with(n, false)
    }

    /// `name_at_is_type`, where a qualified name whose qualifier depends on
    /// a template parameter is a type when a declarator follows it, as in
    /// a declaration's specifiers, which need no `typename` (C++20).
    fn name_at_is_type_with(&self, mut n: usize, implicit: bool) -> bool {
        let mut scope: Option<Option<ScopeId>> = None;
        if self.text(n) == "::" {
            n += 1;
            scope = Some(Some(ScopeId::GLOBAL));
        }
        loop {
            if !self.is_identifier(n) || is_keyword(self.text(n)) {
                return false;
            }
            let word = self.text(n);
            let meaning = match scope {
                None => self.scopes.lookup(word).map(|(_, m)| m),
                Some(Some(s)) => self.scopes.find_in(s, word),
                Some(None) => None,
            };
            let mut after = n + 1;
            if self.text(after) == "<" && meaning.is_some_and(|m| m.template.is_some()) {
                match self.skip_angles_ahead(after) {
                    Some(end) => after = end,
                    None => return false,
                }
            }
            if self.text(after) == "::" && self.is_identifier(after + 1) {
                let next = match scope {
                    None => self.scopes.lookup_scope(word),
                    Some(Some(s)) => self.scopes.child_in(s, word),
                    Some(None) => None,
                };
                // A dependent prefix (a template parameter's member) names
                // a type only with `typename`.
                if next.is_none()
                    && !meaning.is_some_and(|m| m.ty || m.template.is_some())
                    && !(implicit && scope == Some(None))
                {
                    return false;
                }
                scope = Some(next);
                n = after + 1;
                continue;
            }
            return match meaning {
                Some(m) => m.is_type(),
                None if implicit && scope == Some(None) => {
                    // `T::type x`, `H<U>::Maybe f(`: a declarator follows.
                    if self.text(after) == "<" {
                        match self.skip_angles_ahead(after) {
                            Some(end) => after = end,
                            None => return false,
                        }
                    }
                    let next = self.text(after);
                    (self.is_identifier(after) && !is_keyword(next))
                        || matches!(next, "*" | "&" | "&&" | "operator" | "::" | "...")
                }
                None => false,
            };
        }
    }

    /// The token after the template argument list opening `n` tokens
    /// ahead, by bracket counting.
    fn skip_angles_ahead(&self, n: usize) -> Option<usize> {
        self.skip_angles_ahead_with_half(n).map(|(after, _)| after)
    }

    /// Like [`skip_angles_ahead`](Self::skip_angles_ahead), also reporting
    /// whether the closing angle was the first `>` of a `>>` token at `after`.
    fn skip_angles_ahead_with_half(&self, n: usize) -> Option<(usize, bool)> {
        let mut depth = 0i32;
        let mut parens = 0i32;
        let mut i = n;
        loop {
            match self.text(i) {
                "" => return None,
                "(" | "[" | "{" => parens += 1,
                ")" | "]" | "}" => {
                    parens -= 1;
                    if parens < 0 {
                        return None;
                    }
                }
                "<" if parens == 0 => depth += 1,
                ">" if parens == 0 => {
                    depth -= 1;
                    if depth == 0 {
                        return Some((i + 1, false));
                    }
                }
                ">>" if parens == 0 => {
                    depth -= 2;
                    if depth == 0 {
                        return Some((i + 1, false));
                    }
                    // The `>>` closes this list and one outside it: what
                    // follows the list is its second `>`, here.
                    if depth < 0 {
                        return Some((i, true));
                    }
                }
                ";" if parens == 0 => return None,
                _ => {}
            }
            i += 1;
        }
    }

    /// A type-id: specifiers and an abstract declarator (`int*`,
    /// `void(int)`, `T&&`).
    pub fn type_id(&mut self) -> Result<TypeName> {
        self.force_type = true;
        let context = std::mem::replace(&mut self.type_context, true);
        let specifiers = self.decl_specifiers(false);
        self.force_type = false;
        self.type_context = context;
        let (_, base) = specifiers?;
        self.abstract_only = true;
        let declared = self.declarator(base, true);
        self.abstract_only = false;
        let (name, ty) = declared?;
        if name.is_some() {
            return Err(self.error("expected a type"));
        }
        Ok(ty)
    }

    fn qualifiers(&mut self) -> Qualifiers {
        let mut q = Qualifiers::default();
        loop {
            match self.peek() {
                "const" | "__const" => q.constant = true,
                "volatile" | "__volatile__" => q.volatile = true,
                "__restrict" | "__restrict__" | "restrict" | "_Nonnull" | "_Nullable"
                | "_Null_unspecified" | "_Nullable_result" | "__ptr32" | "__ptr64" => {}
                _ => return q,
            }
            self.bump();
        }
    }

    /// Declaration specifiers: storage and function specifiers, and the
    /// type they give. `in_class` allows a constructor to follow.
    fn decl_specifiers(&mut self, in_class: bool) -> Result<(Specifiers, TypeName)> {
        let force_type = std::mem::take(&mut self.force_type);
        let mut s = Specifiers::default();
        let mut q = Qualifiers::default();
        let mut builtin: Vec<Rc<str>> = vec![];
        let mut ty: Option<TypeName> = None;
        loop {
            let t = self.peek().to_string();
            match t.as_str() {
                "typedef" => s.typedef = true,
                "friend" => s.friend = true,
                "static" => s.static_ = true,
                "extern" => s.extern_ = true,
                "inline" | "__inline" | "__inline__" => s.inline = true,
                "virtual" => s.virtual_ = true,
                "explicit" => {
                    s.explicit = true;
                    self.bump();
                    if self.at("(") {
                        self.balanced()?;
                    }
                    continue;
                }
                "constexpr" => s.constexpr = true,
                "consteval" => s.consteval = true,
                "constinit" => s.constinit = true,
                "mutable" => s.mutable = true,
                "thread_local" | "__thread" | "_Thread_local" => s.thread_local = true,
                "register" | "_Noreturn" | "__extension__" => {}
                "const" | "__const" => q.constant = true,
                "volatile" | "__volatile__" => q.volatile = true,
                "__restrict" | "__restrict__" | "restrict" | "_Nonnull" | "_Nullable"
                | "_Null_unspecified" | "_Nullable_result" => {}
                "[" if self.text(1) == "[" => {
                    self.attributes()?;
                    continue;
                }
                "__attribute__" | "__attribute" | "__declspec" | "alignas" | "_Alignas" => {
                    self.attributes()?;
                    continue;
                }
                "_BitInt" if ty.is_none() && self.text(1) == "(" => {
                    self.bump();
                    let width = self.balanced()?;
                    let width: Vec<&str> = self.tokens[width].iter().map(|t| &*t.text).collect();
                    builtin.push(Rc::from(format!("_BitInt({})", width.join(" "))));
                    continue;
                }
                _ if BUILTIN_TYPES.contains(&t.as_str()) && ty.is_none() => {
                    builtin.push(Rc::from(t.as_str()));
                }
                _ if TYPE_TRANSFORMS.contains(&t.as_str())
                    && ty.is_none()
                    && builtin.is_empty()
                    && self.text(1) == "(" =>
                {
                    self.bump();
                    let args = self.balanced()?;
                    ty = Some(TypeName::Transform(Rc::from(t.as_str()), args));
                    continue;
                }
                "auto" if ty.is_none() && builtin.is_empty() => {
                    ty = Some(TypeName::Auto);
                }
                _ if ty.is_none() && builtin.is_empty() && self.at_concept_name() => {
                    // `C auto`, `C<U> decltype(auto)`: a constrained
                    // placeholder.
                    self.name()?;
                    if self.eat("auto") {
                    } else if self.at("decltype") && self.text(1) == "(" && self.text(2) == "auto" {
                        self.bump();
                        self.balanced()?;
                    } else {
                        return Err(self.error("expected `auto` after a concept"));
                    }
                    ty = Some(TypeName::Auto);
                    continue;
                }
                "decltype" if ty.is_none() && builtin.is_empty() => {
                    self.bump();
                    let inner = self.balanced()?;
                    if self.at("::") {
                        // `decltype(x)::member`: a qualified name.
                        let mut name = self.name_after_decltype(inner)?;
                        name.global = false;
                        ty = Some(TypeName::Named(name));
                    } else if self.tokens[inner.clone()].len() == 1
                        && self.tokens[inner.start].is("auto")
                    {
                        ty = Some(TypeName::Auto);
                    } else {
                        ty = Some(TypeName::Decltype(inner));
                    }
                    continue;
                }
                "class" | "struct" | "union" | "__class" if ty.is_none() && builtin.is_empty() => {
                    ty = Some(self.class_specifier(s.friend)?);
                    continue;
                }
                "enum" if ty.is_none() && builtin.is_empty() => {
                    ty = Some(self.enum_specifier()?);
                    continue;
                }
                "typename" if ty.is_none() && builtin.is_empty() => {
                    self.bump();
                    let name = self.name()?;
                    ty = Some(TypeName::Elaborated(Rc::from("typename"), name));
                    continue;
                }
                _ if ty.is_none()
                    && builtin.is_empty()
                    && (self.is_identifier(0) || t == "::")
                    && !is_keyword(&t)
                    && !(in_class && self.at_constructor())
                    && !self.at_out_of_line_constructor()
                    && !self.is_deduction_guide()
                    && (self.name_at_is_type_with(0, true)
                        || force_type && !self.name_at_is_value(0)) =>
                {
                    let name = self.name()?;
                    ty = Some(TypeName::Named(name));
                    continue;
                }
                _ if ty.is_none()
                    && builtin.is_empty()
                    && self.is_identifier(0)
                    && !is_keyword(&t)
                    && !(in_class && self.at_constructor())
                    && !self.at_out_of_line_constructor()
                    && self.unknown_name_is_type() =>
                {
                    // A name not known (from a base the parser cannot see
                    // into) used where only a type can be.
                    let name = self.name()?;
                    ty = Some(TypeName::Named(name));
                    continue;
                }
                _ => break,
            }
            self.bump();
        }
        let base = if !builtin.is_empty() {
            TypeName::Builtin(builtin)
        } else if let Some(ty) = ty {
            ty
        } else {
            // No type: a constructor, destructor or conversion function, or
            // C's implicit int.
            TypeName::Builtin(vec![])
        };
        let base = if q != Qualifiers::default() {
            TypeName::Qualified(q, Box::new(base))
        } else {
            base
        };
        Ok((s, base))
    }

    /// Reads `::name` parts after `decltype(...)`.
    fn name_after_decltype(&mut self, inner: Tokens) -> Result<Name> {
        let mut parts = vec![NamePart {
            name: UnqualifiedName::Decltype(inner.clone()),
            arguments: None,
            template_keyword: false,
            at: inner.start.saturating_sub(2),
        }];
        while self.at("::") && (self.is_identifier(1) || self.text(1) == "template") {
            self.bump();
            let template_keyword = self.eat("template");
            let part_at = self.pos;
            let name = self.unqualified_name()?;
            let arguments = if template_keyword && self.at("<") {
                self.bump();
                Some(self.template_arguments()?)
            } else {
                None
            };
            parts.push(NamePart {
                name,
                arguments,
                template_keyword,
                at: part_at,
            });
        }
        Ok(Name {
            global: false,
            parts,
        })
    }

    /// Whether a name lookup does not know is still a type here: it is
    /// followed by what can only follow a type in a declaration (another
    /// name, or `*`/`&` and then a name), in a class whose bases are not
    /// all known.
    fn unknown_name_is_type(&self) -> bool {
        if self.scopes.lookup(self.peek()).is_some() {
            return false;
        }
        let next = self.text(1);
        (self.is_identifier(1) && !is_keyword(next) && !matches!(next, "const" | "volatile"))
            || (matches!(next, "&" | "&&" | "*") && self.is_identifier(2) && self.text(3) != "(")
            // `A&&... a`: only a type's pack expansion is written so.
            || (matches!(next, "&" | "&&" | "*" | "...") && self.text(2) == "..." || next == "...")
                && self.alone
    }

    /// Whether the class being defined's constructor (`X(`) starts here.
    fn at_constructor(&self) -> bool {
        let Some(class) = self.classes.last() else {
            return false;
        };
        self.peek() == &**class
            && (self.text(1) == "(" && !matches!(self.text(2), "*" | "&" | "&&" | "^")
                || self.text(1) == "<" && self.template_then_paren())
    }

    fn template_then_paren(&self) -> bool {
        self.skip_angles_ahead(1)
            .is_some_and(|end| self.text(end) == "(")
    }

    /// Whether `X::X(` or `X::~X(` (a constructor or destructor defined
    /// out of its class) starts here.
    fn at_out_of_line_constructor(&self) -> bool {
        let mut n = if self.text(0) == "::" { 1 } else { 0 };
        let mut last: Option<&str> = None;
        loop {
            if last.is_some() && self.text(n) == "~" {
                return true;
            }
            if !self.is_identifier(n) {
                return false;
            }
            let word = self.text(n);
            let mut after = n + 1;
            if self.text(after) == "<" {
                match self.skip_angles_ahead(after) {
                    Some(end) => after = end,
                    None => return false,
                }
            }
            if self.text(after) == "::" {
                last = Some(word);
                n = after + 1;
                continue;
            }
            return last == Some(word) && self.text(after) == "(";
        }
    }

    fn class_specifier(&mut self, friend: bool) -> Result<TypeName> {
        let kind = match self.peek() {
            "struct" => RecordKind::Struct,
            "union" => RecordKind::Union,
            _ => RecordKind::Class,
        };
        let key: Rc<str> = Rc::from(self.peek());
        self.bump();
        let mut attributes = self.attributes()?;
        let name = if self.at("{") || self.at(":") && !self.is_identifier(1) {
            None
        } else if self.is_identifier(0) || self.at("::") {
            Some(self.class_name()?)
        } else {
            None
        };
        attributes.extend(self.attributes()?);
        let final_ = (self.at("final") || self.at("sealed")) && matches!(self.text(1), "{" | ":");
        if final_ {
            self.bump();
        }
        let templated = self.scopes[self.scopes.current].kind == ScopeKind::Template;
        let defines = self.at("{")
            || (self.at(":") && !self.at("::") && name.is_some() && self.base_clause_follows());
        if !defines {
            let name = name.ok_or_else(|| self.error("expected a class name"))?;
            // `struct S;` or `struct S* p;`: declares S where it is not
            // known (not for a friend, which names one elsewhere).
            if !friend
                && !name.is_qualified()
                && name.last().arguments.is_none()
                && let Some(id) = name.identifier().map(Rc::<str>::from)
            {
                let at = self.scopes.declaring_scope();
                // `struct S;` declares S here; `struct S* p;` names the S
                // already seen, if there is one.
                let declares = if self.at(";") {
                    self.scopes
                        .find_in(at, &id)
                        .is_none_or(|m| !m.is_type() || templated)
                } else {
                    self.scopes.lookup(&id).is_none_or(|(_, m)| !m.is_type())
                };
                if declares {
                    self.scopes.declare_in(at, &id, |m| {
                        m.ty = true;
                        if templated {
                            m.template = Some(TemplateKind::Type);
                        }
                    });
                    let before = self.scopes.enter(at);
                    self.scopes.enter_named(&id, ScopeKind::Class);
                    self.scopes.current = before;
                }
            }
            return Ok(TypeName::Elaborated(key, name));
        }
        let at = self.pos;
        let outer = self.scopes.current;
        let declaring = self.scopes.declaring_scope();
        let class_name: Rc<str> = name
            .as_ref()
            .and_then(|n| n.identifier())
            .map_or_else(|| Rc::from(format!("<unnamed {at}>")), Rc::from);
        // The scope the class is a member of: its qualifier's, when it is
        // defined out of line.
        let home = match &name {
            Some(n) if n.is_qualified() => self.prefix_scope(n).unwrap_or(declaring),
            _ => declaring,
        };
        let is_specialization = name.as_ref().is_some_and(|n| n.last().arguments.is_some());
        // A specialization declares no name: `X<int>` is still the template
        // X's, wherever X was declared (an inline namespace's).
        if name.is_some() && !is_specialization {
            self.scopes.declare_in(home, &class_name, |m| {
                m.ty = true;
                if templated {
                    m.template = Some(TemplateKind::Type);
                }
            });
        }
        // The class's name is declared from here on: its bases can name
        // it (`struct D : B<D>`).
        let bases = if self.eat(":") {
            self.base_clause()?
        } else {
            vec![]
        };
        self.expect("{")?;
        self.scopes.current = home;
        let scope_name: Rc<str> = match name.as_ref().and_then(|n| n.last().arguments.as_ref()) {
            Some(arguments) => Rc::from(self.specialization_key(&class_name, arguments)),
            None => class_name.clone(),
        };
        let id = self.scopes.enter_named(&scope_name, ScopeKind::Class);
        // Inside a template, the class's own scope is reached through its
        // parameters. One defined out of line (`class X<T>::Y { ... }`) is
        // nested in its qualifier's scope, and sees the parameters written
        // where it is defined after that.
        let out_of_line = home != declaring;
        let fallback = self.scopes.fallback.len();
        if out_of_line {
            self.scopes.fallback.push(outer);
        } else {
            self.scopes[id].parent = Some(outer);
        }
        self.scopes.declare_in(id, &class_name, |m| {
            m.ty = true;
            if templated || is_specialization {
                m.template = Some(TemplateKind::Type);
            }
        });
        // The injected class name names the class's scope too: `X::Member`
        // inside X.
        self.scopes[id].children.insert(class_name.clone(), id);
        for base in &bases {
            match self.scope_of_name(&base.name) {
                Some(s) if s != id => self.scopes[id].bases.push(s),
                _ => self.scopes[id].open = true,
            }
        }
        self.classes.push(class_name);
        let members = self.declarations_until_close();
        self.classes.pop();
        self.scopes.fallback.truncate(fallback);
        self.scopes.current = outer;
        let members = members?;
        Ok(TypeName::Defined(Box::new(Declaration {
            kind: DeclarationKind::Record {
                kind,
                name,
                bases,
                members: Some(members),
                final_,
            },
            attributes,
            at,
        })))
    }

    /// A class's name in its head: possibly qualified, possibly a
    /// template-id (for a specialization), looked up only as far as the
    /// qualifier.
    fn class_name(&mut self) -> Result<Name> {
        let start = self.pos;
        let name = self.name()?;
        // `struct X<T>` where X is new: name() took X alone; a following
        // `<` is then a specialization of a template declared elsewhere.
        if self.at("<") && name.last().arguments.is_none() {
            self.pos = start;
            let global = self.eat("::");
            let mut parts = vec![];
            loop {
                let template_keyword = self.eat("template");
                let part_at = self.pos;
                let part = self.unqualified_name()?;
                let arguments = if self.at("<") {
                    self.bump();
                    Some(self.template_arguments()?)
                } else {
                    None
                };
                parts.push(NamePart {
                    name: part,
                    arguments,
                    template_keyword,
                    at: part_at,
                });
                if self.at("::") && self.is_identifier(1) {
                    self.bump();
                    continue;
                }
                break;
            }
            return Ok(Name { global, parts });
        }
        Ok(name)
    }

    /// Whether `:` after a class name starts its bases (not a bit-field).
    fn base_clause_follows(&self) -> bool {
        match self.text(1) {
            "public" | "protected" | "private" | "virtual" | "::" | "decltype" | "[" => true,
            _ => self.is_identifier(1),
        }
    }

    fn base_clause(&mut self) -> Result<Vec<Base>> {
        let mut out = vec![];
        loop {
            self.attributes()?;
            let mut access = None;
            let mut virtual_ = false;
            loop {
                match self.peek() {
                    "public" => access = Some(Access::Public),
                    "protected" => access = Some(Access::Protected),
                    "private" => access = Some(Access::Private),
                    "virtual" => virtual_ = true,
                    _ => break,
                }
                self.bump();
            }
            let name = if self.at("decltype") {
                self.bump();
                let inner = self.balanced()?;
                if self.at("::") {
                    self.name_after_decltype(inner)?
                } else {
                    Name {
                        global: false,
                        parts: vec![NamePart {
                            name: UnqualifiedName::Decltype(inner.clone()),
                            arguments: None,
                            template_keyword: false,
                            at: inner.start.saturating_sub(2),
                        }],
                    }
                }
            } else {
                self.base_name()?
            };
            let pack = self.eat("...");
            out.push(Base {
                name,
                access,
                virtual_,
                pack,
            });
            if !self.eat(",") {
                return Ok(out);
            }
        }
    }

    /// A base class's name: every `<` after one of its parts opens
    /// template arguments, since only a class can be named there.
    fn base_name(&mut self) -> Result<Name> {
        let global = self.eat("::");
        let mut parts = vec![];
        loop {
            let template_keyword = self.eat("template");
            let part_at = self.pos;
            let part = self.unqualified_name()?;
            let arguments = if self.at("<") {
                self.bump();
                Some(self.template_arguments()?)
            } else {
                None
            };
            parts.push(NamePart {
                name: part,
                arguments,
                template_keyword,
                at: part_at,
            });
            if self.at("::") && (self.is_identifier(1) || self.text(1) == "template") {
                self.bump();
                continue;
            }
            return Ok(Name { global, parts });
        }
    }

    fn enum_specifier(&mut self) -> Result<TypeName> {
        let at = self.pos;
        self.expect("enum")?;
        let scoped = self.eat("class") || self.eat("struct");
        let mut attributes = self.attributes()?;
        let name = if self.is_identifier(0) || self.at("::") {
            Some(self.name()?)
        } else {
            None
        };
        attributes.extend(self.attributes()?);
        let underlying = if self.at(":") && !self.at("::") {
            self.bump();
            Some(self.type_id_no_abstract()?)
        } else {
            None
        };
        let id = name
            .as_ref()
            .and_then(|n| n.identifier())
            .map(Rc::<str>::from);
        if let Some(id) = &id
            && name.as_ref().is_some_and(|n| !n.is_qualified())
        {
            self.scopes.declare(id, |m| m.ty = true);
        }
        if !self.at("{") {
            let name = name.ok_or_else(|| self.error("expected an enumeration's name"))?;
            if underlying.is_some() || scoped {
                return Ok(TypeName::Defined(Box::new(Declaration {
                    kind: DeclarationKind::Enum {
                        scoped,
                        name: Some(name),
                        underlying,
                        enumerators: None,
                    },
                    attributes,
                    at,
                })));
            }
            return Ok(TypeName::Elaborated(Rc::from("enum"), name));
        }
        self.bump();
        let mut enumerators = vec![];
        // A scoped enumeration's enumerators are in its own scope.
        // An unscoped one's are also in the scope around it; both kinds
        // name theirs for `E::a` and `using enum E;`.
        let enum_scope = match &id {
            Some(id) => {
                let outer = self.scopes.current;
                let s = self.scopes.enter_named(id, ScopeKind::Enum);
                self.scopes.current = outer;
                Some(s)
            }
            _ => None,
        };
        while !self.eat("}") {
            let at = self.pos;
            let name = self.identifier()?;
            let attributes = self.attributes()?;
            let value = if self.eat("=") {
                Some(self.skip_expression(&[",", "}"])?)
            } else {
                None
            };
            if let Some(s) = enum_scope {
                self.scopes.declare_in(s, &name, |m| m.value = true);
            }
            if !scoped || enum_scope.is_none() {
                self.scopes.declare(&name, |m| m.value = true);
            }
            enumerators.push(Enumerator {
                name,
                value,
                attributes,
                at,
            });
            if !self.eat(",") {
                self.expect("}")?;
                break;
            }
        }
        Ok(TypeName::Defined(Box::new(Declaration {
            kind: DeclarationKind::Enum {
                scoped,
                name,
                underlying,
                enumerators: Some(enumerators),
            },
            attributes,
            at,
        })))
    }

    /// A type-id where a declarator cannot follow (an enum's underlying
    /// type, before `{`).
    fn type_id_no_abstract(&mut self) -> Result<TypeName> {
        let (_, base) = self.decl_specifiers(false)?;
        Ok(base)
    }

    // ---- simple declarations ----

    fn simple_declaration(
        &mut self,
        templated: bool,
        attributes: &mut Vec<Attribute>,
    ) -> Result<DeclarationKind> {
        let in_class = !self.classes.is_empty()
            && self.scopes[self.scopes.declaring_scope()].kind == ScopeKind::Class;
        let (specifiers, base) = self.decl_specifiers(in_class)?;
        attributes.extend(self.attributes()?);
        if specifiers.friend
            && matches!(base, TypeName::Elaborated(..) | TypeName::Named(_))
            && self.at(";")
        {
            self.bump();
            let at = self.pos;
            return Ok(DeclarationKind::Friend(Box::new(Declaration {
                kind: DeclarationKind::Simple {
                    specifiers,
                    ty: base,
                    declarators: vec![],
                },
                attributes: vec![],
                at,
            })));
        }
        if self.eat(";") {
            // `struct S { ... };`, `enum E : int;`, `class X;`
            if let TypeName::Defined(d) = base {
                // The class head's attributes (`struct [[x]] S`) are the
                // declaration's.
                let d = *d;
                attributes.extend(d.attributes);
                return Ok(d.kind);
            }
            return Ok(DeclarationKind::Simple {
                specifiers,
                ty: base,
                declarators: vec![],
            });
        }
        // A deduction guide: `X(args) -> X<...>;`
        if self.is_deduction_guide() {
            let at = self.pos;
            let template: Rc<str> = Rc::from(self.peek());
            self.bump();
            let suffix = self.function_suffix()?;
            let Some(result) = suffix.trailing else {
                return Err(self.error("expected `->` in a deduction guide"));
            };
            let mut ty = suffix.ty;
            ty.result = result;
            self.expect(";")?;
            return Ok(DeclarationKind::DeductionGuide {
                template,
                ty: TypeName::Function(Box::new(ty)),
                at,
            });
        }
        let mut declarators = vec![];
        loop {
            let at = self.pos;
            let mut declarator = self.init_declarator(&base, &specifiers, templated, at)?;
            let is_function_definition = matches!(declarator.definition, Definition::Body(_));
            // Attributes after a function's body begin the next
            // declaration.
            if !is_function_definition {
                declarator.attributes.extend(self.attributes()?);
            }
            declarators.push(declarator);
            if is_function_definition {
                break;
            }
            if self.eat(",") {
                continue;
            }
            self.expect(";")?;
            break;
        }
        Ok(DeclarationKind::Simple {
            specifiers,
            ty: base,
            declarators,
        })
    }

    fn is_deduction_guide(&self) -> bool {
        if !self.is_identifier(0) {
            return false;
        }
        let Some(meaning) = self.scopes.lookup(self.peek()).map(|(_, m)| m) else {
            return false;
        };
        if meaning.template != Some(TemplateKind::Type) || self.text(1) != "(" {
            return false;
        }
        // `X(...) ->`
        let mut depth = 0;
        let mut n = 1;
        loop {
            match self.text(n) {
                "(" => depth += 1,
                ")" => {
                    depth -= 1;
                    if depth == 0 {
                        return self.text(n + 1) == "->";
                    }
                }
                "" => return false,
                _ => {}
            }
            n += 1;
        }
    }

    fn init_declarator(
        &mut self,
        base: &TypeName,
        specifiers: &Specifiers,
        templated: bool,
        at: usize,
    ) -> Result<Declarator> {
        let before_scope = self.scopes.current;
        let before_fallback = self.scopes.fallback.len();
        let declared = self.declarator(base.clone(), true);
        let result = declared.and_then(|(name, ty)| {
            self.declare_declarator(name.as_ref(), &ty, specifiers, templated);
            let mut attributes = std::mem::take(&mut self.declarator_attributes);
            attributes.extend(self.attributes()?);
            let mut declarator = Declarator {
                name,
                ty,
                attributes: vec![],
                bit_width: None,
                initializer: None,
                definition: Definition::None,
                virt_specifiers: vec![],
                asm_label: None,
                trailing_requires: None,
                at,
            };
            // Virt-specifiers, `= 0`, a requires-clause, a body.
            loop {
                match self.peek() {
                    "override" | "final" if matches!(declarator.ty, TypeName::Function(_)) => {
                        declarator
                            .virt_specifiers
                            .extend(VirtSpecifier::from_token(self.peek()));
                        self.bump();
                    }
                    "requires" => {
                        declarator.trailing_requires = self.requires_clause()?;
                    }
                    "asm" | "__asm" | "__asm__" if self.text(1) == "(" => {
                        // An asm label: the symbol's name (adjacent string
                        // literals concatenated, as glibc's headers write it).
                        self.bump();
                        let range = self.balanced()?;
                        let mut bytes = vec![];
                        for i in range {
                            if self.tokens[i].kind == TokenKind::String {
                                bytes.extend_from_slice(&crate::string_literal::string_bytes(
                                    &self.tokens[i].text,
                                ));
                            }
                        }
                        if let Ok(label) = String::from_utf8(bytes)
                            && !label.is_empty()
                        {
                            declarator.asm_label = Some(label);
                        }
                    }
                    "__attribute__" | "__attribute" => {
                        attributes.extend(self.attributes()?);
                    }
                    _ => break,
                }
            }
            attributes.extend(self.attributes()?);
            declarator.attributes = attributes;
            let is_function = matches!(declarator.ty, TypeName::Function(_));
            if self.at(":") && !self.at("::") {
                if is_function {
                    // A constructor's member initializers, then its body.
                    let start = self.pos;
                    self.bump();
                    self.member_initializers()?;
                    let body = self.balanced()?;
                    declarator.definition = Definition::Body(start..body.end + 1);
                } else {
                    self.bump();
                    declarator.bit_width = Some(self.skip_expression(&[",", ";", "=", "{"])?);
                    if self.eat("=") {
                        declarator.initializer = Some(self.skip_expression(&[",", ";"])?);
                    } else if self.at("{") {
                        declarator.initializer = Some(self.balanced()?);
                    }
                }
            } else if self.at("=") && is_function {
                self.bump();
                declarator.definition = match self.peek() {
                    "0" => Definition::Pure,
                    "default" => Definition::Default,
                    "delete" => Definition::Delete,
                    _ => return Err(self.error("expected `0`, `default` or `delete`")),
                };
                self.bump();
                if self.at("(") && declarator.definition == Definition::Delete {
                    // `= delete("reason")`
                    self.balanced()?;
                }
            } else if self.eat("=") {
                declarator.initializer = Some(self.skip_expression(&[",", ";"])?);
            } else if self.at("{") && is_function {
                let body = self.balanced()?;
                declarator.definition = Definition::Body(body.start - 1..body.end + 1);
            } else if self.at("try") && is_function {
                let start = self.pos;
                self.bump();
                if self.eat(":") {
                    self.member_initializers()?;
                }
                self.balanced()?;
                while self.eat("catch") {
                    self.balanced()?;
                    self.balanced()?;
                }
                declarator.definition = Definition::Body(start..self.pos);
            } else if self.at("{") || self.at("(") && !is_function {
                declarator.initializer = Some(self.balanced()?);
            }
            Ok(declarator)
        });
        self.scopes.current = before_scope;
        self.scopes.fallback.truncate(before_fallback);
        let declarator = result?;
        Ok(declarator)
    }

    /// Declares a declarator's name where it belongs, as soon as its
    /// declarator is read: its initializer can use it.
    fn declare_declarator(
        &mut self,
        name: Option<&Name>,
        ty: &TypeName,
        specifiers: &Specifiers,
        templated: bool,
    ) {
        if let Some(name) = name
            && !name.is_qualified()
            && !specifiers.friend
            && let Some(id) = name
                .identifier()
                .map(Rc::<str>::from)
                // A constructor does not make its class's name a value.
                .filter(|id| self.classes.last() != Some(id))
        {
            self.scopes.declare(&id, |m| {
                if specifiers.typedef {
                    m.ty = true;
                } else {
                    m.value = true;
                    if templated {
                        m.template = Some(TemplateKind::Value);
                    }
                }
            });
            if specifiers.typedef {
                if let TypeName::Named(n) | TypeName::Elaborated(_, n) = ty
                    && let Some(s) = self.scope_of_name(n)
                {
                    let at = self.scopes.declaring_scope();
                    self.scopes[at].children.insert(id.clone(), s);
                }
                if let TypeName::Defined(d) = ty
                    && let DeclarationKind::Record { name: None, .. } = &d.kind
                {
                    let at = self.scopes.declaring_scope();
                    let unnamed: Rc<str> = Rc::from(format!("<unnamed {}>", d.at));
                    if let Some(&s) = self.scopes[at].children.get(&unnamed) {
                        self.scopes[at].children.insert(id.clone(), s);
                    }
                }
            }
        }
    }

    fn member_initializers(&mut self) -> Result<()> {
        loop {
            // `Base<T>(args)`, `member{args}`, `T::Base(args)...`
            self.base_name()?;
            if self.at("(") || self.at("{") {
                self.balanced()?;
            } else {
                return Err(self.error("expected a member initializer"));
            }
            self.eat("...");
            if !self.eat(",") {
                return Ok(());
            }
        }
    }

    /// A declarator around `base`: its name (none for an abstract one,
    /// allowed when `abstract_ok`) and its type.
    pub fn declarator(
        &mut self,
        base: TypeName,
        abstract_ok: bool,
    ) -> Result<(Option<Name>, TypeName)> {
        let _ = abstract_ok;
        // Only this declarator: the parameters' within it may name.
        let abstract_only = std::mem::take(&mut self.abstract_only);
        // Pointer operators, outermost first.
        let mut pointers: Vec<Box<dyn FnOnce(TypeName) -> TypeName>> = vec![];
        loop {
            self.attributes()?;
            if self.eat("*") {
                self.attributes()?;
                let q = self.qualifiers();
                pointers.push(Box::new(move |t| {
                    qualify(q, TypeName::Pointer(Box::new(t)))
                }));
            } else if self.eat("&") {
                self.attributes()?;
                self.qualifiers();
                pointers.push(Box::new(|t| TypeName::LvalueReference(Box::new(t))));
            } else if self.eat("&&") {
                self.attributes()?;
                self.qualifiers();
                pointers.push(Box::new(|t| TypeName::RvalueReference(Box::new(t))));
            } else if self.at("^") {
                // A block pointer (Objective-C blocks): read as a pointer.
                self.bump();
                let q = self.qualifiers();
                pointers.push(Box::new(move |t| {
                    qualify(q, TypeName::Pointer(Box::new(t)))
                }));
            } else if self.at_member_pointer() {
                let class = self.member_pointer_class()?;
                let q = self.qualifiers();
                pointers.push(Box::new(move |t| {
                    qualify(q, TypeName::MemberPointer(class, Box::new(t)))
                }));
            } else {
                break;
            }
        }
        let mut ty = base;
        for p in pointers {
            ty = p(ty);
        }
        // The direct declarator.
        let mut pack = false;
        if self.eat("...") {
            pack = true;
        }
        let mut inner: Option<(usize, usize)> = None;
        let mut name = None;
        let names_inside =
            (self.is_identifier(1) || self.text(1) == "::") && !self.at_member_pointer_at(1);
        if self.at("(")
            && !(abstract_only && names_inside)
            && self.parenthesized_declarator_follows()
        {
            // Read the inner declarator later, around the suffixes' type.
            let start = self.pos + 1;
            let range = self.balanced()?;
            inner = Some((start, range.end));
        } else if self.at_declarator_id() {
            name = Some(self.declarator_name()?);
        }
        // Inside a qualified declarator (`X::f(`), names are looked up in
        // X: entered here, left by the caller.
        if let Some(n) = &name
            && n.is_qualified()
            && let Some(s) = self.prefix_scope(n)
        {
            self.scopes.fallback.push(self.scopes.current);
            self.scopes.current = s;
        }
        let named_attributes = self.attributes()?;
        let mut suffixes: Vec<Suffix> = vec![];
        loop {
            if self.at("[") && self.text(1) != "[" {
                let range = self.balanced()?;
                let size = if range.is_empty() { None } else { Some(range) };
                suffixes.push(Suffix::Array(size));
                self.attributes()?;
            } else if self.at("(")
                // A type-id's `(...)` is parameters: it has no initializer.
                && (abstract_only
                    || (name.is_some() || inner.is_some() || self.parameters_follow())
                        && self.function_parameters_follow(name.is_some()))
            {
                suffixes.push(Suffix::Function(self.function_suffix()?));
            } else {
                break;
            }
        }
        for suffix in suffixes.into_iter().rev() {
            ty = match suffix {
                Suffix::Array(size) => TypeName::Array(Box::new(ty), size),
                Suffix::Function(mut f) => {
                    if let Some(trailing) = f.trailing.take() {
                        f.ty.result = trailing;
                    } else {
                        f.ty.result = ty;
                    }
                    TypeName::Function(Box::new(f.ty))
                }
            };
        }
        if let Some((start, end)) = inner {
            let saved = (self.pos, self.half);
            self.pos = start;
            self.half = false;
            let result = self.declarator(ty, true);
            let at_end = self.pos == end;
            self.pos = saved.0;
            self.half = saved.1;
            let (inner_name, inner_ty) = result?;
            if !at_end {
                return Err(ParseError {
                    at: start,
                    message: "could not read a parenthesized declarator".into(),
                });
            }
            name = inner_name;
            ty = inner_ty;
        } else {
            self.declarator_attributes = named_attributes;
        }
        if pack {
            ty = TypeName::Pack(Box::new(ty));
        }
        Ok((name, ty))
    }

    fn at_member_pointer(&self) -> bool {
        // `C::*`, `::C::*`, `C<T>::*`
        let mut n = if self.text(0) == "::" { 1 } else { 0 };
        loop {
            if !self.is_identifier(n) {
                return false;
            }
            let mut after = n + 1;
            if self.text(after) == "<" {
                match self.skip_angles_ahead(after) {
                    Some(e) => after = e,
                    None => return false,
                }
            }
            if self.text(after) != "::" {
                return false;
            }
            if self.text(after + 1) == "*" {
                return true;
            }
            n = after + 1;
        }
    }

    fn member_pointer_class(&mut self) -> Result<Name> {
        let global = self.eat("::");
        let mut parts = vec![];
        loop {
            let part_at = self.pos;
            let part = self.unqualified_name()?;
            let arguments = if self.at("<") {
                self.bump();
                Some(self.template_arguments()?)
            } else {
                None
            };
            parts.push(NamePart {
                name: part,
                arguments,
                template_keyword: false,
                at: part_at,
            });
            self.expect("::")?;
            if self.eat("*") {
                return Ok(Name { global, parts });
            }
        }
    }

    /// Whether `(` here opens a parenthesized declarator (`(*fp)`, `(&a)`,
    /// `(name)`) rather than parameters or an initializer.
    fn parenthesized_declarator_follows(&self) -> bool {
        match self.text(1) {
            "*" | "&" | "&&" | "^" => true,
            "..." => false,
            _ if self.is_identifier(1) || self.text(1) == "::" => {
                if self.at_member_pointer_at(1) {
                    return true;
                }
                // `(name)` or `(name)[..]`, where name is not a type.
                if self.is_identifier(1) && !self.name_at_is_type(1) && !is_keyword(self.text(1)) {
                    return matches!(self.text(2), ")" | "[");
                }
                // `(::ns::f)(...)`: a qualified name that is not a type, as
                // a friend function is named.
                let mut n = 1 + usize::from(self.text(1) == "::");
                while self.is_identifier(n) && !is_keyword(self.text(n)) {
                    if self.text(n + 1) != "::" {
                        return n > 1
                            && self.text(n + 1) == ")"
                            && matches!(self.text(n + 2), "(" | "[")
                            && !self.name_at_is_type(1);
                    }
                    n += 2;
                }
                false
            }
            _ => false,
        }
    }

    fn at_member_pointer_at(&self, start: usize) -> bool {
        let mut n = start + usize::from(self.text(start) == "::");
        loop {
            if !self.is_identifier(n) {
                return false;
            }
            let mut after = n + 1;
            if self.text(after) == "<" {
                match self.skip_angles_ahead(after) {
                    Some(e) => after = e,
                    None => return false,
                }
            }
            if self.text(after) != "::" {
                return false;
            }
            if self.text(after + 1) == "*" {
                return true;
            }
            n = after + 1;
        }
    }

    fn at_declarator_id(&self) -> bool {
        let t = self.peek();
        t == "operator"
            || t == "::"
            || (t == "~" && self.is_identifier(1))
            || (self.is_identifier(0) && !is_keyword(t))
    }

    /// The name a declarator declares: every `<` after a template's name
    /// opens its arguments (a specialization `f<int>`), as after any name
    /// declared as a template.
    fn declarator_name(&mut self) -> Result<Name> {
        self.name()
    }

    /// Whether `(` after a declarator's name opens parameters (it is a
    /// function) rather than a direct initializer.
    fn function_parameters_follow(&self, named: bool) -> bool {
        let _ = named;
        let t = self.text(1);
        if t == ")" || t == "..." || t == "void" {
            return true;
        }
        if t == "[" && self.text(2) == "[" {
            return true;
        }
        if matches!(t, "__attribute__") {
            return true;
        }
        // A parameter starts with a type.
        self.at_type_start_at(1)
            || self.concept_name_at(1)
            || matches!(t, "this")
            || DECL_SPECIFIER_WORDS.contains(&t)
            || (self.is_identifier(1) && self.unknown_type_at(1))
    }

    fn parameters_follow(&self) -> bool {
        true
    }

    /// `at_type_start` for the token `n` ahead.
    fn at_type_start_at(&self, n: usize) -> bool {
        let t = self.text(n);
        if BUILTIN_TYPES.contains(&t)
            || TYPE_TRANSFORMS.contains(&t)
            || matches!(
                t,
                "const"
                    | "volatile"
                    | "typename"
                    | "class"
                    | "struct"
                    | "union"
                    | "enum"
                    | "auto"
                    | "decltype"
                    | "_BitInt"
            )
        {
            return true;
        }
        (self.is_identifier(n) || t == "::") && self.name_at_is_type(n)
    }

    /// Whether the unknown name `n` tokens ahead reads as a parameter's type:
    /// another name or `*`/`&` and a name follows it.
    fn unknown_type_at(&self, n: usize) -> bool {
        if self.scopes.lookup(self.text(n)).is_some() || is_keyword(self.text(n)) {
            return false;
        }
        let next = self.text(n + 1);
        (self.is_identifier(n + 1) && !is_keyword(next))
            || (matches!(next, "*" | "&" | "&&") && matches!(self.text(n + 2), "," | ")"))
            || (matches!(next, "*" | "&" | "&&") && self.is_identifier(n + 2))
            || (next == "<" && self.in_open_or_unknown())
    }

    fn in_open_or_unknown(&self) -> bool {
        self.scopes.in_open_class()
    }

    fn function_suffix(&mut self) -> Result<FunctionSuffix> {
        self.expect("(")?;
        self.scopes.push(ScopeKind::Function);
        let result = (|| {
            let mut parameters = vec![];
            let mut variadic = false;
            if !(self.at("void") && self.text(1) == ")") {
                while !self.at(")") {
                    if !parameters.is_empty() || variadic {
                        self.expect(",")?;
                    }
                    if self.eat("...") {
                        variadic = true;
                        continue;
                    }
                    parameters.push(self.parameter()?);
                    if self.at("...") && self.text(1) == ")" {
                        self.bump();
                        variadic = true;
                    }
                }
            } else {
                self.bump();
            }
            self.expect(")")?;
            Ok((parameters, variadic))
        })();
        let (parameters, variadic) = match result {
            Ok(r) => r,
            Err(e) => {
                self.scopes.pop();
                return Err(e);
            }
        };
        let tail = (|| {
            self.attributes()?;
            let qualifiers = self.qualifiers();
            let reference = RefQualifier::from_token(self.peek());
            if reference.is_some() {
                self.bump();
            }
            let mut noexcept = false;
            loop {
                if self.eat("noexcept") {
                    noexcept = true;
                    if self.at("(") {
                        self.balanced()?;
                    }
                } else if self.eat("throw") {
                    self.balanced()?;
                } else if self.at("[") && self.text(1) == "[" || self.at("__attribute__") {
                    self.attributes()?;
                } else {
                    break;
                }
            }
            let trailing = if self.eat("->") {
                Some(self.type_id()?)
            } else {
                None
            };
            Ok(FunctionSuffix {
                ty: FunctionType {
                    result: TypeName::Builtin(vec![]),
                    parameters,
                    variadic,
                    qualifiers,
                    reference,
                    noexcept,
                },
                trailing,
            })
        })();
        self.scopes.pop();
        tail
    }

    fn parameter(&mut self) -> Result<Parameter> {
        self.attributes()?;
        if self.eat("this") {
            // An explicit object parameter.
        }
        // Read alone, with no declarations seen, a parameter's first name
        // is its type: `S` in `long(S)`.
        self.force_type = self.alone;
        let (_, base) = self.decl_specifiers(false)?;
        let (name, ty) = self.declarator(base, true)?;
        // A parameter declared an array or a function is a pointer.
        let ty = match ty {
            TypeName::Array(element, _) => TypeName::Pointer(element),
            TypeName::Function(f) => TypeName::Pointer(Box::new(TypeName::Function(f))),
            ty => ty,
        };
        self.attributes()?;
        let default = if self.eat("=") {
            Some(self.skip_expression(&[",", ")"])?)
        } else {
            None
        };
        let name = name.and_then(|n| n.identifier().map(Rc::from));
        if let Some(n) = &name {
            self.scopes
                .declare_in(self.scopes.current, n, |m| m.value = true);
        }
        Ok(Parameter { name, ty, default })
    }

    // ---- expressions ----

    /// Reads past an expression to the first of `terminators` outside any
    /// brackets and template argument lists, which it does not take.
    /// `>` among the terminators ends it at a closing angle (splitting
    /// `>>`).
    pub fn skip_expression(&mut self, terminators: &[&str]) -> Result<Tokens> {
        let context = std::mem::replace(&mut self.type_context, false);
        let result = self.skip_expression_in(terminators);
        self.type_context = context;
        result
    }

    fn skip_expression_in(&mut self, terminators: &[&str]) -> Result<Tokens> {
        let start = self.pos;
        let angle = terminators.contains(&">");
        if angle && self.half {
            return Ok(start..start);
        }
        loop {
            if self.at_end() {
                return Err(self.error("expected the end of an expression"));
            }
            let t = self.peek();
            if angle && self.half {
                // The first half of a `>>` closed a list inside the
                // expression; the token stays with it.
                return Ok(start..self.pos + 1);
            }
            if terminators.contains(&t) || (angle && t == ">>") {
                return Ok(start..self.pos);
            }
            match t {
                "[" if self.lambda_at() => {
                    self.balanced()?;
                    if self.at("<") {
                        // A generic lambda's template parameters.
                        let end = self.pos
                            + self
                                .skip_angles_ahead(0)
                                .ok_or_else(|| self.error("expected `>`"))?;
                        while self.pos < end {
                            self.bump();
                        }
                    }
                    continue;
                }
                "(" | "[" | "{" => {
                    self.balanced()?;
                    continue;
                }
                ")" | "]" | "}" => {
                    return Err(self.error("unbalanced bracket in an expression"));
                }
                ";" => return Err(self.error("unexpected `;` in an expression")),
                "template" if self.is_identifier(1) || self.text(1) == "operator" => {
                    // `x.template f<T>()`, `T::template X<U>`
                    self.bump();
                    self.unqualified_name()?;
                    if self.at("<") {
                        self.bump();
                        self.template_arguments()?;
                    }
                    continue;
                }
                "operator" => {
                    self.bump();
                    self.operator_name()?;
                    continue;
                }
                "static_cast" | "dynamic_cast" | "reinterpret_cast" | "const_cast"
                | "addrspace_cast"
                    if self.text(1) == "<" =>
                {
                    self.bump();
                    self.bump();
                    self.template_arguments()?;
                    continue;
                }
                "sizeof" if self.text(1) == "..." => {
                    self.bump();
                    self.bump();
                    continue;
                }
                "requires" => {
                    self.bump();
                    if self.at("(") {
                        self.balanced()?;
                    }
                    if self.at("{") {
                        self.balanced()?;
                    }
                    continue;
                }
                "typename" => {
                    self.bump();
                    self.name()?;
                    continue;
                }
                _ if self.is_identifier(0) && !is_keyword(t)
                    || t == "::" && self.is_identifier(1) =>
                {
                    // A name, with its template arguments when it names a
                    // template.
                    if self.is_identifier(0)
                        && self.text(1) == "<"
                        && !self.name_is_template(0)
                        && !(self.alone && self.alone_template_follows(1))
                    {
                        self.bump();
                        continue;
                    }
                    self.name()?;
                    continue;
                }
                _ => {}
            }
            self.bump();
        }
    }

    /// Whether the `[` here starts a lambda (not a subscript): it does
    /// where an operand starts.
    fn lambda_at(&self) -> bool {
        if self.text(1) == "[" {
            return false;
        }
        match self.pos.checked_sub(1).map(|p| &self.tokens[p]) {
            None => true,
            Some(t) => match t.kind {
                TokenKind::Identifier => {
                    is_keyword(&t.text)
                        && !matches!(&*t.text, "this" | "true" | "false" | "nullptr")
                }
                TokenKind::Number | TokenKind::Character | TokenKind::String => false,
                _ => !matches!(&*t.text, ")" | "]" | "}"),
            },
        }
    }

    /// Whether the identifier `n` tokens ahead names a template (by
    /// unqualified lookup, or after a qualifier it can resolve).
    fn name_is_template(&self, n: usize) -> bool {
        self.scopes
            .lookup(self.text(n))
            .is_some_and(|(_, m)| m.template.is_some())
    }

    /// When parsing a standalone fragment (`self.alone`, with no prior scopes),
    /// whether a `<` at offset `n` opens template arguments rather than a
    /// comparison: its matching `>` must not consume the outer template's final
    /// closing token.
    fn alone_template_follows(&self, n: usize) -> bool {
        let Some((after, half)) = self.skip_angles_ahead_with_half(n) else {
            return false;
        };
        // A template-argument list cannot contain an unparenthesized
        // assignment outside a conditional (`? :`) arm, e.g.
        // `[](int x = a < b, int y = 1 > 0)`.
        let mut parens = 0i32;
        let mut ternary = 0i32;
        for i in (n + 1)..after {
            match self.text(i) {
                "(" | "[" | "{" => parens += 1,
                ")" | "]" | "}" => parens -= 1,
                "?" if parens == 0 => ternary += 1,
                "," if parens == 0 => ternary = 0,
                "=" | "+=" | "-=" | "*=" | "/=" | "%=" | "&=" | "|=" | "^=" | "<<=" | ">>="
                    if parens == 0 && ternary == 0 =>
                {
                    return false;
                }
                _ => {}
            }
        }
        let valid_follower = matches!(
            self.text(after),
            "::" | ","
                | ">"
                | ">>"
                | "<"
                | "<<"
                | "<=>"
                | ")"
                | "]"
                | "}"
                | ";"
                | "("
                | "["
                | "{"
                | "&&"
                | "||"
                | "=="
                | "!="
                | "<="
                | ">="
                | "+"
                | "-"
                | "*"
                | "/"
                | "%"
                | "&"
                | "|"
                | "^"
                | "?"
                | ":"
                | "."
                | "->"
                | "..."
        );
        if !valid_follower {
            return false;
        }
        // When inside enclosing template-argument lists, ensure enough closing
        // `>` tokens remain afterwards so a comparison like
        // `Pair<a < b, 1>::type` cannot swallow the enclosing `>`.
        if self.angle_depth > 0 {
            let mut closing = usize::from(half);
            let mut i = if half { after + 1 } else { after };
            let mut parens = 0i32;
            while closing < self.angle_depth {
                match self.text(i) {
                    "" => break,
                    "(" | "[" | "{" => parens += 1,
                    ")" | "]" | "}" => {
                        parens -= 1;
                        if parens < 0 {
                            break;
                        }
                    }
                    ";" if parens == 0 => break,
                    ">" if parens == 0 => closing += 1,
                    ">>" if parens == 0 => closing += 2,
                    _ => {}
                }
                i += 1;
            }
            if closing < self.angle_depth {
                return false;
            }
        }
        true
    }
}

fn qualify(q: Qualifiers, ty: TypeName) -> TypeName {
    if q == Qualifiers::default() {
        ty
    } else {
        TypeName::Qualified(q, Box::new(ty))
    }
}

/// Words that are never a name.
pub fn is_keyword(word: &str) -> bool {
    matches!(
        word,
        "alignas"
            | "alignof"
            | "asm"
            | "auto"
            | "bool"
            | "break"
            | "case"
            | "catch"
            | "char"
            | "class"
            | "const"
            | "consteval"
            | "constexpr"
            | "constinit"
            | "const_cast"
            | "continue"
            | "co_await"
            | "co_return"
            | "co_yield"
            | "decltype"
            | "default"
            | "delete"
            | "do"
            | "double"
            | "dynamic_cast"
            | "else"
            | "enum"
            | "explicit"
            | "export"
            | "extern"
            | "false"
            | "float"
            | "for"
            | "friend"
            | "goto"
            | "if"
            | "inline"
            | "int"
            | "long"
            | "mutable"
            | "namespace"
            | "new"
            | "noexcept"
            | "nullptr"
            | "operator"
            | "private"
            | "protected"
            | "public"
            | "register"
            | "reinterpret_cast"
            | "requires"
            | "return"
            | "short"
            | "signed"
            | "sizeof"
            | "static"
            | "static_assert"
            | "static_cast"
            | "struct"
            | "switch"
            | "template"
            | "this"
            | "thread_local"
            | "throw"
            | "true"
            | "try"
            | "typedef"
            | "typeid"
            | "typename"
            | "union"
            | "unsigned"
            | "using"
            | "virtual"
            | "void"
            | "volatile"
            | "wchar_t"
            | "while"
            | "concept"
            | "__attribute__"
            | "__extension__"
            | "__restrict"
            | "__restrict__"
            | "_Nonnull"
            | "_Nullable"
            | "_Null_unspecified"
            | "_Nullable_result"
            | "__inline"
            | "__inline__"
            | "__thread"
            | "__declspec"
            | "__asm__"
            | "__const"
            | "__volatile__"
            | "_Alignas"
            | "_Thread_local"
            | "_Noreturn"
            | "_Static_assert"
    )
}
