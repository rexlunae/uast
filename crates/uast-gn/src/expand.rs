//! String literals: escapes and `$name`, `${name}`, `${scope.member}`,
//! `${list[0]}` and `$0xFF` (GN reference, "Strings").
use crate::{Error, exec::text, frame::Frame, loader::Loader, scope::Scope, value::Value};
use uast_core::NodeId;

impl Loader<'_> {
    /// The value of the string literal `id`.
    pub(crate) fn expand(
        &mut self,
        frame: &Frame,
        scope: &Scope,
        id: NodeId,
    ) -> Result<Value, Error> {
        let file = frame.file.clone();
        let raw = text(&file, id);
        let body = &raw[1..raw.len() - 1];
        if !body.contains(['$', '\\']) {
            return Ok(Value::str(body));
        }
        let bytes = body.as_bytes();
        let mut out: Vec<u8> = Vec::with_capacity(body.len());
        // A string made with an unknown value is unknown: its reason, and
        // the string the machine's answers make, while each has one.
        let mut unknown: Option<(std::rc::Rc<str>, bool)> = None;
        let mut at = 0;
        while at < bytes.len() {
            match bytes[at] {
                b'\\' if matches!(bytes.get(at + 1), Some(b'"' | b'$' | b'\\')) => {
                    out.push(bytes[at + 1]);
                    at += 2;
                }
                b'$' => {
                    at += 1;
                    let (expression, next) = if bytes.get(at) == Some(&b'{') {
                        let close = body[at..].find('}').ok_or_else(|| {
                            self.error_at(frame, id, "\"${\" with no \"}\" after it")
                        })?;
                        (&body[at + 1..at + close], at + close + 1)
                    } else if body[at..].starts_with("0x") {
                        let hex = body.get(at + 2..at + 4).ok_or_else(|| {
                            self.error_at(frame, id, "\"$0x\" needs two hex digits")
                        })?;
                        let byte = u8::from_str_radix(hex, 16).map_err(|_| {
                            self.error_at(frame, id, format!("\"$0x{hex}\" is not a hex byte"))
                        })?;
                        out.push(byte);
                        at += 4;
                        continue;
                    } else {
                        let end = body[at..]
                            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                            .map_or(body.len(), |n| at + n);
                        if end == at {
                            return Err(self.error_at(
                                frame,
                                id,
                                "\"$\" must be followed by a name, \"{\" or \"0x\" (write \"\\$\" for a dollar sign)",
                            ));
                        }
                        (&body[at..end], end)
                    };
                    let value = self.interpolated(frame, scope, id, expression)?;
                    let value = match value.unknown_in() {
                        Some(why) => {
                            let machine = value.machine();
                            let answered = unknown.as_ref().is_none_or(|(_, a)| *a);
                            unknown = Some((
                                unknown.map_or(why, |(w, _)| w),
                                answered && machine.is_some(),
                            ));
                            machine.unwrap_or_default()
                        }
                        None => value,
                    };
                    out.extend_from_slice(value.to_interpolated().as_bytes());
                    at = next;
                }
                b => {
                    out.push(b);
                    at += 1;
                }
            }
        }
        let made = String::from_utf8(out)
            .map(|s| Value::str(&s))
            .map_err(|_| self.error_at(frame, id, "the string is not UTF-8"))?;
        Ok(match unknown {
            Some((why, answered)) => Value::unknown(&why, answered.then_some(made)),
            None => made,
        })
    }

    /// The value of `name`, `scope.member` or `list[index]` inside a string.
    fn interpolated(
        &mut self,
        frame: &Frame,
        scope: &Scope,
        id: NodeId,
        expression: &str,
    ) -> Result<Value, Error> {
        let expression = expression.trim();
        let name_end = expression.find(['.', '[']).unwrap_or(expression.len());
        let name = &expression[..name_end];
        let mut value = match self.lookup(frame, scope, name) {
            Some(value) => value,
            None => self.undefined_read(frame, id, name)?,
        };
        let mut rest = &expression[name_end..];
        while !rest.is_empty() {
            if let Some(after) = rest.strip_prefix('.') {
                let end = after.find(['.', '[']).unwrap_or(after.len());
                let member = &after[..end];
                value = match value {
                    Value::Scope(m, caller) => {
                        self.member(&m, caller, member).ok_or_else(|| {
                            self.error_at(frame, id, format!("the scope has no {member}"))
                        })?
                    }
                    Value::Unknown(u) => Value::unknown(
                        &u.why,
                        match &u.machine {
                            Some(Value::Scope(m, caller)) => self.member(m, *caller, member),
                            _ => None,
                        },
                    ),
                    other => {
                        return Err(self.error_at(
                            frame,
                            id,
                            format!("a {} has no members", other.type_name()),
                        ));
                    }
                };
                rest = &after[end..];
            } else if let Some(after) = rest.strip_prefix('[') {
                let end = after
                    .find(']')
                    .ok_or_else(|| self.error_at(frame, id, "\"[\" with no \"]\""))?;
                let index: usize = after[..end].trim().parse().map_err(|_| {
                    self.error_at(frame, id, format!("{:?} is not an index", &after[..end]))
                })?;
                value = match value {
                    Value::List(items) => items.get(index).cloned().ok_or_else(|| {
                        self.error_at(frame, id, format!("index {index} is past the end"))
                    })?,
                    Value::Unknown(u) => Value::unknown(
                        &u.why,
                        match &u.machine {
                            Some(Value::List(items)) => items.get(index).cloned(),
                            _ => None,
                        },
                    ),
                    other => {
                        return Err(self.error_at(
                            frame,
                            id,
                            format!("a {} cannot be indexed", other.type_name()),
                        ));
                    }
                };
                rest = &after[end + 1..];
            } else {
                return Err(self.error_at(frame, id, format!("cannot read {expression:?}")));
            }
        }
        Ok(value)
    }
}
