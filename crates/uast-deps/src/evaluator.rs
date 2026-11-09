use crate::syntax::{children, decode, decode_literal, field, parse, text};
use crate::{DepsValue, MAX_DEPTH};
use anyhow::{Context, Result, bail, ensure};
use std::collections::BTreeMap;
use tree_sitter::Node;

#[derive(Debug)]
pub(crate) struct Evaluator {
    pub(crate) remaining_bytes: usize,
    pub(crate) condition_depth: usize,
}

impl Evaluator {
    fn charge(&mut self, bytes: usize) -> Result<()> {
        self.remaining_bytes = self
            .remaining_bytes
            .checked_sub(bytes)
            .context("DEPS evaluation exceeds byte budget")?;
        Ok(())
    }

    fn expand(&mut self, value: &str, variables: &BTreeMap<String, DepsValue>) -> Result<String> {
        let mut out = String::new();
        let mut chars = value.chars().peekable();
        while let Some(ch) = chars.next() {
            if matches!(ch, '{' | '}') && chars.peek() == Some(&ch) {
                chars.next();
                out.push(ch);
            } else if ch == '{' {
                let mut name = String::new();
                loop {
                    let next = chars.next().context("unclosed variable template")?;
                    if next == '}' {
                        break;
                    }
                    ensure!(
                        next.is_ascii_alphanumeric() || next == '_',
                        "unsupported variable template access/format"
                    );
                    name.push(next);
                }
                let value = variables
                    .get(&name)
                    .with_context(|| format!("undefined variable {name}"))?;
                let value = match value {
                    DepsValue::Bool(value) => if *value { "True" } else { "False" }.to_owned(),
                    DepsValue::String(value) | DepsValue::Literal(value) => value.clone(),
                    _ => bail!("template variable must be a string or boolean: {name}"),
                };
                self.charge(value.len())?;
                out.push_str(&value);
            } else {
                ensure!(ch != '}', "unmatched closing template brace");
                out.push(ch);
            }
        }
        self.charge(out.len())?;
        Ok(out)
    }

    pub(crate) fn data(
        &mut self,
        node: Node<'_>,
        source: &str,
        variables: Option<&BTreeMap<String, DepsValue>>,
    ) -> Result<DepsValue> {
        let value = match node.kind() {
            "string" => {
                let value = decode(text(node, source))?;
                self.charge(value.len())?;
                DepsValue::String(if let Some(variables) = variables {
                    self.expand(&value, variables)?
                } else {
                    value
                })
            }
            "concatenated_string" => {
                let value = decode_literal(node, source)?;
                self.charge(value.len())?;
                DepsValue::String(if let Some(variables) = variables {
                    self.expand(&value, variables)?
                } else {
                    value
                })
            }
            "true" => DepsValue::Bool(true),
            "false" => DepsValue::Bool(false),
            "none" => DepsValue::Null,
            "integer" => DepsValue::Integer(
                text(node, source)
                    .parse()
                    .context("unsupported integer format")?,
            ),
            "list" | "tuple" => DepsValue::List(
                children(node)
                    .into_iter()
                    .map(|child| self.data(child, source, variables))
                    .collect::<Result<_>>()?,
            ),
            "dictionary" => {
                let mut values = BTreeMap::new();
                for pair in children(node) {
                    ensure!(pair.kind() == "pair", "dictionary expansion unsupported");
                    let key = self
                        .data(field(pair, "key")?, source, variables)?
                        .string()?
                        .to_owned();
                    let value = self.data(field(pair, "value")?, source, variables)?;
                    ensure!(
                        values.insert(key.clone(), value).is_none(),
                        "duplicate DEPS dictionary key: {key}"
                    );
                }
                DepsValue::Dict(values)
            }
            "parenthesized_expression" => self.data(
                *children(node).first().context("empty parentheses")?,
                source,
                variables,
            )?,
            "binary_operator" => {
                ensure!(
                    text(field(node, "operator")?, source) == "+",
                    "only string concatenation is supported in DEPS"
                );
                let left = self.data(field(node, "left")?, source, variables)?;
                let right = self.data(field(node, "right")?, source, variables)?;
                let value = format!("{}{}", left.string()?, right.string()?);
                self.charge(value.len())?;
                DepsValue::String(value)
            }
            "call" => {
                let function = field(node, "function")?;
                ensure!(
                    function.kind() == "identifier",
                    "DEPS attribute calls are forbidden"
                );
                let args = children(field(node, "arguments")?);
                ensure!(
                    args.len() == 1,
                    "DEPS calls need exactly one positional argument"
                );
                match text(function, source) {
                    "Str" => {
                        let value = decode_literal(args[0], source)?;
                        self.charge(value.len())?;
                        DepsValue::Literal(value)
                    }
                    "Var" => {
                        let arg = self.data(args[0], source, variables)?;
                        let name = arg.string()?;
                        if let Some(variables) = variables {
                            let value = variables
                                .get(name)
                                .with_context(|| format!("undefined Var({name})"))?;
                            if let DepsValue::String(value) | DepsValue::Literal(value) = value {
                                self.charge(value.len())?;
                            }
                            let value = value.clone();
                            match value {
                                DepsValue::String(value) | DepsValue::Literal(value) => {
                                    DepsValue::String(value)
                                }
                                value => value,
                            }
                        } else {
                            DepsValue::String(format!("{{{name}}}"))
                        }
                    }
                    name => bail!("DEPS function is forbidden: {name}"),
                }
            }
            kind => bail!(
                "unsupported DEPS expression {kind} at line {}",
                node.start_position().row + 1
            ),
        };
        Ok(value)
    }

    pub(crate) fn condition(
        &mut self,
        source: &str,
        variables: &BTreeMap<String, DepsValue>,
        referenced: &mut Vec<String>,
    ) -> Result<DepsValue> {
        ensure!(
            referenced.len() < MAX_DEPTH,
            "condition reference depth budget exceeded"
        );
        self.charge(source.len())?;
        let tree = parse(source)?;
        let nodes = children(tree.root_node());
        ensure!(
            nodes.len() == 1 && nodes[0].kind() == "expression_statement",
            "condition must be one expression"
        );
        let expressions = children(nodes[0]);
        ensure!(expressions.len() == 1, "condition must be one expression");
        self.condition_node(expressions[0], source, variables, referenced)
    }

    fn condition_node(
        &mut self,
        node: Node<'_>,
        source: &str,
        variables: &BTreeMap<String, DepsValue>,
        referenced: &mut Vec<String>,
    ) -> Result<DepsValue> {
        ensure!(
            self.condition_depth < MAX_DEPTH,
            "condition evaluation depth budget exceeded"
        );
        self.condition_depth += 1;
        let result = self.condition_node_inner(node, source, variables, referenced);
        self.condition_depth -= 1;
        result
    }

    fn condition_node_inner(
        &mut self,
        node: Node<'_>,
        source: &str,
        variables: &BTreeMap<String, DepsValue>,
        referenced: &mut Vec<String>,
    ) -> Result<DepsValue> {
        Ok(match node.kind() {
            "true" => DepsValue::Bool(true),
            "false" => DepsValue::Bool(false),
            "none" => DepsValue::Null,
            "string" | "concatenated_string" => DepsValue::String(decode_literal(node, source)?),
            "identifier" => {
                let name = text(node, source);
                ensure!(
                    !referenced.iter().any(|value| value == name),
                    "cyclic condition variable: {name}"
                );
                match variables.get(name) {
                    Some(DepsValue::String(value)) => {
                        referenced.push(name.to_owned());
                        let result = self.condition(value, variables, referenced);
                        referenced.pop();
                        result?
                    }
                    Some(DepsValue::Literal(value)) => {
                        self.charge(value.len())?;
                        DepsValue::Literal(value.clone())
                    }
                    Some(value) => value.clone(),
                    None => DepsValue::String(name.into()),
                }
            }
            "parenthesized_expression" => {
                self.condition_node(children(node)[0], source, variables, referenced)?
            }
            "boolean_operator" => {
                let left = self
                    .condition_node(field(node, "left")?, source, variables, referenced)?
                    .boolean()?;
                let right = self
                    .condition_node(field(node, "right")?, source, variables, referenced)?
                    .boolean()?;
                DepsValue::Bool(match text(field(node, "operator")?, source) {
                    "and" => left && right,
                    "or" => left || right,
                    _ => bail!("unsupported boolean operator"),
                })
            }
            "not_operator" => DepsValue::Bool(
                !self
                    .condition_node(field(node, "argument")?, source, variables, referenced)?
                    .boolean()?,
            ),
            "comparison_operator" => {
                // `children` yields named nodes only, so the operator tokens (which are
                // unnamed) never overlap the operands. Comments are extras and are skipped.
                let mut cursor = node.walk();
                let operators: Vec<&str> = node
                    .children(&mut cursor)
                    .filter(|child| !child.is_named() && !child.is_extra())
                    .map(|child| text(child, source))
                    .collect();
                let operands: Vec<Node> = children(node)
                    .into_iter()
                    .filter(|child| child.is_named())
                    .collect();
                ensure!(
                    operands.len() == 2 && operators.len() == 1,
                    "condition needs exactly one comparison"
                );
                let left = self.condition_node(operands[0], source, variables, referenced)?;
                let operator = operators[0];
                let right = if operator == "in" && operands[1].kind() == "tuple" {
                    DepsValue::List(
                        children(operands[1])
                            .into_iter()
                            .map(|child| self.condition_node(child, source, variables, referenced))
                            .collect::<Result<_>>()?,
                    )
                } else {
                    self.condition_node(operands[1], source, variables, referenced)?
                };
                DepsValue::Bool(match operator {
                    "==" => condition_eq(&left, &right),
                    "!=" => !condition_eq(&left, &right),
                    "in" => match right {
                        DepsValue::List(values) => {
                            values.iter().any(|right| condition_eq(&left, right))
                        }
                        DepsValue::String(right) => right.contains(left.string()?),
                        _ => bail!("invalid membership operand"),
                    },
                    _ => bail!("unsupported condition comparison: {operator}"),
                })
            }
            kind => bail!("unsupported condition expression: {kind}"),
        })
    }
}

fn condition_eq(left: &DepsValue, right: &DepsValue) -> bool {
    match (left, right) {
        (
            DepsValue::String(a) | DepsValue::Literal(a),
            DepsValue::String(b) | DepsValue::Literal(b),
        ) => a == b,
        _ => left == right,
    }
}
