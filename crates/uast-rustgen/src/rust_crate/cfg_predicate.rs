use super::Syntax as S;

/// A `cfg` predicate: `key = "value"`, `all(...)` or `any(...)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CfgPredicate {
    Pair { key: &'static str, value: String },
    All(Vec<CfgPredicate>),
    Any(Vec<CfgPredicate>),
}

impl CfgPredicate {
    /// `all(...)` of `parts`, or the one part alone.
    pub fn all(mut parts: Vec<CfgPredicate>) -> Self {
        if parts.len() == 1 {
            parts.remove(0)
        } else {
            Self::All(parts)
        }
    }

    /// `any(...)` of `parts`, or the one part alone.
    pub fn any(mut parts: Vec<CfgPredicate>) -> Self {
        if parts.len() == 1 {
            parts.remove(0)
        } else {
            Self::Any(parts)
        }
    }

    /// `#[cfg(predicate)]`, an outer attribute.
    pub fn attribute(&self) -> S {
        let mut arguments = vec![S::token("(")];
        self.tokens(&mut arguments);
        arguments.push(S::token(")"));
        S::node(
            "attribute_item",
            vec![
                S::token("#"),
                S::token("["),
                S::node(
                    "attribute",
                    vec![
                        S::leaf("identifier", "cfg"),
                        S::node("token_tree", arguments).at("arguments"),
                    ],
                ),
                S::token("]"),
            ],
        )
    }

    /// The predicate's tokens, as an attribute's token tree holds them.
    fn tokens(&self, out: &mut Vec<S>) {
        match self {
            Self::Pair { key, value } => {
                out.push(S::leaf("identifier", *key));
                out.push(S::token("="));
                out.push(S::node(
                    "string_literal",
                    vec![
                        S::token("\""),
                        S::leaf("string_content", value.as_str()),
                        S::token("\""),
                    ],
                ));
            }
            Self::All(parts) | Self::Any(parts) => {
                let name = if matches!(self, Self::All(_)) {
                    "all"
                } else {
                    "any"
                };
                out.push(S::leaf("identifier", name));
                let mut inner = vec![S::token("(")];
                for (i, part) in parts.iter().enumerate() {
                    if i > 0 {
                        inner.push(S::token(","));
                    }
                    part.tokens(&mut inner);
                }
                inner.push(S::token(")"));
                out.push(S::node("token_tree", inner));
            }
        }
    }
}
