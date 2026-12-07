//! Reads Modelica tokens into the model dialect.

use std::collections::HashMap;

use uast_core::{Causality, ModelNode, NodeId, NodeType, TokenKind, Unit, Variability};

use crate::modelica_bracket::ModelicaBracket;
use crate::modelica_clause::ModelicaClause;
use crate::modelica_lexer::lex;
use crate::modelica_nested_form::ModelicaNestedForm;
use crate::modelica_plan::{ModelicaPlan, flag, text};
use crate::modelica_section::ModelicaSection;
use crate::modelica_token::ModelicaToken;
use crate::modelica_token_kind::ModelicaTokenKind;
use crate::{
    FlowPrefix, ModelIssue, ModelicaClass, ModelicaComponent, ModelicaConnection, ModelicaDocument,
    ModelicaError, ModelicaRestriction,
};

/// How deeply classes, sections and equations may nest: far deeper than
/// any library nests them, and shallow enough for a small stack.
const MAX_DEPTH: usize = 64;

/// The types every Modelica tool defines.
const PREDEFINED: [&str; 4] = ["Real", "Integer", "Boolean", "String"];

/// The reserved words of Modelica 3.6 (§2.3.3).
const KEYWORDS: &[&str] = &[
    "algorithm",
    "and",
    "annotation",
    "block",
    "break",
    "class",
    "connect",
    "connector",
    "constant",
    "constrainedby",
    "der",
    "discrete",
    "each",
    "else",
    "elseif",
    "elsewhen",
    "encapsulated",
    "end",
    "enumeration",
    "equation",
    "expandable",
    "extends",
    "external",
    "false",
    "final",
    "flow",
    "for",
    "function",
    "if",
    "import",
    "impure",
    "in",
    "initial",
    "inner",
    "input",
    "loop",
    "model",
    "not",
    "operator",
    "or",
    "outer",
    "output",
    "package",
    "parameter",
    "partial",
    "protected",
    "public",
    "pure",
    "record",
    "redeclare",
    "replaceable",
    "return",
    "stream",
    "then",
    "true",
    "type",
    "when",
    "while",
    "within",
];

/// The prefixes an element may open with before saying what it is.
const ELEMENT_PREFIXES: [&str; 5] = ["redeclare", "final", "inner", "outer", "replaceable"];

/// The words that open a class definition once the element prefixes are read.
const CLASS_STARTS: [&str; 14] = [
    "encapsulated",
    "partial",
    "class",
    "model",
    "record",
    "block",
    "expandable",
    "connector",
    "type",
    "package",
    "pure",
    "impure",
    "function",
    "operator",
];

/// The words that end a list of elements or equations.
const LIST_ENDS: [&str; 10] = [
    "end",
    "else",
    "elseif",
    "elsewhen",
    "public",
    "protected",
    "equation",
    "algorithm",
    "external",
    "annotation",
];

/// A significant token and how many brackets enclose it.
type Nested = (ModelicaToken, usize);

/// The text of a string literal's body, its escapes (§2.3.4) resolved;
/// `None` when an escape is not one Modelica defines.
fn decode(raw: &str) -> Option<String> {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        out.push(match chars.next()? {
            '\'' => '\'',
            '"' => '"',
            '?' => '?',
            '\\' => '\\',
            'a' => '\u{7}',
            'b' => '\u{8}',
            'f' => '\u{c}',
            'n' => '\n',
            'r' => '\r',
            't' => '\t',
            'v' => '\u{b}',
            _ => return None,
        });
    }
    Some(out)
}

/// A Modelica unit string as UCUM, where the two differ in name.
fn ucum(unit: &str) -> Option<String> {
    let mapped = match unit {
        "degC" => "Cel",
        "degF" => "[degF]",
        "degRk" => "[degR]",
        other => other,
    };
    Unit::from_ucum(mapped).ok()?.to_ucum().ok()
}

/// The `unit = "…"` of a modification: the parentheses that open the
/// tokens after a declared name or a short class's base type, after any
/// array subscripts. A `unit` argument of a call in a binding is not one.
fn find_unit(source: &str, tokens: &[Nested]) -> Option<String> {
    let mut at = 0;
    // Subscripts first: `[` … `]` at depth 0.
    while tokens
        .get(at)
        .is_some_and(|(token, depth)| *depth == 0 && token.text(source) == "[")
    {
        let close = tokens[at..]
            .iter()
            .position(|(token, depth)| *depth == 0 && token.text(source) == "]")?;
        at += close + 1;
    }
    let (open, 0) = tokens.get(at)? else {
        return None;
    };
    if open.text(source) != "(" {
        return None;
    }
    let end = tokens[at + 1..]
        .iter()
        .position(|(token, depth)| *depth == 0 && token.text(source) == ")")
        .map_or(tokens.len(), |close| at + 1 + close);
    tokens[at + 1..end].windows(3).find_map(|window| {
        let [(name, 1), (equals, 1), (value, 1)] = window else {
            return None;
        };
        (name.text(source) == "unit"
            && equals.text(source) == "="
            && value.kind == ModelicaTokenKind::String)
            .then(|| {
                let raw = value.text(source);
                decode(&raw[1..raw.len() - 1]).unwrap_or_default()
            })
    })
}

/// The identifiers of a component reference, `a[1].'b.c'` → `a`, `'b.c'`:
/// split at dots outside quotes, with subscripts dropped.
fn segments(reference: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let (mut start, mut quoted, mut brackets) = (0, false, 0usize);
    let mut segment_end = None;
    for (at, c) in reference.char_indices() {
        match c {
            '\'' => quoted = !quoted,
            '[' if !quoted => {
                brackets += 1;
                if brackets == 1 {
                    segment_end.get_or_insert(at);
                }
            }
            ']' if !quoted => brackets = brackets.saturating_sub(1),
            '.' if !quoted && brackets == 0 => {
                found.push(&reference[start..segment_end.take().unwrap_or(at)]);
                start = at + 1;
            }
            _ => {}
        }
    }
    found.push(&reference[start..segment_end.unwrap_or(reference.len())]);
    found
}

/// The tokens' text, joined without the trivia between them.
fn joined(source: &str, tokens: &[Nested]) -> String {
    tokens.iter().map(|(token, _)| token.text(source)).collect()
}

/// The state of one read.
pub(crate) struct ModelicaReader<'a> {
    source: &'a str,
    tokens: Vec<ModelicaToken>,
    /// The next token not yet emitted.
    at: usize,
    plan: ModelicaPlan,
    issues: Vec<ModelIssue>,
    within: Option<String>,
    classes: Vec<ModelicaClass>,
    /// The names each class's elements declare, by class index: a
    /// component's with its type as written, a class's with `None`.
    declared: Vec<HashMap<String, Option<String>>>,
    /// The `type` classes: the unit their own modification gives, and the
    /// type they are defined as, by full name.
    types: HashMap<String, (Option<String>, String)>,
    components: Vec<ModelicaComponent>,
    connections: Vec<(ModelicaConnection, usize)>,
    /// The classes being read, innermost last, by index.
    scope: Vec<usize>,
}

impl<'a> ModelicaReader<'a> {
    pub(crate) fn new(source: &'a str) -> Result<Self, ModelicaError> {
        Ok(Self {
            source,
            tokens: lex(source)?,
            at: 0,
            plan: ModelicaPlan::new(),
            issues: Vec::new(),
            within: None,
            classes: Vec::new(),
            declared: Vec::new(),
            types: HashMap::new(),
            components: Vec::new(),
            connections: Vec::new(),
            scope: Vec::new(),
        })
    }

    // --- Tokens ---

    /// The `n`th significant token not yet emitted.
    fn significant(&self, n: usize) -> Option<ModelicaToken> {
        self.tokens[self.at..]
            .iter()
            .filter(|token| !token.kind.is_trivia())
            .nth(n)
            .copied()
    }

    /// The text of the `n`th significant token, or `""` at the end.
    fn word(&self, n: usize) -> &'a str {
        let source = self.source;
        self.significant(n)
            .filter(|token| token.kind != ModelicaTokenKind::String)
            .map_or("", |token| token.text(source))
    }

    fn peek_is(&self, word: &str) -> bool {
        self.word(0) == word
    }

    /// An error at the next significant token, or at the end.
    fn unexpected(&self) -> ModelicaError {
        ModelicaError::Unexpected {
            offset: self
                .significant(0)
                .map_or(self.source.len(), |token| token.start),
        }
    }

    /// Adds one token to the open node.
    fn emit(&mut self, token: ModelicaToken) {
        let kind = match token.kind {
            ModelicaTokenKind::Space => TokenKind::Whitespace,
            ModelicaTokenKind::Comment => TokenKind::Comment,
            ModelicaTokenKind::Ident => TokenKind::Word,
            ModelicaTokenKind::Number => TokenKind::Number,
            ModelicaTokenKind::Symbol => TokenKind::Symbol,
            ModelicaTokenKind::String => TokenKind::Other,
        };
        let mut attributes = Vec::new();
        if token.kind == ModelicaTokenKind::String {
            let raw = token.text(self.source);
            let body = &raw[1..raw.len() - 1];
            match decode(body) {
                Some(value) if value != body => attributes.push(text("value", value)),
                Some(_) => {}
                None => self.issues.push(ModelIssue::InvalidValue {
                    offset: token.start as u64,
                }),
            }
        }
        self.plan.token(kind, token.start, token.end, attributes);
    }

    /// Adds the trivia before the next significant token to the open node.
    fn flush(&mut self) {
        while let Some(&token) = self.tokens.get(self.at) {
            if !token.kind.is_trivia() {
                break;
            }
            self.emit(token);
            self.at += 1;
        }
    }

    /// Adds the next significant token, and the trivia before it, to the open node.
    fn bump(&mut self) -> Result<ModelicaToken, ModelicaError> {
        self.flush();
        let token = *self.tokens.get(self.at).ok_or_else(|| self.unexpected())?;
        self.emit(token);
        self.at += 1;
        Ok(token)
    }

    fn expect(&mut self, word: &str) -> Result<ModelicaToken, ModelicaError> {
        if self.peek_is(word) {
            self.bump()
        } else {
            Err(self.unexpected())
        }
    }

    /// An identifier that is not a keyword.
    fn ident(&mut self) -> Result<(ModelicaToken, &'a str), ModelicaError> {
        let source = self.source;
        match self.significant(0) {
            Some(token)
                if token.kind == ModelicaTokenKind::Ident
                    && !KEYWORDS.contains(&token.text(source)) =>
            {
                self.bump()?;
                Ok((token, token.text(source)))
            }
            _ => Err(self.unexpected()),
        }
    }

    /// A name: `Modelica.Blocks.Interfaces.SISO`, or `.Modelica.Icons`.
    fn name(&mut self) -> Result<String, ModelicaError> {
        let mut name = String::new();
        if self.peek_is(".") {
            self.bump()?;
            name.push('.');
        }
        loop {
            name.push_str(self.ident()?.1);
            let next_is_ident = self
                .significant(1)
                .is_some_and(|token| token.kind == ModelicaTokenKind::Ident);
            if !(self.peek_is(".") && next_is_ident) {
                return Ok(name);
            }
            self.bump()?;
            name.push('.');
        }
    }

    /// Tokens up to, not including, the first of `stops` outside brackets,
    /// with an annotation in them as a decorator. With `count_ifs`, a `then`
    /// that closes an `if` expression is not a stop.
    fn balanced(&mut self, stops: &[&str], count_ifs: bool) -> Result<Vec<Nested>, ModelicaError> {
        // The brackets open, innermost last.
        let mut open: Vec<ModelicaBracket> = Vec::new();
        let mut ifs = 0usize;
        let mut out = Vec::new();
        loop {
            let token = self.significant(0).ok_or_else(|| self.unexpected())?;
            let word = self.word(0);
            if open.is_empty() {
                if count_ifs && matches!(word, "if" | "elseif") {
                    ifs += 1;
                } else if count_ifs && word == "then" && ifs > 0 {
                    ifs -= 1;
                    self.bump()?;
                    out.push((token, 0));
                    continue;
                } else if stops.contains(&word) {
                    return Ok(out);
                }
            }
            if token.kind == ModelicaTokenKind::Ident && word == "annotation" {
                self.annotation()?;
                continue;
            }
            let symbol = token.kind == ModelicaTokenKind::Symbol;
            let at = if let Some(bracket) = ModelicaBracket::opened_by(word).filter(|_| symbol) {
                open.push(bracket);
                open.len() - 1
            } else if let Some(bracket) = ModelicaBracket::closed_by(word).filter(|_| symbol) {
                if open.pop() != Some(bracket) {
                    return Err(self.unexpected());
                }
                open.len()
            } else {
                open.len()
            };
            self.bump()?;
            out.push((token, at));
        }
    }

    /// `annotation(…)`, as a decorator whose one child is the modification.
    fn annotation(&mut self) -> Result<(), ModelicaError> {
        self.open(NodeType::DECORATOR, Vec::new())?;
        self.expect("annotation")?;
        self.open(
            NodeType::GROUP,
            vec![text("clause", ModelicaClause::Modification.name())],
        )?;
        self.expect("(")?;
        self.balanced(&[")"], false)?;
        self.expect(")")?;
        self.plan.close();
        self.plan.close();
        Ok(())
    }

    /// Opens a node, after giving the trivia before it to the parent.
    fn open(
        &mut self,
        node_type: NodeType,
        attributes: Vec<(String, uast_core::AttributeValue)>,
    ) -> Result<(), ModelicaError> {
        if self.plan.depth() >= MAX_DEPTH {
            return Err(self.unexpected());
        }
        self.flush();
        self.plan.open(node_type, attributes);
        Ok(())
    }

    // --- Classes ---

    /// The whole file.
    pub(crate) fn read(mut self) -> Result<ModelicaDocument, ModelicaError> {
        if self.peek_is("within") {
            self.open(
                NodeType::GROUP,
                vec![text("clause", ModelicaClause::Within.name())],
            )?;
            self.bump()?;
            if !self.peek_is(";") {
                let name = self.name()?;
                self.plan.attribute(text("name", name.clone()));
                self.within = Some(name);
            }
            self.expect(";")?;
            self.plan.close();
        }
        while self.significant(0).is_some() {
            self.class_element(None)?;
        }
        self.flush();
        self.finish()
    }

    /// The full name of a class called `name` in the current scope.
    fn full_name(&self, name: &str) -> String {
        match self.scope.last() {
            Some(&outer) => format!("{}.{name}", self.classes[outer].name),
            None => match &self.within {
                Some(within) => format!("{within}.{name}"),
                None => name.to_string(),
            },
        }
    }

    /// Notes a name an element of `class` declares, a component's with its
    /// type, and a second declaration of it.
    fn declare(
        &mut self,
        class: Option<usize>,
        name: &str,
        type_name: Option<&str>,
        offset: usize,
    ) {
        let Some(class) = class else {
            return;
        };
        let declared = &mut self.declared[class];
        if declared.contains_key(name) {
            self.issues.push(ModelIssue::DuplicateId {
                offset: offset as u64,
                id: name.to_string(),
            });
        } else {
            declared.insert(name.to_string(), type_name.map(str::to_string));
        }
    }

    /// A class definition with its prefixes and the `;` that ends it, as
    /// an element of `owner` or, with `None`, of the file.
    fn class_element(&mut self, owner: Option<usize>) -> Result<(), ModelicaError> {
        self.open(ModelNode::Model.node_type(), Vec::new())?;
        let offset = self.significant(0).map_or(0, |token| token.start);
        let (mut partial, mut encapsulated) = (false, false);
        loop {
            match self.word(0) {
                "partial" => partial = true,
                "encapsulated" => encapsulated = true,
                word if ELEMENT_PREFIXES.contains(&word) || word == "final" => {}
                _ => break,
            }
            self.bump()?;
        }
        let restriction = self.restriction()?;
        self.plan.retype_open(restriction.node_type());
        self.plan.attribute(text("restriction", restriction.name()));
        if partial {
            self.plan.attribute(flag("partial", true));
        }
        let index = self.classes.len();
        let extends_form = self.peek_is("extends");
        if extends_form {
            self.bump()?;
        }
        let (name_token, name) = self.ident()?;
        self.plan.attribute(text("name", name));
        self.declare(owner, name, None, name_token.start);
        self.classes.push(ModelicaClass {
            offset: offset as u64,
            name: self.full_name(name),
            restriction,
            partial,
            encapsulated,
            extends: if extends_form {
                vec![name.to_string()]
            } else {
                Vec::new()
            },
            node: NodeId::new(0),
        });
        self.declared.push(HashMap::new());
        if !extends_form && self.peek_is("=") {
            self.bump()?;
            let base = if self.peek_is("enumeration") || self.peek_is("der") {
                None
            } else {
                while matches!(self.word(0), "input" | "output") {
                    self.bump()?;
                }
                Some(self.name()?)
            };
            let rest = self.balanced(&[";"], false)?;
            if let Some(base) = base {
                if restriction == ModelicaRestriction::Type {
                    let unit = find_unit(self.source, &rest);
                    let full = self.classes[index].name.clone();
                    self.types.insert(full, (unit, base.clone()));
                }
                self.classes[index].extends.push(base);
            } else if restriction == ModelicaRestriction::Type {
                // An enumeration is a type of its own, with no unit.
                let full = self.classes[index].name.clone();
                self.types.insert(full, (None, String::new()));
            }
        } else {
            if self.peek_is("(") {
                self.bump()?;
                self.balanced(&[")"], false)?;
                self.expect(")")?;
            }
            while self
                .significant(0)
                .is_some_and(|token| token.kind == ModelicaTokenKind::String)
                || self.peek_is("+")
            {
                self.bump()?;
            }
            self.scope.push(index);
            self.composition(index)?;
            self.scope.pop();
            self.expect("end")?;
            let (end_token, end_name) = self.ident()?;
            if end_name != name {
                self.issues.push(ModelIssue::MismatchedEnd {
                    offset: end_token.start as u64,
                    expected: name.to_string(),
                    found: end_name.to_string(),
                });
            }
        }
        self.balanced(&[";"], false)?;
        self.expect(";")?;
        let node = self.plan.close();
        self.classes[index].node = NodeId::new(node as u32);
        Ok(())
    }

    /// The keywords that say what kind of class a definition is.
    fn restriction(&mut self) -> Result<ModelicaRestriction, ModelicaError> {
        use ModelicaRestriction as R;
        let word = self.word(0);
        let restriction = match word {
            "class" => R::Class,
            "model" => R::Model,
            "record" => R::Record,
            "block" => R::Block,
            "connector" => R::Connector,
            "type" => R::Type,
            "package" => R::Package,
            "function" => R::Function,
            "expandable" => {
                self.bump()?;
                self.expect("connector")?;
                return Ok(R::ExpandableConnector);
            }
            "operator" => {
                self.bump()?;
                return Ok(match self.word(0) {
                    "record" => {
                        self.bump()?;
                        R::OperatorRecord
                    }
                    "function" => {
                        self.bump()?;
                        R::OperatorFunction
                    }
                    _ => R::Operator,
                });
            }
            "pure" | "impure" => {
                self.bump()?;
                let operator = self.peek_is("operator");
                if operator {
                    self.bump()?;
                }
                self.expect("function")?;
                return Ok(if operator {
                    R::OperatorFunction
                } else {
                    R::Function
                });
            }
            _ => return Err(self.unexpected()),
        };
        self.bump()?;
        Ok(restriction)
    }

    /// Whether the next element defines a class.
    fn class_ahead(&self) -> bool {
        let mut n = 0;
        while ELEMENT_PREFIXES.contains(&self.word(n)) {
            n += 1;
        }
        CLASS_STARTS.contains(&self.word(n))
    }

    /// Whether the next words open an `initial equation` or `initial algorithm` section.
    fn initial_section_ahead(&self) -> bool {
        self.peek_is("initial") && matches!(self.word(1), "equation" | "algorithm")
    }

    /// The elements and sections of a long class definition, up to its `end`.
    fn composition(&mut self, class: usize) -> Result<(), ModelicaError> {
        self.elements(class)?;
        loop {
            match self.word(0) {
                "public" | "protected" => {
                    let section = if self.word(0) == "public" {
                        ModelicaSection::Public
                    } else {
                        ModelicaSection::Protected
                    };
                    self.open(NodeType::BLOCK, vec![text("section", section.name())])?;
                    self.bump()?;
                    self.elements(class)?;
                    self.plan.close();
                }
                "equation" | "algorithm" => self.section(class, false)?,
                "initial" if self.initial_section_ahead() => self.section(class, true)?,
                "external" => {
                    self.open(
                        NodeType::BLOCK,
                        vec![text("section", ModelicaSection::External.name())],
                    )?;
                    self.bump()?;
                    self.balanced(&[";"], false)?;
                    self.expect(";")?;
                    self.plan.close();
                }
                "annotation" => {
                    self.annotation()?;
                    self.expect(";")?;
                }
                _ => return Ok(()),
            }
        }
    }

    /// Elements up to the next section or the class's `end`.
    fn elements(&mut self, class: usize) -> Result<(), ModelicaError> {
        loop {
            let word = self.word(0);
            if self.significant(0).is_none() {
                return Err(self.unexpected());
            }
            if LIST_ENDS.contains(&word) || self.initial_section_ahead() {
                return Ok(());
            }
            match word {
                "import" => {
                    self.open(
                        NodeType::GROUP,
                        vec![text("clause", ModelicaClause::Import.name())],
                    )?;
                    self.bump()?;
                    self.balanced(&[";"], false)?;
                    self.expect(";")?;
                    self.plan.close();
                }
                "extends" => {
                    self.open(
                        NodeType::GROUP,
                        vec![text("clause", ModelicaClause::Extends.name())],
                    )?;
                    self.bump()?;
                    let base = self.name()?;
                    self.plan.attribute(text("base", base.clone()));
                    self.classes[class].extends.push(base);
                    self.balanced(&[";"], false)?;
                    self.expect(";")?;
                    self.plan.close();
                }
                _ if self.class_ahead() => self.class_element(Some(class))?,
                _ => self.component_clause(class)?,
            }
        }
    }

    /// `parameter Real a = 1, b(unit="m");`: a group holding one node per
    /// declaration.
    fn component_clause(&mut self, class: usize) -> Result<(), ModelicaError> {
        self.open(
            NodeType::GROUP,
            vec![text("clause", ModelicaClause::Component.name())],
        )?;
        let (mut causality, mut variability, mut flow) = (None, None, None);
        loop {
            match self.word(0) {
                "flow" => flow = Some(FlowPrefix::Flow),
                "stream" => flow = Some(FlowPrefix::Stream),
                "constant" => variability = Some(Variability::Constant),
                "discrete" => variability = Some(Variability::Discrete),
                "parameter" => {
                    variability = Some(Variability::Fixed);
                    causality = Some(Causality::Parameter);
                }
                "input" => causality = Some(Causality::Input),
                "output" => causality = Some(Causality::Output),
                word if ELEMENT_PREFIXES.contains(&word) => {}
                _ => break,
            }
            self.bump()?;
        }
        let type_name = self.name()?;
        self.plan.attribute(text("type", type_name.clone()));
        if self.peek_is("[") {
            self.bump()?;
            self.balanced(&["]"], false)?;
            self.expect("]")?;
        }
        loop {
            self.open(ModelNode::Component.node_type(), Vec::new())?;
            let (name_token, name) = self.ident()?;
            self.plan.attribute(text("name", name));
            let rest = self.balanced(&[",", ";"], false)?;
            let node = self.plan.close();
            self.declare(Some(class), name, Some(&type_name), name_token.start);
            self.components.push(ModelicaComponent {
                offset: name_token.start as u64,
                class: self.classes[class].name.clone(),
                name: name.to_string(),
                type_name: type_name.clone(),
                causality,
                variability,
                flow,
                unit: find_unit(self.source, &rest),
                variable: false,
                node: NodeId::new(node as u32),
            });
            if !self.peek_is(",") {
                break;
            }
            self.bump()?;
        }
        self.expect(";")?;
        self.plan.close();
        Ok(())
    }

    // --- Equations ---

    /// An equation or algorithm section and everything in it.
    fn section(&mut self, class: usize, initial: bool) -> Result<(), ModelicaError> {
        let keyword = if initial { self.word(1) } else { self.word(0) };
        let section = match (initial, keyword == "algorithm") {
            (false, false) => ModelicaSection::Equation,
            (false, true) => ModelicaSection::Algorithm,
            (true, false) => ModelicaSection::InitialEquation,
            (true, true) => ModelicaSection::InitialAlgorithm,
        };
        self.open(NodeType::BLOCK, vec![text("section", section.name())])?;
        if initial {
            self.bump()?;
        }
        self.bump()?;
        self.equations(class, section.is_algorithm())?;
        self.plan.close();
        Ok(())
    }

    /// Equations, or statements, up to the end of the list they are in.
    fn equations(&mut self, class: usize, algorithm: bool) -> Result<(), ModelicaError> {
        loop {
            if self.significant(0).is_none() {
                return Err(self.unexpected());
            }
            let word = self.word(0);
            if LIST_ENDS.contains(&word) || self.initial_section_ahead() {
                return Ok(());
            }
            let equation = ModelNode::Equation.node_type();
            match word {
                "connect" if !algorithm => self.connection(class)?,
                "when" => self.nested(
                    class,
                    algorithm,
                    ModelNode::Event.node_type(),
                    ModelicaNestedForm::When,
                )?,
                "if" => {
                    let node_type = if algorithm { NodeType::GROUP } else { equation };
                    self.nested(class, algorithm, node_type, ModelicaNestedForm::If)?;
                }
                "for" | "while" => {
                    let node_type = if algorithm { NodeType::LOOP } else { equation };
                    let form = if word == "for" {
                        ModelicaNestedForm::For
                    } else {
                        ModelicaNestedForm::While
                    };
                    self.nested(class, algorithm, node_type, form)?;
                }
                _ => {
                    let node_type = if !algorithm {
                        equation
                    } else if self.assignment_ahead() {
                        NodeType::ASSIGNMENT
                    } else {
                        NodeType::EXPRESSION_STATEMENT
                    };
                    self.open(node_type, Vec::new())?;
                    self.balanced(&[";"], false)?;
                    self.expect(";")?;
                    self.plan.close();
                }
            }
        }
    }

    /// Whether the statement ahead has `:=` outside brackets.
    fn assignment_ahead(&self) -> bool {
        let source = self.source;
        let mut depth = 0usize;
        for token in self.tokens[self.at..]
            .iter()
            .filter(|t| !t.kind.is_trivia())
        {
            if token.kind != ModelicaTokenKind::Symbol {
                continue;
            }
            match token.text(source) {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => depth = depth.saturating_sub(1),
                ":=" if depth == 0 => return true,
                ";" if depth == 0 => return false,
                _ => {}
            }
        }
        false
    }

    /// `if`, `when`, `for` or `while`: a header, the equations it governs,
    /// its other branches, and `end if;`.
    fn nested(
        &mut self,
        class: usize,
        algorithm: bool,
        node_type: NodeType,
        form: ModelicaNestedForm,
    ) -> Result<(), ModelicaError> {
        let keyword = form.keyword();
        let opener = form.opener();
        self.open(node_type, vec![text("form", keyword)])?;
        self.bump()?;
        self.balanced(&[opener], true)?;
        self.expect(opener)?;
        loop {
            self.equations(class, algorithm)?;
            match self.word(0) {
                "elseif" | "elsewhen" => {
                    self.bump()?;
                    self.balanced(&["then"], true)?;
                    self.expect("then")?;
                }
                "else" => {
                    self.bump()?;
                }
                "end" => {
                    self.bump()?;
                    self.expect(keyword)?;
                    break;
                }
                _ => return Err(self.unexpected()),
            }
        }
        self.balanced(&[";"], false)?;
        self.expect(";")?;
        self.plan.close();
        Ok(())
    }

    /// `connect(a.p, b.n) annotation(…);`
    fn connection(&mut self, class: usize) -> Result<(), ModelicaError> {
        self.open(ModelNode::Connection.node_type(), Vec::new())?;
        let offset = self.bump()?.start;
        self.expect("(")?;
        let from = self.balanced(&[","], false)?;
        self.expect(",")?;
        let to = self.balanced(&[")"], false)?;
        self.expect(")")?;
        self.balanced(&[";"], false)?;
        self.expect(";")?;
        let node = self.plan.close();
        let (from, to) = (joined(self.source, &from), joined(self.source, &to));
        self.plan.set(node, text("from", from.clone()));
        self.plan.set(node, text("to", to.clone()));
        self.connections.push((
            ModelicaConnection {
                offset: offset as u64,
                class: self.classes[class].name.clone(),
                from,
                to,
                node: NodeId::new(node as u32),
            },
            class,
        ));
        Ok(())
    }

    // --- After the read ---

    /// The class the file defines that `written` names from inside the
    /// class whose full name is `scope`: a name with a leading dot is
    /// looked up from the top, any other in `scope` and then in each class
    /// enclosing it, innermost first.
    fn lookup(&self, scope: &str, written: &str) -> Option<usize> {
        let find = |name: &str| self.classes.iter().position(|class| class.name == name);
        if let Some(absolute) = written.strip_prefix('.') {
            return find(absolute);
        }
        let mut scope = scope;
        loop {
            if scope.is_empty() {
                return find(written);
            }
            if let Some(found) = find(&format!("{scope}.{written}")) {
                return Some(found);
            }
            scope = scope.rsplit_once('.').map_or("", |(outer, _)| outer);
        }
    }

    /// Whether `written`, in the class named `scope`, is a predefined type
    /// or one the file defines, and the unit that type gives.
    fn resolve(&self, scope: &str, written: &str) -> (bool, Option<String>) {
        let (mut scope, mut name) = (scope.to_string(), written.to_string());
        for _ in 0..16 {
            if PREDEFINED.contains(&name.as_str()) {
                return (true, None);
            }
            let Some(class) = self.lookup(&scope, &name) else {
                return (false, None);
            };
            let full = &self.classes[class].name;
            let Some((unit, base)) = self.types.get(full) else {
                return (false, None);
            };
            if unit.is_some() || base.is_empty() {
                return (true, unit.clone());
            }
            // The base is named from the scope the type is defined in.
            scope = full
                .rsplit_once('.')
                .map_or("", |(outer, _)| outer)
                .to_string();
            name = base.clone();
        }
        (false, None)
    }

    /// The first part of a `connect` end that names nothing it could: a
    /// head no element of `class` declares, a class where a component
    /// belongs, or a member a connector this file defines does not have.
    /// Parts below a class this file does not define, or one that extends
    /// another or is expandable, are not checked.
    fn dangling(&self, class: usize, end: &str) -> bool {
        let mut owner = class;
        for part in segments(end) {
            let checkable = self.classes[owner].extends.is_empty()
                && self.classes[owner].restriction != ModelicaRestriction::ExpandableConnector;
            if !checkable {
                return false;
            }
            let type_name = match self.declared[owner].get(part) {
                None => return true,
                Some(None) => return true,
                Some(Some(type_name)) => type_name,
            };
            // A member's type is named from inside the class declaring it.
            match self.lookup(&self.classes[owner].name, type_name) {
                Some(found) if !self.types.contains_key(&self.classes[found].name) => {
                    owner = found;
                }
                _ => return false,
            }
        }
        false
    }

    fn finish(mut self) -> Result<ModelicaDocument, ModelicaError> {
        let mut components = std::mem::take(&mut self.components);
        for component in &mut components {
            let (variable, type_unit) = self.resolve(&component.class, &component.type_name);
            component.variable = variable;
            if component.unit.is_none() {
                component.unit = type_unit;
            }
            let index = component.node.index() as usize;
            if variable {
                self.plan.retype(index, ModelNode::Variable.node_type());
            }
            if let Some(unit) = &component.unit {
                self.plan.set(index, text("unit", unit.clone()));
                if let Some(code) = ucum(unit) {
                    self.plan.set(index, text("ucum", code));
                }
            }
            if let Some(causality) = component.causality {
                self.plan.set(index, text("causality", causality.name()));
            }
            if let Some(variability) = component.variability {
                self.plan
                    .set(index, text("variability", variability.name()));
            }
            if let Some(flow) = component.flow {
                self.plan.set(index, text("flow", flow.name()));
            }
        }
        let mut connections = Vec::new();
        for (connection, class) in std::mem::take(&mut self.connections) {
            for end in [&connection.from, &connection.to] {
                if self.dangling(class, end) {
                    self.issues.push(ModelIssue::DanglingReference {
                        offset: connection.offset,
                        reference: end.clone(),
                    });
                }
            }
            connections.push(connection);
        }
        self.issues.sort_by_key(ModelIssue::offset);
        let tree = self.plan.finish(self.source.len(), "code:modelica")?;
        Ok(ModelicaDocument {
            tree,
            within: self.within,
            classes: self.classes,
            components,
            connections,
            issues: self.issues,
        })
    }
}
