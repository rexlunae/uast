//! Reads Modelica tokens into the model dialect.

use std::collections::{HashMap, HashSet};

use uast_core::{Causality, ModelNode, NodeId, NodeType, TokenKind, Unit, Variability};

use crate::modelica_lexer::lex;
use crate::modelica_plan::{ModelicaPlan, flag, text};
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

/// The first `unit = "…"` directly inside the first parentheses.
fn find_unit(source: &str, tokens: &[Nested]) -> Option<String> {
    tokens.windows(3).find_map(|window| {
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
    /// The names each class's elements declare, by class index.
    declared: Vec<HashSet<String>>,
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
        let mut depth = 0usize;
        let mut ifs = 0usize;
        let mut out = Vec::new();
        loop {
            let token = self.significant(0).ok_or_else(|| self.unexpected())?;
            let word = self.word(0);
            if depth == 0 {
                if count_ifs && matches!(word, "if" | "elseif") {
                    ifs += 1;
                } else if count_ifs && word == "then" && ifs > 0 {
                    ifs -= 1;
                    self.bump()?;
                    out.push((token, depth));
                    continue;
                } else if stops.contains(&word) {
                    return Ok(out);
                }
            }
            if token.kind == ModelicaTokenKind::Ident && word == "annotation" {
                self.annotation()?;
                continue;
            }
            let at = match (token.kind, word) {
                (ModelicaTokenKind::Symbol, "(" | "[" | "{") => {
                    depth += 1;
                    depth - 1
                }
                (ModelicaTokenKind::Symbol, ")" | "]" | "}") => {
                    depth = depth.checked_sub(1).ok_or_else(|| self.unexpected())?;
                    depth
                }
                _ => depth,
            };
            self.bump()?;
            out.push((token, at));
        }
    }

    /// `annotation(…)`, as a decorator whose one child is the modification.
    fn annotation(&mut self) -> Result<(), ModelicaError> {
        self.open(NodeType::DECORATOR, Vec::new())?;
        self.expect("annotation")?;
        self.open(NodeType::GROUP, vec![text("clause", "modification")])?;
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
            self.open(NodeType::GROUP, vec![text("clause", "within")])?;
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

    /// Notes a name an element of `class` declares, and a second declaration of it.
    fn declare(&mut self, class: Option<usize>, name: &str, offset: usize) {
        let Some(class) = class else {
            return;
        };
        if !self.declared[class].insert(name.to_string()) {
            self.issues.push(ModelIssue::DuplicateId {
                offset: offset as u64,
                id: name.to_string(),
            });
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
        self.declare(owner, name, name_token.start);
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
        self.declared.push(HashSet::new());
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
                    let section = self.word(0);
                    self.open(NodeType::BLOCK, vec![text("section", section)])?;
                    self.bump()?;
                    self.elements(class)?;
                    self.plan.close();
                }
                "equation" | "algorithm" => self.section(class, false)?,
                "initial" if self.initial_section_ahead() => self.section(class, true)?,
                "external" => {
                    self.open(NodeType::BLOCK, vec![text("section", "external")])?;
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
                    self.open(NodeType::GROUP, vec![text("clause", "import")])?;
                    self.bump()?;
                    self.balanced(&[";"], false)?;
                    self.expect(";")?;
                    self.plan.close();
                }
                "extends" => {
                    self.open(NodeType::GROUP, vec![text("clause", "extends")])?;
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
        self.open(NodeType::GROUP, vec![text("clause", "component")])?;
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
            self.declare(Some(class), name, name_token.start);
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
        let name = if initial {
            format!("initial {keyword}")
        } else {
            keyword.to_string()
        };
        self.open(NodeType::BLOCK, vec![text("section", name)])?;
        if initial {
            self.bump()?;
        }
        self.bump()?;
        self.equations(class, keyword == "algorithm")?;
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
                "when" => self.nested(class, algorithm, ModelNode::Event.node_type(), "then")?,
                "if" => {
                    let node_type = if algorithm { NodeType::GROUP } else { equation };
                    self.nested(class, algorithm, node_type, "then")?;
                }
                "for" | "while" => {
                    let node_type = if algorithm { NodeType::LOOP } else { equation };
                    self.nested(class, algorithm, node_type, "loop")?;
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
        opener: &str,
    ) -> Result<(), ModelicaError> {
        let keyword = self.word(0);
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

    /// The `type` class the file defines that `written`, in `class`, names.
    fn local_type(&self, written: &str) -> Option<&(Option<String>, String)> {
        let suffix = format!(".{written}");
        self.types
            .iter()
            .filter(|(name, _)| *name == written || name.ends_with(&suffix))
            .min_by_key(|(name, _)| name.len())
            .map(|(_, entry)| entry)
    }

    /// Whether `written` is a predefined type or one the file defines, and
    /// the unit that type gives.
    fn resolve(&self, written: &str) -> (bool, Option<String>) {
        let mut name = written;
        for _ in 0..16 {
            if PREDEFINED.contains(&name) {
                return (true, None);
            }
            let Some((unit, base)) = self.local_type(name) else {
                return (false, None);
            };
            if unit.is_some() || base.is_empty() {
                return (true, unit.clone());
            }
            name = base;
        }
        (false, None)
    }

    fn finish(mut self) -> Result<ModelicaDocument, ModelicaError> {
        let mut components = std::mem::take(&mut self.components);
        for component in &mut components {
            let (variable, type_unit) = self.resolve(&component.type_name);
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
            // A class that extends another may connect what it inherits,
            // which this file need not declare.
            if self.classes[class].extends.is_empty() {
                for end in [&connection.from, &connection.to] {
                    let head = end.split(['.', '[']).next().unwrap_or_default();
                    if !self.declared[class].contains(head) {
                        self.issues.push(ModelIssue::DanglingReference {
                            offset: connection.offset,
                            reference: end.clone(),
                        });
                    }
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
