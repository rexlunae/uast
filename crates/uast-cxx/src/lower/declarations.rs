//! Local declarations, and objects initialized as declarations and
//! `return` initialize them.

use std::rc::Rc;

use uast_core::Span;
use uast_semantic::{Expression, ExpressionKind as K, Statement, ValueType};

use super::body::Result;
use super::conversions::{address_of_binding, constant, name};
use super::declaration_specifiers::DeclarationSpecifiers;
use super::{Body, Init, Local, LowerError, Lvalue, Operand, PointerOperator, Storage};
use crate::TokenKind;
use crate::sema::{Category, Evaluator, Found, Type, TypeId};
use crate::syntax::{Name, Tokens};

/// The keywords that start a declaration.
pub(crate) const DECLARATION_KEYWORDS: &[&str] = &[
    "const",
    "volatile",
    "static",
    "alignas",
    "constexpr",
    "constinit",
    "register",
    "thread_local",
    "extern",
    "inline",
    "auto",
    "void",
    "bool",
    "char",
    "wchar_t",
    "char8_t",
    "char16_t",
    "char32_t",
    "short",
    "int",
    "long",
    "signed",
    "unsigned",
    "float",
    "double",
    "__int128",
    "struct",
    "class",
    "union",
    "enum",
    "typename",
    "decltype",
];

/// The keywords that name a fundamental type, or part of one.
const BUILTIN_KEYWORDS: &[&str] = &[
    "void", "bool", "char", "wchar_t", "char8_t", "char16_t", "char32_t", "short", "int", "long",
    "signed", "unsigned", "float", "double", "__int128",
];

/// Whether a token is a keyword naming a fundamental type, or part of one.
pub(crate) fn is_builtin(t: &str) -> bool {
    BUILTIN_KEYWORDS.contains(&t)
}

/// Whether a token can only start a type.
pub(crate) fn starts_type(t: &str) -> bool {
    is_builtin(t)
        || matches!(
            t,
            "const" | "volatile" | "struct" | "class" | "union" | "enum" | "typename" | "decltype"
        )
}

/// Whether a GNU `__attribute__((...))` name (with any surrounding `__`
/// stripped) is a non-semantic diagnostic, analysis, or optimization hint that
/// can be skipped without altering defined behavior.
fn is_ignored_gnu_attribute(name: &str) -> bool {
    matches!(
        name,
        "unused"
            | "maybe_unused"
            | "used"
            | "retain"
            | "deprecated"
            | "unavailable"
            | "availability"
            | "nonnull"
            | "returns_nonnull"
            | "warn_unused_result"
            | "nodiscard"
            | "visibility"
            | "cold"
            | "hot"
            | "always_inline"
            | "noinline"
            | "gnu_inline"
            | "flatten"
            | "artificial"
            | "pure"
            | "const"
            | "noreturn"
            | "nothrow"
            | "fallthrough"
            | "likely"
            | "unlikely"
            | "lifetimebound"
            | "uninitialized"
            | "reinitializes"
            | "gsl_suppress"
            | "no_sanitize"
            | "no_sanitize_address"
            | "no_sanitize_memory"
            | "no_sanitize_thread"
            | "no_sanitize_undefined"
            | "disable_sanitizer_instrumentation"
            | "diagnose_if"
            | "format"
            | "format_arg"
            | "malloc"
            | "alloc_size"
            | "assume_aligned"
            | "nonstring"
            | "sentinel"
            | "nodebug"
            | "optnone"
            | "minsize"
            | "no_stack_protector"
            | "no_profile_instrument_function"
            | "annotate"
            | "guarded_by"
            | "pt_guarded_by"
            | "acquired_before"
            | "acquired_after"
            | "requires_capability"
            | "exclusive_locks_required"
            | "shared_locks_required"
            | "locks_excluded"
            | "lock_returned"
            | "no_thread_safety_analysis"
            | "scoped_lockable"
            | "lockable"
            | "capability"
    )
}

impl Body<'_, '_> {
    /// Reads a possibly qualified name, with its template arguments.
    pub(crate) fn read_name(&mut self) -> Result<Name> {
        let ctx = self.ctx.clone();
        let mut ev = Evaluator {
            sema: &mut *self.p.sema,
            pos: self.pos,
            end: self.end,
            ctx,
            locals: Rc::default(),
            dry: false,
            this: None,
        };
        let name = ev.read_name();
        let pos = ev.pos;
        match name {
            Ok(n) => {
                self.pos = pos;
                Ok(n)
            }
            Err(_) => Err(self.error("expected a name")),
        }
    }

    /// The template arguments written from the `<` being read through its
    /// `>`.
    pub(crate) fn template_arguments_written(
        &mut self,
    ) -> Result<Vec<crate::syntax::TemplateArgument>> {
        let ctx = self.ctx.clone();
        let mut ev = Evaluator {
            sema: &mut *self.p.sema,
            pos: self.pos,
            end: self.end,
            ctx,
            locals: Rc::default(),
            dry: false,
            this: None,
        };
        let written = ev.template_arguments();
        let pos = ev.pos;
        match written {
            Ok(args) => {
                self.pos = pos;
                Ok(args)
            }
            Err(_) => Err(self.error("expected template arguments")),
        }
    }

    /// The type a name names, when it names one.
    pub(crate) fn name_type(&mut self, name: &Name) -> Option<TypeId> {
        let ctx = self.ctx.clone();
        match self.p.sema.resolve_name(name, &ctx)? {
            (Found::Type(t), _) => Some(t),
            (Found::Entity(e), _) => {
                let e = self.p.sema.follow(e).first().copied().unwrap_or(e);
                match self.p.sema.entity(e).kind {
                    crate::sema::EntityKind::Record(_)
                    | crate::sema::EntityKind::Enumeration(_)
                    | crate::sema::EntityKind::Alias(_) => Some(self.p.sema.type_of_entity(e)),
                    _ => None,
                }
            }
        }
    }

    /// Whether the statement being read is a declaration.
    pub(crate) fn is_declaration(&mut self) -> Result<bool> {
        let saved = self.pos;
        self.skip_attributes()?;
        let result = self.is_declaration_here(false);
        self.pos = saved;
        result
    }

    /// Whether a condition (`if (...)`, `while (...)`, `for (...; cond; ...)`,
    /// `switch (...)`) is a declaration (`T x = expr`, `T x{expr}`) rather than
    /// an expression (such as a functional cast `bool(n)` or `int{n}`).
    pub(crate) fn is_condition_declaration(&mut self) -> Result<bool> {
        let saved = self.pos;
        self.skip_attributes()?;
        let result = self.is_declaration_here(true);
        self.pos = saved;
        result
    }

    /// Whether the `(` at `open` opens a parenthesized declarator (`(x)`,
    /// `((x))`, `(*f)(A)`, `(&r)(A)`). In condition context, a simple `(x)`
    /// declarator also requires a following initializer (`=` or `{`).
    fn is_parenthesized_declarator_start(&self, open: usize, condition: bool) -> bool {
        let Ok(outer_close) = self.matching(open) else {
            return false;
        };
        let mut i = open;
        let mut close = outer_close;
        while self.text(i) == "(" {
            if matches!(self.text(i + 1), "*" | "&" | "&&") {
                return true;
            }
            if close == i + 2
                && self
                    .p
                    .sema
                    .tokens
                    .get(i + 1)
                    .is_some_and(|t| t.kind == TokenKind::Identifier && !crate::is_keyword(&t.text))
            {
                return !condition || matches!(self.text(outer_close + 1), "=" | "{");
            }
            if self.text(i + 1) == "(" && self.matching(i + 1).ok() == Some(close - 1) {
                i += 1;
                close -= 1;
                continue;
            }
            return false;
        }
        false
    }

    fn is_declaration_here(&mut self, condition: bool) -> Result<bool> {
        let t = self.peek().to_string();
        if BUILTIN_KEYWORDS.contains(&t.as_str()) {
            // A functional cast (`bool(n)`, `int{n}`, `void(x + 0)`) starts
            // with builtin type keywords followed by `{` or `(` (when not a
            // parenthesized declarator, which C++ disambiguates as a
            // declaration in statement position).
            let mut i = self.pos;
            while BUILTIN_KEYWORDS.contains(&self.text(i)) {
                i += 1;
            }
            if self.text(i) == "{" {
                return Ok(false);
            }
            if self.text(i) == "(" && !self.is_parenthesized_declarator_start(i, condition) {
                return Ok(false);
            }
            return Ok(true);
        }
        if t == "typename" {
            let saved = self.pos;
            self.pos += 1;
            let after = self.read_name().ok().map(|_| self.pos);
            self.pos = saved;
            if let Some(after) = after
                && (self.text(after) == "{"
                    || (self.text(after) == "("
                        && !self.is_parenthesized_declarator_start(after, condition)))
            {
                return Ok(false);
            }
            return Ok(true);
        }
        if DECLARATION_KEYWORDS.contains(&t.as_str()) {
            return Ok(true);
        }
        let identifier = self
            .p
            .sema
            .tokens
            .get(self.pos)
            .is_some_and(|t| t.kind == TokenKind::Identifier && !crate::is_keyword(&t.text));
        if !(identifier || t == "::") {
            return Ok(false);
        }
        if identifier && self.local(&t).is_some() {
            return Ok(false);
        }
        let start = self.pos;
        let name = self.read_name();
        let next = self.peek().to_string();
        self.pos = start;
        let Ok(name) = name else { return Ok(false) };
        if self.name_type(&name).is_none() {
            return Ok(false);
        }
        if matches!(next.as_str(), "*" | "&" | "&&" | "const" | "volatile") {
            return Ok(true);
        }
        let after = self.pos_after_name(start);
        // `T (*f)(A)`, `T (&f)(A)`: a pointer or reference to a function
        // declared, where `T(...)` would be a cast.
        if self.text(after) == "("
            && matches!(self.text(after + 1), "*" | "&")
            && self
                .p
                .sema
                .tokens
                .get(after + 2)
                .is_some_and(|t| t.is_identifier() && !crate::is_keyword(&t.text))
            && self.text(after + 3) == ")"
            && self.text(after + 4) == "("
        {
            return Ok(true);
        }
        Ok(self
            .p
            .sema
            .tokens
            .get(after)
            .is_some_and(|t| t.kind == TokenKind::Identifier))
    }

    /// The token after the name at `start`.
    fn pos_after_name(&mut self, start: usize) -> usize {
        let save = self.pos;
        self.pos = start;
        let _ = self.read_name();
        let after = self.pos;
        self.pos = save;
        after
    }

    /// A parenthesized declarator from its `(`, after the type written in
    /// `written`: its name's token, and the type it declares with the
    /// token after it.
    fn parenthesized_declarator(
        &mut self,
        written: std::ops::Range<usize>,
    ) -> Result<(usize, (TypeId, usize))> {
        let open = self.pos;
        let close = self.matching(open)?;
        let name_at = close - 1;
        let around_name = (open + 1..name_at)
            .all(|i| matches!(self.text(i), "*" | "&" | "&&" | "const" | "volatile"));
        let name = &self.p.sema.tokens[name_at];
        if name_at <= open || !name.is_identifier() || crate::is_keyword(&name.text) || !around_name
        {
            return Err(self.unsupported(open, "this parenthesized declarator"));
        }
        // What follows: a function's parameters and qualifiers.
        if self.text(close + 1) != "(" {
            return Err(self.unsupported(open, "a parenthesized declarator not of a function"));
        }
        let mut after = self.matching(close + 1)? + 1;
        while matches!(self.text(after), "const" | "noexcept" | "volatile") {
            after += 1;
        }
        // The type it names, read from its tokens without the name.
        let tokens = &self.p.sema.tokens;
        let mut type_tokens: Vec<crate::Token> = tokens[written].to_vec();
        type_tokens.extend_from_slice(&tokens[open..name_at]);
        type_tokens.extend_from_slice(&tokens[close..after]);
        if type_tokens.iter().any(|t| {
            matches!(
                &*t.text,
                "[" | "decltype" | "sizeof" | "alignof" | "noexcept("
            )
        }) {
            return Err(self.unsupported(open, "this parenthesized declarator"));
        }
        let n = type_tokens.len();
        let written = crate::Parser::type_in(&type_tokens, 0..n)
            .ok_or_else(|| LowerError::at(open, "a declarator's type that cannot be read"))?;
        let ctx = self.ctx.clone();
        let t = self.p.sema.resolve_type(&written, &ctx);
        Ok((name_at, (t, after)))
    }

    /// Skips C++11 `[[...]]` and non-semantic GNU `__attribute__((...))`
    /// attributes at the current position, rejecting GNU attributes that
    /// carry runtime or layout semantics (such as `cleanup` or `aligned`).
    pub(crate) fn skip_attributes(&mut self) -> Result<()> {
        loop {
            if self.at("[") && self.peek_at(1) == "[" {
                self.pos = self.matching(self.pos)? + 1;
            } else if matches!(self.peek(), "__attribute__" | "__attribute")
                && self.peek_at(1) == "("
            {
                let open = self.pos + 1;
                let close = self.matching(open)?;
                self.check_gnu_attribute(open, close)?;
                self.pos = close + 1;
            } else {
                return Ok(());
            }
        }
    }

    /// Verifies that every attribute inside `__attribute__((...))` is a
    /// non-semantic annotation that can be ignored without changing behavior.
    fn check_gnu_attribute(&self, open: usize, close: usize) -> Result<()> {
        if open + 1 >= close || self.text(open + 1) != "(" {
            return Err(self.unsupported(open, "this GNU attribute"));
        }
        let inner_close = self.matching(open + 1)?;
        if inner_close + 1 != close {
            return Err(self.unsupported(open, "this GNU attribute"));
        }
        let mut i = open + 2;
        while i < inner_close {
            if self.text(i) == "," {
                i += 1;
                continue;
            }
            let raw = self.text(i);
            let name = raw
                .strip_prefix("__")
                .and_then(|s| s.strip_suffix("__"))
                .unwrap_or(raw);
            if !is_ignored_gnu_attribute(name) {
                return Err(self.unsupported(i, &format!("GNU attribute `{raw}`")));
            }
            i += 1;
            if i < inner_close && self.text(i) == "(" {
                i = self.matching(i)? + 1;
            }
            if i < inner_close && self.text(i) != "," {
                return Err(self.unsupported(i, "this GNU attribute"));
            }
        }
        Ok(())
    }

    /// Reads declaration specifiers and the base type of a local declaration.
    fn declaration_specifiers(&mut self, at: usize) -> Result<DeclarationSpecifiers> {
        let mut is_static = false;
        let mut constexpr = false;
        loop {
            match self.peek() {
                "static" | "thread_local" => is_static = true,
                // A `constexpr` object is `const`.
                "constexpr" => constexpr = true,
                "constinit" | "register" | "inline" => {}
                "extern" => return Err(self.unsupported(at, "a local `extern` declaration")),
                "alignas" => {
                    // Every object's storage is aligned to 16 bytes.
                    let open = self.pos + 1;
                    let close = self.matching(open)?;
                    let alignment = match self.text(open + 1).parse::<u64>() {
                        Ok(n) if close == open + 2 => n,
                        _ => {
                            // A constant expression, `alignas(T::Alignment())`,
                            // or a type, whose alignment it is.
                            let ctx = self.ctx.clone();
                            let value = self.p.sema.evaluate(open + 1..close, &ctx).ok();
                            match value.and_then(|v| v.integer()) {
                                Some(n) => u64::try_from(n).unwrap_or(0),
                                None => {
                                    let t = self.type_in(open + 1..close)?;
                                    self.p.sema.size_align(t).map_or(0, |(_, a)| a)
                                }
                            }
                        }
                    };
                    if alignment == 0 || alignment > 16 {
                        return Err(self.unsupported(at, "an alignment past 16 bytes"));
                    }
                    self.pos = close;
                }
                "[" if self.peek_at(1) == "[" => {
                    self.pos = self.matching(self.pos)?;
                }
                "__attribute__" | "__attribute" if self.peek_at(1) == "(" => {
                    let open = self.pos + 1;
                    let close = self.matching(open)?;
                    self.check_gnu_attribute(open, close)?;
                    self.pos = close;
                }
                _ => break,
            }
            self.pos += 1;
        }
        let type_start = self.pos;
        let mut auto = false;
        let mut named = false;
        let mut builtin = false;
        loop {
            let t = self.peek().to_string();
            match t.as_str() {
                "const" | "volatile" => self.pos += 1,
                "auto" if !named && !builtin => {
                    auto = true;
                    self.pos += 1;
                }
                "static" | "constexpr" | "inline" => {
                    return Err(self.unsupported(self.pos, "a storage class after a type"));
                }
                "decltype" if !named && !builtin && !auto => {
                    if self.peek_at(2) == "auto" {
                        return Err(self.unsupported(self.pos, "`decltype(auto)`"));
                    }
                    self.pos += 1;
                    let open = self.pos;
                    self.pos = self.matching(open)? + 1;
                    named = true;
                }
                "struct" | "class" | "union" | "enum" | "typename" if !named && !builtin => {
                    self.pos += 1;
                    self.read_name()?;
                    named = true;
                }
                t if BUILTIN_KEYWORDS.contains(&t) && !named => {
                    builtin = true;
                    self.pos += 1;
                }
                _ if !named && !builtin && !auto => {
                    self.read_name()?;
                    named = true;
                }
                _ => break,
            }
        }
        let type_end = self.pos;
        let base = if auto {
            None
        } else {
            Some(self.type_in(type_start..type_end)?)
        };
        let constant_auto = auto && (type_start..type_end).any(|i| self.text(i) == "const");
        Ok(DeclarationSpecifiers {
            base,
            written: type_start..type_end,
            constant_auto,
            constexpr,
            is_static,
        })
    }

    /// Lowers the declaration being read, through its `;`.
    pub(crate) fn declaration(&mut self, out: &mut Vec<Statement>) -> Result<()> {
        let at = self.pos;
        let ranged = self.injected.is_some();
        let spec = self.declaration_specifiers(at)?;
        loop {
            self.declarator(
                spec.base,
                spec.written.clone(),
                spec.constant_auto,
                spec.constexpr,
                spec.is_static,
                out,
            )?;
            if self.eat(",") {
                continue;
            }
            if ranged && self.pos >= self.end {
                return Ok(());
            }
            self.expect(";")?;
            return Ok(());
        }
    }

    /// Lowers a single declaration used as a condition (`if (T x = expr)`,
    /// `while (T x = expr)`, `for (...; T x = expr; ...)`, `switch (T x = expr)`),
    /// returning the declared variable as an operand.
    pub(crate) fn condition_declaration(&mut self, out: &mut Vec<Statement>) -> Result<Operand> {
        let at = self.pos;
        let spec = self.declaration_specifiers(at)?;
        self.declarator(
            spec.base,
            spec.written,
            spec.constant_auto,
            spec.constexpr,
            spec.is_static,
            out,
        )?;
        let local = self
            .scopes
            .last()
            .and_then(|s| s.locals.last())
            .cloned()
            .ok_or_else(|| self.error("expected a declared condition"))?;
        Ok(self.local_operand(&local))
    }

    /// `declared`, a constant of `value`, in the scope constant
    /// expressions after it read: the value converted to the declared
    /// type, as the initialization converts it.
    fn local_constant(
        &mut self,
        at: usize,
        declared: &Rc<str>,
        ty: TypeId,
        value: Option<crate::sema::Value>,
    ) {
        let Some(crate::sema::Value::Integer(v, _)) = value else {
            return;
        };
        let c = self.p.sema.canonical(ty);
        let bare = self.p.sema.unqualified(c);
        let v = crate::sema::Value::Integer(crate::sema::convert_value(self.p.sema, v, bare), bare);
        let scope = self.ctx.scope;
        self.ctx.scope = self
            .p
            .sema
            .local_constant(at, declared.clone(), v, None, scope);
    }

    /// One declarator of a declaration and its initializer, declared.
    fn declarator(
        &mut self,
        base: Option<TypeId>,
        written: std::ops::Range<usize>,
        constant_auto: bool,
        constexpr: bool,
        is_static: bool,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        let at = self.pos;
        let mark = self.temporaries.len();
        // Pointers and their qualifiers, in the order written.
        let mut ops: Vec<PointerOperator> = vec![];
        let mut reference: Option<bool> = None;
        loop {
            match self.peek() {
                "*" => ops.push(PointerOperator::Pointer),
                "const" => ops.push(PointerOperator::Const),
                "volatile" => ops.push(PointerOperator::Volatile),
                "&" => reference = Some(false),
                "&&" => reference = Some(true),
                "__restrict" | "__restrict__" | "restrict" | "_Nonnull" | "_Nullable"
                | "_Null_unspecified" | "_Nullable_result" | "__ptr32" | "__ptr64" => {}
                _ => break,
            }
            self.pos += 1;
        }
        // `T (x)` (simple parenthesized name) or `T (*f)(A)` / `T (&f)(A)`.
        let mut parenthesized = None;
        if self.at("(")
            && let Some(base_ty) = base
            && ops.is_empty()
            && reference.is_none()
        {
            let open = self.pos;
            let close = self.matching(open)?;
            if close == open + 2
                && self.text(close + 1) != "("
                && self
                    .p
                    .sema
                    .tokens
                    .get(open + 1)
                    .is_some_and(|t| t.kind == TokenKind::Identifier && !crate::is_keyword(&t.text))
            {
                parenthesized = Some((base_ty, close + 1));
                self.pos = open + 1;
            } else {
                let (name_at, t) = self.parenthesized_declarator(written.clone())?;
                parenthesized = Some(t);
                self.pos = name_at;
            }
        } else if self.at("(") {
            return Err(self.unsupported(self.pos, "a parenthesized declarator"));
        }
        let name_at = self.pos;
        let is_name = self
            .p
            .sema
            .tokens
            .get(name_at)
            .is_some_and(|t| t.kind == TokenKind::Identifier && !crate::is_keyword(&t.text));
        if !is_name {
            return Err(self.error("expected a declarator's name"));
        }
        let declared: Rc<str> = self.p.sema.tokens[name_at].text.clone();
        self.pos += 1;
        let base = match parenthesized {
            Some((t, after)) => {
                self.pos = after;
                Some(t)
            }
            None => base,
        };
        self.skip_attributes()?;
        let mut dims: Vec<Option<u64>> = vec![];
        while self.at("[") && self.peek_at(1) != "[" {
            let close = self.matching(self.pos)?;
            if close == self.pos + 1 {
                dims.push(None);
            } else {
                let ctx = self.ctx.clone();
                let n = self
                    .p
                    .sema
                    .evaluate(self.pos + 1..close, &ctx)
                    .ok()
                    .and_then(|v| v.integer())
                    .ok_or_else(|| {
                        self.unsupported(self.pos, "an array bound that is not a constant")
                    })?;
                dims.push(Some(n as u64));
            }
            self.pos = close + 1;
        }
        self.skip_attributes()?;
        let init_from = self.pos;
        let init = self.initializer()?;
        let init_tokens = init_from..self.pos;
        // Where an object's storage is declared: before what `auto`'s
        // initializer makes, which may build the object in it.
        let storage_at = out.len();
        // The initializer as written, which a constant's value is read
        // from even where `auto` takes the type from it first.
        // `= e`, `{e}` and `(e)` all give a scalar its value.
        let written_init = match &init {
            Init::Expression(r) => Some(r.clone()),
            Init::Parenthesized(items) | Init::Braced(items) if items.len() == 1 => {
                Some(items[0].clone())
            }
            _ => None,
        };
        let (ty, init) = match base {
            Some(base) => {
                // `pair p(1, 'c');`: the class template's arguments
                // deduced from the initializer.
                let base = if ops.is_empty() && reference.is_none() && dims.is_empty() {
                    match &init {
                        Init::Parenthesized(items) | Init::Braced(items) => {
                            self.deduced_class(base, items, at)?
                        }
                        Init::Expression(r) => {
                            self.deduced_class(base, std::slice::from_ref(r), at)?
                        }
                        _ => base,
                    }
                } else {
                    base
                };
                let mut ty = self.pointers(base, &ops);
                if dims.first() == Some(&None) {
                    // The first bound is left to the initializer.
                    let mut element = ty;
                    for d in dims[1..].iter().rev() {
                        let size =
                            d.ok_or_else(|| self.unsupported(at, "an array of unknown bound"))?;
                        element = self.p.sema.intern(Type::ConstantArray { element, size });
                    }
                    let n = self.initializer_length(element, &init, at)?;
                    dims[0] = Some(n);
                }
                for d in dims.iter().rev() {
                    let size =
                        d.ok_or_else(|| self.unsupported(at, "an array of unknown bound"))?;
                    ty = self
                        .p
                        .sema
                        .intern(Type::ConstantArray { element: ty, size });
                }
                self.declaring = Some((declared.clone(), ty, init_tokens));
                (ty, init)
            }
            None => {
                if !dims.is_empty() {
                    return Err(self.unsupported(at, "an array of `auto`"));
                }
                // A static local's initializer runs once, inside its
                // guard: its type is read here without its effects.
                if is_static {
                    let (pos, end) = (self.pos, self.end);
                    let mark = self.temporaries.len();
                    let mut scratch = vec![];
                    self.unevaluated_depth += 1;
                    let op = self.deduction_operand(init.clone(), at, &mut scratch);
                    self.unevaluated_depth -= 1;
                    self.temporaries.truncate(mark);
                    (self.pos, self.end) = (pos, end);
                    let (op, _) = op?;
                    let ty = self.deduced(&op, &ops, reference, constant_auto, at)?;
                    (ty, init)
                } else {
                    let (op, op_at) = self.deduction_operand(init, at, out)?;
                    let ty = self.deduced(&op, &ops, reference, constant_auto, at)?;
                    (ty, Init::Operand(op, op_at))
                }
            }
        };
        // A type that is a reference already (an alias's, `decltype`'s),
        // the references collapsed: any lvalue reference makes one.
        let (ty, reference) = {
            let c = self.p.sema.canonical(ty);
            match self.p.sema.ty(c).clone() {
                Type::LValueReference(r) => (r, Some(false)),
                Type::RValueReference(r) => (r, Some(reference.unwrap_or(true))),
                _ => (ty, reference),
            }
        };
        if let Some(rvalue) = reference {
            let declared_type = self.p.sema.intern(if rvalue {
                Type::RValueReference(ty)
            } else {
                Type::LValueReference(ty)
            });
            if is_static {
                return Err(self.unsupported(at, "a static reference"));
            }
            let op = self.single_operand(init, at, out)?;
            let address = self.bind_reference(op, ty, at, out)?;
            self.extend_temporary(&address, mark);
            let binding = self.binding(&declared);
            out.push(Statement::Let {
                name: binding.clone(),
                value_type: Some(ValueType::Pointer),
                value: address,
                span: self.span(at),
            });
            self.end_temporaries(mark, out)?;
            self.declare(Local {
                name: declared,
                binding,
                ty,
                declared: declared_type,
                storage: Storage::Indirect,
            });
            return Ok(());
        }
        let ty = self.p.sema.qualify(ty, constexpr, false);
        // A `const` integer with a constant value, `static` or not, is a
        // constant that constant expressions after it read.
        let constant_value = match &written_init {
            Some(r) if self.p.scalar(ty).is_some() && self.constant_integer_type(ty) => {
                let ctx = self.ctx.clone();
                self.p.sema.evaluate(r.clone(), &ctx).ok()
            }
            _ => None,
        };
        if is_static {
            if self.p.scalar(ty).is_none() {
                return self.static_object(declared, ty, init, at, out);
            }
            if !self.static_local(declared.clone(), ty, init.clone(), at)? {
                // Initialized when first reached.
                return self.static_object(declared, ty, init, at, out);
            }
            self.local_constant(at, &declared, ty, constant_value);
            return Ok(());
        }
        let binding = self.binding(&declared);
        if let Some(vt) = self.p.scalar(ty) {
            let value = self.scalar_initializer(init, ty, vt, at, out)?;
            self.local_constant(at, &declared, ty, constant_value);
            out.push(Statement::Let {
                name: binding.clone(),
                value_type: Some(vt),
                value,
                span: self.span(at),
            });
            self.end_temporaries(mark, out)?;
            self.declare(Local {
                name: declared,
                binding,
                ty,
                declared: ty,
                storage: Storage::Value,
            });
            return Ok(());
        }
        // The local every `return` names is built in the result.
        if let super::body::Returns::Object(r) = self.returns
            && self.returned.as_deref() == Some(&*declared)
            && self.bare(r) == self.bare(ty)
            && self.local(&declared).is_none()
        {
            let target = Lvalue::Memory(name(super::body::RESULT));
            self.initialize(&target, ty, init, at, out)?;
            self.end_temporaries(mark, out)?;
            self.declare(Local {
                name: declared,
                binding: super::body::RESULT.into(),
                ty,
                declared: ty,
                storage: Storage::Indirect,
            });
            return Ok(());
        }
        let storage = self.p.storage(ty, at)?;
        out.insert(
            storage_at,
            Statement::Let {
                name: binding.clone(),
                value_type: Some(storage),
                value: Expression::new(K::Zero(storage), Span::EMPTY),
                span: self.span(at),
            },
        );
        // The name is in scope in its own initializer.
        self.declare(Local {
            name: declared,
            binding: binding.clone(),
            ty,
            declared: ty,
            storage: Storage::Object,
        });
        let target = Lvalue::Memory(address_of_binding(&binding));
        self.initialize(&target, ty, init, at, out)?;
        self.end_temporaries(mark, out)?;
        self.local_made(address_of_binding(&binding), ty);
        Ok(())
    }

    /// `base` with the pointers and qualifiers of a declarator applied.
    fn pointers(&mut self, base: TypeId, ops: &[PointerOperator]) -> TypeId {
        let mut ty = base;
        for op in ops {
            ty = match op {
                PointerOperator::Pointer => self.p.sema.intern(Type::Pointer(ty)),
                PointerOperator::Const => self.p.sema.qualify(ty, true, false),
                PointerOperator::Volatile => self.p.sema.qualify(ty, false, true),
            };
        }
        ty
    }

    /// The type `auto` with a declarator's pointers deduces from an
    /// initializer.
    fn deduced(
        &mut self,
        op: &Operand,
        ops: &[PointerOperator],
        reference: Option<bool>,
        constant: bool,
        at: usize,
    ) -> Result<TypeId> {
        let t = match op {
            Operand::Value(_, t) | Operand::Object(_, t, _) => *t,
            _ => return Err(self.unsupported(at, "`auto` deduced from a function or type")),
        };
        let mut deduced = match reference {
            // `auto&` keeps the referee's qualifiers; `auto&&` of an
            // lvalue is an lvalue reference, the same.
            Some(_) => self.p.sema.canonical(t),
            None => self.p.sema.decay(t),
        };
        // `auto*` deduces what the pointer points to.
        for op in ops {
            if *op == PointerOperator::Pointer {
                let c = self.bare(deduced);
                match self.p.sema.ty(c).clone() {
                    Type::Pointer(p) => deduced = p,
                    _ => {
                        return Err(LowerError::at(
                            at,
                            "`auto*` deduced from a value that is not a pointer",
                        ));
                    }
                }
            }
        }
        if constant {
            deduced = self.p.sema.qualify(deduced, true, false);
        }
        Ok(self.pointers(deduced, ops))
    }

    /// The initializer of the declarator being read, up to its `,` or `;`.
    fn initializer(&mut self) -> Result<Init> {
        // A range-based `for`'s variable, initialized from the iterator.
        if self.pos >= self.end
            && let Some(init) = self.injected.take()
        {
            return Ok(init);
        }
        match self.peek() {
            "=" => {
                self.pos += 1;
                if self.at("{") {
                    let items = self.braced_items()?;
                    return Ok(Init::Braced(items));
                }
                let start = self.pos;
                let end = self.expression_end(start)?;
                self.pos = end;
                Ok(Init::Expression(start..end))
            }
            "{" => Ok(Init::Braced(self.braced_items()?)),
            "(" => {
                let close = self.matching(self.pos)?;
                let items = self.items(self.pos + 1, close);
                self.pos = close + 1;
                Ok(Init::Parenthesized(items))
            }
            _ => Ok(Init::Default),
        }
    }

    /// Where the assignment-expression at `start` ends: the first `,` or
    /// `;` outside brackets, or the range's end.
    fn expression_end(&mut self, start: usize) -> Result<usize> {
        let mut depth = 0i32;
        let mut i = start;
        while i < self.end {
            match self.text(i) {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => {
                    if depth == 0 {
                        return Ok(i);
                    }
                    depth -= 1;
                }
                "," | ";" if depth == 0 => return Ok(i),
                "<" => {
                    if let Some(close) = self.template_close(i, self.end) {
                        i = close;
                    }
                }
                _ => {}
            }
            i += 1;
        }
        Ok(self.end)
    }

    /// When the `<` at `open` begins a template's arguments, the last
    /// token of the name they end: the name before it is read as names
    /// are, which takes `<` as the arguments' start only after a
    /// template's name.
    pub(crate) fn template_close(&mut self, open: usize, limit: usize) -> Option<usize> {
        if open == 0 || !self.p.sema.tokens[open - 1].is_identifier() {
            return None;
        }
        let mut start = open - 1;
        while start >= 2
            && self.text(start - 1) == "::"
            && self.p.sema.tokens[start - 2].is_identifier()
        {
            start -= 2;
        }
        if start >= 1 && self.text(start - 1) == "::" {
            start -= 1;
        }
        // A local hides a template of its name: `n < 2` compares.
        if start == open - 1 && self.local(self.text(start)).is_some() {
            return None;
        }
        let (pos, end) = (self.pos, self.end);
        self.pos = start;
        self.end = limit;
        let name = self.read_name();
        let after = self.pos;
        (self.pos, self.end) = (pos, end);
        name.ok()?;
        (after > open + 1).then(|| after - 1)
    }

    /// The items of the braces being read, which are passed.
    pub(crate) fn braced_items(&mut self) -> Result<Vec<Tokens>> {
        let open = self.pos;
        let close = self.matching(open)?;
        self.pos = close + 1;
        Ok(self.items(open + 1, close))
    }

    /// The comma-separated items of `start..end`.
    pub(crate) fn items(&mut self, start: usize, end: usize) -> Vec<Tokens> {
        let mut out = vec![];
        let mut from = start;
        let mut depth = 0i32;
        let mut i = start;
        while i < end {
            match self.text(i) {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => depth -= 1,
                "," if depth == 0 => {
                    out.push(from..i);
                    from = i + 1;
                }
                // A template's arguments: `f(id<int, long>(7))`.
                "<" => {
                    if let Some(close) = self.template_close(i, end) {
                        i = close;
                    }
                }
                _ => {}
            }
            i += 1;
        }
        if from < end {
            out.push(from..end);
        }
        out
    }

    /// How many elements an initializer gives an array of unknown bound.
    fn initializer_length(&mut self, element: TypeId, init: &Init, at: usize) -> Result<u64> {
        match init {
            Init::Braced(items) => {
                let widths = self.expanded_widths(items)?;
                self.p
                    .sema
                    .elided_count(element, items, &widths)
                    .ok_or_else(|| {
                        LowerError::at(at, "more initializers than the array has elements")
                    })
            }
            // A string literal, or adjacent ones, which are one.
            Init::Expression(r)
                if !r.is_empty()
                    && r.clone()
                        .all(|i| self.p.sema.tokens[i].kind == TokenKind::String) =>
            {
                let bytes: usize = r
                    .clone()
                    .map(|i| super::expressions::string_bytes(&self.p.sema.tokens[i].text).len())
                    .sum();
                Ok(bytes as u64 + 1)
            }
            _ => Err(self.unsupported(at, "an array of unknown bound with this initializer")),
        }
    }

    /// Reads the tokens `r` as one assignment-expression.
    pub(crate) fn operand_in(&mut self, r: Tokens, out: &mut Vec<Statement>) -> Result<Operand> {
        let (pos, end) = (self.pos, self.end);
        self.pos = r.start;
        self.end = r.end;
        let op = self.assignment(out);
        let done = self.pos == r.end;
        let error = if done {
            None
        } else {
            Some(self.error("expected the expression's end"))
        };
        self.pos = pos;
        self.end = end;
        let op = op?;
        match error {
            Some(e) => Err(e),
            None => Ok(op),
        }
    }

    /// The one expression an initializer gives, lowered.
    pub(crate) fn single_operand(
        &mut self,
        init: Init,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Operand> {
        match init {
            Init::Operand(op, _) => Ok(op),
            Init::Expression(r) => self.operand_in(r, out),
            Init::Parenthesized(items) | Init::Braced(items) if items.len() == 1 => {
                let r = items[0].clone();
                if self.text(r.start) == "{" {
                    return Err(self.unsupported(at, "nested braces here"));
                }
                // `T(std::forward<Args>(args)...)` of a scalar: a pack of
                // one.
                if self.is_expansion(&r) {
                    let mut args = self.arguments(&items, out)?;
                    if args.len() != 1 {
                        return Err(LowerError::at(
                            at,
                            "a scalar initialized from other than one value",
                        ));
                    }
                    return Ok(args.remove(0));
                }
                self.operand_in(r, out)
            }
            _ => Err(LowerError::at(
                at,
                "a reference or `auto` needs one initializer",
            )),
        }
    }

    /// The operand `auto` is deduced from, and where it starts.
    fn deduction_operand(
        &mut self,
        init: Init,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<(Operand, usize)> {
        let op_at = match &init {
            Init::Expression(r) => r.start,
            Init::Parenthesized(items) | Init::Braced(items) => {
                items.first().map_or(at, |r| r.start)
            }
            Init::Operand(_, a) => *a,
            Init::Default => at,
        };
        Ok((self.single_operand(init, at, out)?, op_at))
    }

    /// The value a scalar is initialized to.
    fn scalar_initializer(
        &mut self,
        init: Init,
        ty: TypeId,
        vt: ValueType,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Expression> {
        match init {
            Init::Default => Ok(Expression::new(K::Zero(vt), Span::EMPTY)),
            Init::Braced(items) | Init::Parenthesized(items) if items.is_empty() => {
                constant(0, vt, at)
            }
            // `T(args...)` with an empty pack: value-initialized.
            Init::Braced(items) | Init::Parenthesized(items)
                if items.len() == 1
                    && self.is_expansion(&items[0])
                    && self.expansion(items[0].start..items[0].end - 1)?.length == 0 =>
            {
                constant(0, vt, at)
            }
            init => {
                let op_at = match &init {
                    Init::Expression(r) => r.start,
                    Init::Operand(_, a) => *a,
                    _ => at,
                };
                let op = self.single_operand(init, at, out)?;
                self.value_as(op, ty, op_at, out)
            }
        }
    }

    /// A static local of class or array type: a global, built the first
    /// time control passes its declaration, as a flag beside it records.
    fn static_object(
        &mut self,
        declared: Rc<str>,
        ty: TypeId,
        init: Init,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        let spelling = format!("{}::{declared}", {
            let function = self.p.sema.past_local_aliases(self.ctx.scope);
            self.p.sema.qualified_spelling(function)
        });
        let global = self.p.fresh(&spelling);
        let vt = self.p.storage(ty, at)?;
        self.p.program.globals.push(uast_semantic::Global {
            name: global.clone(),
            value_type: vt,
            value: Expression::new(K::Zero(vt), Span::EMPTY),
            span: Span::EMPTY,
            constant: false,
        });
        self.declare(Local {
            name: declared,
            binding: global.clone(),
            ty,
            declared: ty,
            storage: Storage::Global,
        });
        let place = Lvalue::Memory(address_of_binding(&global));
        // Nothing to build: `static T x;` of a class built trivially is
        // all zeros, as the global starts.
        if matches!(init, Init::Default) && self.p.sema.trivially_constructible(ty, &[]) {
            return Ok(());
        }
        let int = self.builtin(crate::sema::Builtin::Int);
        let int_vt = self.scalar_of(int, at)?;
        let built = self.p.fresh(&format!("{spelling}::built"));
        self.p.program.globals.push(uast_semantic::Global {
            name: built.clone(),
            value_type: int_vt,
            value: Expression::new(K::Zero(int_vt), Span::EMPTY),
            span: Span::EMPTY,
            constant: false,
        });
        let flag = Lvalue::Memory(address_of_binding(&built));
        let mut then_body = vec![];
        let mark = self.temporaries.len();
        self.initialize(&place, ty, init, at, &mut then_body)?;
        self.end_temporaries(mark, &mut then_body)?;
        // Marked once built: an initializer that throws leaves it to be
        // built the next time.
        let one = constant(1, int_vt, at)?;
        self.store(&flag, int, one, at, &mut then_body)?;
        let unbuilt = super::conversions::binary(
            uast_semantic::BinaryOp::Equal,
            self.load(&flag, int, at)?,
            constant(0, int_vt, at)?,
        );
        out.push(Statement::If {
            condition: unbuilt,
            then_body,
            else_body: vec![],
        });
        Ok(())
    }

    /// A static local: a global made once, with a constant initial value.
    /// Whether it was: one whose initializer is no constant is built
    /// when first reached instead.
    fn static_local(
        &mut self,
        declared: Rc<str>,
        ty: TypeId,
        init: Init,
        at: usize,
    ) -> Result<bool> {
        let Some(vt) = self.p.scalar(ty) else {
            return Err(self.unsupported(at, "a static local that is not a scalar"));
        };
        // `{e}` and `(e)` initialize a scalar as `= e` does; `{}` with zero.
        let init = match init {
            Init::Parenthesized(mut items) | Init::Braced(mut items) if items.len() == 1 => {
                Init::Expression(items.remove(0))
            }
            Init::Braced(items) if items.is_empty() => Init::Default,
            init => init,
        };
        let value = match init {
            Init::Default => Expression::new(K::Zero(vt), Span::EMPTY),
            Init::Expression(r) => {
                let ctx = self.ctx.clone();
                // A call of a function that is not `constexpr` makes no
                // constant: `static int k = count();` runs `count` once.
                let calls = self.p.sema.nonconstant_calls;
                let v = self.p.sema.evaluate(r, &ctx).ok().and_then(|v| v.integer());
                match v {
                    Some(v) if self.p.sema.nonconstant_calls == calls => constant(v, vt, at)?,
                    _ => return Ok(false),
                }
            }
            _ => return Ok(false),
        };
        let spelling = format!("{}::{declared}", {
            let function = self.p.sema.past_local_aliases(self.ctx.scope);
            self.p.sema.qualified_spelling(function)
        });
        let global = self.p.fresh(&spelling);
        self.p.program.globals.push(uast_semantic::Global {
            name: global.clone(),
            value_type: vt,
            value,
            span: Span::EMPTY,
            constant: false,
        });
        self.declare(Local {
            name: declared,
            binding: global,
            ty,
            declared: ty,
            storage: Storage::Global,
        });
        Ok(true)
    }

    /// Where a local is.
    pub(crate) fn local_lvalue(local: &Local) -> Lvalue {
        match local.storage {
            Storage::Value => Lvalue::Binding(local.binding.clone()),
            Storage::Object | Storage::Global => Lvalue::Memory(address_of_binding(&local.binding)),
            Storage::Indirect => Lvalue::Memory(name(&local.binding)),
        }
    }

    /// The address a reference to `t` bound to an operand holds: the
    /// object's, or a temporary's holding the operand's value.
    pub(crate) fn bind_reference(
        &mut self,
        op: Operand,
        t: TypeId,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Expression> {
        // A class object binds through its conversion function: to the
        // object a reference result names, else to a temporary.
        let op = self.converted_object(op, t, at, out)?;
        // A bit-field has no address: a reference to one binds a
        // temporary holding its value.
        if let Operand::Object(place, from, _) = &op
            && !matches!(place, Lvalue::BitField { .. })
        {
            let from_bare = self.bare(*from);
            let to_bare = self.bare(t);
            if from_bare == to_bare {
                return Ok(self.address(place));
            }
            if let Some(path) = self.base_path(from_bare, to_bare) {
                let address = self.address(place);
                return self.base_address(address, path, at);
            }
        }
        // A temporary of the class, made from the operand by a converting
        // constructor.
        if self.p.is_class(t) {
            let c = self.p.sema.canonical(t);
            let u = self.p.sema.unqualified(c);
            if let Operand::Object(place, ..) =
                self.temporary_object(u, Init::Operand(op, at), at, out)?
            {
                return Ok(self.address(&place));
            }
            let spelled = self.p.sema.spelling(t);
            return Err(LowerError::at(
                at,
                format!("a temporary `{spelled}` that is not an object"),
            ));
        }
        // A temporary holding the value, converted.
        let Some(vt) = self.p.scalar(t) else {
            let spelled = self.p.sema.spelling(t);
            return Err(self.unsupported(
                at,
                &format!("binding a `{spelled}&` to an object of another type"),
            ));
        };
        let value = self.value_as(op, t, at, out)?;
        let temporary = self.temporary();
        out.push(Statement::Let {
            name: temporary.clone(),
            value_type: Some(vt),
            value,
            span: self.span(at),
        });
        Ok(address_of_binding(&temporary))
    }

    /// Initializes the object at `target` from the initializer being read,
    /// which runs to the range's end: braces, or an expression.
    pub(crate) fn initialize_from_tokens(
        &mut self,
        target: &Lvalue,
        t: TypeId,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        let init = if self.at("{") {
            Init::Braced(self.braced_items()?)
        } else {
            let start = self.pos;
            self.pos = self.end;
            Init::Expression(start..self.end)
        };
        self.initialize(target, t, init, at, out)
    }

    /// Initializes the object of type `t` at `target`.
    pub(crate) fn initialize(
        &mut self,
        target: &Lvalue,
        t: TypeId,
        init: Init,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        let c = self.p.sema.canonical(t);
        let u = self.p.sema.unqualified(c);
        match self.p.sema.ty(u).clone() {
            Type::ConstantArray { element, size } => {
                self.initialize_array(target, element, size, init, at, out)
            }
            Type::Record(_) => match init {
                // `std::initializer_list<E> l{a, b}`: over an array the
                // list makes, not a constructor's arguments.
                Init::Braced(items) if self.p.sema.initializer_list_element(u).is_some() => {
                    let element = self
                        .p
                        .sema
                        .initializer_list_element(u)
                        .expect("checked above");
                    self.named_initializer_list(items, u, element, target, at, out)
                }
                init => self.construct(target, u, init, at, out),
            },
            _ => {
                let vt = self.scalar_of(u, at)?;
                if let Init::Default = init {
                    return Ok(());
                }
                let value = self.scalar_initializer(init, u, vt, at, out)?;
                self.store(target, u, value, at, out)
            }
        }
    }

    fn initialize_array(
        &mut self,
        target: &Lvalue,
        element: TypeId,
        size: u64,
        init: Init,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        let element_size = self.p.size_of(element, at)?;
        let base = self.address(target);
        let element_at = |i: u64| -> Result<Lvalue> {
            Ok(Lvalue::Memory(if i == 0 {
                base.clone()
            } else {
                super::conversions::binary(
                    uast_semantic::BinaryOp::Add,
                    base.clone(),
                    constant(
                        (i * element_size) as i128,
                        super::conversions::offset_integer(),
                        at,
                    )?,
                )
            }))
        };
        match init {
            Init::Default | Init::Parenthesized(_) if self.p.is_class(element) => {
                for i in 0..size {
                    let place = element_at(i)?;
                    self.initialize(&place, element, Init::Default, at, out)?;
                }
                Ok(())
            }
            Init::Default => Ok(()),
            Init::Braced(items) => {
                let mut inits = self.list_items(&items)?;
                for i in 0..size {
                    let place = element_at(i)?;
                    let init = self
                        .next_item(&mut inits, out)?
                        .unwrap_or(Init::Braced(vec![]));
                    self.initialize_item(&place, element, init, &mut inits, at, out)?;
                }
                // Checked once the elements have taken theirs: an element
                // whose braces are elided takes several.
                if inits.left > 0 {
                    return Err(LowerError::at(
                        at,
                        "more initializers than the array has elements",
                    ));
                }
                Ok(())
            }
            // A string literal, or adjacent ones, which are one.
            Init::Expression(r)
                if !r.is_empty()
                    && r.clone()
                        .all(|i| self.p.sema.tokens[i].kind == TokenKind::String) =>
            {
                let bytes: Vec<u8> = r
                    .clone()
                    .flat_map(|i| super::expressions::string_bytes(&self.p.sema.tokens[i].text))
                    .collect();
                if bytes.len() as u64 + 1 > size && bytes.len() as u64 != size {
                    return Err(LowerError::at(at, "a string longer than its array"));
                }
                let vt = self.scalar_of(element, at)?;
                for (i, b) in bytes.iter().enumerate() {
                    let place = element_at(i as u64)?;
                    let v = constant(i128::from(*b), vt, at)?;
                    self.store(&place, element, v, at, out)?;
                }
                Ok(())
            }
            // A copy of an array of the same type (a lambda's capture):
            // element by element, each as its type copies.
            Init::Operand(Operand::Object(place, from, category), op_at)
                if {
                    let f = self.p.sema.canonical(from);
                    let f = self.p.sema.unqualified(f);
                    match self.p.sema.ty(f).clone() {
                        Type::ConstantArray {
                            element: e,
                            size: n,
                        } => n == size && self.bare(e) == self.bare(element),
                        _ => false,
                    }
                } =>
            {
                let source = self.address(&place);
                // Copied as bytes unless a class is within: arrays of
                // arrays of a class copy each one.
                if self.element_class(element).is_none() {
                    return self.copy_bytes(base, source, element_size * size, at, out);
                }
                // Each element is read as the array is: `const` from a
                // `const` array, and moved from one that is moved.
                let f = self.p.sema.canonical(from);
                let read_only = matches!(self.p.sema.ty(f), Type::Qualified { constant: true, .. });
                let item_type = match self.p.sema.ty(self.p.sema.unqualified(f)).clone() {
                    Type::ConstantArray { element: e, .. } => e,
                    _ => element,
                };
                let item_type = self.p.sema.qualify(item_type, read_only, false);
                let item_category = if category == Category::LValue {
                    Category::LValue
                } else {
                    Category::XValue
                };
                for i in 0..size {
                    let offset = constant(
                        (i * element_size) as i128,
                        super::conversions::offset_integer(),
                        at,
                    )?;
                    let from_element = Lvalue::Memory(super::conversions::binary(
                        uast_semantic::BinaryOp::Add,
                        source.clone(),
                        offset,
                    ));
                    let item = Operand::Object(from_element, item_type, item_category);
                    let target = element_at(i)?;
                    self.initialize(&target, element, Init::Operand(item, op_at), at, out)?;
                }
                Ok(())
            }
            _ => Err(self.unsupported(at, "an array initialized this way")),
        }
    }

    /// Initializes the element or member of type `t` at `target` from
    /// `init`, an item of the braced list `items` is reading: an
    /// expression where `t` is an array begins its elements, the rest read
    /// on from the same list with their braces elided (`int[2][2]` from
    /// `{1, 2, 3, 4}`, `std::array<bool, 3>` from `{true, false, true}`).
    pub(crate) fn initialize_item(
        &mut self,
        target: &Lvalue,
        t: TypeId,
        init: Init,
        items: &mut super::list_items::ListItems,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        let c = self.p.sema.canonical(t);
        let u = self.p.sema.unqualified(c);
        if let Type::ConstantArray { element, size } = self.p.sema.ty(u).clone() {
            let elided = match &init {
                Init::Expression(r) => !self.p.sema.string_for_array(r.clone(), element),
                // A pack's element, `N...`: a scalar begins the elements.
                Init::Operand(Operand::Value(_, t) | Operand::Object(_, t, _), _) => {
                    let c = self.p.sema.canonical(*t);
                    !matches!(self.p.sema.ty(c), Type::ConstantArray { .. })
                }
                _ => false,
            };
            if elided {
                return self.initialize_elided_array(target, element, size, init, items, at, out);
            }
        }
        self.initialize(target, t, init, at, out)
    }

    /// Initializes the array of `size` `element`s at `target` from `first`
    /// and the items after it in `items`, its braces elided; elements the
    /// list leaves out are value-initialized.
    #[allow(clippy::too_many_arguments)]
    fn initialize_elided_array(
        &mut self,
        target: &Lvalue,
        element: TypeId,
        size: u64,
        first: Init,
        items: &mut super::list_items::ListItems,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        let element_size = self.p.size_of(element, at)?;
        let base = self.address(target);
        let mut first = Some(first);
        for i in 0..size {
            let place = Lvalue::Memory(if i == 0 {
                base.clone()
            } else {
                super::conversions::binary(
                    uast_semantic::BinaryOp::Add,
                    base.clone(),
                    constant(
                        (i * element_size) as i128,
                        super::conversions::offset_integer(),
                        at,
                    )?,
                )
            });
            let init = match first.take() {
                Some(init) => init,
                None => match self.next_item(items, out)? {
                    Some(init) => init,
                    None => Init::Braced(vec![]),
                },
            };
            self.initialize_item(&place, element, init, items, at, out)?;
        }
        Ok(())
    }

    /// The category an operand naming a local has.
    pub(crate) fn local_operand(&mut self, local: &Local) -> Operand {
        Operand::Object(Self::local_lvalue(local), local.ty, Category::LValue)
    }
}

impl Body<'_, '_> {
    /// Whether `t` is a `const` integer or enumeration type.
    fn constant_integer_type(&mut self, t: TypeId) -> bool {
        let c = self.p.sema.canonical(t);
        let Type::Qualified {
            inner,
            constant: true,
            ..
        } = *self.p.sema.ty(c)
        else {
            return false;
        };
        let inner = self.p.sema.canonical(inner);
        match *self.p.sema.ty(inner) {
            Type::Builtin(b) => b.is_integer() || b == crate::sema::Builtin::Bool,
            Type::Enum(_) => true,
            _ => false,
        }
    }
}
