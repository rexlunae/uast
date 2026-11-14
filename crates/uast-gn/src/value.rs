use crate::{caller::Caller, unknown::Unknown};
use std::{collections::BTreeMap, fmt, rc::Rc};

/// The variables of a scope value, by name.
pub type Members = BTreeMap<Rc<str>, Value>;

/// A GN value (GN reference, "Language": types).
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Value {
    /// What an unset variable or a function with no result gives.
    #[default]
    None,
    Bool(bool),
    Int(i64),
    Str(Rc<str>),
    List(Rc<Vec<Value>>),
    /// A scope: a `{ ... }` evaluated as a value, or `invoker`, which also
    /// sees its template's caller.
    Scope(Rc<Members>, Caller),
    /// What the machine could not say, for a platform other than its own.
    Unknown(Rc<Unknown>),
}

impl Value {
    pub fn str(s: &str) -> Self {
        Self::Str(Rc::from(s))
    }

    pub fn list(items: Vec<Value>) -> Self {
        Self::List(Rc::new(items))
    }

    /// A scope value of `members` alone.
    pub fn scope(members: Members) -> Self {
        Self::Scope(Rc::new(members), Caller::default())
    }

    pub fn strings<I: IntoIterator<Item = S>, S: AsRef<str>>(items: I) -> Self {
        Self::list(items.into_iter().map(|s| Self::str(s.as_ref())).collect())
    }

    /// A value the machine could not give: `why`, and what the machine
    /// answers, if anything.
    pub fn unknown(why: &str, machine: Option<Value>) -> Self {
        Self::Unknown(Rc::new(Unknown {
            why: Rc::from(why),
            machine,
        }))
    }

    /// Why this value, or a value in it (a list's), is not known.
    pub fn unknown_in(&self) -> Option<Rc<str>> {
        match self {
            Self::Unknown(u) => Some(u.why.clone()),
            Self::List(items) => items.iter().find_map(Self::unknown_in),
            Self::Scope(members, _) => members.values().find_map(Self::unknown_in),
            _ => None,
        }
    }

    /// The value as the machine has it: a known value itself, an unknown
    /// one the machine's answer, or nothing when the machine has none.
    pub fn machine(&self) -> Option<Value> {
        match self {
            Self::Unknown(u) => u.machine.as_ref().and_then(Self::machine),
            Self::List(items) if items.iter().any(|i| i.unknown_in().is_some()) => items
                .iter()
                .map(Self::machine)
                .collect::<Option<Vec<_>>>()
                .map(Self::list),
            Self::Scope(members, caller) if members.values().any(|v| v.unknown_in().is_some()) => {
                let members = members
                    .iter()
                    .map(|(k, v)| Some((k.clone(), v.machine()?)))
                    .collect::<Option<Members>>()?;
                Some(Self::Scope(Rc::new(members), *caller))
            }
            other => Some(other.clone()),
        }
    }

    /// The type's name, for messages.
    pub fn type_name(&self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Bool(_) => "boolean",
            Self::Int(_) => "integer",
            Self::Str(_) => "string",
            Self::List(_) => "list",
            Self::Scope(..) => "scope",
            Self::Unknown(_) => "unknown value",
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_list(&self) -> Option<&[Value]> {
        match self {
            Self::List(items) => Some(items),
            _ => None,
        }
    }

    /// The value as `$value` puts it in a string: strings as they are,
    /// everything else as GN prints it.
    pub fn to_interpolated(&self) -> String {
        match self {
            Self::Str(s) => s.to_string(),
            other => other.to_string(),
        }
    }
}

impl fmt::Display for Value {
    /// How GN prints a value: strings quoted with `"`, `$` and `\` escaped.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::None => f.write_str("<void>"),
            Self::Bool(b) => write!(f, "{b}"),
            Self::Int(i) => write!(f, "{i}"),
            Self::Str(s) => {
                f.write_str("\"")?;
                for c in s.chars() {
                    if matches!(c, '"' | '$' | '\\') {
                        f.write_str("\\")?;
                    }
                    write!(f, "{c}")?;
                }
                f.write_str("\"")
            }
            Self::List(items) => {
                f.write_str("[")?;
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{item}")?;
                }
                f.write_str("]")
            }
            Self::Scope(members, _) => {
                f.write_str("{\n")?;
                for (name, value) in members.iter() {
                    writeln!(f, "  {name} = {value}")?;
                }
                f.write_str("}")
            }
            Self::Unknown(u) => write!(f, "<unknown: {}>", u.why),
        }
    }
}
