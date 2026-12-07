//! The state of reading one formula's meaning, and the reading itself.

use uast_core::{
    AttributeKey, AttributeName, AttributeValue, MathNode, MathVariant, NodeId, NodeType, Rational,
    TableKind, Tree,
};

use super::{
    ADDITION, CONJUNCTION, Connective, EQUIVALENCE, IMPLICATION, JUXTAPOSITION, MULTIPLICATION,
    Operand, POSTFIX, RELATION, SEPARATOR, Term, TermParser, approach_of, big_symbol,
    binding_clause, combine, combining, connective, decimal, derivative, first_variable,
    function_symbol, infix, inverse_function, is_closing, is_integral, is_minus_one, is_opening,
    limit_symbol, operand, quantified, relation, symbol_of_operator, variable,
};
use crate::{
    Ambiguity, Conventions, MathExpression, MathExpressionKind, MathSymbol, Reading, Variable,
};

/// MathML's explicit function application, U+2061.
const APPLICATION: &str = "\u{2061}";

/// The state of reading one formula's meaning.
pub(super) struct Lowering<'a> {
    pub(super) tree: &'a Tree,
    pub(super) conventions: &'a Conventions,
    pub(super) ambiguities: Vec<Ambiguity>,
    /// The variables bound by the binders around the expression being read.
    pub(super) bound: Vec<String>,
    /// The style of the `Styled` group being read, if any.
    pub(super) style: Option<MathVariant>,
}

impl Lowering<'_> {
    // ----- reading the layout -----

    fn kind(&self, id: NodeId) -> Option<MathNode> {
        MathNode::from_type(self.tree.node(id).node_type)
    }

    fn text(&self, id: NodeId, key: impl AttributeName) -> Option<&str> {
        self.tree
            .node(id)
            .attribute(key)
            .and_then(AttributeValue::as_text)
    }

    fn value(&self, id: NodeId) -> &str {
        self.text(id, "value").unwrap_or("")
    }

    fn variant(&self, id: NodeId) -> Option<MathVariant> {
        self.text(id, "variant").and_then(MathVariant::from_name)
    }

    fn integer(&self, id: NodeId, key: &str) -> Option<i64> {
        match self.tree.node(id).attribute(key) {
            Some(AttributeValue::Integer(value)) => Some(*value),
            _ => None,
        }
    }

    /// The children that carry meaning: not tokens, not space.
    fn operands(&self, id: NodeId) -> Vec<NodeId> {
        self.tree
            .node(id)
            .children
            .iter()
            .copied()
            .filter(|&child| {
                let node_type = self.tree.node(child).node_type;
                node_type != NodeType::TOKEN && self.kind(child) != Some(MathNode::Space)
            })
            .collect()
    }

    /// The structural children, space included, as the arity rules count them.
    fn structural(&self, id: NodeId) -> Vec<NodeId> {
        self.tree
            .node(id)
            .children
            .iter()
            .copied()
            .filter(|&child| self.tree.node(child).node_type != NodeType::TOKEN)
            .collect()
    }

    /// The items of a node read as a row: a `Row`'s children, or the node itself.
    fn row_items(&self, id: NodeId) -> Vec<NodeId> {
        match self.kind(id) {
            Some(MathNode::Row | MathNode::Formula | MathNode::TableCell) => self.operands(id),
            _ => vec![id],
        }
    }

    fn is_operator(&self, id: NodeId, values: &[&str]) -> bool {
        self.kind(id) == Some(MathNode::Operator) && values.contains(&self.value(id))
    }

    fn is_identifier(&self, id: NodeId, value: &str) -> bool {
        self.kind(id) == Some(MathNode::Identifier) && self.value(id) == value
    }

    /// The base and scripts of a `Script` or `UnderOver`: (base, under or sub,
    /// over or sup).
    fn scripts(&self, id: NodeId) -> (Option<NodeId>, Option<NodeId>, Option<NodeId>) {
        let children = self.structural(id);
        let base_index = self.integer(id, "base").unwrap_or(0) as usize;
        let base = children.get(base_index).copied();
        let scripts: Vec<NodeId> = children
            .iter()
            .enumerate()
            .filter(|&(index, _)| index != base_index)
            .map(|(_, &child)| child)
            .collect();
        let position = self.text(id, AttributeKey::Position).unwrap_or("");
        let (low, high) = match (position, scripts.as_slice()) {
            ("sub" | "under", [low]) => (Some(*low), None),
            ("sup" | "over", [high]) => (None, Some(*high)),
            ("subsup" | "underover", [low, high]) => (Some(*low), Some(*high)),
            ("supsub" | "overunder", [high, low]) => (Some(*low), Some(*high)),
            _ => (None, None),
        };
        (base, low, high)
    }

    // ----- nodes -----

    pub(super) fn node(&mut self, id: NodeId) -> MathExpression {
        if self.tree.node(id).node_type == NodeType::ERROR {
            let message = self
                .text(id, AttributeKey::Message)
                .unwrap_or("unreadable layout");
            return MathExpression::error(message).at(id);
        }
        let Some(kind) = self.kind(id) else {
            return MathExpression::error("not a math node").at(id);
        };
        let expression = match kind {
            MathNode::Formula | MathNode::Row | MathNode::TableCell => {
                let items = self.operands(id);
                self.row(&items)
            }
            MathNode::Styled => match self.operands(id).first() {
                Some(&child) => {
                    // The style is on every letter inside that has none of
                    // its own.
                    let outer = self.style;
                    self.style = self.variant(id).or(outer);
                    let expression = self.node(child);
                    self.style = outer;
                    expression
                }
                None => MathExpression::error("empty style"),
            },
            MathNode::Identifier => self.identifier(id),
            MathNode::Number => self.number(id),
            MathNode::Operator => self.operator_alone(id),
            MathNode::Text => {
                MathExpression::new(MathExpressionKind::Text(self.value(id).to_string()), None)
            }
            MathNode::Space => MathExpression::error("space has no meaning"),
            MathNode::Fraction => self.fraction(id),
            MathNode::Radical => self.radical(id),
            MathNode::Script => self.script(id),
            MathNode::UnderOver => self.under_over(id),
            MathNode::Fenced => self.fenced(id).0,
            MathNode::Table => self.table(id),
            MathNode::Prescript => self.multiscript(id),
            MathNode::TableRow => {
                MathExpression::error(format!("{} has no meaning on its own", kind.name()))
            }
        };
        if expression.source().is_some() {
            expression
        } else {
            expression.at(id)
        }
    }

    fn identifier(&mut self, id: NodeId) -> MathExpression {
        let value = self.value(id).to_string();
        let variant = self.variant(id).or(self.style);
        if variant == Some(MathVariant::DoubleStruck) {
            let set = match value.as_str() {
                "N" => Some(MathSymbol::Naturals),
                "Z" => Some(MathSymbol::Integers),
                "Q" => Some(MathSymbol::Rationals),
                "R" => Some(MathSymbol::Reals),
                "C" => Some(MathSymbol::Complexes),
                "P" => Some(MathSymbol::Primes),
                _ => None,
            };
            if let Some(set) = set {
                return MathExpression::symbol(set);
            }
        }
        let upright = variant == Some(MathVariant::Normal);
        let free = !self.bound.contains(&value);
        match value.as_str() {
            "π" => return MathExpression::symbol(MathSymbol::Pi),
            "∞" => return MathExpression::symbol(MathSymbol::Infinity),
            "∅" => return MathExpression::symbol(MathSymbol::EmptySet),
            "∂" => return MathExpression::symbol(MathSymbol::Partial),
            "∇" => return MathExpression::symbol(MathSymbol::Gradient),
            "ⅇ" => return MathExpression::symbol(MathSymbol::E),
            "ⅈ" | "ⅉ" => return MathExpression::symbol(MathSymbol::I),
            "e" if upright && free => return MathExpression::symbol(MathSymbol::E),
            "i" if upright && free => return MathExpression::symbol(MathSymbol::I),
            "i" if free && self.conventions.imaginary_unit() => {
                self.choose(id, Reading::ImaginaryUnit, Reading::Variable);
                return MathExpression::symbol(MathSymbol::I);
            }
            _ => {}
        }
        if let Some(symbol) = function_symbol(&value) {
            return MathExpression::symbol(symbol);
        }
        MathExpression::variable(variable(&value, variant))
    }

    fn number(&self, id: NodeId) -> MathExpression {
        let value = self.value(id);
        match decimal(value) {
            Some(number) => MathExpression::number(number),
            None => MathExpression::error(format!("the numeral {value} is too large to be exact")),
        }
    }

    fn operator_alone(&self, id: NodeId) -> MathExpression {
        let value = self.value(id);
        match symbol_of_operator(value) {
            Some(symbol) => MathExpression::symbol(symbol),
            None => MathExpression::error(format!("the operator {value:?} alone")),
        }
    }

    fn fraction(&mut self, id: NodeId) -> MathExpression {
        let operands = self.structural(id);
        let [numerator, denominator] = operands[..] else {
            return MathExpression::error("a fraction without two operands");
        };
        if self.tree.node(id).attribute("line") == Some(&AttributeValue::Flag(false)) {
            let top = self.node(numerator);
            let bottom = self.node(denominator);
            return MathExpression::apply(MathSymbol::Binomial, vec![top, bottom]);
        }
        if let Some(Term::Derivative {
            variable,
            order,
            partial,
            of: Some(of),
            ..
        }) = self.derivative(id)
        {
            return derivative(variable, order, partial, of);
        }
        let top = self.node(numerator);
        let bottom = self.node(denominator);
        MathExpression::apply(MathSymbol::Divide, vec![top, bottom])
    }

    /// `d/dx`, `dy/dx`, `d²y/dx²`, `∂f/∂x` as a derivative term.
    fn derivative(&mut self, id: NodeId) -> Option<Term> {
        let operands = self.structural(id);
        let [numerator, denominator] = operands[..] else {
            return None;
        };
        let top = self.row_items(numerator);
        let bottom = self.row_items(denominator);
        // The numerator starts with `d` or `∂`, maybe raised to an order.
        let (marker, order) = match top.first().copied() {
            Some(first) if self.kind(first) == Some(MathNode::Script) => {
                let (base, _, high) = self.scripts(first);
                let order = high
                    .filter(|&high| self.kind(high) == Some(MathNode::Number))
                    .and_then(|high| self.value(high).parse::<u32>().ok())?;
                (base?, order)
            }
            Some(first) => (first, 1),
            None => return None,
        };
        let partial = self.is_identifier(marker, "∂") || self.is_operator(marker, &["∂"]);
        if !partial && !self.is_identifier(marker, "d") {
            return None;
        }
        // The denominator is the same marker and then the variable, maybe
        // raised to the same order.
        let [d, x] = bottom[..] else {
            return None;
        };
        let same_marker = if partial {
            self.is_identifier(d, "∂") || self.is_operator(d, &["∂"])
        } else {
            self.is_identifier(d, "d")
        };
        if !same_marker {
            return None;
        }
        // `dx³` must raise the variable to the numerator's order, and a
        // first derivative's variable is not raised at all.
        let variable_node = if self.kind(x) == Some(MathNode::Script) {
            let (base, low, high) = self.scripts(x);
            let raised = high
                .filter(|&high| self.kind(high) == Some(MathNode::Number))
                .and_then(|high| self.value(high).parse::<u32>().ok());
            if low.is_some() || raised != Some(order) || order == 1 {
                return None;
            }
            base?
        } else if order == 1 {
            x
        } else {
            return None;
        };
        if self.kind(variable_node) != Some(MathNode::Identifier) {
            return None;
        }
        let with_respect_to = variable(self.value(variable_node), self.variant(variable_node));
        let of = match &top[1..] {
            [] => None,
            rest => Some(self.row(rest)),
        };
        Some(Term::Derivative {
            variable: with_respect_to,
            order,
            partial,
            of,
            node: id,
        })
    }

    fn radical(&mut self, id: NodeId) -> MathExpression {
        let operands = self.structural(id);
        match (operands.len(), self.integer(id, "index")) {
            (1, _) => {
                let radicand = self.node(operands[0]);
                MathExpression::apply(
                    MathSymbol::Root,
                    vec![radicand, MathExpression::number(Rational::from_integer(2))],
                )
            }
            (2, Some(index)) if index == 0 || index == 1 => {
                let index = index as usize;
                let degree = self.node(operands[index]);
                let radicand = self.node(operands[1 - index]);
                MathExpression::apply(MathSymbol::Root, vec![radicand, degree])
            }
            _ => MathExpression::error("a root whose index cannot be told from its radicand"),
        }
    }

    fn script(&mut self, id: NodeId) -> MathExpression {
        let (Some(base), low, high) = self.scripts(id) else {
            return MathExpression::error("a script without a base");
        };
        let mut expression = match low {
            Some(low) => self.subscripted(base, low),
            None => self.node(base),
        };
        if let Some(high) = high {
            expression = self.superscripted(id, base, expression, high);
        }
        expression
    }

    /// A base with pairs of scripts after it and, past the `prescripts`
    /// count, before it. One pair after and none before reads as a base with
    /// a subscript and a superscript; tensor indices and prescripts have no
    /// reading yet.
    fn multiscript(&mut self, id: NodeId) -> MathExpression {
        let children = self.structural(id);
        let before = self.integer(id, "prescripts").unwrap_or(0) as usize;
        let Some((&base, scripts)) = children.split_first() else {
            return MathExpression::error("a script without a base");
        };
        let present = |lowering: &Self, script: NodeId| {
            (lowering.kind(script) != Some(MathNode::Row)
                || !lowering.structural(script).is_empty())
            .then_some(script)
        };
        if before != 0 || scripts.len() != 2 {
            return MathExpression::error("tensor indices and prescripts have no reading yet");
        }
        let (low, high) = (present(self, scripts[0]), present(self, scripts[1]));
        let mut expression = match low {
            Some(low) => self.subscripted(base, low),
            None => self.node(base),
        };
        if let Some(high) = high {
            expression = self.superscripted(id, base, expression, high);
        }
        expression
    }

    /// A base with a subscript: a variable's name when the subscript is a
    /// numeral (`x₁`), and an index otherwise (`aₙ`).
    fn subscripted(&mut self, base: NodeId, low: NodeId) -> MathExpression {
        if self.kind(base) == Some(MathNode::Identifier)
            && self.kind(low) == Some(MathNode::Number)
            && function_symbol(self.value(base)).is_none()
        {
            let name = format!("{}_{}", self.value(base), self.value(low));
            return MathExpression::variable(variable(&name, self.variant(base))).at(base);
        }
        let base_expression = self.node(base);
        // `a_{ij}`: letters side by side in a subscript are separate indices.
        let parts = if self.kind(low) == Some(MathNode::Row) {
            self.operands(low)
        } else {
            Vec::new()
        };
        let separate = parts.len() > 1
            && parts.iter().all(|&part| {
                self.kind(part) == Some(MathNode::Identifier)
                    && self.value(part).chars().count() == 1
            });
        let mut arguments = vec![base_expression];
        if separate {
            arguments.extend(parts.into_iter().map(|part| self.node(part)));
        } else {
            arguments.push(self.node(low));
        }
        MathExpression::apply(MathSymbol::Index, arguments)
    }

    /// A base raised: a power, or a prime, transpose, conjugate or inverse.
    fn superscripted(
        &mut self,
        id: NodeId,
        base: NodeId,
        base_expression: MathExpression,
        high: NodeId,
    ) -> MathExpression {
        let primes = match self.value(high) {
            "′" => 1,
            "″" => 2,
            "‴" => 3,
            "⁗" => 4,
            _ => 0,
        };
        if primes > 0 && self.kind(high) == Some(MathNode::Operator) {
            let mut expression = base_expression;
            for _ in 0..primes {
                expression = MathExpression::apply(MathSymbol::Diff, vec![expression]);
            }
            return expression;
        }
        if self.is_identifier(high, "T") || self.is_operator(high, &["⊤"]) {
            self.choose(id, Reading::Transpose, Reading::Power);
            return MathExpression::apply(MathSymbol::Transpose, vec![base_expression]);
        }
        if self.is_operator(high, &["∗", "*", "†"]) {
            return MathExpression::apply(MathSymbol::Conjugate, vec![base_expression]);
        }
        let exponent = self.node(high);
        let names_function = base_expression
            .as_variable()
            .is_some_and(|variable| self.conventions.is_function(variable.name()));
        if names_function && is_minus_one(&exponent) {
            self.choose(id, Reading::Inverse, Reading::Power);
            return MathExpression::apply(MathSymbol::Inverse, vec![base_expression]);
        }
        let euler = base_expression
            .as_variable()
            .is_some_and(|variable| variable.name() == "e")
            && self.kind(base) == Some(MathNode::Identifier)
            && !self.bound.iter().any(|name| name == "e")
            && self.conventions.eulers_number();
        let base_expression = if euler {
            self.choose(base, Reading::EulersNumber, Reading::Variable);
            MathExpression::symbol(MathSymbol::E).at(base)
        } else {
            base_expression
        };
        MathExpression::apply(MathSymbol::Power, vec![base_expression, exponent])
    }

    fn under_over(&mut self, id: NodeId) -> MathExpression {
        let (Some(base), low, high) = self.scripts(id) else {
            return MathExpression::error("limits without a base");
        };
        let accent = self.tree.node(id).attribute("accent") == Some(&AttributeValue::Flag(true));
        if accent && self.kind(base) == Some(MathNode::Identifier) {
            // An accented letter is its own variable: x̂ is not x.
            let mark = low.or(high).map(|mark| combining(self.value(mark)));
            if let Some(Some(mark)) = mark {
                let name = format!("{}{mark}", self.value(base));
                return MathExpression::variable(variable(&name, self.variant(base)));
            }
        }
        if let Some(term @ Term::Big { .. }) = self.big(id) {
            // Limits on a big operator with nothing after it to bind.
            let mut terms = vec![term];
            return self.parse(&mut terms);
        }
        // A label over or under something annotates it.
        self.node(base)
    }

    /// The meaning of a fenced group, and its elements when it is in
    /// parentheses (so it can be a function's arguments).
    fn fenced(&mut self, id: NodeId) -> (MathExpression, Option<Vec<MathExpression>>) {
        let children = self.structural(id);
        let [open, row, close] = children[..] else {
            return (MathExpression::error("a fence without its parts"), None);
        };
        let open_value = self.value(open).to_string();
        let close_value = self.value(close).to_string();
        let inner = self.operands(row);
        self.brackets(id, &open_value, &close_value, &inner)
    }

    /// The meaning of the items between two brackets, and their elements
    /// when the brackets are parentheses (so they can be a function's
    /// arguments). `id` is where a choice between readings is recorded.
    fn brackets(
        &mut self,
        id: NodeId,
        open_value: &str,
        close_value: &str,
        inner: &[NodeId],
    ) -> (MathExpression, Option<Vec<MathExpression>>) {
        // A table inside fences is a matrix, a determinant, or cases.
        if let [only] = inner[..]
            && self.kind(only) == Some(MathNode::Table)
        {
            let table = self.table(only);
            let expression = match (open_value, close_value) {
                ("|", "|") => MathExpression::apply(MathSymbol::Determinant, vec![table]),
                _ => table,
            };
            return (expression, None);
        }
        if open_value == "{"
            && let Some(set) = self.set_builder(inner)
        {
            return (set, None);
        }
        let elements = self.elements(inner);
        let count = elements.len();
        let expression = match (open_value, close_value) {
            ("(", ")") if count == 1 => elements[0].clone(),
            ("(", ")") if count == 2 => {
                self.choose(id, Reading::Tuple, Reading::Interval);
                MathExpression::apply(MathSymbol::List, elements.clone())
            }
            ("(", ")") => MathExpression::apply(MathSymbol::List, elements.clone()),
            ("[", "]") if count == 2 => {
                self.choose(id, Reading::Interval, Reading::Tuple);
                MathExpression::apply(MathSymbol::IntervalCc, elements.clone())
            }
            ("[", "]") if count == 1 => elements[0].clone(),
            ("[", "]") => MathExpression::apply(MathSymbol::List, elements.clone()),
            ("(", "]") if count == 2 => {
                MathExpression::apply(MathSymbol::IntervalOc, elements.clone())
            }
            ("[", ")") if count == 2 => {
                MathExpression::apply(MathSymbol::IntervalCo, elements.clone())
            }
            ("]", "[") if count == 2 => {
                MathExpression::apply(MathSymbol::IntervalOo, elements.clone())
            }
            ("{", "}") if count == 0 => MathExpression::symbol(MathSymbol::EmptySet),
            ("{", "}") => MathExpression::apply(MathSymbol::Set, elements.clone()),
            ("|", "|") if count == 1 => {
                let element = elements[0].clone();
                let is_set_name = element
                    .as_variable()
                    .is_some_and(|variable| variable.name().chars().all(char::is_uppercase));
                if is_set_name {
                    self.choose(id, Reading::Cardinality, Reading::AbsoluteValue);
                    MathExpression::apply(MathSymbol::Size, vec![element])
                } else {
                    MathExpression::apply(MathSymbol::Abs, vec![element])
                }
            }
            ("‖", "‖") if count == 1 => {
                MathExpression::apply(MathSymbol::Norm, elements.clone())
            }
            ("⌊", "⌋") if count == 1 => {
                MathExpression::apply(MathSymbol::Floor, elements.clone())
            }
            ("⌈", "⌉") if count == 1 => {
                MathExpression::apply(MathSymbol::Ceiling, elements.clone())
            }
            ("⟨", "⟩") => MathExpression::apply(MathSymbol::InnerProduct, elements.clone()),
            ("", "") if count == 1 => elements[0].clone(),
            _ => MathExpression::error(format!(
                "brackets {open_value}…{close_value} around {count} elements"
            )),
        };
        let arguments = (open_value == "(" && close_value == ")").then_some(elements);
        (expression, arguments)
    }

    /// The elements of a bracket's content, separated by commas and semicolons.
    fn elements(&mut self, items: &[NodeId]) -> Vec<MathExpression> {
        let mut elements = Vec::new();
        let mut current = Vec::new();
        for &item in items {
            if self.is_operator(item, &[",", ";"]) {
                elements.push(self.row(&current));
                current.clear();
            } else {
                current.push(item);
            }
        }
        if !current.is_empty() || !elements.is_empty() {
            elements.push(self.row(&current));
        }
        elements
    }

    /// `{x ∈ S ∣ P}`, `{x : P}`, `{x | P}`: the elements of a set that satisfy
    /// a predicate.
    fn set_builder(&mut self, items: &[NodeId]) -> Option<MathExpression> {
        let split = items
            .iter()
            .position(|&item| self.is_operator(item, &["|", "∣", ":"]))?;
        if split == 0 {
            return None;
        }
        let clause = self.row(&items[..split]);
        let (variable, domain) = binding_clause(&clause)?;
        self.bound.push(variable.name().to_string());
        let predicate = self.row(&items[split + 1..]);
        self.bound.pop();
        let lambda = MathExpression::bind(MathSymbol::Lambda, vec![variable], predicate);
        let mut arguments = Vec::new();
        if let Some(domain) = domain {
            arguments.push(domain);
        }
        arguments.push(lambda);
        Some(MathExpression::apply(MathSymbol::SuchThat, arguments))
    }

    fn table(&mut self, id: NodeId) -> MathExpression {
        // A child that is not a row (an `Error` the reader put in its place)
        // leaves the table without a meaning.
        if let Some(error) = self
            .structural(id)
            .into_iter()
            .find(|&row| self.tree.node(row).node_type == NodeType::ERROR)
        {
            return self.node(error);
        }
        let kind = self.text(id, "kind").and_then(TableKind::from_name);
        let rows: Vec<Vec<NodeId>> = self
            .structural(id)
            .into_iter()
            .map(|row| self.structural(row))
            .collect();
        match kind {
            Some(TableKind::Matrix | TableKind::Array) | None => {
                let rows = rows
                    .iter()
                    .map(|cells| {
                        let cells = cells.iter().map(|&cell| self.node(cell)).collect();
                        MathExpression::apply(MathSymbol::MatrixRow, cells)
                    })
                    .collect();
                MathExpression::apply(MathSymbol::Matrix, rows)
            }
            Some(TableKind::Cases) => {
                let pieces = rows.iter().map(|cells| self.piece(cells)).collect();
                MathExpression::apply(MathSymbol::Piecewise, pieces)
            }
            Some(TableKind::Aligned) => {
                // A row that starts with a relation continues the one above it:
                // `a &= b \\ &= c` is the chain `a = b = c`.
                let mut statements: Vec<Vec<NodeId>> = Vec::new();
                for cells in &rows {
                    let items: Vec<NodeId> =
                        cells.iter().flat_map(|&cell| self.operands(cell)).collect();
                    if items.is_empty() {
                        continue;
                    }
                    let continues = self.kind(items[0]) == Some(MathNode::Operator)
                        && relation(self.value(items[0])).is_some();
                    match statements.last_mut() {
                        Some(last) if continues => last.extend(items),
                        _ => statements.push(items),
                    }
                }
                let mut expressions: Vec<MathExpression> =
                    statements.iter().map(|items| self.row(items)).collect();
                if expressions.len() == 1 {
                    expressions.remove(0)
                } else {
                    MathExpression::apply(MathSymbol::Equations, expressions)
                }
            }
        }
    }

    /// One row of `cases`: a value and the condition it holds under.
    fn piece(&mut self, cells: &[NodeId]) -> MathExpression {
        let value = match cells.first() {
            Some(&cell) => self.node(cell),
            None => return MathExpression::error("an empty case"),
        };
        let mut condition: Vec<NodeId> = cells[1..]
            .iter()
            .flat_map(|&cell| self.operands(cell))
            .collect();
        // Words before the condition are prose, not part of it.
        while let Some(&first) = condition.first() {
            let word = self.kind(first) == Some(MathNode::Text) || self.is_operator(first, &[","]);
            if !word {
                break;
            }
            let text = self.value(first).trim().to_lowercase();
            if matches!(text.as_str(), "otherwise" | "else" | "sonst") {
                return MathExpression::apply(MathSymbol::Otherwise, vec![value]);
            }
            condition.remove(0);
        }
        if condition.is_empty() {
            return MathExpression::apply(MathSymbol::Otherwise, vec![value]);
        }
        let condition = self.row(&condition);
        MathExpression::apply(MathSymbol::Piece, vec![value, condition])
    }

    /// Parentheses read as a function's arguments are neither a tuple nor an
    /// interval, so the choice between those is not a choice.
    fn as_arguments(&mut self, group: NodeId) {
        self.ambiguities.retain(|ambiguity| {
            ambiguity.node() != Some(group)
                || !matches!(ambiguity.chosen(), Reading::Tuple | Reading::Interval)
        });
    }

    fn choose(&mut self, id: NodeId, chosen: Reading, rejected: Reading) {
        self.ambiguities
            .push(Ambiguity::new(Some(id), chosen, vec![rejected]));
    }

    /// A binder's body with `name` bound in it. Terms are read before the
    /// binder that governs them, so a letter the conventions took for a
    /// constant (`e`, `i`) is read again now that it names the bound variable,
    /// and the choice recorded for it is dropped.
    fn rebind(&mut self, expression: MathExpression, name: &str) -> MathExpression {
        let source = expression.source();
        let kind = match expression.kind() {
            MathExpressionKind::Symbol(MathSymbol::E | MathSymbol::I) => {
                return match source {
                    Some(id)
                        if self.kind(id) == Some(MathNode::Identifier)
                            && self.value(id) == name =>
                    {
                        self.ambiguities
                            .retain(|ambiguity| ambiguity.node() != Some(id));
                        self.node(id)
                    }
                    _ => expression,
                };
            }
            MathExpressionKind::Apply { head, arguments } => MathExpressionKind::Apply {
                head: Box::new(self.rebind((**head).clone(), name)),
                arguments: arguments
                    .clone()
                    .into_iter()
                    .map(|argument| self.rebind(argument, name))
                    .collect(),
            },
            MathExpressionKind::Bind {
                binder,
                variables,
                body,
            } if !variables.iter().any(|variable| variable.name() == name) => {
                MathExpressionKind::Bind {
                    binder: *binder,
                    variables: variables.clone(),
                    body: Box::new(self.rebind((**body).clone(), name)),
                }
            }
            _ => return expression,
        };
        MathExpression::new(kind, source)
    }

    // ----- rows -----

    fn row(&mut self, items: &[NodeId]) -> MathExpression {
        let mut terms = self.terms(items);
        if terms.is_empty() {
            return MathExpression::error("nothing to read");
        }
        self.parse(&mut terms)
    }

    /// The terms of a row.
    fn terms(&mut self, items: &[NodeId]) -> Vec<Term> {
        let mut terms = Vec::new();
        let mut integral_open = false;
        let mut index = 0;
        while index < items.len() {
            let id = items[index];
            index += 1;
            let kind = self.kind(id);
            if kind == Some(MathNode::Operator)
                && let Some(close) = self.partner(items, index - 1, &terms)
            {
                let open_value = self.value(id).to_string();
                let closing = items[close];
                let close_value = self.bracket_value(closing).unwrap_or_default().to_string();
                let (mut expression, mut arguments) =
                    self.brackets(id, &open_value, &close_value, &items[index..close]);
                expression = expression.at(id);
                if self.kind(closing) == Some(MathNode::Script) {
                    // The scripts on the closing bracket are on the group.
                    let (base, low, high) = self.scripts(closing);
                    if let Some(low) = low {
                        let index = self.node(low);
                        expression =
                            MathExpression::apply(MathSymbol::Index, vec![expression, index]);
                    }
                    if let (Some(base), Some(high)) = (base, high) {
                        expression = self.superscripted(closing, base, expression, high);
                    }
                    arguments = None;
                }
                terms.push(operand(expression, id, arguments));
                index = close + 1;
                continue;
            }
            match kind {
                Some(MathNode::Operator) => {
                    let mut value = self.value(id).to_string();
                    // MathML's invisible operators say what print leaves to
                    // juxtaposition: function application applies what is
                    // before it (a function name needs no telling), and the
                    // others are the operators they hide.
                    match value.as_str() {
                        "\u{2061}" if matches!(terms.last(), Some(Term::Function { .. })) => {
                            continue;
                        }
                        "\u{2062}" => value = "⋅".into(),
                        "\u{2063}" => value = ",".into(),
                        "\u{2064}" => value = "+".into(),
                        _ => {}
                    }
                    if value == ":"
                        && items
                            .get(index)
                            .is_some_and(|&next| self.is_operator(next, &["="]))
                    {
                        value = "≔".into();
                        index += 1;
                    }
                    match big_symbol(&value) {
                        Some(symbol) => {
                            integral_open |= is_integral(symbol);
                            terms.push(Term::Big {
                                symbol,
                                under: None,
                                over: None,
                                node: id,
                            });
                        }
                        None => terms.push(Term::Operator { value, node: id }),
                    }
                }
                Some(MathNode::Text) => {
                    let text = self.value(id).trim().to_lowercase();
                    if connective(&text).is_some() {
                        terms.push(Term::Operator {
                            value: text,
                            node: id,
                        });
                    } else {
                        let expression = self.node(id);
                        terms.push(operand(expression, id, None));
                    }
                }
                Some(MathNode::Script | MathNode::UnderOver)
                    if let Some(term) = self.big(id).or_else(|| self.function_with_scripts(id)) =>
                {
                    if let Term::Big { symbol, .. } = &term {
                        integral_open |= is_integral(*symbol);
                    }
                    terms.push(term);
                }
                Some(MathNode::Identifier) if self.names_function(id) => {
                    let head = self.function_head(id);
                    terms.push(Term::Function {
                        head,
                        power: None,
                        inverse: false,
                        base: None,
                        node: id,
                    });
                }
                Some(MathNode::Identifier)
                    if integral_open
                        && self.value(id) == "d"
                        && items
                            .get(index)
                            .is_some_and(|&next| self.kind(next) == Some(MathNode::Identifier)) =>
                {
                    let next = items[index];
                    index += 1;
                    terms.push(Term::Differential {
                        variable: variable(self.value(next), self.variant(next)),
                        node: next,
                    });
                }
                Some(MathNode::Fraction) if let Some(term) = self.derivative(id) => match term {
                    Term::Derivative {
                        variable,
                        order,
                        partial,
                        of: Some(of),
                        ..
                    } => {
                        let expression = derivative(variable, order, partial, of).at(id);
                        terms.push(operand(expression, id, None));
                    }
                    term => terms.push(term),
                },
                Some(MathNode::Fenced) => {
                    let (expression, arguments) = self.fenced(id);
                    terms.push(operand(expression.at(id), id, arguments));
                }
                _ => {
                    let expression = self.node(id);
                    terms.push(operand(expression, id, None));
                }
            }
        }
        terms
    }

    /// Where the bracket opened by the operator at `start` of a row closes,
    /// when it is an opening bracket and its partner is in the same row.
    /// A `|` or `‖` opens only where an operand is expected, and closes at
    /// the next one outside other brackets.
    /// The bracket an item is: an operator, or the operator a script is on
    /// (`)` in `(x+1)^2`, where TeX puts the script on the bracket).
    fn bracket_value(&self, item: NodeId) -> Option<&str> {
        match self.kind(item)? {
            MathNode::Operator => Some(self.value(item)),
            MathNode::Script => {
                let (base, _, _) = self.scripts(item);
                let base = base?;
                (self.kind(base)? == MathNode::Operator).then(|| self.value(base))
            }
            _ => None,
        }
    }

    fn partner(&self, items: &[NodeId], start: usize, terms: &[Term]) -> Option<usize> {
        let open = self.value(items[start]);
        let symmetric = matches!(open, "|" | "‖");
        if symmetric {
            let expects_operand = match terms.last() {
                None => true,
                Some(Term::Operator { value, .. }) => value != "!",
                Some(Term::Big { .. } | Term::Function { .. } | Term::Derivative { .. }) => true,
                Some(Term::Operand(_) | Term::Differential { .. }) => false,
            };
            if !expects_operand {
                return None;
            }
        } else if !is_opening(open) {
            return None;
        }
        let mut depth = 0usize;
        // Bars opened inside this one, as in `|a - |b||`.
        let mut nested = 0usize;
        for (offset, &item) in items[start + 1..].iter().enumerate() {
            let Some(value) = self.bracket_value(item) else {
                continue;
            };
            if symmetric && depth == 0 && value == open {
                let previous = items[start + offset];
                let opens = previous != items[start]
                    && self.kind(previous) == Some(MathNode::Operator)
                    && !is_closing(self.value(previous))
                    && !matches!(self.value(previous), "!" | "|" | "‖");
                if opens {
                    nested += 1;
                } else if nested > 0 {
                    nested -= 1;
                } else {
                    return Some(start + 1 + offset);
                }
                continue;
            }
            if !symmetric && depth == 0 && is_closing(value) {
                return Some(start + 1 + offset);
            }
            if is_opening(value) {
                depth += 1;
            } else if is_closing(value) {
                depth = depth.checked_sub(1)?;
            }
        }
        None
    }

    /// Whether an identifier names a function: a known one, or one the
    /// conventions name.
    fn names_function(&self, id: NodeId) -> bool {
        let value = self.value(id);
        function_symbol(value).is_some() || self.conventions.is_function(value)
    }

    fn function_head(&self, id: NodeId) -> MathExpression {
        let value = self.value(id);
        match function_symbol(value) {
            Some(symbol) => MathExpression::symbol(symbol).at(id),
            None => MathExpression::variable(variable(value, self.variant(id))).at(id),
        }
    }

    /// A big operator with its limits, when `id` is one.
    fn big(&mut self, id: NodeId) -> Option<Term> {
        let accent = self.tree.node(id).attribute("accent") == Some(&AttributeValue::Flag(true));
        if accent {
            return None;
        }
        let (base, low, high) = self.scripts(id);
        let base = base?;
        let symbol = match self.kind(base) {
            Some(MathNode::Operator) => big_symbol(self.value(base))?,
            Some(MathNode::Identifier) => limit_symbol(self.value(base))?,
            _ => return None,
        };
        Some(Term::Big {
            symbol,
            under: low,
            over: high,
            node: id,
        })
    }

    /// A function name with scripts: `sin²`, `sin⁻¹`, `log₂`, `f′`.
    fn function_with_scripts(&mut self, id: NodeId) -> Option<Term> {
        if self.kind(id) != Some(MathNode::Script) {
            return None;
        }
        let (base, low, high) = self.scripts(id);
        let base = base?;
        if self.kind(base) != Some(MathNode::Identifier) || !self.names_function(base) {
            return None;
        }
        let mut head = self.function_head(base);
        let mut power = None;
        let mut inverse = false;
        if let Some(high) = high {
            let primes = match self.value(high) {
                "′" => 1,
                "″" => 2,
                "‴" => 3,
                _ => 0,
            };
            if primes > 0 && self.kind(high) == Some(MathNode::Operator) {
                for _ in 0..primes {
                    head = MathExpression::apply(MathSymbol::Diff, vec![head]);
                }
            } else {
                let exponent = self.node(high);
                if is_minus_one(&exponent) {
                    self.choose(id, Reading::Inverse, Reading::Power);
                    inverse = true;
                } else {
                    power = Some(exponent);
                }
            }
        }
        let base_of_logarithm = low.map(|low| self.node(low));
        Some(Term::Function {
            head,
            power,
            inverse,
            base: base_of_logarithm,
            node: id,
        })
    }

    // ----- parsing terms by precedence -----

    fn parse(&mut self, terms: &mut Vec<Term>) -> MathExpression {
        terms.reverse();
        let mut parser = TermParser {
            terms: std::mem::take(terms),
            in_argument: false,
        };
        let mut statements = Vec::new();
        loop {
            if parser.terms.is_empty() {
                break;
            }
            let before = parser.terms.len();
            let expression = self.expression(&mut parser, SEPARATOR + 1);
            statements.push(expression);
            // A separator ends one statement; anything else left over is read
            // as the next one.
            if let Some(Term::Operator { value, .. }) = parser.terms.last()
                && connective(value) == Some(Connective::Separator)
            {
                parser.terms.pop();
            }
            if parser.terms.len() == before {
                parser.terms.pop();
                statements.push(MathExpression::error(
                    "an operator with nothing to apply to",
                ));
            }
        }
        match statements.len() {
            0 => MathExpression::error("nothing to read"),
            1 => statements.remove(0),
            _ => MathExpression::apply(MathSymbol::List, statements),
        }
    }

    fn expression(&mut self, parser: &mut TermParser, minimum: u8) -> MathExpression {
        let mut left = self.prefix(parser);
        while let Some(next) = parser.terms.last() {
            match next {
                Term::Operator { value, node } => {
                    let value = value.clone();
                    let node = *node;
                    if let Some(symbol) = relation(&value) {
                        if RELATION < minimum {
                            break;
                        }
                        left = self.chain(parser, left, symbol);
                        continue;
                    }
                    if value == APPLICATION {
                        if JUXTAPOSITION < minimum {
                            break;
                        }
                        parser.terms.pop();
                        left = self.applied(parser, left, node);
                        continue;
                    }
                    if value == "!" {
                        if POSTFIX < minimum {
                            break;
                        }
                        parser.terms.pop();
                        left = MathExpression::apply(MathSymbol::Factorial, vec![left]).at(node);
                        continue;
                    }
                    let Some((power, symbol)) = infix(&value) else {
                        break;
                    };
                    if power < minimum {
                        break;
                    }
                    parser.terms.pop();
                    // Right-associative implication; everything else left.
                    let right_power = if power == IMPLICATION {
                        power
                    } else {
                        power + 1
                    };
                    let right = self.expression(parser, right_power);
                    left = combine(symbol, left, right);
                }
                Term::Differential { .. } => break,
                Term::Function { .. } if parser.in_argument => break,
                _ => {
                    // Juxtaposition: a product, or a function applied.
                    if JUXTAPOSITION < minimum {
                        break;
                    }
                    if let Some(applied) = self.application(parser, &left) {
                        left = applied;
                        continue;
                    }
                    let right = self.expression(parser, JUXTAPOSITION + 1);
                    left = combine(MathSymbol::Times, left, right);
                }
            }
        }
        left
    }

    /// `left` applied to what follows an explicit function application
    /// (U+2061): a group's elements are its arguments, and anything else is
    /// the one argument. The layout says it is an application, so there is no
    /// choice to record.
    fn applied(
        &mut self,
        parser: &mut TermParser,
        left: MathExpression,
        node: NodeId,
    ) -> MathExpression {
        if let Some(Term::Operand(Operand {
            arguments: Some(arguments),
            node: group,
            ..
        })) = parser.terms.last()
        {
            let arguments = arguments.clone();
            let group = *group;
            parser.terms.pop();
            self.as_arguments(group);
            return MathExpression::apply_to(left, arguments);
        }
        if parser.terms.is_empty() {
            return MathExpression::error("a function application with no argument").at(node);
        }
        let argument = self.expression(parser, JUXTAPOSITION + 1);
        MathExpression::apply_to(left, vec![argument])
    }

    /// `f(x, y)` where `f` names a function: the application, recorded as a
    /// choice over the product whenever the name is a single letter.
    fn application(
        &mut self,
        parser: &mut TermParser,
        left: &MathExpression,
    ) -> Option<MathExpression> {
        let Some(Term::Operand(Operand {
            arguments: Some(arguments),
            node,
            ..
        })) = parser.terms.last()
        else {
            return None;
        };
        let name = left.as_variable()?.name().to_string();
        let node = *node;
        let arguments = arguments.clone();
        if self.conventions.is_function(&name) {
            parser.terms.pop();
            self.as_arguments(node);
            self.choose(node, Reading::Application, Reading::Multiplication);
            return Some(MathExpression::apply_to(left.clone(), arguments));
        }
        self.choose(node, Reading::Multiplication, Reading::Application);
        None
    }

    /// A chain of relations from `left`: `a < b ≤ c` is `a < b ∧ b ≤ c`.
    fn chain(
        &mut self,
        parser: &mut TermParser,
        left: MathExpression,
        first: MathSymbol,
    ) -> MathExpression {
        let mut links = Vec::new();
        let mut current = left;
        let mut symbol = first;
        loop {
            parser.terms.pop();
            let right = self.expression(parser, RELATION + 1);
            links.push(MathExpression::apply(symbol, vec![current, right.clone()]));
            current = right;
            match parser.terms.last() {
                Some(Term::Operator { value, .. }) if let Some(next) = relation(value) => {
                    symbol = next;
                }
                _ => break,
            }
        }
        if links.len() == 1 {
            links.remove(0)
        } else {
            MathExpression::apply(MathSymbol::And, links)
        }
    }

    fn prefix(&mut self, parser: &mut TermParser) -> MathExpression {
        let Some(term) = parser.terms.pop() else {
            return MathExpression::error("missing operand");
        };
        match term {
            Term::Operand(operand) => operand.expression,
            Term::Operator { value, node } => {
                if parser.terms.is_empty() || is_closing(&value) {
                    return match symbol_of_operator(&value) {
                        Some(symbol) => MathExpression::symbol(symbol).at(node),
                        None => {
                            MathExpression::error(format!("the operator {value:?} alone")).at(node)
                        }
                    };
                }
                match value.as_str() {
                    "-" | "−" => {
                        let operand = self.expression(parser, MULTIPLICATION);
                        MathExpression::apply(MathSymbol::UnaryMinus, vec![operand]).at(node)
                    }
                    "+" => self.expression(parser, MULTIPLICATION),
                    "±" | "∓" => {
                        let operand = self.expression(parser, MULTIPLICATION);
                        let symbol = if value == "±" {
                            MathSymbol::PlusMinus
                        } else {
                            MathSymbol::MinusPlus
                        };
                        MathExpression::apply(symbol, vec![operand]).at(node)
                    }
                    "¬" | "not" => {
                        let operand = self.expression(parser, RELATION);
                        MathExpression::apply(MathSymbol::Not, vec![operand]).at(node)
                    }
                    "∀" | "∃" | "∄" => self.quantifier(parser, &value, node),
                    "∇" => {
                        let operand = self.expression(parser, JUXTAPOSITION + 1);
                        MathExpression::apply(MathSymbol::Gradient, vec![operand]).at(node)
                    }
                    _ => match symbol_of_operator(&value) {
                        Some(symbol) => MathExpression::symbol(symbol).at(node),
                        None => MathExpression::error(format!(
                            "the operator {value:?} has no left operand"
                        ))
                        .at(node),
                    },
                }
            }
            Term::Big {
                symbol,
                under,
                over,
                node,
            } => self.big_expression(parser, symbol, under, over, node),
            Term::Function {
                head,
                power,
                inverse,
                base,
                node,
            } => {
                let mut applied = match parser.terms.last() {
                    Some(Term::Operand(Operand {
                        arguments: Some(arguments),
                        node: group,
                        ..
                    })) => {
                        let arguments = arguments.clone();
                        let group = *group;
                        parser.terms.pop();
                        self.as_arguments(group);
                        Some(arguments)
                    }
                    Some(Term::Operand(_) | Term::Function { .. } | Term::Derivative { .. }) => {
                        let saved = parser.in_argument;
                        parser.in_argument = true;
                        let argument = self.expression(parser, JUXTAPOSITION);
                        parser.in_argument = saved;
                        Some(vec![argument])
                    }
                    _ => None,
                };
                let head = if inverse {
                    match head.head_symbol().and_then(inverse_function) {
                        Some(symbol) if head.arguments().is_empty() => {
                            MathExpression::symbol(symbol)
                        }
                        _ => MathExpression::apply(MathSymbol::Inverse, vec![head]),
                    }
                } else {
                    head
                };
                let mut expression = match applied.take() {
                    // `det` before bars that already say determinant.
                    Some(arguments)
                        if head.head_symbol() == Some(MathSymbol::Determinant)
                            && head.arguments().is_empty()
                            && arguments.len() == 1
                            && arguments[0].head_symbol() == Some(MathSymbol::Determinant) =>
                    {
                        arguments[0].clone()
                    }
                    Some(mut arguments) => {
                        if let Some(base) = base {
                            arguments.insert(0, base);
                        }
                        MathExpression::apply_to(head, arguments)
                    }
                    None => head,
                };
                if let Some(power) = power {
                    expression = MathExpression::apply(MathSymbol::Power, vec![expression, power]);
                }
                expression.at(node)
            }
            Term::Differential { variable, node } => {
                // A differential with no integral before it is a product `d x`.
                MathExpression::apply(
                    MathSymbol::Times,
                    vec![
                        MathExpression::variable(Variable::new("d")),
                        MathExpression::variable(variable),
                    ],
                )
                .at(node)
            }
            Term::Derivative {
                variable,
                order,
                partial,
                node,
                ..
            } => {
                self.bound.push(variable.name().to_string());
                let body = if parser.terms.is_empty() {
                    MathExpression::error("a derivative of nothing")
                } else {
                    let body = self.expression(parser, MULTIPLICATION);
                    self.rebind(body, variable.name())
                };
                self.bound.pop();
                derivative(variable, order, partial, body).at(node)
            }
        }
    }

    /// `∀x ∈ S: P`, `∃δ > 0 …`: the variable, its condition, and the body.
    fn quantifier(&mut self, parser: &mut TermParser, value: &str, node: NodeId) -> MathExpression {
        // `∀x \, P`: a lone variable followed by another operand is the
        // variable, and what follows is the body.
        let count = parser.terms.len();
        let lone = count >= 2
            && matches!(
                &parser.terms[count - 1],
                Term::Operand(Operand { expression, .. }) if expression.as_variable().is_some()
            )
            && matches!(
                parser.terms[count - 2],
                Term::Operand(_)
                    | Term::Function { .. }
                    | Term::Big { .. }
                    | Term::Derivative { .. }
            );
        let clause = if lone && let Some(Term::Operand(operand)) = parser.terms.pop() {
            operand.expression
        } else {
            self.expression(parser, CONJUNCTION + 1)
        };
        let Some((variable, condition)) = quantified(&clause) else {
            return MathExpression::error("a quantifier without a variable").at(node);
        };
        if let Some(Term::Operator { value, .. }) = parser.terms.last()
            && matches!(
                value.as_str(),
                "," | ":" | "." | "|" | "∣" | "such that" | "s.t."
            )
        {
            parser.terms.pop();
        }
        self.bound.push(variable.name().to_string());
        let body = if parser.terms.is_empty() {
            None
        } else {
            let body = self.expression(parser, EQUIVALENCE);
            Some(self.rebind(body, variable.name()))
        };
        self.bound.pop();
        let (binder, joined) = match value {
            "∀" => (MathSymbol::Forall, MathSymbol::Implies),
            _ => (MathSymbol::Exists, MathSymbol::And),
        };
        let body = match (condition, body) {
            (Some(condition), Some(body)) => MathExpression::apply(joined, vec![condition, body]),
            (Some(condition), None) => condition,
            (None, Some(body)) => body,
            (None, None) => MathExpression::symbol(MathSymbol::True),
        };
        let bound = MathExpression::bind(binder, vec![variable], body);
        if value == "∄" {
            MathExpression::apply(MathSymbol::Not, vec![bound]).at(node)
        } else {
            bound.at(node)
        }
    }

    /// A big operator applied to the body after it.
    /// How many integrals an integral sign writes: two for `∬`, three for `∭`.
    fn integral_count(&self, node: NodeId) -> usize {
        let sign = match self.kind(node) {
            Some(MathNode::Script | MathNode::UnderOver) => {
                let base_index = self.integer(node, "base").unwrap_or(0) as usize;
                self.operands(node).get(base_index).copied().unwrap_or(node)
            }
            _ => node,
        };
        match self.value(sign) {
            "∬" | "∯" => 2,
            "∭" | "∰" => 3,
            "⨌" => 4,
            _ => 1,
        }
    }

    fn big_expression(
        &mut self,
        parser: &mut TermParser,
        symbol: MathSymbol,
        under: Option<NodeId>,
        over: Option<NodeId>,
        node: NodeId,
    ) -> MathExpression {
        let lower = under.map(|under| self.node(under));
        let upper = over.map(|over| self.node(over));
        if is_integral(symbol) {
            let body = if parser.terms.is_empty() {
                MathExpression::error("an integral of nothing")
            } else {
                self.expression(parser, ADDITION)
            };
            // `∬` and `∭` integrate over as many variables as they have signs,
            // each named by one differential.
            let mut variables = Vec::new();
            while variables.len() < self.integral_count(node)
                && let Some(Term::Differential { variable, .. }) = parser.terms.last()
            {
                variables.push(variable.clone());
                parser.terms.pop();
            }
            let integrand = if variables.is_empty() {
                body
            } else {
                // The body was read before the variables were known to be
                // bound, so what it took for a constant is read again.
                let mut body = body;
                for variable in &variables {
                    self.bound.push(variable.name().to_string());
                    body = self.rebind(body, variable.name());
                }
                self.bound.truncate(self.bound.len() - variables.len());
                MathExpression::bind(MathSymbol::Lambda, variables, body)
            };
            return match (lower, upper) {
                (Some(lower), Some(upper)) => MathExpression::apply(
                    MathSymbol::DefInt,
                    vec![
                        MathExpression::apply(MathSymbol::IntervalCc, vec![lower, upper]),
                        integrand,
                    ],
                ),
                (Some(domain), None) => {
                    MathExpression::apply(MathSymbol::DefInt, vec![domain, integrand])
                }
                _ => MathExpression::apply(MathSymbol::Int, vec![integrand]),
            }
            .at(node);
        }
        // The variable and domain the limits name.
        let (variable, domain, approach) = match (&lower, &upper) {
            (Some(lower), _) if symbol == MathSymbol::Limit => match lower.head_symbol() {
                Some(MathSymbol::Arrow) if lower.arguments().len() == 2 => {
                    let variable = lower.arguments()[0].as_variable().cloned();
                    let (point, approach) = approach_of(&lower.arguments()[1]);
                    (variable, Some(point), Some(approach))
                }
                _ => (None, None, None),
            },
            (Some(lower), upper) => match lower.head_symbol() {
                Some(MathSymbol::Eq) if lower.arguments().len() == 2 => {
                    let variable = lower.arguments()[0].as_variable().cloned();
                    let start = lower.arguments()[1].clone();
                    let end = upper
                        .clone()
                        .unwrap_or_else(|| MathExpression::symbol(MathSymbol::Infinity));
                    let domain =
                        MathExpression::apply(MathSymbol::IntegerInterval, vec![start, end]);
                    (variable, Some(domain), None)
                }
                Some(MathSymbol::In) if lower.arguments().len() == 2 => (
                    lower.arguments()[0].as_variable().cloned(),
                    Some(lower.arguments()[1].clone()),
                    None,
                ),
                _ => match lower.as_variable() {
                    Some(variable) => (Some(variable.clone()), None, None),
                    None => {
                        // A condition: the domain is what satisfies it.
                        let variable = first_variable(lower);
                        let domain = variable.as_ref().map(|variable| {
                            MathExpression::apply(
                                MathSymbol::SuchThat,
                                vec![MathExpression::bind(
                                    MathSymbol::Lambda,
                                    vec![variable.clone()],
                                    lower.clone(),
                                )],
                            )
                        });
                        (variable, domain, None)
                    }
                },
            },
            _ => (None, None, None),
        };
        if let Some(variable) = &variable {
            self.bound.push(variable.name().to_string());
        }
        let body = if parser.terms.is_empty() {
            MathExpression::error("a big operator with nothing to apply to")
        } else {
            let body = self.expression(parser, MULTIPLICATION);
            match &variable {
                Some(variable) => self.rebind(body, variable.name()),
                None => body,
            }
        };
        if variable.is_some() {
            self.bound.pop();
        }
        let body = match variable {
            Some(variable) => MathExpression::bind(MathSymbol::Lambda, vec![variable], body),
            None => body,
        };
        let mut arguments = Vec::new();
        if let Some(domain) = domain {
            arguments.push(domain);
        }
        if let Some(approach) = approach {
            arguments.push(MathExpression::symbol(approach));
        }
        arguments.push(body);
        MathExpression::apply(symbol, arguments).at(node)
    }
}
