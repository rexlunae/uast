use super::AbnfIssue;
use super::combinator::Combinator;
use super::core_rules::is_core;
use super::element::Element;
use super::numeric::Numeric;
use super::rule::Rule;
use std::collections::HashMap;
use std::ops::Range;
use uast_core::{AttributeValue, NodeId, NodeType, Span, TokenKind, TreeBuilder, TreeError};

/// Writes parsed rules into a tree, resolving each reference to the name
/// of the rule it means and noting what the rule list gets wrong.
pub(super) struct Emitter {
    pub(super) builder: TreeBuilder,
    /// Each rule's defining name node, by its name in lowercase: rule names
    /// are case-insensitive.
    defined: HashMap<String, NodeId>,
    pub(super) issues: Vec<AbnfIssue>,
}

impl Emitter {
    pub(super) fn new() -> Self {
        Self {
            builder: TreeBuilder::new(),
            defined: HashMap::new(),
            issues: Vec::new(),
        }
    }

    /// The rule list as a `Module` over `len` bytes, each rule an
    /// `Assignment` holding the comments written inside it, and the other
    /// comments the module's own.
    pub(super) fn module(
        &mut self,
        rules: &[Rule],
        comments: &[Range<usize>],
        len: usize,
    ) -> Result<NodeId, TreeError> {
        // Names first, so a reference to a rule defined further on can
        // point at it.
        let mut names = Vec::with_capacity(rules.len());
        for rule in rules {
            let name = self
                .builder
                .push_leaf(NodeType::NAME, span(&rule.name_span), Vec::new())?;
            names.push(name);
            let key = rule.name.to_ascii_lowercase();
            let offset = rule.name_span.start;
            match (rule.incremental, self.defined.contains_key(&key)) {
                (false, false) => {
                    self.defined.insert(key, name);
                }
                (false, true) => self.issues.push(AbnfIssue::Redefined {
                    name: rule.name.clone(),
                    offset,
                }),
                (true, false) => self.issues.push(AbnfIssue::IncrementalBeforeDefinition {
                    name: rule.name.clone(),
                    offset,
                }),
                (true, true) => {}
            }
        }
        let mut children = Vec::with_capacity(rules.len());
        let mut comments = comments.iter().peekable();
        for (rule, name) in rules.iter().zip(names) {
            while let Some(comment) = comments.next_if(|comment| comment.start < rule.span.start) {
                children.push(self.comment(comment)?);
            }
            let elements = self.element(&rule.elements)?;
            let mut parts = vec![name, elements];
            while let Some(comment) = comments.next_if(|comment| comment.end <= rule.span.end) {
                parts.push(self.comment(comment)?);
            }
            let mut attributes =
                vec![("name".to_string(), AttributeValue::Text(rule.name.clone()))];
            if rule.incremental {
                attributes.push(("incremental".to_string(), AttributeValue::Flag(true)));
            }
            children.push(self.builder.push(
                NodeType::ASSIGNMENT,
                span(&rule.span),
                attributes,
                &parts,
            )?);
        }
        for comment in comments {
            children.push(self.comment(comment)?);
        }
        self.builder
            .push(NodeType::MODULE, span(&(0..len)), Vec::new(), &children)
    }

    fn comment(&mut self, range: &Range<usize>) -> Result<NodeId, TreeError> {
        self.builder.push_leaf(
            NodeType::TOKEN,
            span(range),
            vec![(
                "kind".to_string(),
                AttributeValue::Text(TokenKind::Comment.as_str().into()),
            )],
        )
    }

    fn element(&mut self, element: &Element) -> Result<NodeId, TreeError> {
        let at = span(&element.span());
        match element {
            Element::Combined {
                combinator, parts, ..
            } => {
                let mut children = Vec::with_capacity(parts.len());
                for part in parts {
                    children.push(self.element(part)?);
                }
                self.builder.push(
                    NodeType::GROUP,
                    at,
                    vec![text("combinator", combinator.name())],
                    &children,
                )
            }
            Element::Repetition {
                min, max, inner, ..
            } => {
                let inner = self.element(inner)?;
                let mut attributes = vec![integer("min", *min)];
                if let Some(max) = max {
                    attributes.push(integer("max", *max));
                }
                self.builder.push(NodeType::LOOP, at, attributes, &[inner])
            }
            Element::Group { inner, .. } => {
                let inner = self.element(inner)?;
                self.builder.push(NodeType::GROUP, at, Vec::new(), &[inner])
            }
            Element::Reference { name, span } => {
                let attribute = if let Some(&rule) = self.defined.get(&name.to_ascii_lowercase()) {
                    ("rule".to_string(), AttributeValue::NodeRef(rule))
                } else if is_core(name) {
                    ("core".to_string(), AttributeValue::Flag(true))
                } else {
                    self.issues.push(AbnfIssue::Undefined {
                        name: name.clone(),
                        offset: span.start,
                    });
                    ("undefined".to_string(), AttributeValue::Flag(true))
                };
                self.builder.push_leaf(NodeType::NAME, at, vec![attribute])
            }
            Element::Text { case_sensitive, .. } => self.builder.push_leaf(
                NodeType::STRING,
                at,
                vec![(
                    "case_sensitive".to_string(),
                    AttributeValue::Flag(*case_sensitive),
                )],
            ),
            Element::Number { radix, value, .. } => {
                let radix = integer("radix", *radix);
                match value {
                    Numeric::Range { first, last } => self.builder.push_leaf(
                        NodeType::LITERAL,
                        at,
                        vec![radix, integer("first", *first), integer("last", *last)],
                    ),
                    Numeric::Values(values) if values.len() == 1 => self.builder.push_leaf(
                        NodeType::LITERAL,
                        at,
                        vec![radix, integer("value", values[0].0)],
                    ),
                    // `%d13.10` is `%d13 %d10`: a concatenation of values.
                    Numeric::Values(values) => {
                        let mut children = Vec::with_capacity(values.len());
                        for (value, range) in values {
                            children.push(self.builder.push_leaf(
                                NodeType::LITERAL,
                                span(range),
                                vec![radix.clone(), integer("value", *value)],
                            )?);
                        }
                        let combinator = text("combinator", Combinator::Concatenation.name());
                        self.builder
                            .push(NodeType::GROUP, at, vec![combinator], &children)
                    }
                }
            }
            Element::Prose { .. } => self.builder.push_leaf(
                NodeType::LITERAL,
                at,
                vec![("prose".to_string(), AttributeValue::Flag(true))],
            ),
        }
    }
}

fn span(range: &Range<usize>) -> Span {
    Span::new(range.start as u64, range.end as u64).unwrap_or(Span::EMPTY)
}

fn text(key: &str, value: &str) -> (String, AttributeValue) {
    (key.to_string(), AttributeValue::Text(value.to_string()))
}

fn integer(key: &str, value: u32) -> (String, AttributeValue) {
    (key.to_string(), AttributeValue::Integer(i64::from(value)))
}
